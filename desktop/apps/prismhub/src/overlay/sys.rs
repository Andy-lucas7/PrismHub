//! O que a sobreposição faz no Windows sem tocar no jogo (sem hook de DirectX):
//! descobrir o jogo em primeiro plano, capturar a tela, mandar teclas (Game Bar e atalhos dos
//! emuladores), volume por processo (WASAPI), plano de energia, brilho e luz noturna (rampa de
//! gama) e números do sistema (CPU, RAM, GPU).

use std::path::PathBuf;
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
    eConsole, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, DEVICE_STATE_ACTIVE,
    MMDeviceEnumerator,
};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, STGM_READ};
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W,
    PDH_FMT_DOUBLE,
};
use windows::Win32::System::Power::PowerSetActiveScheme;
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
    GetForegroundWindow, IsIconic, IsWindowVisible, ShowWindow, SW_RESTORE, GetWindowTextW, GetWindowThreadProcessId, IsWindow, PostMessageW, SetForegroundWindow, WM_CLOSE,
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

/// A janela existe e está à mostra (minimizada conta). Jogo ou lançador que "fecha" para a bandeja
/// só esconde a janela, e não está mais aberto para quem olha.
pub fn window_shown(hwnd: isize) -> bool {
    unsafe { IsWindowVisible(HWND(hwnd as _)).as_bool() }
}

/// O processo roda como administrador? Sem permissão para saber, conta como não.
pub fn elevated(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows::Win32::System::Threading::{OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut token = HANDLE::default();
        let mut info = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = OpenProcessToken(process, TOKEN_QUERY, &mut token).is_ok();
        let up = ok
            && GetTokenInformation(token, TokenElevation, Some(&mut info as *mut _ as *mut _), size_of::<TOKEN_ELEVATION>() as u32, &mut len).is_ok()
            && info.TokenIsElevated != 0;
        if ok {
            let _ = CloseHandle(token);
        }
        let _ = CloseHandle(process);
        up
    }
}

