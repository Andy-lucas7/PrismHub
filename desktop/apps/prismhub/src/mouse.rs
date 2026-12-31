//! Modo mouse: o cursor anda numa thread própria, no ritmo dele. Na da janela ele esperava cada quadro,
//! cada troca de foco e cada resposta do Windows, e travava junto.
//!
//! Com o mouse USB instalado ([`prism_stream::vhid`]) tudo sai por ele e vale também nas janelas de
//! administrador e na tela de permissão; sem ele, pelo `SendInput`.
//!
//! O direcional anda como o teclado: direita é Tab, esquerda é Shift+Tab. Vale o último usado: depois
//! dele o A é Enter; depois do analógico, o A volta a ser clique.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Instant;

use prism_stream::{input, vhid};
use prism_ui::pointer::{velocity, Click, Wheel};
use prism_ui::sdl::PadPointer;
use windows::Win32::Foundation::{CloseHandle, HANDLE, POINT, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, GetCurrentThread, SetThreadPriority, SetWaitableTimer, WaitForSingleObject, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
    INFINITE, THREAD_PRIORITY_HIGHEST,
};

use crate::overlay::sys::key_event;

/// Passo com o analógico em uso e parado.
const STEP_MS: i64 = 4;
const IDLE_MS: i64 = 8;

/// Solta os botões e para ao sair do escopo.
pub struct Drive {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drive {
    pub fn start() -> Option<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::Builder::new().name("prismhub-mouse".into()).spawn(move || run(&flag)).ok()?;
        Some(Self { stop, thread: Some(thread) })
    }
}

impl Drop for Drive {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Relógio de alta resolução; sem ele (Windows antigo) serve o sono comum.
struct Clock(Option<HANDLE>);

impl Clock {
    fn new() -> Self {
        // 0x001F_0003 = TIMER_ALL_ACCESS.
        Self(unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, 0x001F_0003).ok() })
    }

    fn sleep(&self, ms: i64) {
        unsafe {
            if let Some(h) = self.0 {
                if SetWaitableTimer(h, &(-ms * 10_000), 0, None, None, false).is_ok() {
                    WaitForSingleObject(h, INFINITE);
                    return;
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(ms as u64));
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        if let Some(h) = self.0 {
            unsafe {
                let _ = CloseHandle(h);
            }
        }
    }
}

struct Cursor {
    /// Mouse USB instalado: conferido uma vez, porque a procura é lenta.
    usb: bool,
    /// Onde o cursor deve estar, com a fração de pixel. `None`: perguntar ao Windows, que só mostra um
    /// movimento um instante depois de recebê-lo.
    at: Option<(f32, f32)>,
    /// Sobra do movimento relativo.
    rest: (f32, f32),
    /// Botões apertados pelo `SendInput` (bit 0 esquerdo, bit 1 direito).
    soft: u8,
}

fn monitor(x: i32, y: i32) -> RECT {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST), &mut info);
    }
    info.rcMonitor
}

impl Cursor {
    fn go(&mut self, stick: (f32, f32), dt: f32) {
        let seen = input::pointer();
        // Na tela de permissão o Windows não diz onde o cursor está; ela fica no monitor principal.
        let secure = seen.is_err();
        let known = match seen {
            Ok(Some((x, y))) => self.at.or(Some((x as f32, y as f32))),
            Ok(None) => None,
            Err(_) => Some(self.at.unwrap_or_else(|| {
                let m = monitor(0, 0);
                (m.right as f32 / 2.0, m.bottom as f32 / 2.0)
            })),
        };
        let Some((x, y)) = known else {
            // Um jogo escondeu o cursor: ele lê o quanto andou, não onde está.
            let v = velocity(stick, 1080.0);
            self.at = None;
            return self.nudge(v.0 * dt, v.1 * dt);
        };
        let m = if secure { monitor(0, 0) } else { monitor(x as i32, y as i32) };
        let v = velocity(stick, (m.bottom - m.top) as f32);
        let (dx, dy) = (v.0 * dt, v.1 * dt);
        let to = (x + dx, y + dy);
        // O monitor sob o destino; no canto sem monitor, o mais perto.
        let m = if secure { m } else { monitor(to.0.floor() as i32, to.1.floor() as i32) };
        let to = (to.0.clamp(m.left as f32, m.right as f32 - 1.0), to.1.clamp(m.top as f32, m.bottom as f32 - 1.0));
        let (px, py) = (to.0 as i32, to.1 as i32);
        // A posição do mouse USB só alcança o monitor principal (o que começa em 0, 0); nos outros ele
        // anda como um mouse comum, e a posição volta a ser a que o Windows disser.
        if self.usb && (m.left, m.top) != (0, 0) {
            self.at = None;
            return self.nudge(dx, dy);
        }
        self.at = Some(to);
        self.rest = (0.0, 0.0);
        if (px, py) != (x as i32, y as i32) && !(self.usb && vhid::move_to(px, py)) {
            input::point_at(px, py);
        }
    }

    fn nudge(&mut self, dx: f32, dy: f32) {
        self.rest = (self.rest.0 + dx, self.rest.1 + dy);
        let (nx, ny) = (self.rest.0.trunc(), self.rest.1.trunc());
        self.rest = (self.rest.0 - nx, self.rest.1 - ny);
        let (nx, ny) = (nx as i32, ny as i32);
        if (nx, ny) != (0, 0) && !(self.usb && vhid::move_by(nx, ny)) {
            input::nudge(nx, ny);
        }
    }

