//! Telas ligadas, com o nome que a pessoa reconhece (TV, Monitor, Tela do aparelho), e a mudança
//! da janela da frente de uma para outra.

use windows::core::PCWSTR;
use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsZoomed, SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOZORDER, SW_MAXIMIZE, SW_RESTORE};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Builtin,
    Tv,
    Monitor,
}

#[derive(Clone, Debug)]
pub struct Screen {
    pub handle: isize,
    /// Número do Windows (`\\.\DISPLAYn`), para a ordem e a numeração.
    number: u32,
    pub rect: RECT,
    work: RECT,
    kind: Kind,
    pub label: String,
}

fn wide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())])
}

/// TV: o nome diz, ou é uma tela HDMI grande demais para mesa. Nenhum dado do Windows diz "é TV";
/// na dúvida fica "Monitor".
fn classify(technology: i32, name: &str, inches: Option<f32>) -> Kind {
    // LVDS, DisplayPort/UDI embutidos e a saída "interna".
    if matches!(technology, 6 | 11 | 13) || technology == i32::MIN {
        return Kind::Builtin;
    }
    let named = name.to_ascii_uppercase().split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w.ends_with("TV"));
    if named || (technology == 5 && inches.is_some_and(|d| d >= 39.0)) {
        Kind::Tv
    } else {
        Kind::Monitor
    }
}

/// Diagonal em polegadas pelo EDID que o Windows guarda no registro.
fn inches(device_path: &str) -> Option<f32> {
    // "\\?\DISPLAY#GSM5BBF#5&abc&0&UID4353#{guid}"
    let mut parts = device_path.split('#').skip(1);
    let (model, instance) = (parts.next()?, parts.next()?);
    let key: Vec<u16> = format!("SYSTEM\\CurrentControlSet\\Enum\\DISPLAY\\{model}\\{instance}\\Device Parameters\0").encode_utf16().collect();
    let value: Vec<u16> = "EDID\0".encode_utf16().collect();
    let mut edid = [0u8; 512];
    let mut size = edid.len() as u32;
    let rc = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()), RRF_RT_REG_BINARY, None, Some(edid.as_mut_ptr().cast()), Some(&mut size))
    };
    if rc.0 != 0 || size < 23 || edid[21] == 0 || edid[22] == 0 {
        return None;
    }
    Some(f32::from(edid[21]).hypot(f32::from(edid[22])) / 2.54)
}

/// (nome GDI da tela, tipo) de cada caminho ativo.
fn kinds() -> Vec<(String, Kind)> {
    let mut out = Vec::new();
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).0 != 0 {
            return out;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None).0 != 0 {
            return out;
        }
        for path in paths.iter().take(np as usize) {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            if DisplayConfigGetDeviceInfo(&mut source.header) != 0 || DisplayConfigGetDeviceInfo(&mut target.header) != 0 {
                continue;
            }
            let name = wide(&target.monitorFriendlyDeviceName);
            let diagonal = inches(&wide(&target.monitorDevicePath));
            out.push((wide(&source.viewGdiDeviceName), classify(target.outputTechnology.0, &name, diagonal)));
        }
    }
    out
}

unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    let list = &mut *(data.0 as *mut Vec<(isize, MONITORINFOEXW)>);
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(monitor, &mut info.monitorInfo).as_bool() {
        list.push((monitor.0 as isize, info));
    }
    true.into()
}

/// Um nome por tipo, numerado só quando há mais de um do mesmo.
fn name(screens: &mut [Screen]) {
    screens.sort_by_key(|s| s.number);
    let all: Vec<Kind> = screens.iter().map(|s| s.kind).collect();
    for (i, s) in screens.iter_mut().enumerate() {
        let base = match s.kind {
            Kind::Builtin => "Tela do aparelho",
            Kind::Tv => "TV",
            Kind::Monitor => "Monitor",
        };
        s.label = if all.iter().filter(|k| **k == s.kind).count() > 1 {
            format!("{base} {}", all[..=i].iter().filter(|k| **k == s.kind).count())
        } else {
            base.to_string()
        };
    }
}

