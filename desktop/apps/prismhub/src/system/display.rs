//! A tela onde o PrismHub está: resolução, taxa de atualização, escala, HDR e projeção, como em
//! Configurações > Sistema > Tela. Nada aqui pede administrador.

use windows::core::PCWSTR;
use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, DisplayConfigSetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
    DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE, DISPLAYCONFIG_DEVICE_INFO_TYPE,
    DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE,
    DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME, DISPLAYCONFIG_TOPOLOGY_ID, QDC_DATABASE_CURRENT, QDC_ONLY_ACTIVE_PATHS,
};
use windows::Win32::Foundation::{HWND, LUID};
use windows::Win32::Graphics::Gdi::{
    ChangeDisplaySettingsExW, EnumDisplaySettingsW, GetMonitorInfoW, MonitorFromWindow, CDS_TEST, CDS_TYPE, CDS_UPDATEREGISTRY, DEVMODEW,
    DISP_CHANGE_SUCCESSFUL, DM_DISPLAYFREQUENCY, DM_PELSHEIGHT, DM_PELSWIDTH, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE, MONITORINFOEXW,
    MONITOR_DEFAULTTONEAREST,
};

/// Degraus de escala do Windows, em %.
const SCALES: [u32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];
// Ler e gravar a escala não têm binding público; são os pedidos que o app Configurações usa.
const GET_DPI_SCALE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(-3);
const SET_DPI_SCALE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(-4);

#[repr(C)]
struct DpiScaleGet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    // Passos relativos ao recomendado.
    min: i32,
    cur: i32,
    max: i32,
}

#[repr(C)]
struct DpiScaleSet {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    step: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub hz: u32,
}

/// Escala atual, a recomendada e as que a tela aceita.
#[derive(Clone, Debug)]
pub struct Scale {
    pub current: u32,
    pub recommended: u32,
    pub options: Vec<u32>,
}

/// Ids do caminho ativo na API CCD.
#[derive(Clone, Copy, Debug)]
struct Path {
    adapter: LUID,
    source: u32,
    target: u32,
}

#[derive(Clone, Debug)]
pub struct Screen {
    /// Nome GDI (`\\.\DISPLAY1`), terminado em zero.
    device: [u16; 32],
    path: Option<Path>,
    pub mode: Mode,
    pub modes: Vec<Mode>,
    pub scale: Option<Scale>,
    /// `None` = a tela não faz HDR.
    pub hdr: Option<bool>,
}

impl Screen {
    /// Resoluções, da maior para a menor.
    pub fn resolutions(&self) -> Vec<(u32, u32)> {
        let mut v: Vec<(u32, u32)> = self.modes.iter().map(|m| (m.width, m.height)).collect();
        v.sort_unstable_by(|a, b| b.cmp(a));
        v.dedup();
        v
    }

    /// Taxas aceitas na resolução atual, da maior para a menor.
    pub fn rates(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self.modes.iter().filter(|m| (m.width, m.height) == (self.mode.width, self.mode.height)).map(|m| m.hz).collect();
        v.sort_unstable_by(|a, b| b.cmp(a));
        v.dedup();
        v
    }

    /// Modo para trocar de resolução: mantém a taxa atual se der, senão a maior.
    pub fn with_resolution(&self, width: u32, height: u32) -> Option<Mode> {
        let at = || self.modes.iter().filter(move |m| m.width == width && m.height == height);
        at().find(|m| m.hz == self.mode.hz).or_else(|| at().max_by_key(|m| m.hz)).copied()
    }
}

fn devmode() -> DEVMODEW {
    DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() }
}

fn mode_of(d: &DEVMODEW) -> Mode {
    Mode { width: d.dmPelsWidth, height: d.dmPelsHeight, hz: d.dmDisplayFrequency }
}

/// A tela onde está a janela `hwnd` (bloqueia alguns ms; chamar fora do quadro).
pub fn screen_of(hwnd: isize) -> Option<Screen> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: `info` tem o tamanho informado.
    unsafe {
        let monitor = MonitorFromWindow(HWND(hwnd as _), MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(monitor, &mut info.monitorInfo).as_bool() {
            return None;
        }
    }
    let device = info.szDevice;
    let name = PCWSTR(device.as_ptr());
    let mut d = devmode();
    // SAFETY: nome terminado em zero e DEVMODE com o tamanho informado.
    if !unsafe { EnumDisplaySettingsW(name, ENUM_CURRENT_SETTINGS, &mut d) }.as_bool() {
        return None;
    }
    let mode = mode_of(&d);
    let mut modes = Vec::new();
    for i in 0.. {
        let mut d = devmode();
        // SAFETY: como acima.
        if !unsafe { EnumDisplaySettingsW(name, ENUM_DISPLAY_SETTINGS_MODE(i), &mut d) }.as_bool() {
            break;
        }
        let m = mode_of(&d);
        if d.dmBitsPerPel == 32 && m.height >= 720 && !modes.contains(&m) {
            modes.push(m);
        }
    }
    let path = path_of(&device);
    Some(Screen { device, path, mode, modes, scale: path.and_then(scale), hdr: path.and_then(hdr) })
}