    /// `b`: 0 esquerdo, 1 direito.
    fn click(&mut self, b: u8, down: bool) {
        let bit = 1 << b;
        if self.usb && self.soft & bit == 0 && vhid::button(b, down) {
            return;
        }
        self.soft = if down { self.soft | bit } else { self.soft & !bit };
        input::press_button(b + 1, down);
    }

    fn wheel(&mut self, notches: f32) {
        if notches != 0.0 && !(self.usb && vhid::wheel(notches as i32)) {
            input::turn_wheel((notches * 120.0).round() as i32);
        }
    }
}

const TAB: u16 = 0x09;
const ENTER: u16 = 0x0D;
const SHIFT: u16 = 0x10;
const ESC: u16 = 0x1B;
/// Na ordem de `PointerPad::dpad`: cima, baixo, esquerda, direita.
const DPAD: [&[u16]; 4] = [&[0x26], &[0x28], &[SHIFT, TAB], &[TAB]];

/// Teclas apertadas por um botão do controle, soltas junto com ele.
#[derive(Default)]
struct Keys(&'static [u16]);

impl Keys {
    fn press(&mut self, keys: &'static [u16]) {
        self.release();
        self.0 = keys;
        keys.iter().for_each(|k| key_event(*k, false));
    }

    fn release(&mut self) {
        std::mem::take(&mut self.0).iter().rev().for_each(|k| key_event(*k, true));
    }
}

/// O que o botão A está segurando.
#[derive(Clone, Copy, PartialEq)]
enum Holding {
    Nothing,
    Enter,
    LeftButton,
}

fn run(stop: &AtomicBool) {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
    let clock = Clock::new();
    let mut pad = PadPointer::default();
    let mut cursor = Cursor { usb: vhid::ready(), at: None, rest: (0.0, 0.0), soft: 0 };
    let mut wheel = Wheel::default();
    let mut dpad: [(Click, Keys); 4] = Default::default();
    let (mut south, mut west, mut east) = (Click::default(), Click::default(), Click::default());
    let (mut enter, mut esc) = (Keys::default(), Keys::default());
    let mut holding = Holding::Nothing;
    // Vale o teclado (direcional) ou o cursor. Uma pergunta do Windows começa com um botão já em foco.
    let mut by_keys = false;
    let (mut prompt, mut looked) = (false, None::<Instant>);
    let (mut last, mut moved) = (Instant::now(), Instant::now());
    while !stop.load(Relaxed) {
        let now = pad.read();
        // Um atraso do Windows não vira um salto.
        let dt = last.elapsed().as_secs_f32().min(0.03);
        last = Instant::now();
        let moving = velocity(now.left, 1080.0) != (0.0, 0.0);
        if moving {
            cursor.go(now.left, dt);
            moved = last;
        } else if moved.elapsed().as_millis() > 100 {
            // Parado, quem manda na posição é o Windows: outro mouse pode ter mexido.
            cursor.at = None;
        }
        if looked.is_none_or(|t| t.elapsed().as_millis() >= 50) {
            looked = Some(last);
            let open = input::prompt_open();
            by_keys |= open && !prompt;
            prompt = open;
        }
        for ((button, down), (held, keys)) in dpad.iter_mut().zip(now.dpad.into_iter().zip(DPAD)) {
            match button.set(held) {
                Some(true) => {
                    down.press(keys);
                    by_keys = true;
                }
                Some(false) => down.release(),
                None => {}
            }
        }
        by_keys &= !moving;
        // O A solta o que apertou, mesmo que a vez tenha mudado no meio.
        match (south.set(now.south), holding) {
            (Some(true), _) if by_keys => {
                enter.press(&[ENTER]);
                holding = Holding::Enter;
            }
            (Some(true), _) => {
                cursor.click(0, true);
                holding = Holding::LeftButton;
            }
            (Some(false), Holding::Enter) => {
                enter.release();
                holding = Holding::Nothing;
            }
            (Some(false), Holding::LeftButton) => {
                cursor.click(0, false);
                holding = Holding::Nothing;
            }
            _ => {}
        }
        if let Some(down) = west.set(now.west) {
            cursor.click(1, down);
        }
        // Fora da pergunta o B sai do modo mouse, e quem cuida disso é a janela do hub.
        match east.set(now.east) {
            Some(true) if prompt => esc.press(&[ESC]),
            Some(false) => esc.release(),
            _ => {}
        }
        // O mouse USB só tem dentes inteiros; o `SendInput` aceita um quarto, que rola mais macio.
        let turn = wheel.turn(now.right_y, dt, if cursor.usb { 1.0 } else { 0.25 });
        cursor.wheel(turn);
        clock.sleep(if moving || now.right_y != 0.0 { STEP_MS } else { IDLE_MS });
    }
    dpad.iter_mut().for_each(|(_, k)| k.release());
    enter.release();
    esc.release();
    if holding == Holding::LeftButton {
        cursor.click(0, false);
    }
    if west.set(false).is_some() {
        cursor.click(1, false);
    }
}
