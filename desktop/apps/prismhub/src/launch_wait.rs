//! A abertura fica na tela até o jogo abrir de verdade: alguns levam bem mais que outros, e o hub
//! não pode voltar para a home no meio. Um lançador passando na frente não conta como o jogo.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use prism_library::Game;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId};

use crate::app::Waker;
use crate::launch;
use crate::overlay::{sys, Overlay};

/// De quanto em quanto tempo olhar a janela da frente.
const LOOK: Duration = Duration::from_millis(250);
/// Jogo que nunca abriu (erro da loja, atualização longa): a abertura não fica presa para sempre.
const GIVE_UP: Duration = Duration::from_secs(180);

pub struct LaunchWait {
    id: String,
    since: Instant,
    looked: Instant,
    /// Resposta do pedido ao Windows, que roda fora da thread da tela.
    asked: Option<Receiver<Result<(), String>>>,
}

impl LaunchWait {
    /// Pede o jogo e passa a esperar por ele. O pedido vai em outra thread: o `ShellExecute` de uma
    /// loja (ou o aviso de administrador) leva segundos, e a tela não pode parar.
    pub fn start(g: &Game, waker: Waker) -> Self {
        let now = Instant::now();
        let (tx, rx) = mpsc::channel();
        let game = g.clone();
        std::thread::spawn(move || {
            // SAFETY: a thread é só deste pedido; o `ShellExecute` usa COM em apartamento.
            let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
            let _ = tx.send(launch::launch(&game));
            waker();
            if com.is_ok() {
                // SAFETY: par do `CoInitializeEx` acima, na mesma thread.
                unsafe { CoUninitialize() };
            }
        });
        Self { id: g.id.clone(), since: now, looked: now, asked: Some(rx) }
    }

    /// O Windows já respondeu ao pedido (antes disso a espera não pode ser largada: o erro se perderia).
    pub fn answered(&self) -> bool {
        self.asked.is_none()
    }

    /// O motivo, uma vez, se o Windows não conseguiu abrir o jogo.
    pub fn failed(&mut self) -> Option<String> {
        let answer = match self.asked.as_ref()?.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("o pedido ao Windows parou no meio".into()),
        };
        self.asked = None;
        answer.err()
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

/// A janela da frente, que não é a área de trabalho, cobre o monitor inteiro: pode ser um jogo que a
/// biblioteca não conhece.
pub fn full_front() -> bool {
    // SAFETY: só leem a janela da frente e a classe dela.
    unsafe {
        let front = GetForegroundWindow();
        let mut class = [0u16; 16];
        let n = GetClassNameW(front, &mut class).max(0) as usize;
        !matches!(String::from_utf16_lossy(&class[..n]).as_str(), "" | "Progman" | "WorkerW") && fills_monitor(front.0 as isize)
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
