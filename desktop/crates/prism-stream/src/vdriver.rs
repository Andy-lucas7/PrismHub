//! Instala e remove o driver do monitor virtual (Virtual Display Driver, MIT, assinado pela SignPath
//! Foundation). Nada dele vem com o PrismHub: o pacote é baixado quando a pessoa pede, e tudo aqui,
//! fora `state`, roda numa cópia do app aberta como administrador.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use windows::core::{w, GUID, HSTRING, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Foundation::{BOOL, HWND};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::{RegCloseKey, RegQueryValueExW, KEY_QUERY_VALUE};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

use crate::vdisplay;

/// Versão travada: um pacote diferente deste não é instalado.
pub const URL: &str = "https://github.com/VirtualDrivers/Virtual-Display-Driver/releases/download/26.12.3/VirtualDisplayDriver-x64.Driver.Only.zip";
pub const SHA256: &str = "9238068c6288e05445381e7bfb111d71e1a554d44f5f9293d5156d181c83c066";
pub const INSTALL_ARG: &str = "--instalar-tela";
pub const REMOVE_ARG: &str = "--remover-tela";

const HARDWARE_ID: &str = r"Root\MttVDD";
/// Classe "Adaptadores de vídeo".
const DISPLAY_CLASS: GUID = GUID::from_u128(0x4d36e968_e325_11ce_bfc1_08002be10318);
const DATA: &str = r"C:\VirtualDisplayDriver";

pub fn verified(zip: &[u8]) -> bool {
    Sha256::digest(zip).iter().map(|b| format!("{b:02x}")).collect::<String>() == SHA256
}

/// Pasta só de administrador onde ficam os arquivos que o PrismHub instalou.
fn home() -> Result<PathBuf, String> {
    // Pela API, e não pela variável de ambiente, que a pessoa comum consegue trocar.
    let p = unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None) }.map_err(|e| e.message())?;
    let dir = unsafe { p.to_string() }.map_err(|e| e.to_string());
    unsafe { CoTaskMemFree(Some(p.0.cast())) };
    Ok(Path::new(&dir?).join("PrismHub").join("tela"))
}

/// "none": sem driver. "ours": instalado por aqui (dá para remover). "other": já estava no PC.
pub fn state() -> &'static str {
    match (vdisplay::installed(), home().is_ok_and(|d| d.join("MttVDD.inf").exists())) {
        (false, _) => "none",
        (true, true) => "ours",
        (true, false) => "other",
    }
}

fn system(exe: &str) -> Result<PathBuf, String> {
    let mut buf = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if n == 0 || n >= buf.len() {
        return Err("pasta do Windows não encontrada".into());
    }
    Ok(Path::new(&String::from_utf16_lossy(&buf[..n])).join(exe))
}

fn run(exe: &str, args: &[&std::ffi::OsStr]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let s = std::process::Command::new(system(exe)?).args(args).creation_flags(NO_WINDOW).status().map_err(|e| e.to_string())?;
    s.success().then_some(()).ok_or_else(|| format!("{exe} falhou ({s})"))
}

struct Devices(HDEVINFO);

impl Drop for Devices {
    fn drop(&mut self) {
        unsafe {
            let _ = SetupDiDestroyDeviceInfoList(self.0);
        }
    }
}

fn empty_device() -> SP_DEVINFO_DATA {
    SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() }
}

/// Os dispositivos de vídeo com o identificador do driver, presentes ou não.
fn devices() -> Result<(Devices, Vec<SP_DEVINFO_DATA>), String> {
    let fail = |e: windows::core::Error| e.message();
    unsafe {
        let set = Devices(SetupDiGetClassDevsW(Some(&DISPLAY_CLASS), PCWSTR::null(), HWND::default(), SETUP_DI_GET_CLASS_DEVS_FLAGS(0)).map_err(fail)?);
        let mut found = Vec::new();
        for i in 0.. {
            let mut d = empty_device();
            if SetupDiEnumDeviceInfo(set.0, i, &mut d).is_err() {
                break;
            }
            let mut buf = [0u8; 1024];
            if SetupDiGetDeviceRegistryPropertyW(set.0, &d, SPDRP_HARDWAREID, None, Some(&mut buf), None).is_err() {
                continue;
            }
            let wide: Vec<u16> = buf.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
            if wide.split(|c| *c == 0).any(|id| String::from_utf16_lossy(id).eq_ignore_ascii_case(HARDWARE_ID)) {
                found.push(d);
            }
        }
        Ok((set, found))
    }
}

