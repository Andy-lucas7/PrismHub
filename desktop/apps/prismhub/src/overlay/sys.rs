//! O que a sobreposição faz no Windows sem tocar no jogo (sem hook de DirectX):
//! descobrir o jogo em primeiro plano, capturar a tela, mandar teclas (Game Bar e atalhos dos
//! emuladores), volume por processo (WASAPI), plano de energia, brilho e luz noturna (rampa de
//! gama) e números do sistema (CPU, RAM, GPU).

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use windows::core::{Interface, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW, MonitorFromWindow,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, SRCCOPY,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume,
    MMDeviceEnumerator,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W,
    PDH_FMT_DOUBLE,
};
use windows::Win32::System::Power::{PowerGetActiveScheme, PowerSetActiveScheme};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetProcessTimes, GetSystemTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::ColorSystem::SetDeviceGammaRamp;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, IsWindow, PostMessageW, SetForegroundWindow, WM_CLOSE,
};

// ───────────────────────── Jogo em primeiro plano ─────────────────────────

/// Janela que estava na frente quando a sobreposição abriu.
#[derive(Debug, Clone)]
pub struct Foreground {
    pub hwnd: isize,
    pub pid: u32,
    pub exe: Option<PathBuf>,
    pub title: String,
    /// Quando o processo começou (tempo de sessão).
    pub started: Option<SystemTime>,
}

pub fn foreground() -> Option<Foreground> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let mut buf = [0u16; 256];
        let n = GetWindowTextW(hwnd, &mut buf).max(0) as usize;
        let title = String::from_utf16_lossy(&buf[..n]);
        let (exe, started) = process_info(pid);
        Some(Foreground { hwnd: hwnd.0 as isize, pid, exe, title, started })
    }
}

fn process_info(pid: u32) -> (Option<PathBuf>, Option<SystemTime>) {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return (None, None) };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let exe = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
            .ok()
            .map(|_| PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])));
        let (mut c, mut e, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let started = GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u).ok().and_then(|_| filetime_to_system(c));
        let _ = CloseHandle(h);
        (exe, started)
    }
}

fn filetime_to_system(f: FILETIME) -> Option<SystemTime> {
    let t = ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    // 100 ns desde 1601 → Unix.
    let unix_100ns = t.checked_sub(116_444_736_000_000_000)?;
    Some(SystemTime::UNIX_EPOCH + Duration::from_nanos(unix_100ns * 100))
}

pub fn window_alive(hwnd: isize) -> bool {
    unsafe { IsWindow(HWND(hwnd as _)).as_bool() }
}

/// Devolve o foco ao jogo ("Retomar").
pub fn focus_window(hwnd: isize) {
    unsafe {
        let _ = SetForegroundWindow(HWND(hwnd as _));
    }
}

/// Pede para o jogo fechar (o mesmo que o X da janela: ele pode salvar antes).
pub fn close_window(hwnd: isize) {
    unsafe {
        let _ = PostMessageW(HWND(hwnd as _), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

// ───────────────────────── Monitor e captura ─────────────────────────

/// Retângulo do monitor onde a janela está (px físicos).
pub fn monitor_rect(hwnd: isize) -> RECT {
    unsafe {
        let m: HMONITOR = MonitorFromWindow(HWND(hwnd as _), MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(m, &mut info).as_bool() {
            info.rcMonitor
        } else {
            RECT { left: 0, top: 0, right: 1920, bottom: 1080 }
        }
    }
}

/// Quadro da tela (RGBA, alpha 255).
pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

/// Copia a área `r` da tela (GDI). Jogos em tela cheia exclusiva podem vir pretos: o Windows
/// atual promove quase todos a "flip" com janela, que a captura enxerga.
pub fn capture(r: RECT) -> Option<Frame> {
    let (w, h) = ((r.right - r.left).max(1), (r.bottom - r.top).max(1));
    unsafe {
        let screen = GetDC(HWND::default());
        let mem = CreateCompatibleDC(screen);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let out = match CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(bmp) if !bits.is_null() => {
                let old = SelectObject(mem, bmp);
                let ok = BitBlt(mem, 0, 0, w, h, screen, r.left, r.top, SRCCOPY).is_ok();
                let mut rgba = Vec::new();
                if ok {
                    let src = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
                    rgba = src.to_vec();
                    for px in rgba.chunks_exact_mut(4) {
                        px.swap(0, 2);
                        px[3] = 255;
                    }
                }
                SelectObject(mem, old);
                let _ = DeleteObject(bmp);
                ok.then_some(Frame { w: w as u32, h: h as u32, rgba })
            }
            _ => None,
        };
        let _ = DeleteDC(mem);
        ReleaseDC(HWND::default(), screen);
        out
    }
}

impl Frame {
    /// Fundo da sobreposição: reduz ~16×, desfoca e escurece (o "blur 22px, brilho .5" do canvas).
    pub fn backdrop(&self) -> Frame {
        let f = 16u32;
        let (w, h) = ((self.w / f).max(1), (self.h / f).max(1));
        let mut small = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0u32; 3];
                let mut n = 0u32;
                // Média de 4×4 amostras do bloco.
                for sy in 0..4 {
                    for sx in 0..4 {
                        let px = (x * f + sx * f / 4).min(self.w - 1);
                        let py = (y * f + sy * f / 4).min(self.h - 1);
                        let i = ((py * self.w + px) * 4) as usize;
                        acc[0] += self.rgba[i] as u32;
                        acc[1] += self.rgba[i + 1] as u32;
                        acc[2] += self.rgba[i + 2] as u32;
                        n += 1;
                    }
                }
                let o = ((y * w + x) * 4) as usize;
                for c in 0..3 {
                    small[o + c] = (acc[c] / n) as u8;
                }
                small[o + 3] = 255;
            }
        }
        // Duas passadas de caixa 5×5 e brilho a 50%.
        for _ in 0..2 {
            small = box_blur(&small, w, h, 2);
        }
        for px in small.chunks_exact_mut(4) {
            for c in &mut px[..3] {
                *c = (*c as f32 * 0.5) as u8;
            }
        }
        Frame { w, h, rgba: small }
    }

    pub fn save_png(&self, path: &Path) -> bool {
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        image::RgbaImage::from_raw(self.w, self.h, self.rgba.clone()).is_some_and(|img| img.save(path).is_ok())
    }
}

