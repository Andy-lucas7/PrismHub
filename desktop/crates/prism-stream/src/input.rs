//! Comandos do celular aplicados no PC: controle virtual (ViGEmBus), mouse e teclado (`SendInput`).

use std::collections::BTreeSet;
use std::mem::size_of;
use std::sync::Arc;
use std::time::{Duration, Instant};

use vigem_client::{Client, TargetId, XButtons, XGamepad, Xbox360Wired};
use vigem_rust as ds4;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorInfo, GetSystemMetrics, CURSORINFO, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

use crate::vhid;
use crate::wire::{Event, Pad};

pub type Rumble = Arc<dyn Fn(u8, u8, u8) + Send + Sync>;

/// O driver do controle virtual está instalado?
pub fn has_pad_driver() -> bool {
    Client::connect().is_ok()
}

/// Espera antes de tentar ligar de novo um controle que falhou.
const RETRY: Duration = Duration::from_secs(5);

pub struct Injector {
    client: Option<Arc<Client>>,
    pads: [Option<Virtual>; 4],
    /// Quais índices o celular quer como DualShock 4.
    playstation: [bool; 4],
    ds4: Option<ds4::Client>,
    /// Quando cada índice falhou ao ligar.
    failed: [Option<Instant>; 4],
    keys: BTreeSet<u16>,
    buttons: BTreeSet<u8>,
    rumble: Rumble,
    /// Uma pergunta do Windows está aberta: o mouse e o teclado do celular vão pelos aparelhos USB.
    usb: bool,
    /// Quando se procurou a pergunta, e onde o cursor está nela, que o Windows não diz.
    looked: Option<Instant>,
    prompt_at: Option<(i32, i32)>,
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
    pointer().ok().flatten().map(|(x, y)| POINT { x, y })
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

/// Leva o ponteiro ao pixel (x, y) da área de todos os monitores.
pub fn point_at(x: i32, y: i32) {
    send(&[move_to(x, y)]);
}

/// Movimento relativo, o que um jogo com o ponteiro escondido lê.
pub fn nudge(dx: i32, dy: i32) {
    send(&[mouse(dx, dy, 0, MOUSEEVENTF_MOVE)]);
}

/// Botão do mouse pelo `SendInput`: 1 esquerdo, 2 direito, 3 do meio.
pub fn press_button(b: u8, down: bool) {
    send(&button_input(b, down).map_or_else(Vec::new, |i| vec![i]));
}

/// Roda do mouse; 120 = um dente para cima.
pub fn turn_wheel(delta: i32) {
    send(&[mouse(0, 0, delta, MOUSEEVENTF_WHEEL)]);
}

/// O Windows está na tela de permissão (ou na de bloqueio), que não se deixa consultar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prompt;

/// Onde está o ponteiro. `Ok(None)`: um jogo o escondeu.
pub fn pointer() -> Result<Option<(i32, i32)>, Prompt> {
    let mut c = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    unsafe { GetCursorInfo(&mut c) }.map_err(|_| Prompt)?;
    Ok((c.flags.0 != 0 && !c.hCursor.is_invalid()).then_some((c.ptScreenPos.x, c.ptScreenPos.y)))
}

/// O Windows está perguntando algo que só um mouse ou teclado de verdade responde: a tela escurecida, ou a
/// mesma janela sem o escurecimento.
pub fn prompt_open() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow};
    if pointer().is_err() {
        return true;
    }
    let mut name = [0u16; 64];
    let n = unsafe { GetClassNameW(GetForegroundWindow(), &mut name) }.max(0) as usize;
    String::from_utf16_lossy(&name[..n]) == "Credential Dialog Xaml Host"
}

