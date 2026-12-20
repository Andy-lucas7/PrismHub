//! "Sobre o dispositivo": processador, placa de vídeo, memória, armazenamento, tela, Windows.
//! Lido uma vez (é tudo estático durante a sessão), fora do quadro.

use windows::core::{w, PCWSTR};
use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

/// Um disco do aparelho: letra, nome do volume e espaço em GB.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Disk {
    pub letter: String,
    pub label: String,
    pub free_gb: f32,
    pub total_gb: f32,
}

#[derive(Clone, Debug, Default)]
pub struct DeviceInfo {
    /// Todos os discos fixos e removíveis, o do sistema primeiro.
    pub disks: Vec<Disk>,
    pub cpu: String,
    pub threads: usize,
    pub gpu: String,
    pub ram_gb: f32,
    /// Disco do sistema: (livre, total) em GB.
    pub disk_gb: Option<(f32, f32)>,
    pub display: String,
    pub windows: String,
    pub app_version: &'static str,
}

impl DeviceInfo {
    /// `gpu` vem do adapter já aberto pelo motor (nome real usado no render).
    pub fn read(gpu: &str) -> Self {
        Self {
            cpu: reg_string(w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0"), w!("ProcessorNameString"))
                .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
                .unwrap_or_else(|| "Desconhecido".into()),
            threads: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0),
            gpu: gpu.to_string(),
            ram_gb: ram_gb(),
            disk_gb: disk_gb(),
            disks: disks(),
            display: display(),
            windows: windows_version(),
            app_version: env!("CARGO_PKG_VERSION"),
        }
    }
}

fn reg_string(key: PCWSTR, value: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 512];
    let mut size = (buf.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key, value, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut size))
    };
    if rc.is_err() {
        return None;
    }
    let len = (size as usize / 2).saturating_sub(1).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]).trim().to_string())
}

fn reg_dword(key: PCWSTR, value: PCWSTR) -> Option<u32> {
    let mut v = 0u32;
    let mut size = 4u32;
    let rc = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key, value, RRF_RT_REG_DWORD, None, Some((&mut v as *mut u32).cast()), Some(&mut size))
    };
    rc.is_ok().then_some(v)
}

fn ram_gb() -> f32 {
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_err() {
        return 0.0;
    }
    m.ullTotalPhys as f32 / (1024.0 * 1024.0 * 1024.0)
}

fn disk_gb() -> Option<(f32, f32)> {
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()) + "\\";
    let wide: Vec<u16> = drive.encode_utf16().chain(std::iter::once(0)).collect();
    let (mut free, mut total) = (0u64, 0u64);
    unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), None, Some(&mut total), Some(&mut free)) }.ok()?;
    let gb = |b: u64| b as f32 / 1_000_000_000.0;
    Some((gb(free), gb(total)))
}

fn disks() -> Vec<Disk> {
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()).to_uppercase();
    let mask = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = format!("{}:", (b'A' + i as u8) as char);
        let root: Vec<u16> = format!("{letter}\\").encode_utf16().chain(std::iter::once(0)).collect();
        let kind = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) };
        if kind != DRIVE_FIXED && kind != DRIVE_REMOVABLE {
            continue;
        }
        let (mut free, mut total) = (0u64, 0u64);
        if unsafe { GetDiskFreeSpaceExW(PCWSTR(root.as_ptr()), None, Some(&mut total), Some(&mut free)) }.is_err() || total == 0 {
            continue;
        }
        let mut name = [0u16; 261];
        let label = if unsafe { GetVolumeInformationW(PCWSTR(root.as_ptr()), Some(&mut name), None, None, None, None) }.is_ok() {
            let n = name.iter().position(|c| *c == 0).unwrap_or(name.len());
            String::from_utf16_lossy(&name[..n])
        } else {
            String::new()
        };
        let gb = |b: u64| b as f32 / 1_000_000_000.0;
        out.push(Disk { letter, label, free_gb: gb(free), total_gb: gb(total) });
    }
    out.sort_by_key(|d| d.letter != system);
    out
}

fn display() -> String {
    let mut mode = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
    if unsafe { EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut mode) }.as_bool() {
        format!("{} × {} · {} Hz", mode.dmPelsWidth, mode.dmPelsHeight, mode.dmDisplayFrequency)
    } else {
        "Desconhecida".into()
    }
}

fn windows_version() -> String {
    let key = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let build: u32 = reg_string(key, w!("CurrentBuild")).and_then(|b| b.parse().ok()).unwrap_or(0);
    // ProductName ainda diz "Windows 10" no 11; a versão de verdade vem do build.
    let name = if build >= 22000 { "Windows 11" } else { "Windows 10" };
    let edition = reg_string(key, w!("EditionID")).unwrap_or_default();
    let display = reg_string(key, w!("DisplayVersion")).unwrap_or_default();
    let ubr = reg_dword(key, w!("UBR")).map(|u| format!(".{u}")).unwrap_or_default();
    format!("{name} {edition} {display} · build {build}{ubr}").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Diagonal da tela principal em polegadas (pelo tamanho físico que o monitor informa).
pub fn primary_diagonal_inches() -> Option<f32> {
    use windows::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, HORZSIZE, VERTSIZE};
    unsafe {
        let dc = GetDC(None);
        let w = GetDeviceCaps(dc, HORZSIZE) as f32;
        let h = GetDeviceCaps(dc, VERTSIZE) as f32;
        ReleaseDC(None, dc);
        (w > 0.0 && h > 0.0).then(|| (w * w + h * h).sqrt() / 25.4)
    }
}