fn box_blur(src: &[u8], w: u32, h: u32, r: i32) -> Vec<u8> {
    let mut out = src.to_vec();
    let (wi, hi) = (w as i32, h as i32);
    for y in 0..hi {
        for x in 0..wi {
            let mut acc = [0u32; 3];
            let mut n = 0;
            for dy in -r..=r {
                for dx in -r..=r {
                    let (sx, sy) = ((x + dx).clamp(0, wi - 1), (y + dy).clamp(0, hi - 1));
                    let i = ((sy * wi + sx) * 4) as usize;
                    acc[0] += src[i] as u32;
                    acc[1] += src[i + 1] as u32;
                    acc[2] += src[i + 2] as u32;
                    n += 1;
                }
            }
            let o = ((y * wi + x) * 4) as usize;
            for c in 0..3 {
                out[o + c] = (acc[c] / n) as u8;
            }
        }
    }
    out
}

/// Pasta das capturas: Imagens\PrismHub.
pub fn screenshots_dir() -> PathBuf {
    let base = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
    base.join("Pictures").join("PrismHub")
}

// ───────────────────────── Teclas ─────────────────────────

/// Aperta a combinação (modificadores primeiro, soltos na ordem inversa).
pub fn send_keys(keys: &[u16]) {
    let key = |vk: u16, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let mut v: Vec<INPUT> = keys.iter().map(|&k| key(k, false)).collect();
    v.extend(keys.iter().rev().map(|&k| key(k, true)));
    unsafe {
        SendInput(&v, std::mem::size_of::<INPUT>() as i32);
    }
}

pub mod vk {
    pub const SHIFT: u16 = 0x10;
    pub const CTRL: u16 = 0x11;
    pub const ALT: u16 = 0x12;
    pub const SPACE: u16 = 0x20;
    pub const WIN: u16 = 0x5B;
    pub const G: u16 = 0x47;
    pub const R: u16 = 0x52;
    pub const TAB: u16 = 0x09;
    pub const F1: u16 = 0x70;
    pub fn f(n: u16) -> u16 {
        F1 + n - 1
    }
}

/// Game Bar: "gravar o que aconteceu" (Win+Alt+G) e gravar (Win+Alt+R).
pub fn gamebar_clip() {
    send_keys(&[vk::WIN, vk::ALT, vk::G]);
}
pub fn gamebar_record() {
    send_keys(&[vk::WIN, vk::ALT, vk::R]);
}

// ───────────────────────── Som ─────────────────────────

fn enumerator() -> Option<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok() }
}

fn endpoint_volume() -> Option<IAudioEndpointVolume> {
    unsafe {
        let dev = enumerator()?.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
    }
}

/// Volume geral do Windows (0..1).
pub fn system_volume() -> Option<f32> {
    unsafe { endpoint_volume()?.GetMasterVolumeLevelScalar().ok() }
}

pub fn set_system_volume(v: f32) {
    if let Some(e) = endpoint_volume() {
        unsafe {
            let _ = e.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null());
        }
    }
}

/// Volumes das sessões de áudio do processo `pid` (o mixer do Windows, por app).
fn sessions_of(pid: u32) -> Vec<ISimpleAudioVolume> {
    let mut out = Vec::new();
    unsafe {
        let Some(dev) = enumerator().and_then(|e| e.GetDefaultAudioEndpoint(eRender, eConsole).ok()) else { return out };
        let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { return out };
        let Ok(list) = mgr.GetSessionEnumerator() else { return out };
        let n = list.GetCount().unwrap_or(0);
        for i in 0..n {
            let Ok(ctl) = list.GetSession(i) else { continue };
            let Ok(ctl2) = ctl.cast::<IAudioSessionControl2>() else { continue };
            if ctl2.GetProcessId().ok() == Some(pid) {
                if let Ok(v) = ctl.cast::<ISimpleAudioVolume>() {
                    out.push(v);
                }
            }
        }
    }
    out
}

