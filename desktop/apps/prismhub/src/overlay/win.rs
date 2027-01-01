//! Janela da sobreposição: criada uma vez na abertura do hub, escondida, com a superfície da GPU
//! já pronta. Abrir é só capturar o fundo, mostrar e desenhar (1 a 2 quadros). Fechada, não
//! desenha nada. Com o HUD ligado, a mesma janela vira uma caixinha no canto, sem foco e
//! transparente ao mouse, redesenhada uma vez por segundo.

use std::sync::atomic::{AtomicIsize, Ordering};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED};
use windows::Win32::Graphics::Gdi::{InvalidateRect, ValidateRect};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetForegroundWindow, GetWindowLongPtrW, GetWindowThreadProcessId, IsHungAppWindow, KillTimer,
    RegisterClassExW, SetForegroundWindow, LoadCursorW, IDC_ARROW, SetTimer, SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, ShowWindow, BringWindowToTop, SWP_NOZORDER, SW_SHOWNOACTIVATE, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    GWL_EXSTYLE, HMENU, HWND_TOPMOST, MA_NOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, WINDOW_EX_STYLE,
    WM_CHAR, WM_CLOSE, WM_MOUSEWHEEL, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_ERASEBKGND, WM_KEYDOWN, WM_KEYUP, WM_MOUSEACTIVATE, WM_PAINT, WM_SIZE, WM_WINDOWPOSCHANGING, WM_SYSKEYDOWN,
    WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::window::with_app;

const CLASS: PCWSTR = w!("PrismHubOverlay");
/// Timer do HUD (1 s) e das animações da sobreposição aberta.
pub const HUD_TIMER: usize = 2;

/// Janela da sobreposição (0 antes de criar). Lida pelo acordador de outras threads.
pub static HWND_OVERLAY: AtomicIsize = AtomicIsize::new(0);

pub fn create(hinstance: HINSTANCE) -> Option<HWND> {
    unsafe {
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance,
            // Sem cursor na classe, o Windows deixava o de "carregando" para sempre sobre ela.
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&class);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            CLASS,
            w!("PrismHub"),
            WS_POPUP,
            0,
            0,
            640,
            360,
            HWND::default(),
            HMENU::default(),
            hinstance,
            None,
        )
        .ok()?;
        // Sem a animação de janela do Windows: quem anima é o desenho.
        let off = windows::Win32::Foundation::BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, std::ptr::from_ref(&off).cast(), 4);
        HWND_OVERLAY.store(hwnd.0 as isize, Ordering::Relaxed);
        Some(hwnd)
    }
}

fn set_ex(hwnd: HWND, hud: bool) {
    unsafe {
        let mut ex = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
        if hud {
            ex |= WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
        } else {
            ex &= !(WS_EX_NOACTIVATE | WS_EX_TRANSPARENT);
        }
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex.0 as isize);
    }
}

/// Mostra em tela cheia no monitor `r` e toma o foco do jogo.
pub fn show_full(hwnd: HWND, r: RECT) {
    unsafe {
        if crate::system::test_offscreen() {
            set_ex(hwnd, true);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetTimer(hwnd, HUD_TIMER, 250, None);
            let _ = InvalidateRect(hwnd, None, false);
            return;
        }
        set_ex(hwnd, false);
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_SHOWWINDOW);
        // O Windows só deixa trocar o primeiro plano de quem recebeu a última entrada: com o
        // controle (SDL) não fomos nós, então um movimento de zero pixel nos dá essa vez.
        let fg = GetForegroundWindow();
        super::sys::allow_foreground();
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        // Recusado: junta a fila de entrada da janela da frente. Só em último caso, porque com o jogo
        // ocupado (carregando) a troca fica esperando por ele; travado, nem tenta.
        if GetForegroundWindow() != hwnd && !IsHungAppWindow(fg).as_bool() {
            let fg_thread = GetWindowThreadProcessId(fg, None);
            let me = GetCurrentThreadId();
            if fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, true).as_bool() {
                let _ = BringWindowToTop(hwnd);
                let _ = SetForegroundWindow(hwnd);
                let _ = AttachThreadInput(me, fg_thread, false);
            }
        }
        let _ = SetTimer(hwnd, HUD_TIMER, 250, None);
        let _ = InvalidateRect(hwnd, None, false);
    }
}

