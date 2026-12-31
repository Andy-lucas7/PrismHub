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

use crate::{vdisplay, wide};

/// Versão travada: um pacote diferente deste não é instalado.
pub const URL: &str = "https://github.com/VirtualDrivers/Virtual-Display-Driver/releases/download/26.12.3/VirtualDisplayDriver-x64.Driver.Only.zip";
pub const SHA256: &str = "9238068c6288e05445381e7bfb111d71e1a554d44f5f9293d5156d181c83c066";
pub const INSTALL_ARG: &str = "--instalar-tela";
pub const REMOVE_ARG: &str = "--remover-tela";

/// Dispositivo "de raiz": não há hardware que o Windows detecte, então quem instala o cria.
pub(crate) struct Root {
    pub hardware_id: &'static str,
    pub class: GUID,
    pub class_name: PCWSTR,
}

/// Classe "Adaptadores de vídeo".
const SCREEN: Root =
    Root { hardware_id: r"Root\MttVDD", class: GUID::from_u128(0x4d36e968_e325_11ce_bfc1_08002be10318), class_name: w!("Display") };
const DATA: &str = r"C:\VirtualDisplayDriver";

/// Os erros de instalação de driver não têm texto no Windows: o código diz qual foi.
fn why(e: &windows::core::Error) -> String {
    format!("{} (0x{:08X})", e.message(), e.code().0).trim_start().to_owned()
}

pub fn verified(zip: &[u8]) -> bool {
    hash_is(zip, SHA256)
}

pub(crate) fn hash_is(bytes: &[u8], sha256: &str) -> bool {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect::<String>() == sha256
}

/// Pasta só de administrador onde ficam os arquivos que o PrismHub instalou.
pub(crate) fn home(what: &str) -> Result<PathBuf, String> {
    // Pela API, e não pela variável de ambiente, que a pessoa comum consegue trocar.
    let p = unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None) }.map_err(|e| why(&e))?;
    let dir = unsafe { p.to_string() }.map_err(|e| e.to_string());
    unsafe { CoTaskMemFree(Some(p.0.cast())) };
    Ok(Path::new(&dir?).join("PrismHub").join(what))
}

/// "none": sem driver. "ours": instalado por aqui (dá para remover). "other": já estava no PC.
pub fn state() -> &'static str {
    match (vdisplay::installed(), home("tela").is_ok_and(|d| d.join("MttVDD.inf").exists())) {
        (false, _) => "none",
        (true, true) => "ours",
        (true, false) => "other",
    }
}

pub(crate) fn system(exe: &str) -> Result<PathBuf, String> {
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

/// Os dispositivos com o identificador do driver, presentes ou não.
fn devices(root: &Root) -> Result<(Devices, Vec<SP_DEVINFO_DATA>), String> {
    let fail = |e: windows::core::Error| why(&e);
    unsafe {
        let set = Devices(SetupDiGetClassDevsW(Some(&root.class), PCWSTR::null(), HWND::default(), SETUP_DI_GET_CLASS_DEVS_FLAGS(0)).map_err(fail)?);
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
            if wide.split(|c| *c == 0).any(|id| String::from_utf16_lossy(id).eq_ignore_ascii_case(root.hardware_id)) {
                found.push(d);
            }
        }
        Ok((set, found))
    }
}

/// Cria o dispositivo e instala o driver nele. `false`: ele já existia.
pub(crate) fn add_device(root: &Root, inf: &Path) -> Result<bool, String> {
    let fail = |e: windows::core::Error| why(&e);
    let id: Vec<u8> = root.hardware_id.encode_utf16().chain([0, 0]).flat_map(u16::to_le_bytes).collect();
    unsafe {
        let made = if devices(root)?.1.is_empty() {
            let set = Devices(SetupDiCreateDeviceInfoList(Some(&root.class), HWND::default()).map_err(fail)?);
            let mut d = empty_device();
            SetupDiCreateDeviceInfoW(set.0, root.class_name, &root.class, PCWSTR::null(), HWND::default(), DICD_GENERATE_ID, Some(&mut d)).map_err(fail)?;
            SetupDiSetDeviceRegistryPropertyW(set.0, &mut d, SPDRP_HARDWAREID, Some(&id)).map_err(fail)?;
            SetupDiCallClassInstaller(DIF_REGISTERDEVICE, set.0, Some(&d)).map_err(fail)?;
            true
        } else {
            false
        };
        let mut reboot = BOOL(0);
        let r = UpdateDriverForPlugAndPlayDevicesW(HWND::default(), &HSTRING::from(root.hardware_id), &HSTRING::from(inf.as_os_str()), INSTALLFLAG_FORCE, Some(&mut reboot));
        if let Err(e) = r {
            // Não deixa para trás um dispositivo sem driver.
            if made {
                let _ = remove_devices(root);
            }
            return Err(format!("o Windows não instalou o driver: {}", why(&e)));
        }
        Ok(made)
    }
}