/// Volume do jogo (`None` = o jogo não tem som aberto agora).
pub fn app_volume(pid: u32) -> Option<f32> {
    sessions_of(pid).first().and_then(|v| unsafe { v.GetMasterVolume().ok() })
}

pub fn set_app_volume(pid: u32, v: f32) -> bool {
    let s = sessions_of(pid);
    for x in &s {
        unsafe {
            let _ = x.SetMasterVolume(v.clamp(0.0, 1.0), std::ptr::null());
        }
    }
    !s.is_empty()
}

// ───────────────────────── Energia ─────────────────────────

/// Planos de energia do Windows ligados aos perfis do canvas.
pub const POWER_SAVER: GUID = GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a);
pub const POWER_BALANCED: GUID = GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
pub const POWER_HIGH: GUID = GUID::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c);

#[allow(dead_code)]
pub fn power_scheme() -> Option<GUID> {
    unsafe {
        let mut p: *mut GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut p).0 != 0 || p.is_null() {
            return None;
        }
        let g = *p;
        let _ = windows::Win32::Foundation::LocalFree(windows::Win32::Foundation::HLOCAL(p.cast()));
        Some(g)
    }
}

/// Troca o plano. `false` se o plano não existe neste PC (ex.: notebooks com só "Equilibrado").
pub fn set_power_scheme(g: &GUID) -> bool {
    unsafe { PowerSetActiveScheme(None, Some(g)).0 == 0 }
}

// ───────────────────────── Brilho e luz noturna ─────────────────────────

/// Aplica brilho (0.3..1) e luz noturna (0..1 de calor) pela rampa de gama da tela.
/// Funciona sobre qualquer jogo, sem hook; o Windows limita a rampa a uma faixa segura.
pub fn set_gamma(brightness: f32, warmth: f32) -> bool {
    let b = brightness.clamp(0.3, 1.0);
    let w = warmth.clamp(0.0, 1.0);
    let mults = [b, b * (1.0 - 0.18 * w), b * (1.0 - 0.45 * w)];
    let mut ramp = [[0u16; 256]; 3];
    for (c, m) in mults.iter().enumerate() {
        for i in 0..256 {
            ramp[c][i] = ((i as f32 * 257.0 * m).min(65535.0)) as u16;
        }
    }
    unsafe {
        let dc = GetDC(HWND::default());
        let ok = SetDeviceGammaRamp(dc, ramp.as_ptr().cast()).as_bool();
        ReleaseDC(HWND::default(), dc);
        ok
    }
}

// ───────────────────────── Números do sistema ─────────────────────────

/// CPU (%), RAM usada (GB) e total, GPU 3D (%) quando o contador existe.
#[derive(Debug, Clone, Copy, Default)]
pub struct Stats {
    pub cpu: f32,
    pub ram_used: f32,
    pub ram_total: f32,
    pub gpu: Option<f32>,
}

pub struct Probe {
    last: Option<(u64, u64)>,
    pdh: Option<(isize, isize)>,
}

fn ft(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

impl Probe {
    pub fn new() -> Self {
        let pdh = unsafe {
            let mut q = 0isize;
            let mut c = 0isize;
            let path: Vec<u16> = "\\GPU Engine(*engtype_3D)\\Utilization Percentage\0".encode_utf16().collect();
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut q) == 0 && PdhAddEnglishCounterW(q, PCWSTR(path.as_ptr()), 0, &mut c) == 0 {
                let _ = PdhCollectQueryData(q);
                Some((q, c))
            } else {
                None
            }
        };
        Self { last: None, pdh }
    }

    pub fn sample(&mut self) -> Stats {
        let mut s = Stats::default();
        unsafe {
            let (mut idle, mut kern, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
            if GetSystemTimes(Some(&mut idle), Some(&mut kern), Some(&mut user)).is_ok() {
                let (i, t) = (ft(idle), ft(kern) + ft(user));
                if let Some((li, lt)) = self.last {
                    let dt = t.saturating_sub(lt).max(1);
                    s.cpu = 100.0 * (1.0 - i.saturating_sub(li) as f32 / dt as f32);
                }
                self.last = Some((i, t));
            }
            let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            if GlobalMemoryStatusEx(&mut m).is_ok() {
                let gb = 1024.0 * 1024.0 * 1024.0;
                s.ram_total = m.ullTotalPhys as f32 / gb;
                s.ram_used = (m.ullTotalPhys - m.ullAvailPhys) as f32 / gb;
            }
            if let Some((q, c)) = self.pdh {
                if PdhCollectQueryData(q) == 0 {
                    let (mut size, mut count) = (0u32, 0u32);
                    let _ = PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, None);
                    if size > 0 {
                        let n = size as usize / std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() + 1;
                        let mut buf: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> = Vec::with_capacity(n);
                        if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut count, Some(buf.as_mut_ptr())) == 0 {
                            buf.set_len(count as usize);
                            let total: f64 = buf.iter().map(|it| it.FmtValue.Anonymous.doubleValue).sum();
                            s.gpu = Some(total.min(100.0) as f32);
                        }
                    }
                }
            }
        }
        s
    }
}
