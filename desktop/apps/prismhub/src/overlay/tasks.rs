//! Os apps abertos agora (as mesmas janelas do Alt+Tab), com uma miniatura de cada.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, RECT, WAIT_OBJECT_0};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};
use windows::Win32::UI::HiDpi::{GetWindowDpiAwarenessContext, SetThreadDpiAwarenessContext};
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, IsWindow, GetClassNameW, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsHungAppWindow, IsIconic, IsWindowVisible, GWL_EXSTYLE, GW_OWNER, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

use super::sys::Frame;

/// Maior miniatura guardada.
const THUMB: (u32, u32) = (480, 270);
/// `PW_RENDERFULLCONTENT`: inclui o que o programa desenha pela placa de vídeo.
const FULL_CONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);
/// Janela que hospeda os apps da Store: um processo só para todos.
const UWP_HOST: &str = "applicationframehost.exe";

#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub hwnd: isize,
    pub pid: u32,
    /// Nome do programa.
    pub name: String,
    pub title: String,
    pub exe: Option<PathBuf>,
}

impl Task {
    pub fn is_uwp(exe: Option<&Path>) -> bool {
        exe.and_then(|e| e.file_name()).is_some_and(|n| n.eq_ignore_ascii_case(UWP_HOST))
    }
}

/// Janelas de apps abertos, da frente para o fundo, sem as deste processo.
pub fn list() -> Vec<Task> {
    unsafe extern "system" fn each(hwnd: HWND, out: LPARAM) -> BOOL {
        let out = &mut *(out.0 as *mut Vec<Task>);
        if let Some(t) = task(hwnd) {
            out.push(t);
        }
        BOOL(1)
    }
    let mut out: Vec<Task> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(std::ptr::from_mut(&mut out) as isize));
    }
    out
}

/// Há um processo deste tipo, mesmo sem janela ainda?
pub fn any_process(mut is: impl FnMut(&Path, u32) -> bool) -> bool {
    let mut ids = [0u32; 2048];
    let mut used = 0u32;
    unsafe {
        if EnumProcesses(ids.as_mut_ptr(), std::mem::size_of_val(&ids) as u32, &mut used).is_err() {
            return false;
        }
        ids.iter().take(used as usize / 4).any(|&pid| exe_of(pid).is_some_and(|e| is(&e, pid)))
    }
}

unsafe fn task(hwnd: HWND) -> Option<Task> {
    if !IsWindowVisible(hwnd).as_bool() {
        return None;
    }
    let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    let app = ex & WS_EX_APPWINDOW.0 != 0;
    if !app && (ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 || GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.0.is_null())) {
        return None;
    }
    // Encoberta: app da Store suspenso ou janela de outra área de trabalho virtual.
    let mut cloaked = 0u32;
    let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, std::ptr::from_mut(&mut cloaked).cast(), 4);
    if cloaked != 0 {
        return None;
    }
    let mut buf = [0u16; 256];
    let n = GetWindowTextW(hwnd, &mut buf).max(0) as usize;
    let title = String::from_utf16_lossy(&buf[..n]);
    if title.is_empty() {
        return None;
    }
    let n = GetClassNameW(hwnd, &mut buf).max(0) as usize;
    if matches!(String::from_utf16_lossy(&buf[..n]).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
        return None;
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == std::process::id() {
        return None;
    }
    let exe = exe_of(pid);
    let name = app_name(exe.as_deref(), &title);
    Some(Task { hwnd: hwnd.0 as isize, pid, name, title, exe })
}

unsafe fn exe_of(pid: u32) -> Option<PathBuf> {
    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
    let _ = CloseHandle(h);
    ok.then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
}

/// A descrição do exe ("Google Chrome"); nos apps da Store, ou sem ela, o título ou o exe.
fn app_name(exe: Option<&Path>, title: &str) -> String {
    if Task::is_uwp(exe) {
        return title.to_string();
    }
    // A lista é relida enquanto está na tela: a descrição de cada exe é lida uma vez.
    static SEEN: std::sync::Mutex<std::collections::BTreeMap<PathBuf, String>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
    let Some(exe) = exe else { return title.to_string() };
    if let Some(name) = SEEN.lock().ok().and_then(|seen| seen.get(exe).cloned()) {
        return name;
    }
    let name = prism_library::util::pe::read(exe)
        .and_then(|i| i.file_description)
        .map(|d| d.trim().to_string())
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| exe.file_stem().map_or_else(|| title.to_string(), |s| s.to_string_lossy().into_owned()));
    if let Ok(mut seen) = SEEN.lock() {
        seen.insert(exe.to_path_buf(), name.clone());
    }
    name
}