fn change(device: &[u16; 32], mode: Mode, flags: CDS_TYPE) -> bool {
    let mut d = devmode();
    d.dmPelsWidth = mode.width;
    d.dmPelsHeight = mode.height;
    d.dmDisplayFrequency = mode.hz;
    d.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
    // SAFETY: nome terminado em zero e DEVMODE preenchido.
    unsafe { ChangeDisplaySettingsExW(PCWSTR(device.as_ptr()), Some(&d), HWND::default(), flags, None) == DISP_CHANGE_SUCCESSFUL }
}

/// Aplica o modo só por agora (reiniciar o PC desfaz). `false` = a tela recusou.
pub fn try_mode(screen: &Screen, mode: Mode) -> bool {
    !super::test_copy() && change(&screen.device, mode, CDS_TEST) && change(&screen.device, mode, CDS_TYPE(0))
}

/// Grava o modo como o do Windows. Com um monitor virtual ligado não grava nada: a topologia
/// temporária da transmissão não pode virar a do PC.
pub fn keep_mode(screen: &Screen, mode: Mode) {
    if !virtual_active() {
        change(&screen.device, mode, CDS_UPDATEREGISTRY);
    }
}

/// Volta a um modo que já estava valendo.
pub fn restore_mode(screen: &Screen, mode: Mode) {
    change(&screen.device, mode, CDS_TYPE(0));
}

fn active_paths() -> Vec<DISPLAYCONFIG_PATH_INFO> {
    // SAFETY: os vetores têm os tamanhos que o Windows pediu.
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).0 != 0 {
            return Vec::new();
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None).0 != 0 {
            return Vec::new();
        }
        paths.truncate(np as usize);
        paths
    }
}

fn header<T>(kind: DISPLAYCONFIG_DEVICE_INFO_TYPE, adapter: LUID, id: u32) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: kind, size: std::mem::size_of::<T>() as u32, adapterId: adapter, id }
}

fn path_of(device: &[u16; 32]) -> Option<Path> {
    active_paths().iter().find_map(|p| {
        let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
            header: header::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, p.sourceInfo.adapterId, p.sourceInfo.id),
            ..Default::default()
        };
        // SAFETY: o cabeçalho informa o tamanho da estrutura.
        let ok = unsafe { DisplayConfigGetDeviceInfo(&mut name.header) } == 0;
        (ok && name.viewGdiDeviceName == *device).then_some(Path { adapter: p.sourceInfo.adapterId, source: p.sourceInfo.id, target: p.targetInfo.id })
    })
}

/// Há um monitor virtual (driver VDD/MTT) ativo agora.
pub fn virtual_active() -> bool {
    active_paths().iter().any(|p| {
        let mut t = DISPLAYCONFIG_TARGET_DEVICE_NAME {
            header: header::<DISPLAYCONFIG_TARGET_DEVICE_NAME>(DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, p.targetInfo.adapterId, p.targetInfo.id),
            ..Default::default()
        };
        // SAFETY: o cabeçalho informa o tamanho da estrutura.
        if unsafe { DisplayConfigGetDeviceInfo(&mut t.header) } != 0 {
            return false;
        }
        let name = String::from_utf16_lossy(&t.monitorFriendlyDeviceName);
        name.contains("VDD") || name.contains("MTT")
    })
}

fn dpi_steps(path: Path) -> Option<DpiScaleGet> {
    let mut g = DpiScaleGet { header: header::<DpiScaleGet>(GET_DPI_SCALE, path.adapter, path.source), min: 0, cur: 0, max: 0 };
    // SAFETY: o cabeçalho informa o tamanho da estrutura inteira.
    (unsafe { DisplayConfigGetDeviceInfo(&mut g.header) } == 0).then_some(g)
}

