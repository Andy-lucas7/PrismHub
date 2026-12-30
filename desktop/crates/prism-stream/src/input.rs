//! Comandos do celular aplicados no PC: controle virtual (ViGEmBus), mouse e teclado (`SendInput`).

use std::collections::BTreeSet;
use std::mem::size_of;
use std::sync::Arc;

use vigem_client::{Client, TargetId, XButtons, XGamepad, Xbox360Wired};
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorInfo, GetSystemMetrics, CURSORINFO, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

use crate::wire::{Event, Pad};

pub type Rumble = Arc<dyn Fn(u8, u8, u8) + Send + Sync>;

/// O driver do controle virtual está instalado?
pub fn has_pad_driver() -> bool {
    Client::connect().is_ok()
}

pub struct Injector {
    client: Option<Arc<Client>>,
    pads: [Option<Xbox360Wired<Arc<Client>>>; 4],
    keys: BTreeSet<u16>,
    buttons: BTreeSet<u8>,
    rumble: Rumble,
    /// Monitor transmitido, para o toque direto.
    pub screen: RECT,
}

/// Código evdev → (scancode, estendida). Até 88 os dois mapas são o mesmo por herança do teclado AT.
fn scan(evdev: u16) -> Option<(u16, bool)> {
    Some(match evdev {
        1..=83 | 86..=88 => (evdev, false),
        89 => (0x73, false),
        96 => (0x1c, true),
        97 => (0x1d, true),
        98 => (0x35, true),
        99 => (0x37, true),
        100 => (0x38, true),
        102 => (0x47, true),
        103 => (0x48, true),
        104 => (0x49, true),
        105 => (0x4b, true),
        106 => (0x4d, true),
        107 => (0x4f, true),
        108 => (0x50, true),
        109 => (0x51, true),
        110 => (0x52, true),
        111 => (0x53, true),
        113 => (0x20, true),
        114 => (0x2e, true),
        115 => (0x30, true),
        117 => (0x59, false),
        121 => (0x7e, false),
        125 => (0x5b, true),
        126 => (0x5c, true),
        127 => (0x5d, true),
        _ => return None,
    })
}