/// Reinicia o dispositivo: é quando o driver lê o arquivo de modos.
fn restart_devices() -> Result<(), String> {
    let fail = |e: windows::core::Error| format!("o monitor virtual não reiniciou: {}. Reinicie o PC.", why(&e));
    let (set, found) = devices(&SCREEN)?;
    for d in found {
        let change = SP_PROPCHANGE_PARAMS {
            ClassInstallHeader: SP_CLASSINSTALL_HEADER { cbSize: size_of::<SP_CLASSINSTALL_HEADER>() as u32, InstallFunction: DIF_PROPERTYCHANGE },
            StateChange: DICS_PROPCHANGE,
            Scope: DICS_FLAG_GLOBAL,
            HwProfile: 0,
        };
        unsafe {
            SetupDiSetClassInstallParamsW(set.0, Some(&d), Some(&change.ClassInstallHeader), size_of::<SP_PROPCHANGE_PARAMS>() as u32).map_err(fail)?;
            SetupDiCallClassInstaller(DIF_PROPERTYCHANGE, set.0, Some(&d)).map_err(fail)?;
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

/// `true`: só termina quando o Windows reiniciar.
pub(crate) fn remove_devices(root: &Root) -> Result<bool, String> {
    let (set, found) = devices(root)?;
    let mut pending = false;
    for d in found {
        unsafe {
            let inf = published(set.0, &d);
            let mut reboot = BOOL(0);
            DiUninstallDevice(HWND::default(), set.0, &d, 0, Some(&mut reboot)).map_err(|e| why(&e))?;
            pending |= reboot.as_bool();
            if let Some(inf) = inf {
                let _ = SetupUninstallOEMInfW(PCWSTR(inf.as_ptr()), SUOI_FORCEDELETE, None);
            }
        }
    }
    Ok(pending)
}

/// Instala, ou reinstala para acrescentar `modes` (largura, altura) de outro celular.
pub fn install(zip: &Path, modes: &[(u32, u32)]) -> Result<(), String> {
    let io = |e: std::io::Error| e.to_string();
    let bytes = std::fs::read(zip).map_err(io)?;
    if !verified(&bytes) {
        return Err("o pacote baixado não é o esperado".into());
    }
    // Daqui em diante só a cópia na pasta de administrador, que ninguém troca no meio.
    let dir = home("tela")?;
    std::fs::create_dir_all(&dir).map_err(io)?;
    let copy = dir.join("driver.zip");
    std::fs::write(&copy, &bytes).map_err(io)?;
    run("tar.exe", &["-xf".as_ref(), copy.as_os_str(), "-C".as_ref(), dir.as_os_str()])?;
    let settings = Path::new(DATA).join("vdd_settings.xml");
    std::fs::create_dir_all(DATA).map_err(io)?;
    if !settings.exists() {
        std::fs::copy(dir.join("vdd_settings.xml"), &settings).map_err(io)?;
    }
    let mut xml = std::fs::read_to_string(&settings).map_err(io)?;
    for &(w, h) in modes {
        if let Some(new) = wide::with_mode(&xml, w, h) {
            xml = new;
        }
    }
    std::fs::write(&settings, xml).map_err(io)?;
    // Criado agora, o dispositivo já lê o arquivo; um que já existia precisa reiniciar.
    if !add_device(&SCREEN, &dir.join("MttVDD.inf"))? {
        restart_devices()?;
    }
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
    remove_devices(&SCREEN)?;
    let _ = std::fs::remove_dir_all(DATA);
    let _ = std::fs::remove_dir_all(home("tela")?);
    Ok(())
}