pub fn list() -> Vec<Screen> {
    let mut found: Vec<(isize, MONITORINFOEXW)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(HDC::default(), None, Some(collect), LPARAM(std::ptr::from_mut(&mut found) as isize));
    }
    let kinds = kinds();
    let mut out: Vec<Screen> = found
        .into_iter()
        .map(|(handle, info)| {
            let device = wide(&info.szDevice);
            Screen {
                handle,
                number: device.trim_start_matches(|c: char| !c.is_ascii_digit()).parse().unwrap_or(0),
                rect: info.monitorInfo.rcMonitor,
                work: info.monitorInfo.rcWork,
                kind: kinds.iter().find(|k| k.0 == device).map_or(Kind::Monitor, |k| k.1),
                label: String::new(),
            }
        })
        .collect();
    name(&mut out);
    out
}

pub fn of_window(hwnd: isize) -> isize {
    unsafe { MonitorFromWindow(HWND(hwnd as _), MONITOR_DEFAULTTONEAREST).0 as isize }
}

/// Leva a janela para `to`: tela cheia continua cheia, maximizada continua maximizada e janela
/// comum vai para o meio, no mesmo tamanho (ou o que couber).
pub fn move_window(hwnd: isize, to: &Screen) -> bool {
    let h = HWND(hwnd as _);
    let from = of_window(hwnd);
    let mut r = RECT::default();
    unsafe {
        if GetWindowRect(h, &mut r).is_err() {
            return false;
        }
        let zoomed = IsZoomed(h).as_bool();
        let full = !zoomed && list().iter().any(|s| s.handle == from && r.left <= s.rect.left && r.top <= s.rect.top && r.right >= s.rect.right && r.bottom >= s.rect.bottom);
        if zoomed {
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = GetWindowRect(h, &mut r);
        }
        let t = if full { to.rect } else { to.work };
        let (tw, th) = (t.right - t.left, t.bottom - t.top);
        let (w, hh) = if full { (tw, th) } else { ((r.right - r.left).min(tw), (r.bottom - r.top).min(th)) };
        let ok = SetWindowPos(h, HWND::default(), t.left + (tw - w) / 2, t.top + (th - hh) / 2, w, hh, SWP_NOZORDER | SWP_NOACTIVATE).is_ok();
        if zoomed {
            let _ = ShowWindow(h, SW_MAXIMIZE);
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tv_only_with_a_clear_sign() {
        assert_eq!(classify(5, "LG TV SSCR2", None), Kind::Tv);
        assert_eq!(classify(5, "SAMSUNG", Some(55.0)), Kind::Tv);
        assert_eq!(classify(5, "LG ULTRAGEAR", Some(31.5)), Kind::Monitor);
        assert_eq!(classify(10, "Odyssey Ark", Some(55.0)), Kind::Monitor);
        assert_eq!(classify(11, "", None), Kind::Builtin);
        assert_eq!(classify(i32::MIN, "", None), Kind::Builtin);
    }

    #[test]
    fn numbers_only_repeated_kinds() {
        let s = |number, kind| Screen { handle: 0, number, rect: RECT::default(), work: RECT::default(), kind, label: String::new() };
        let mut v = [s(3, Kind::Monitor), s(1, Kind::Monitor), s(2, Kind::Tv)];
        name(&mut v);
        assert_eq!(v.map(|s| s.label), ["Monitor 1", "TV", "Monitor 2"]);
    }

    /// `cargo test -- --ignored screens --nocapture`: o que este PC tem ligado.
    #[test]
    #[ignore]
    fn screens() {
        for s in list() {
            println!("T {} {:?} {:?}", s.number, s.label, s.rect);
        }
        println!("T projetando {}", super::super::sys::projecting());
    }
}