/// Argumento da cópia elevada que encerra um app de administrador: `<pid> <exe>`.
pub const KILL_ARG: &str = "--encerrar-app";
/// Quanto o app tem para sair sozinho (salvar o que precisa) antes de ser encerrado.
const GRACE: Duration = Duration::from_secs(4);
/// Processos do próprio Windows que hospedam várias janelas: encerrá-los derruba a área de trabalho.
const SHELL: [&str; 2] = ["explorer.exe", UWP_HOST];

fn is_shell(exe: Option<&Path>) -> bool {
    exe.and_then(|e| e.file_name()).is_some_and(|n| SHELL.iter().any(|s| n.eq_ignore_ascii_case(s)))
}

/// Fecha o app, peça ele o que pedir: primeiro como o X da janela; se não sair, encerra o processo.
/// Um app de administrador ignora o pedido de um programa comum, então o Windows pergunta antes.
/// O canal recebe o resultado.
pub fn close(t: &Task) -> mpsc::Receiver<Result<(), String>> {
    let (tx, rx) = mpsc::channel();
    let t = t.clone();
    let _ = std::thread::Builder::new().name("prismhub-fechar".into()).spawn(move || {
        let _ = tx.send(close_now(&t));
    });
    rx
}

fn close_now(t: &Task) -> Result<(), String> {
    // App da Store: a janela é do hospedeiro, o processo é o de dentro dela.
    let pid = if Task::is_uwp(t.exe.as_deref()) { uwp_child(t.hwnd, t.pid) } else { (!is_shell(t.exe.as_deref())).then_some(t.pid) };
    let failed = || format!("{} não fechou.", t.name);
    if let Some(pid) = pid.filter(|&p| crate::elevation::above_us(p)) {
        let exe = unsafe { exe_of(pid) }.ok_or_else(failed)?;
        let args = [KILL_ARG.into(), pid.to_string().into(), exe.into_os_string()];
        return match crate::elevation::run_as_admin(&args) {
            Some(0) => Ok(()),
            Some(_) => Err(failed()),
            None => Err(format!("{} é de administrador e a permissão do Windows não foi dada.", t.name)),
        };
    }
    // Aberto antes do pedido: o handle continua sendo deste processo mesmo se o número for reusado.
    let process = pid.and_then(|p| unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, p) }.ok());
    super::sys::close_window(t.hwnd);
    let gone = |wait: u32| process.is_some_and(|h| unsafe { WaitForSingleObject(h, wait) } == WAIT_OBJECT_0);
    let shown = || unsafe { IsWindow(HWND(t.hwnd as _)).as_bool() && IsWindowVisible(HWND(t.hwnd as _)).as_bool() };
    let start = Instant::now();
    let mut done = false;
    while !done && start.elapsed() < GRACE {
        // Com outras janelas abertas (navegador), sumir esta já basta.
        done = gone(100) || (!shown() && (process.is_none() || list().iter().any(|w| w.pid == t.pid)));
        if process.is_none() && !done {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    let ok = done
        || process.is_some_and(|h| unsafe { TerminateProcess(h, 1) }.is_ok() && gone(3000));
    if let Some(h) = process {
        unsafe {
            let _ = CloseHandle(h);
        }
    }
    ok.then_some(()).ok_or_else(failed)
}

/// O processo do app dentro da moldura da Store.
fn uwp_child(hwnd: isize, host: u32) -> Option<u32> {
    unsafe extern "system" fn each(child: HWND, out: LPARAM) -> BOOL {
        let out = &mut *(out.0 as *mut (u32, Option<u32>));
        let mut pid = 0u32;
        GetWindowThreadProcessId(child, Some(&mut pid));
        if pid != out.0 {
            out.1 = Some(pid);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut found = (host, None);
    unsafe {
        let _ = EnumChildWindows(HWND(hwnd as _), Some(each), LPARAM(std::ptr::from_mut(&mut found) as isize));
    }
    found.1
}

/// Roda na cópia elevada: encerra o processo, se ainda for o mesmo programa. Devolve o código de saída.
pub fn kill_elevated(args: &[std::ffi::OsString]) -> i32 {
    let (Some(pid), Some(exe)) = (args.first().and_then(|a| a.to_str()?.parse::<u32>().ok()), args.get(1)) else { return 2 };
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return 1 };
        let same = exe_of(pid).is_some_and(|e| e.as_os_str() == exe && !is_shell(Some(&e)));
        let ok = same && TerminateProcess(h, 1).is_ok() && WaitForSingleObject(h, 3000) == WAIT_OBJECT_0;
        let _ = CloseHandle(h);
        i32::from(!ok)
    }
}

pub struct Shot {
    pub hwnd: isize,
    /// `None` = minimizada ou o Windows não entregou a imagem: vale o ícone.
    pub thumb: Option<Frame>,
    pub icon: Option<PathBuf>,
}

/// Miniaturas e ícones numa thread (uma janela lenta não trava a sobreposição).
pub fn shots(tasks: &[Task]) -> mpsc::Receiver<Shot> {
    shots_sized(tasks, THUMB)
}

/// Como [`shots`], com a miniatura cabendo em `max`.
pub fn shots_sized(tasks: &[Task], max: (u32, u32)) -> mpsc::Receiver<Shot> {
    let (tx, rx) = mpsc::channel();
    let tasks: Vec<(isize, Option<PathBuf>)> = tasks.iter().map(|t| (t.hwnd, t.exe.clone())).collect();
    let _ = std::thread::Builder::new().name("prismhub-tasks".into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        for (hwnd, exe) in tasks {
            let shot = Shot { hwnd, thumb: capture(hwnd, max), icon: exe.as_deref().and_then(super::apps::exe_icon) };
            if tx.send(shot).is_err() {
                return;
            }
        }
    });
    rx
}