/// Caixinha do HUD no canto superior direito de `r`, sem foco e sem mouse.
pub fn show_hud(hwnd: HWND, r: RECT, size: (i32, i32)) {
    unsafe {
        set_ex(hwnd, true);
        let (w, h) = size;
        let m = 24;
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, r.right - w - m, r.top + m, w, h, SWP_SHOWWINDOW | SWP_NOACTIVATE);
        let _ = SetTimer(hwnd, HUD_TIMER, 1000, None);
        let _ = InvalidateRect(hwnd, None, false);
    }
}

/// Tira a janela da captura de tela (para o fundo ao vivo não capturar a si mesmo). `false` se o
/// Windows não deixou.
pub fn exclude_from_capture(hwnd: HWND, on: bool) -> bool {
    unsafe { SetWindowDisplayAffinity(hwnd, if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }).is_ok() }
}

/// Põe a janela em `r` sem mostrar: o primeiro quadro é desenhado antes, para não piscar.
pub fn place(hwnd: HWND, r: RECT) {
    unsafe {
        let _ = SetWindowPos(hwnd, HWND::default(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOZORDER);
    }
}

/// Teclado de tela sobre outro programa: não toma o foco, mas aceita clique.
pub fn show_keys(hwnd: HWND) {
    unsafe {
        set_ex(hwnd, true);
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & !(WS_EX_TRANSPARENT.0 as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
        let _ = KillTimer(hwnd, HUD_TIMER);
        let _ = InvalidateRect(hwnd, None, false);
    }
}

/// Pede um quadro da janela (o fade de fechar roda sobre quadros pedidos).
pub fn invalidate(hwnd: HWND) {
    unsafe {
        let _ = InvalidateRect(hwnd, None, false);
    }
}

pub fn hide(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(hwnd, HUD_TIMER);
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_WINDOWPOSCHANGING => {
            crate::system::keep_offscreen(lparam);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SIZE => {
            let (w, h) = ((lparam.0 & 0xFFFF) as u32, ((lparam.0 >> 16) & 0xFFFF) as u32);
            with_app(|a| a.overlay_resize(w, h));
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut again = false;
            let _ = ValidateRect(hwnd, None);
            let t = std::time::Instant::now();
            with_app(|a| again = a.render_overlay());
            crate::prof::overlay_frame(t.elapsed(), again);
            if again {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == HUD_TIMER => {
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let repeat = (lparam.0 >> 30) & 1 == 1;
            with_app(|a| a.key_down(wparam.0 as u32, repeat));
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_KEYUP => {
            with_app(|a| a.key_up(wparam.0 as u32));
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(c) = char::from_u32(wparam.0 as u32) {
                with_app(|a| a.char_in(c));
            }
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP => {
            let (x, y) = ((lparam.0 & 0xFFFF) as i16 as f32, ((lparam.0 >> 16) & 0xFFFF) as i16 as f32);
            let down = wparam.0 & 0x0001 != 0;
            let mut again = false;
            match msg {
                WM_LBUTTONDOWN => with_app(|a| again = a.overlay_pointer(x, y, true, false)),
                WM_MOUSEMOVE => with_app(|a| again = a.overlay_pointer(x, y, down, down)),
                _ => with_app(|a| again = a.overlay_release(x, y)),
            }
            if again {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        // Botão direito e toque longo: lista de redes ou de aparelhos.
        windows::Win32::UI::WindowsAndMessaging::WM_RBUTTONUP => {
            let (x, y) = ((lparam.0 & 0xFFFF) as i16 as f32, ((lparam.0 >> 16) & 0xFFFF) as i16 as f32);
            let mut again = false;
            with_app(|a| again = a.overlay_secondary(x, y));
            if again {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            with_app(|a| a.overlay_wheel(if delta > 0 { -1 } else { 1 }));
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // Alt+F4 na sobreposição fecha só ela, nunca o hub.
        WM_CLOSE => {
            with_app(|a| a.close_overlay());
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