/// Texto pelo teclado USB, se ele está instalado e o layout alcança a letra; senão como teclas Unicode,
/// com quebra de linha e apagar pelas teclas de verdade.
pub fn type_text(s: &str) {
    let mut v = Vec::new();
    // Um texto colado do celular entra de uma vez; tecla por tecla demoraria.
    let short = s.chars().take(33).count() <= 32;
    for c in s.chars() {
        if short {
            send(&std::mem::take(&mut v));
            if vhid::type_char(c) {
                continue;
            }
        }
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
            playstation: [false; 4],
            ds4: None,
            failed: [None; 4],
            keys: BTreeSet::new(),
            buttons: BTreeSet::new(),
            rumble,
            usb: false,
            looked: None,
            prompt_at: None,
            screen: RECT::default(),
        }
    }

    pub fn apply(&mut self, events: Vec<Event>) {
        let mut v = Vec::new();
        // Onde o ponteiro estará depois do que já está em `v`.
        let mut pointer = None;
        self.look();
        for e in events {
            if self.by_usb(&e) {
                continue;
            }
            match e {
                Event::Pad(i, p) => self.pad(i, p),
                Event::PadGone(i) => {
                    if let Some(p) = self.pads.get_mut(i as usize) {
                        *p = None;
                    }
                }
                Event::PadKind(i, ps) => {
                    let Some(want) = self.playstation.get_mut(i as usize) else { continue };
                    if *want != ps {
                        *want = ps;
                        self.failed[i as usize] = None;
                        // Sai o antigo antes de o próximo estado criar o novo: nunca há dois.
                        self.pads[i as usize] = None;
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

    fn look(&mut self) {
        if self.looked.is_some_and(|t| t.elapsed() < Duration::from_millis(50)) {
            return;
        }
        self.looked = Some(Instant::now());
        let usb = prompt_open() && vhid::ready();
        if usb && !self.usb {
            self.prompt_at = None;
        }
        self.usb = usb;
    }

    /// O comando saiu pelo mouse ou teclado USB. O que foi apertado por eles também é solto por eles,
    /// mesmo depois de a pergunta fechar.
    fn by_usb(&mut self, e: &Event) -> bool {
        match *e {
            Event::MouseButton(b @ 1..=3, false) => !self.buttons.contains(&b) && vhid::button(b - 1, false),
            Event::Key(k, false) => !self.keys.contains(&k) && scan(k).is_some_and(|(sc, ext)| vhid::key_at(sc, ext, false)),
            _ if !self.usb => false,
            Event::MouseMove(x, y) => {
                let (w, h) = vhid::screen();
                let from = self.prompt_at.or_else(|| pointer().ok().flatten()).unwrap_or((w / 2, h / 2));
                let to = ((from.0 + i32::from(x)).clamp(0, w - 1), (from.1 + i32::from(y)).clamp(0, h - 1));
                self.prompt_at = Some(to);
                vhid::move_to(to.0, to.1)
            }
            Event::MouseAt(x, y) => {
                let to = self.at(x, y);
                self.prompt_at = Some(to);
                vhid::move_to(to.0, to.1)
            }
            Event::MouseButton(b @ 1..=3, true) => vhid::button(b - 1, true),
            Event::Wheel(y, _) => vhid::wheel(i32::from(y) / 120),
            Event::Key(k, true) => scan(k).is_some_and(|(sc, ext)| vhid::key_at(sc, ext, true)),
            _ => false,
        }
    }

    /// Ponto do monitor transmitido, em pixels.
    fn at(&self, x: u16, y: u16) -> (i32, i32) {
        let s = &self.screen;
        let px = s.left as i64 + (s.right - s.left - 1).max(0) as i64 * x as i64 / 65535;
        let py = s.top as i64 + (s.bottom - s.top - 1).max(0) as i64 * y as i64 / 65535;
        (px as i32, py as i32)
    }

    fn pad(&mut self, i: u8, p: Pad) {
        let n = i as usize;
        if n >= self.pads.len() {
            return;
        }
        if self.pads[n].is_none() {
            // Cada tentativa pode levar segundos nesta mesma thread, que também aplica mouse e teclado.
            if self.failed[n].is_some_and(|t| t.elapsed() < RETRY) {
                return;
            }
            // Um DualShock 4 que não liga não deixa a pessoa sem controle.
            let ds4 = if self.playstation[n] { self.plug_ds4(i) } else { None };
            self.pads[n] = ds4.or_else(|| self.plug_xbox(i));
            self.failed[n] = self.pads[n].is_none().then(Instant::now);
        }
        match &mut self.pads[n] {
            Some(Virtual::Xbox(t)) => {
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
            Some(Virtual::Ds4(t)) => report_ds4(t, &ds4_report(&p), 20),
            None => {}
        }
    }

    fn plug_xbox(&mut self, i: u8) -> Option<Virtual> {
        if self.client.is_none() {
            self.client = Client::connect().ok().map(Arc::new);
        }
        let mut t = Xbox360Wired::new(self.client.clone()?, TargetId::XBOX360_WIRED);
        if t.plugin().is_err() || t.wait_ready().is_err() {
            return None;
        }
        if let Ok(n) = t.request_notification() {
            let rumble = self.rumble.clone();
            n.spawn_thread(move |_, n| rumble(i, n.large_motor, n.small_motor));
        }
        // O controle nasce com os analógicos fora do centro, e o driver ignora um estado igual ao anterior.
        report(&mut t, &XGamepad { thumb_lx: 1, ..Default::default() }, 400);
        report(&mut t, &XGamepad::default(), 50);
        Some(Virtual::Xbox(t))
    }

    fn plug_ds4(&mut self, i: u8) -> Option<Virtual> {
        if self.ds4.is_none() {
            self.ds4 = ds4::Client::connect().ok();
        }
        let t = self.ds4.as_ref()?.new_ds4_target().plug().ok()?.wait_for_ready().ok()?;
        if let Ok(felt) = t.register_notification() {
            let rumble = self.rumble.clone();
            // Acaba sozinha quando o controle é desligado.
            std::thread::spawn(move || {
                while let Ok(n) = felt.recv() {
                    rumble(i, n.large_motor, n.small_motor);
                }
            });
        }
        report_ds4(&t, &ds4::Ds4Report::default(), 400);
        Some(Virtual::Ds4(t))
    }

    /// Solta tudo o que ficou apertado. Os controles seguem ligados, em repouso.
    pub fn release(&mut self) {
        if self.usb {
            vhid::release();
        }
        let mut v: Vec<INPUT> = std::mem::take(&mut self.keys).into_iter().filter_map(|k| key_input(k, false)).collect();
        v.extend(std::mem::take(&mut self.buttons).into_iter().filter_map(|b| button_input(b, false)));
        send(&v);
        for p in self.pads.iter_mut().flatten() {
            match p {
                Virtual::Xbox(t) => report(t, &XGamepad::default(), 20),
                Virtual::Ds4(t) => report_ds4(t, &ds4::Ds4Report::default(), 20),
            }
        }
    }
}

enum Virtual {
    Xbox(Xbox360Wired<Arc<Client>>),
    Ds4(ds4::TargetHandle<ds4::DualShock4>),
}

/// O estado do celular (bits do XInput) como um DualShock 4: cada posição vira o botão da mesma posição.
fn ds4_report(p: &Pad) -> ds4::Ds4Report {
    use ds4::{Ds4ButtonFlags as B, Ds4Dpad as D};
    let has = |bit: u16| p.buttons & bit != 0;
    let mut r = ds4::Ds4Report::default();
    for (bit, button) in [
        (XButtons::A, B::CROSS),
        (XButtons::B, B::CIRCLE),
        (XButtons::X, B::SQUARE),
        (XButtons::Y, B::TRIANGLE),
        (XButtons::LB, B::SHOULDER_LEFT),
        (XButtons::RB, B::SHOULDER_RIGHT),
        (XButtons::LTHUMB, B::THUMB_LEFT),
        (XButtons::RTHUMB, B::THUMB_RIGHT),
        (XButtons::BACK, B::SHARE),
        (XButtons::START, B::OPTIONS),
    ] {
        if has(bit) {
            r.buttons |= button;
        }
    }
    if p.lt > 0 {
        r.buttons |= B::TRIGGER_LEFT;
    }
    if p.rt > 0 {
        r.buttons |= B::TRIGGER_RIGHT;
    }
    let x = has(XButtons::RIGHT) as i8 - has(XButtons::LEFT) as i8;
    let y = has(XButtons::DOWN) as i8 - has(XButtons::UP) as i8;
    r.set_dpad(match (x, y) {
        (0, -1) => D::North,
        (1, -1) => D::NorthEast,
        (1, 0) => D::East,
        (1, 1) => D::SouthEast,
        (0, 1) => D::South,
        (-1, 1) => D::SouthWest,
        (-1, 0) => D::West,
        (-1, -1) => D::NorthWest,
        _ => D::Neutral,
    });
    if has(XButtons::GUIDE) {
        r.special |= ds4::Ds4SpecialButton::PS;
    }
    // Aqui o centro é 128 e o Y cresce para baixo.
    let axis = |v: i16| ((v as i32 + 32768) >> 8) as u8;
    r.thumb_lx = axis(p.axes[0]);
    r.thumb_ly = axis(p.axes[1].saturating_neg());
    r.thumb_rx = axis(p.axes[2]);
    r.thumb_ry = axis(p.axes[3].saturating_neg());
    r.trigger_left = p.lt;
    r.trigger_right = p.rt;
    r
}

/// Como [`report`]: um estado recusado se perde, então insiste.
fn report_ds4(t: &ds4::TargetHandle<ds4::DualShock4>, r: &ds4::Ds4Report, tries: u32) {
    for _ in 0..tries {
        if t.update(r).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_micros(500));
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
    fn ds4_por_posicao() {
        let p = Pad { buttons: XButtons::A | XButtons::UP | XButtons::RIGHT, lt: 255, rt: 0, axes: [32767, 32767, -32768, 0] };
        let r = ds4_report(&p);
        assert!(r.buttons.contains(ds4::Ds4ButtonFlags::CROSS | ds4::Ds4ButtonFlags::TRIGGER_LEFT));
        assert!(!r.buttons.contains(ds4::Ds4ButtonFlags::CIRCLE));
        assert_eq!((r.thumb_lx, r.thumb_ly, r.thumb_rx), (255, 0, 0));
        // O botão da sobreposição chega como Home e sai como PS.
        let home = ds4_report(&Pad { buttons: XButtons::GUIDE, lt: 0, rt: 0, axes: [0; 4] });
        assert!(home.special.contains(ds4::Ds4SpecialButton::PS));
    }

    #[test]
    fn teclas_por_posicao() {
        assert_eq!(scan(17), Some((0x11, false))); // W
        assert_eq!(scan(103), Some((0x48, true))); // seta para cima
        assert_eq!(scan(86), Some((0x56, false))); // tecla entre Shift e Z
        assert_eq!(scan(84), None);
        assert_eq!(scan(999), None);
    }
}