/// Imagem de uma janela, mesmo coberta, já reduzida.
fn capture(hwnd: isize, max: (u32, u32)) -> Option<Frame> {
    let hwnd = HWND(hwnd as _);
    unsafe {
        if IsIconic(hwnd).as_bool() || IsHungAppWindow(hwnd).as_bool() {
            return None;
        }
        // A janela e o quadro dela como aparecem na tela (px físicos).
        let mut full = RECT::default();
        GetWindowRect(hwnd, &mut full).ok()?;
        let mut seen = RECT::default();
        let framed = DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, std::ptr::from_mut(&mut seen).cast(), std::mem::size_of::<RECT>() as u32).is_ok();
        // Programa sem suporte a DPI alto desenha no tamanho que ele enxerga: mede como ele.
        let before = SetThreadDpiAwarenessContext(GetWindowDpiAwarenessContext(hwnd));
        let img = print(hwnd);
        SetThreadDpiAwarenessContext(before);
        let img = img?;
        // Corta a borda invisível que o Windows põe em volta da janela.
        let img = if framed {
            let kx = img.width() as f32 / (full.right - full.left).max(1) as f32;
            let ky = img.height() as f32 / (full.bottom - full.top).max(1) as f32;
            let x = (((seen.left - full.left).max(0) as f32 * kx) as u32).min(img.width() - 1);
            let y = (((seen.top - full.top).max(0) as f32 * ky) as u32).min(img.height() - 1);
            let cw = (((seen.right - seen.left).max(1) as f32 * kx) as u32).clamp(1, img.width() - x);
            let ch = (((seen.bottom - seen.top).max(1) as f32 * ky) as u32).clamp(1, img.height() - y);
            image::imageops::crop_imm(&img, x, y, cw, ch).to_image()
        } else {
            img
        };
        let k = (max.0 as f32 / img.width() as f32).min(max.1 as f32 / img.height() as f32).min(1.0);
        let (tw, th) = (((img.width() as f32 * k) as u32).max(1), ((img.height() as f32 * k) as u32).max(1));
        let small = image::imageops::thumbnail(&img, tw, th);
        Some(Frame { w: tw, h: th, rgba: small.into_raw() })
    }
}

/// O que a janela desenha, no tamanho dela.
fn print(hwnd: HWND) -> Option<image::RgbaImage> {
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(hwnd, &mut r).ok()?;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w < 8 || h < 8 {
            return None;
        }
        let screen = GetDC(HWND::default());
        let mem = CreateCompatibleDC(screen);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut rgba = None;
        if let Ok(bmp) = CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(mem, bmp);
            if !bits.is_null() && PrintWindow(hwnd, mem, FULL_CONTENT).as_bool() {
                rgba = Some(std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec());
            }
            SelectObject(mem, old);
            let _ = DeleteObject(bmp);
        }
        let _ = DeleteDC(mem);
        ReleaseDC(HWND::default(), screen);
        let mut rgba = rgba?;
        // Tudo preto: o programa não deixou capturar.
        if rgba.as_chunks::<4>().0.iter().step_by(97).all(|p| p[0] < 4 && p[1] < 4 && p[2] < 4) {
            return None;
        }
        for p in rgba.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
            p[3] = 255;
        }
        image::RgbaImage::from_raw(w as u32, h as u32, rgba)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn open_windows_have_name_and_title() {
        assert!(super::list().iter().all(|t| !t.name.is_empty() && !t.title.is_empty() && t.pid != std::process::id()));
    }
}