fn scale_from(min: i32, cur: i32, max: i32) -> Option<Scale> {
    let recommended = usize::try_from(min.checked_neg()?).ok()?;
    let at = |step: i32| SCALES.get(usize::try_from(recommended as i32 + step).ok()?).copied();
    Some(Scale { current: at(cur.clamp(min, max.max(min)))?, recommended: at(0)?, options: (min..=max).filter_map(at).collect() })
}

fn scale(path: Path) -> Option<Scale> {
    let g = dpi_steps(path)?;
    scale_from(g.min, g.cur, g.max)
}

/// Troca a escala (o Windows aplica e grava na hora).
pub fn set_scale(screen: &Screen, percent: u32) -> bool {
    if super::test_copy() {
        return false;
    }
    let Some((path, scale)) = screen.path.zip(screen.scale.as_ref()) else { return false };
    let index = |p: u32| SCALES.iter().position(|s| *s == p);
    let (Some(want), Some(recommended)) = (index(percent), index(scale.recommended)) else { return false };
    let set = DpiScaleSet { header: header::<DpiScaleSet>(SET_DPI_SCALE, path.adapter, path.source), step: want as i32 - recommended as i32 };
    // SAFETY: como acima.
    unsafe { DisplayConfigSetDeviceInfo(&set.header) == 0 }
}

fn hdr(path: Path) -> Option<bool> {
    let mut info = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
        header: header::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>(DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, path.adapter, path.target),
        ..Default::default()
    };
    // SAFETY: como acima; `value` é o campo de bits (1 = suporta, 2 = ligado, 8 = bloqueado).
    let bits = unsafe {
        if DisplayConfigGetDeviceInfo(&mut info.header) != 0 {
            return None;
        }
        info.Anonymous.value
    };
    (bits & 1 != 0 && bits & 8 == 0).then_some(bits & 2 != 0)
}

pub fn set_hdr(screen: &Screen, on: bool) -> bool {
    if super::test_copy() {
        return false;
    }
    let Some(path) = screen.path else { return false };
    let mut set = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE {
        header: header::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>(DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE, path.adapter, path.target),
        ..Default::default()
    };
    set.Anonymous.value = u32::from(on);
    // SAFETY: como acima.
    unsafe { DisplayConfigSetDeviceInfo(&set.header) == 0 }
}

/// Projeção atual (Win+P): 0 só PC, 1 duplicar, 2 estender, 3 só a segunda tela.
pub fn projection() -> Option<usize> {
    // SAFETY: os vetores têm os tamanhos que o Windows pediu.
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_DATABASE_CURRENT, &mut np, &mut nm).0 != 0 {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        let mut topology = DISPLAYCONFIG_TOPOLOGY_ID::default();
        if QueryDisplayConfig(QDC_DATABASE_CURRENT, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), Some(&mut topology)).0 != 0 {
            return None;
        }
        [1, 2, 4, 8].iter().position(|t| *t == topology.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_steps_are_relative_to_recommended() {
        // Recomendado 150% (dois passos acima de 100%), em uso 125%, vai até 225%.
        let s = scale_from(-2, -1, 3).unwrap();
        assert_eq!((s.current, s.recommended), (125, 150));
        assert_eq!(s.options, [100, 125, 150, 175, 200, 225]);
    }

    #[test]
    fn resolution_keeps_the_rate_when_it_can() {
        let m = |width, height, hz| Mode { width, height, hz };
        let screen = Screen {
            device: [0; 32],
            path: None,
            mode: m(1920, 1080, 144),
            modes: vec![m(1920, 1080, 144), m(1920, 1080, 60), m(2560, 1440, 120), m(2560, 1440, 144), m(1280, 720, 60)],
            scale: None,
            hdr: None,
        };
        assert_eq!(screen.resolutions(), [(2560, 1440), (1920, 1080), (1280, 720)]);
        assert_eq!(screen.rates(), [144, 60]);
        assert_eq!(screen.with_resolution(2560, 1440), Some(m(2560, 1440, 144)));
        assert_eq!(screen.with_resolution(1280, 720), Some(m(1280, 720, 60)));
    }

    /// `cargo test -- --ignored screen_probe --nocapture`: só lê a tela principal.
    #[test]
    #[ignore]
    fn screen_probe() {
        let s = screen_of(0).expect("tela");
        println!("{:?} hz={:?} escala={:?} hdr={:?} projeção={:?} virtual={}", s.mode, s.rates(), s.scale, s.hdr, projection(), virtual_active());
    }
}