/// Cria o dispositivo "de raiz" (não há hardware que o Windows detecte) e instala o driver nele.
fn add_device(inf: &Path) -> Result<(), String> {
    let fail = |e: windows::core::Error| e.message();
    let id: Vec<u8> = HARDWARE_ID.encode_utf16().chain([0, 0]).flat_map(u16::to_le_bytes).collect();
    unsafe {
        let made = if devices()?.1.is_empty() {
            let set = Devices(SetupDiCreateDeviceInfoList(Some(&DISPLAY_CLASS), HWND::default()).map_err(fail)?);
            let mut d = empty_device();
            SetupDiCreateDeviceInfoW(set.0, w!("Display"), &DISPLAY_CLASS, PCWSTR::null(), HWND::default(), DICD_GENERATE_ID, Some(&mut d)).map_err(fail)?;
            SetupDiSetDeviceRegistryPropertyW(set.0, &mut d, SPDRP_HARDWAREID, Some(&id)).map_err(fail)?;
            SetupDiCallClassInstaller(DIF_REGISTERDEVICE, set.0, Some(&d)).map_err(fail)?;
            true
        } else {
            false
        };
        let mut reboot = BOOL(0);
        let r = UpdateDriverForPlugAndPlayDevicesW(HWND::default(), &HSTRING::from(HARDWARE_ID), &HSTRING::from(inf.as_os_str()), INSTALLFLAG_FORCE, Some(&mut reboot));
        if let Err(e) = r {
            // Não deixa para trás um dispositivo sem driver.
            if made {
                let _ = remove_devices();
            }
            return Err(format!("o Windows não instalou o driver: {}", e.message()));
        }
    }
    Ok(())
}

/// Nome do INF como o Windows o guardou (`oemNN.inf`).
unsafe fn published(set: HDEVINFO, d: &SP_DEVINFO_DATA) -> Option<Vec<u16>> {
    let key = SetupDiOpenDevRegKey(set, d, DICS_FLAG_GLOBAL.0, 0, DIREG_DRV, KEY_QUERY_VALUE.0).ok()?;
    let mut buf = [0u16; 260];
    let mut len = size_of_val(&buf) as u32;
    let r = RegQueryValueExW(key, w!("InfPath"), None, None, Some(buf.as_mut_ptr().cast()), Some(&mut len));
    let _ = RegCloseKey(key);
    r.is_ok().then(|| buf[..len as usize / 2].iter().copied().take_while(|c| *c != 0).chain([0]).collect())
}

fn remove_devices() -> Result<(), String> {
    let (set, found) = devices()?;
    for mut d in found {
        unsafe {
            let inf = published(set.0, &d);
            SetupDiCallClassInstaller(DIF_REMOVE, set.0, Some(&d)).map_err(|e| e.message())?;
            if let Some(inf) = inf {
                let _ = SetupUninstallOEMInfW(PCWSTR(inf.as_ptr()), SUOI_FORCEDELETE, None);
            }
        }
        let _ = &mut d;
    }
    Ok(())
}

pub fn install(zip: &Path) -> Result<(), String> {
    let io = |e: std::io::Error| e.to_string();
    let bytes = std::fs::read(zip).map_err(io)?;
    if !verified(&bytes) {
        return Err("o pacote baixado não é o esperado".into());
    }
    // Daqui em diante só a cópia na pasta de administrador, que ninguém troca no meio.
    let dir = home()?;
    std::fs::create_dir_all(&dir).map_err(io)?;
    let copy = dir.join("driver.zip");
    std::fs::write(&copy, &bytes).map_err(io)?;
    run("tar.exe", &["-xf".as_ref(), copy.as_os_str(), "-C".as_ref(), dir.as_os_str()])?;
    let settings = Path::new(DATA).join("vdd_settings.xml");
    std::fs::create_dir_all(DATA).map_err(io)?;
    if !settings.exists() {
        std::fs::copy(dir.join("vdd_settings.xml"), &settings).map_err(io)?;
    }
    // O app comum acrescenta modos aqui. S-1-5-32-545 = grupo Usuários.
    run("icacls.exe", &[settings.as_os_str(), "/grant".as_ref(), "*S-1-5-32-545:M".as_ref()])?;
    add_device(&dir.join("MttVDD.inf"))?;
    let until = Instant::now() + Duration::from_secs(20);
    while !vdisplay::installed() {
        if Instant::now() > until {
            return Err("o driver foi instalado, mas o monitor virtual não apareceu. Reinicie o PC.".into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    // O Windows liga o monitor novo sozinho: fica desligado até uma transmissão pedir.
    std::thread::sleep(Duration::from_secs(1));
    vdisplay::detach();
    Ok(())
}

pub fn remove() -> Result<(), String> {
    if state() == "other" {
        return Err("esse driver não foi instalado pelo PrismHub".into());
    }
    remove_devices()?;
    let _ = std::fs::remove_dir_all(DATA);
    let _ = std::fs::remove_dir_all(home()?);
    Ok(())
}