/// Devolve o foco ao jogo ("Retomar").
pub fn focus_window(hwnd: isize) {
    unsafe {
        // Jogo em tela cheia se minimiza ao perder o foco: restaura antes.
        if IsIconic(HWND(hwnd as _)).as_bool() {
            let _ = ShowWindow(HWND(hwnd as _), SW_RESTORE);
        }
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
                    for px in rgba.as_chunks_mut::<4>().0 {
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
    /// Grava em outra thread (comprimir uma tela cheia leva centenas de ms) e avisa se deu certo.
    pub fn save_png(&self, path: PathBuf) -> std::sync::mpsc::Receiver<bool> {
        let (tx, rx) = std::sync::mpsc::channel();
        let (w, h, rgba) = (self.w, self.h, self.rgba.clone());
        std::thread::spawn(move || {
            if let Some(d) = path.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = tx.send(image::save_buffer(&path, &rgba, w, h, image::ExtendedColorType::Rgba8).is_ok());
        });
        rx
    }
}

/// Pasta das capturas: Imagens\PrismHub, onde quer que o Windows (ou o OneDrive) guarde a Imagens.
pub fn screenshots_dir() -> PathBuf {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Pictures, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    let known = unsafe {
        SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None).ok().and_then(|p| {
            let path = p.to_string().ok().map(PathBuf::from);
            CoTaskMemFree(Some(p.0.cast()));
            path
        })
    };
    let base = known.unwrap_or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default().join("Pictures"));
    base.join("PrismHub")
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

/// Aperta e solta com um intervalo curto (jogos que leem o teclado por quadro perdem um toque
/// instantâneo). Roda numa thread para não travar o hub.
pub fn tap_key(vk: u16) {
    std::thread::spawn(move || {
        key_event(vk, false);
        std::thread::sleep(std::time::Duration::from_millis(50));
        key_event(vk, true);
    });
}

fn key_event(vk: u16, up: bool) {
    let i = INPUT {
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
    unsafe {
        SendInput(&[i], std::mem::size_of::<INPUT>() as i32);
    }
}

// ───────────────────────── COM sem binding ─────────────────────────

/// Ponteiro de uma interface COM sem binding no crate `windows`, chamada pela vtable.
unsafe fn raw_interface(clsid: GUID, iid: GUID) -> Option<windows::core::IUnknown> {
    let unk: windows::core::IUnknown = CoCreateInstance(&clsid, None, CLSCTX_ALL).ok()?;
    let mut out = std::ptr::null_mut();
    unk.query(&iid, &mut out).ok().ok()?;
    (!out.is_null()).then(|| windows::core::IUnknown::from_raw(out))
}

// ───────────────────────── Saída de áudio ─────────────────────────

/// Saídas ativas (id, nome) e qual é a padrão.
pub fn audio_outputs() -> (Vec<(String, String)>, usize) {
    let mut out = Vec::new();
    let mut current = 0;
    unsafe {
        let Some(en) = enumerator() else { return (out, current) };
        let default = en.GetDefaultAudioEndpoint(eRender, eConsole).ok().and_then(|d| device_id(&d));
        let Ok(list) = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else { return (out, current) };
        for i in 0..list.GetCount().unwrap_or(0) {
            let Ok(dev) = list.Item(i) else { continue };
            let Some(id) = device_id(&dev) else { continue };
            let name = dev
                .OpenPropertyStore(STGM_READ)
                .and_then(|s| s.GetValue(&PKEY_Device_FriendlyName))
                .map(|v| v.to_string())
                .unwrap_or_else(|_| "Saída".into());
            if Some(&id) == default.as_ref() {
                current = out.len();
            }
            out.push((id, name));
        }
    }
    (out, current)
}

unsafe fn device_id(d: &IMMDevice) -> Option<String> {
    let p = d.GetId().ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

/// Torna `id` a saída padrão do Windows. Usa a `IPolicyConfig` (a mesma do painel de som, sem
/// binding público): `SetDefaultEndpoint` é o 14º método da vtable.
pub fn set_audio_output(id: &str) -> bool {
    unsafe {
        let Some(cfg) = raw_interface(
            GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9),
            GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8),
        ) else {
            return false;
        };
        let this = cfg.as_raw();
        let vtbl = *(this as *const *const usize);
        let set: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, i32) -> windows::core::HRESULT = std::mem::transmute(*vtbl.add(13));
        let wide: Vec<u16> = id.encode_utf16().chain([0]).collect();
        // Console, multimídia e comunicações: o mesmo que "Definir como padrão". Tenta os três,
        // mesmo que um seja recusado.
        let mut ok = false;
        for role in 0..3 {
            ok |= set(this, PCWSTR(wide.as_ptr()), role).is_ok();
        }
        ok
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
    for (channel, m) in ramp.iter_mut().zip(mults) {
        for (i, v) in channel.iter_mut().enumerate() {
            *v = (i as f32 * 257.0 * m).min(65535.0) as u16;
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

// ───────────────────────── Microfone, mouse e telas ─────────────────────────

/// Todos os microfones ligados ao PC (id e volume): o Discord ou o jogo pode estar usando outro
/// que não o padrão.
fn mics() -> Vec<(String, IAudioEndpointVolume)> {
    let mut out = Vec::new();
    unsafe {
        let Some(en) = enumerator() else { return out };
        let Ok(list) = en.EnumAudioEndpoints(windows::Win32::Media::Audio::eCapture, DEVICE_STATE_ACTIVE) else { return out };
        for i in 0..list.GetCount().unwrap_or(0) {
            let Ok(dev) = list.Item(i) else { continue };
            let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) else { continue };
            let id = dev.GetId().ok().and_then(|p| {
                let s = p.to_string().ok();
                windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
                s
            });
            out.push((id.unwrap_or_default(), vol));
        }
    }
    out
}

fn silent(m: &IAudioEndpointVolume) -> bool {
    unsafe { m.GetMute().is_ok_and(|v| v.as_bool()) || m.GetMasterVolumeLevelScalar().is_ok_and(|v| v <= 0.001) }
}

/// Mudo só quando todos estão. `None` = não há microfone.
pub fn mic_muted() -> Option<bool> {
    let all = mics();
    (!all.is_empty()).then(|| all.iter().all(|(_, m)| silent(m)))
}

/// Silencia (ou religa) todos os microfones. Há microfone USB que recusa o mudo do Windows
/// ("parâmetro incorreto"): nesse o volume vai a zero, e `levels` guarda o de antes.
/// `false` = algum não obedeceu, ou não há nenhum.
pub fn set_mic_muted(on: bool, levels: &mut std::collections::HashMap<String, f32>) -> bool {
    let all = mics();
    let mut done = !all.is_empty();
    for (id, m) in &all {
        unsafe {
            let muted = m.SetMute(on, std::ptr::null()).is_ok();
            if on && !muted {
                if let Ok(v) = m.GetMasterVolumeLevelScalar() {
                    if v > 0.001 {
                        levels.insert(id.clone(), v);
                    }
                }
                let _ = m.SetMasterVolumeLevelScalar(0.0, std::ptr::null());
            } else if !on {
                if let Some(v) = levels.remove(id) {
                    let _ = m.SetMasterVolumeLevelScalar(v, std::ptr::null());
                }
            }
        }
        done &= silent(m) == on;
    }
    done
}

/// `set_mic_muted` numa thread; o canal recebe uma vez.
pub fn mute_mics(on: bool, mut levels: std::collections::HashMap<String, f32>) -> std::sync::mpsc::Receiver<super::MicDone> {
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new().name("prismhub-mic".into()).spawn(move || {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let ok = set_mic_muted(on, &mut levels);
        let _ = tx.send(super::MicDone { muted: mic_muted(), levels, ok });
    });
    rx
}

fn mouse(flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT_MOUSE, MOUSEINPUT};
    let i = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    unsafe {
        SendInput(&[i], std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn mouse_move(dx: i32, dy: i32) {
    mouse(windows::Win32::UI::Input::KeyboardAndMouse::MOUSEEVENTF_MOVE, dx, dy, 0);
}

pub fn mouse_button(right: bool, down: bool) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP};
    let f = match (right, down) {
        (false, true) => MOUSEEVENTF_LEFTDOWN,
        (false, false) => MOUSEEVENTF_LEFTUP,
        (true, true) => MOUSEEVENTF_RIGHTDOWN,
        (true, false) => MOUSEEVENTF_RIGHTUP,
    };
    mouse(f, 0, 0, 0);
}

/// Roda do mouse; `notches` positivo = para cima.
pub fn mouse_wheel(notches: i32) {
    mouse(windows::Win32::UI::Input::KeyboardAndMouse::MOUSEEVENTF_WHEEL, 0, 0, notches * 120);
}

/// Projeção de tela do Windows (o mesmo que Win+P): `/internal`, `/clone`, `/extend`, `/external`.
/// A imagem vai para além da tela do PC (duplicada, estendida ou só na outra).
pub fn projecting() -> bool {
    use windows::Win32::Devices::Display::{
        GetDisplayConfigBufferSizes, QueryDisplayConfig, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
        DISPLAYCONFIG_TOPOLOGY_ID, DISPLAYCONFIG_TOPOLOGY_INTERNAL, QDC_DATABASE_CURRENT,
    };
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_DATABASE_CURRENT, &mut np, &mut nm).0 != 0 {
            return false;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        let mut topology = DISPLAYCONFIG_TOPOLOGY_ID::default();
        let rc = QueryDisplayConfig(QDC_DATABASE_CURRENT, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), Some(&mut topology));
        rc.0 == 0 && topology != DISPLAYCONFIG_TOPOLOGY_INTERNAL
    }
}

pub fn project(mode: &str) -> bool {
    std::process::Command::new("DisplaySwitch.exe").arg(mode).spawn().is_ok()
}

#[cfg(test)]
mod mic_tests {
    /// `cargo test -- --ignored mutes`: silencia todos os microfones, confere e devolve como estava.
    #[test]
    #[ignore]
    fn mutes_every_mic_and_restores() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let state = || {
            super::mics().iter().map(|(_, m)| unsafe { (m.GetMute().unwrap().as_bool(), m.GetMasterVolumeLevelScalar().unwrap()) }).collect::<Vec<_>>()
        };
        let before = state();
        let mut levels = Default::default();
        let ok = super::set_mic_muted(true, &mut levels);
        let muted = state();
        let back = super::set_mic_muted(false, &mut levels);
        let unmuted = state();
        for ((_, m), (mute, vol)) in super::mics().iter().zip(&before) {
            unsafe {
                let _ = m.SetMasterVolumeLevelScalar(*vol, std::ptr::null());
                let _ = m.SetMute(*mute, std::ptr::null());
            }
            let (mut min, mut max, mut step) = (0.0, 0.0, 0.0);
            unsafe { m.GetVolumeRange(&mut min, &mut max, &mut step) }.unwrap();
            println!("faixa {min} a {max} dB");
        }
        println!("antes {before:?}\nmudo {ok} {muted:?}\nreligado {back} {unmuted:?}\nfim {:?}", state());
        assert!(ok && back);
    }
}
