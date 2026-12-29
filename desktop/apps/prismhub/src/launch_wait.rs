//! A abertura fica na tela até o jogo abrir de verdade: alguns levam bem mais que outros, e o hub
//! não pode voltar para a home no meio. Um lançador passando na frente não conta como o jogo.

use std::time::{Duration, Instant};

use prism_library::Game;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId};

use crate::overlay::{sys, Overlay};

/// De quanto em quanto tempo olhar a janela da frente.
const LOOK: Duration = Duration::from_millis(250);
/// Jogo que nunca abriu (erro da loja, atualização longa): a abertura não fica presa para sempre.
const GIVE_UP: Duration = Duration::from_secs(180);

pub struct LaunchWait {
    id: String,
    since: Instant,
    looked: Instant,
}

impl LaunchWait {
    pub fn new(g: &Game) -> Self {
        let now = Instant::now();
        Self { id: g.id.clone(), since: now, looked: now }
    }

    /// `Some` = a abertura pode sair: com o processo do jogo que está na frente, ou `Some(None)` se
    /// ele não vem mais. `own` = janelas do hub.
    pub fn over(&mut self, overlay: &Overlay, own: &[isize]) -> Option<Option<u32>> {
        if self.looked.elapsed() < LOOK {
            return None;
        }
        self.looked = Instant::now();
        if self.since.elapsed() > GIVE_UP {
            return Some(None);
        }
        let f = sys::foreground().filter(|f| !own.contains(&f.hwnd))?;
        if overlay.match_game(&f).is_some_and(|g| g.id == self.id) {
            return Some(Some(f.pid));
        }
        // Jogo que a biblioteca não reconhece pelo exe: tomou a tela inteira.
        let shell = f.exe.as_ref().and_then(|e| e.file_name()).is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe"));
        (!shell && fills_monitor(f.hwnd)).then_some(Some(f.pid))
    }
}

/// O jogo (processo `pid`) está na frente, cobrindo inteiro o monitor onde o hub está: nada do hub
/// aparece, e desenhar atrás dele só tiraria quadros do jogo.
pub fn covers(pid: u32, hub: isize) -> bool {
    // SAFETY: só leem a janela da frente e o monitor de cada janela.
    unsafe {
        let front = GetForegroundWindow();
        let mut owner = 0u32;
        GetWindowThreadProcessId(front, Some(&mut owner));
        owner == pid
            && front.0 as isize != hub
            && MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST) == MonitorFromWindow(HWND(hub as _), MONITOR_DEFAULTTONEAREST)
            && fills_monitor(front.0 as isize)
    }
}

fn fills_monitor(hwnd: isize) -> bool {
    let hwnd = HWND(hwnd as _);
    let mut m = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let mut r = Default::default();
    // SAFETY: chamadas de leitura com estruturas locais do tamanho certo.
    unsafe {
        if !GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() || GetWindowRect(hwnd, &mut r).is_err() {
            return false;
        }
    }
    let m = m.rcMonitor;
    r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
}