fn key(sc: u16, vk: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: sc, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

fn mouse(dx: i32, dy: i32, data: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

/// Área de todos os monitores: esquerda, topo, largura e altura.
fn desktop() -> (i32, i32, i32, i32) {
    let m = |i| unsafe { GetSystemMetrics(i) };
    (m(SM_XVIRTUALSCREEN), m(SM_YVIRTUALSCREEN), m(SM_CXVIRTUALSCREEN).max(1), m(SM_CYVIRTUALSCREEN).max(1))
}

fn move_to(x: i32, y: i32) -> INPUT {
    let (left, top, w, h) = desktop();
    let n = |p: i32, from: i32, size: i32| ((p - from) as i64 * 65536 / size as i64 + 1) as i32;
    mouse(n(x, left, w), n(y, top, h), 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK)
}

/// Onde está o ponteiro, se nenhum jogo o escondeu: com `ShowCursor` some a marca, com `SetCursor` nulo
/// some o desenho. Depois de um toque na tela o Windows o marca como suprimido, e ele volta no primeiro
/// movimento.
fn visible_pointer() -> Option<POINT> {
    let mut c = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    (unsafe { GetCursorInfo(&mut c) }.is_ok() && c.flags.0 != 0 && !c.hCursor.is_invalid()).then_some(c.ptScreenPos)
}

/// Movimento relativo do celular. Com o ponteiro à vista vira posição absoluta: o `SendInput` relativo
/// passa pela aceleração do Windows ("precisão do ponteiro"), que encolhe os passos de 1 ou 2 pixels
/// de um arrasto e deixa o cursor lento em qualquer velocidade. Com o ponteiro escondido (câmera de
/// jogo) o relativo é o que o jogo lê.
fn shift(pointer: &mut Option<POINT>, dx: i32, dy: i32) -> INPUT {
    let Some(from) = pointer.or_else(visible_pointer) else { return mouse(dx, dy, 0, MOUSEEVENTF_MOVE) };
    let (left, top, w, h) = desktop();
    let to = POINT { x: (from.x + dx).clamp(left, left + w - 1), y: (from.y + dy).clamp(top, top + h - 1) };
    *pointer = Some(to);
    move_to(to.x, to.y)
}

fn send(v: &[INPUT]) {
    if !v.is_empty() {
        unsafe { SendInput(v, size_of::<INPUT>() as i32) };
    }
}

fn key_input(evdev: u16, down: bool) -> Option<INPUT> {
    let up = if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP };
    if evdev == 119 {
        return Some(key(0, VK_PAUSE.0, up));
    }
    let (sc, ext) = scan(evdev)?;
    let ext = if ext { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
    Some(key(sc, 0, KEYEVENTF_SCANCODE | ext | up))
}

fn button_input(b: u8, down: bool) -> Option<INPUT> {
    let (d, u, data) = match b {
        1 => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
        2 => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
        3 => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
        4 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
        5 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
        _ => return None,
    };
    Some(mouse(0, 0, data, if down { d } else { u }))
}

/// Texto como teclas Unicode. Quebra de linha e apagar viram as teclas de verdade.
pub fn type_text(s: &str) {
    let mut v = Vec::new();
    for c in s.chars() {
        let evdev = match c {
            '\n' | '\r' => 28,
            '\u{8}' => 14,
            _ => 0,
        };
        if evdev != 0 {
            v.extend(key_input(evdev, true));
            v.extend(key_input(evdev, false));
            continue;
        }
        for u in c.encode_utf16(&mut [0; 2]) {
            v.push(key(*u, 0, KEYEVENTF_UNICODE));
            v.push(key(*u, 0, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        }
    }
    send(&v);
}

impl Injector {
    pub fn new(rumble: Rumble) -> Self {
        Self {
            client: None,
            pads: Default::default(),
            keys: BTreeSet::new(),
            buttons: BTreeSet::new(),
            rumble,
            screen: RECT::default(),
        }
    }

    pub fn apply(&mut self, events: Vec<Event>) {
        let mut v = Vec::new();
        // Onde o ponteiro estará depois do que já está em `v`.
        let mut pointer = None;
        for e in events {
            match e {
                Event::Pad(i, p) => self.pad(i, p),
                Event::PadGone(i) => {
                    if let Some(p) = self.pads.get_mut(i as usize) {
                        *p = None;
                    }
                }
                Event::MouseMove(x, y) => v.push(shift(&mut pointer, x as i32, y as i32)),
                Event::MouseAt(x, y) => {
                    let (px, py) = self.at(x, y);
                    pointer = Some(POINT { x: px, y: py });
                    v.push(move_to(px, py));
                }
                Event::MouseButton(b, d) => {
                    if let Some(i) = button_input(b, d) {
                        if d { self.buttons.insert(b) } else { self.buttons.remove(&b) };
                        v.push(i);
                    }
                }
                Event::Wheel(y, x) => {
                    if y != 0 {
                        v.push(mouse(0, 0, y as i32, MOUSEEVENTF_WHEEL));
                    }
                    if x != 0 {
                        v.push(mouse(0, 0, x as i32, MOUSEEVENTF_HWHEEL));
                    }
                }
                Event::Key(k, d) => {
                    if let Some(i) = key_input(k, d) {
                        if d { self.keys.insert(k) } else { self.keys.remove(&k) };
                        v.push(i);
                    }
                }
                Event::Text(s) => {
                    send(&std::mem::take(&mut v));
                    type_text(&s);
                }
            }
        }
        send(&v);
    }

    /// Ponto do monitor transmitido, em pixels.
    fn at(&self, x: u16, y: u16) -> (i32, i32) {
        let s = &self.screen;
        let px = s.left as i64 + (s.right - s.left - 1).max(0) as i64 * x as i64 / 65535;
        let py = s.top as i64 + (s.bottom - s.top - 1).max(0) as i64 * y as i64 / 65535;
        (px as i32, py as i32)
    }

    fn pad(&mut self, i: u8, p: Pad) {
        let Some(slot) = self.pads.get_mut(i as usize) else { return };
        if slot.is_none() {
            if self.client.is_none() {
                self.client = Client::connect().ok().map(Arc::new);
            }
            let Some(c) = &self.client else { return };
            let mut t = Xbox360Wired::new(c.clone(), TargetId::XBOX360_WIRED);
            if t.plugin().is_err() || t.wait_ready().is_err() {
                return;
            }
            if let Ok(n) = t.request_notification() {
                let rumble = self.rumble.clone();
                n.spawn_thread(move |_, n| rumble(i, n.large_motor, n.small_motor));
            }
            // O controle nasce com os analógicos fora do centro, e o driver ignora um estado igual ao anterior.
            report(&mut t, &XGamepad { thumb_lx: 1, ..Default::default() }, 400);
            report(&mut t, &XGamepad::default(), 50);
            *slot = Some(t);
        }
        if let Some(t) = slot {
            let g = XGamepad {
                buttons: XButtons { raw: p.buttons },
                left_trigger: p.lt,
                right_trigger: p.rt,
                thumb_lx: p.axes[0],
                thumb_ly: p.axes[1],
                thumb_rx: p.axes[2],
                thumb_ry: p.axes[3],
            };
            report(t, &g, 20);
        }
    }

    /// Solta tudo o que ficou apertado. Os controles seguem ligados, em repouso.
    pub fn release(&mut self) {
        let mut v: Vec<INPUT> = std::mem::take(&mut self.keys).into_iter().filter_map(|k| key_input(k, false)).collect();
        v.extend(std::mem::take(&mut self.buttons).into_iter().filter_map(|b| button_input(b, false)));
        send(&v);
        for p in self.pads.iter_mut().flatten() {
            report(p, &XGamepad::default(), 20);
        }
    }
}

/// Entrega o estado ao Windows. O driver recusa enquanto ninguém está lendo o controle, e um estado recusado se
/// perde: sem insistir, um botão poderia ficar preso.
fn report(t: &mut Xbox360Wired<Arc<Client>>, g: &XGamepad, tries: u32) {
    for _ in 0..tries {
        if t.update(g).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_micros(500));
    }
}

impl Drop for Injector {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teclas_por_posicao() {
        assert_eq!(scan(17), Some((0x11, false))); // W
        assert_eq!(scan(103), Some((0x48, true))); // seta para cima
        assert_eq!(scan(86), Some((0x56, false))); // tecla entre Shift e Z
        assert_eq!(scan(84), None);
        assert_eq!(scan(999), None);
    }
}
