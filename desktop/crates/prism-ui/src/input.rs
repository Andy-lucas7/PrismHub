//! Neutral input vocabulary. Platform code (Win32 keys, SDL3 gamepads, touch)
//! feeds [`InputRouter`]; the UI only sees [`NavAction`]s.

use crate::Direction;

/// What the UI reacts to. Same set as the Android hub's button legend.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NavAction {
    Move(Direction),
    /// A / Enter / Space.
    Confirm,
    /// B / Esc / Backspace.
    Back,
    /// Y: favorite (★).
    Favorite,
    /// X / Menu key: options (⋯).
    Options,
    /// LB/RB, Q/E: previous/next tab (platform).
    TabPrev,
    TabNext,
    /// LT/RT, PageUp/PageDown: jump a page/shelf.
    PagePrev,
    PageNext,
    /// Home key: quick panel. On a pad the hub gives Guide to the overlay and View to the panel.
    Home,
    /// Start: settings.
    Start,
    /// Back/View button, F1: help/tutorial.
    Help,
    /// Clique do analógico direito, R: voltar ao jogo que ficou aberto.
    Resume,
    /// Clique do analógico esquerdo, Delete: fechar o jogo que ficou aberto.
    Dismiss,
}

/// Keys the hub understands, independent of the windowing layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Space,
    Escape,
    Backspace,
    F,
    Tab,
    Q,
    E,
    PageUp,
    PageDown,
    Home,
    F1,
    Menu,
    H,
    R,
    Delete,
    W,
    A,
    S,
    D,
}

impl Key {
    /// Maps a Win32 virtual-key code (`VK_*`).
    pub fn from_vk(vk: u32) -> Option<Key> {
        Some(match vk {
            0x26 => Key::Up,
            0x28 => Key::Down,
            0x25 => Key::Left,
            0x27 => Key::Right,
            0x0D => Key::Enter,
            0x20 => Key::Space,
            0x1B => Key::Escape,
            0x08 => Key::Backspace,
            0x09 => Key::Tab,
            0x46 => Key::F,
            0x51 => Key::Q,
            0x45 => Key::E,
            0x57 => Key::W,
            0x41 => Key::A,
            0x53 => Key::S,
            0x44 => Key::D,
            0x21 => Key::PageUp,
            0x22 => Key::PageDown,
            0x24 => Key::Home,
            0x70 => Key::F1,
            0x5D => Key::Menu,
            0x48 => Key::H,
            0x52 => Key::R,
            0x2E => Key::Delete,
            _ => return None,
        })
    }

    pub fn action(self) -> NavAction {
        use NavAction::*;
        match self {
            Key::Up | Key::W => Move(Direction::Up),
            Key::Down | Key::S => Move(Direction::Down),
            Key::Left | Key::A => Move(Direction::Left),
            Key::Right | Key::D => Move(Direction::Right),
            Key::Enter | Key::Space => Confirm,
            Key::Escape | Key::Backspace => Back,
            Key::F => Favorite,
            Key::Menu => Options,
            Key::Q => TabPrev,
            Key::E | Key::Tab => TabNext,
            Key::PageUp => PagePrev,
            Key::PageDown => PageNext,
            Key::Home | Key::H => Home,
            Key::F1 => Help,
            Key::R => Resume,
            Key::Delete => Dismiss,
        }
    }
}

/// Gamepad buttons in SDL3's positional naming (South = A on Xbox, ✕ on PlayStation).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PadButton {
    South,
    East,
    West,
    North,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    LeftShoulder,
    RightShoulder,
    LeftTrigger,
    RightTrigger,
    Guide,
    Start,
    Back,
    LeftStick,
    RightStick,
}

impl PadButton {
    pub const ALL: [PadButton; 17] = [
        PadButton::South,
        PadButton::East,
        PadButton::West,
        PadButton::North,
        PadButton::DpadUp,
        PadButton::DpadDown,
        PadButton::DpadLeft,
        PadButton::DpadRight,
        PadButton::LeftShoulder,
        PadButton::RightShoulder,
        PadButton::LeftTrigger,
        PadButton::RightTrigger,
        PadButton::Guide,
        PadButton::Start,
        PadButton::Back,
        PadButton::LeftStick,
        PadButton::RightStick,
    ];

    /// Nome estável para salvar nas preferências.
    pub fn key(self) -> &'static str {
        match self {
            PadButton::South => "sul",
            PadButton::East => "leste",
            PadButton::West => "oeste",
            PadButton::North => "norte",
            PadButton::DpadUp => "cima",
            PadButton::DpadDown => "baixo",
            PadButton::DpadLeft => "esquerda",
            PadButton::DpadRight => "direita",
            PadButton::LeftShoulder => "lb",
            PadButton::RightShoulder => "rb",
            PadButton::LeftTrigger => "lt",
            PadButton::RightTrigger => "rt",
            PadButton::Guide => "guia",
            PadButton::Start => "start",
            PadButton::Back => "voltar",
            PadButton::LeftStick => "ls",
            PadButton::RightStick => "rs",
        }
    }

    pub fn from_key(k: &str) -> Option<PadButton> {
        PadButton::ALL.into_iter().find(|b| b.key() == k)
    }

    /// Nome curto, no estilo Xbox, para mostrar nos botões de remapeamento.
    pub fn label(self) -> &'static str {
        match self {
            PadButton::South => "A",
            PadButton::East => "B",
            PadButton::West => "X",
            PadButton::North => "Y",
            PadButton::DpadUp => "↑",
            PadButton::DpadDown => "↓",
            PadButton::DpadLeft => "←",
            PadButton::DpadRight => "→",
            PadButton::LeftShoulder => "LB",
            PadButton::RightShoulder => "RB",
            PadButton::LeftTrigger => "LT",
            PadButton::RightTrigger => "RT",
            PadButton::Guide => "Guide",
            PadButton::Start => "Menu",
            PadButton::Back => "View",
            PadButton::LeftStick => "LS",
            PadButton::RightStick => "RS",
        }
    }

    pub fn action(self) -> NavAction {
        use NavAction::*;
        match self {
            PadButton::South => Confirm,
            PadButton::East => Back,
            PadButton::North => Favorite,
            PadButton::West => Options,
            PadButton::DpadUp => Move(Direction::Up),
            PadButton::DpadDown => Move(Direction::Down),
            PadButton::DpadLeft => Move(Direction::Left),
            PadButton::DpadRight => Move(Direction::Right),
            PadButton::LeftShoulder => TabPrev,
            PadButton::RightShoulder => TabNext,
            PadButton::LeftTrigger => PagePrev,
            PadButton::RightTrigger => PageNext,
            PadButton::Guide => Home,
            PadButton::Start => Start,
            PadButton::Back => Help,
            PadButton::LeftStick => Dismiss,
            PadButton::RightStick => Resume,
        }
    }
}

/// Key-repeat timing for held directions (console feel: slow start, fast scroll).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RepeatConfig {
    pub initial_delay: f32,
    pub interval: f32,
    /// Interval after holding for `accel_after` seconds.
    pub fast_interval: f32,
    pub accel_after: f32,
}

impl Default for RepeatConfig {
    fn default() -> Self {
        Self { initial_delay: 0.38, interval: 0.11, fast_interval: 0.06, accel_after: 1.4 }
    }
}

/// Stick thresholds with hysteresis, so a stick resting near the edge does not chatter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StickConfig {
    pub press: f32,
    pub release: f32,
}

impl Default for StickConfig {
    fn default() -> Self {
        Self { press: 0.55, release: 0.35 }
    }
}

/// Controller family, for button glyphs (SDL3 detects it: Xbox, PlayStation, Nintendo...).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PadKind {
    #[default]
    Xbox,
    PlayStation,
    Nintendo,
    Generic,
}

impl PadKind {
    /// Label for the button that triggers `a` on this controller (legend chips).
    pub fn glyph(self, a: NavAction) -> &'static str {
        use NavAction::*;
        match (self, a) {
            (PadKind::PlayStation, Confirm) => "✕",
            (PadKind::PlayStation, Back) => "○",
            (PadKind::PlayStation, Favorite) => "△",
            (PadKind::PlayStation, Options) => "□",
            (PadKind::PlayStation, TabPrev) => "L1",
            (PadKind::PlayStation, TabNext) => "R1",
            (PadKind::PlayStation, PagePrev) => "L2",
            (PadKind::PlayStation, PageNext) => "R2",
            (PadKind::PlayStation, Home) => "PS",
            (PadKind::PlayStation, Start) => "≡",
            (PadKind::PlayStation, Help) => "⧉",
            // SDL3 maps Nintendo pads by position: South is the button labelled B.
            (PadKind::Nintendo, Confirm) => "B",
            (PadKind::Nintendo, Back) => "A",
            (PadKind::Nintendo, Favorite) => "X",
            (PadKind::Nintendo, Options) => "Y",
            (PadKind::Nintendo, TabPrev) => "L",
            (PadKind::Nintendo, TabNext) => "R",
            (PadKind::Nintendo, PagePrev) => "ZL",
            (PadKind::Nintendo, PageNext) => "ZR",
            (PadKind::Nintendo, Home) => "⌂",
            (PadKind::Nintendo, Start) => "+",
            (PadKind::Nintendo, Help) => "−",
            (_, Confirm) => "A",
            (_, Back) => "B",
            (_, Favorite) => "Y",
            (_, Options) => "X",
            (_, TabPrev) => "LB",
            (_, TabNext) => "RB",
            (_, PagePrev) => "LT",
            (_, PageNext) => "RT",
            (_, Home) => "⌂",
            (_, Start) => "≡",
            (_, Help) => "⧉",
            (_, Move(_)) => "✛",
            (PadKind::PlayStation, Resume) => "R3",
            (PadKind::PlayStation, Dismiss) => "L3",
            (_, Resume) => "RS",
            (_, Dismiss) => "LS",
        }
    }
}

impl InputSource {
    /// Keyboard label for `a` (legend chips when the last input was the keyboard).
    pub fn key_glyph(a: NavAction) -> &'static str {
        use NavAction::*;
        match a {
            Confirm => "Enter",
            Back => "Esc",
            Favorite => "F",
            Options => "Menu",
            TabPrev => "Q",
            TabNext => "E",
            PagePrev => "PgUp",
            PageNext => "PgDn",
            Home => "H",
            Start => "",
            Help => "F1",
            Resume => "R",
            Dismiss => "Del",
            Move(_) => "Setas",
        }
    }
}

/// A finger on a controller touchpad (DualSense/DualShock 4, Steam Controller), 0..1 each axis.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TouchPoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug)]
struct TouchTrack {
    start: TouchPoint,
    last: TouchPoint,
    /// Distance already turned into steps on each axis.
    consumed: (f32, f32),
    age: f32,
}

/// Touchpad distance (fraction of the pad) per navigation step while swiping.
const SWIPE_STEP: f32 = 0.16;

/// Remapeamento escolhido pelo usuário: uma tecla e um botão de controle por ação.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bindings {
    pub keys: Vec<(NavAction, u32)>,
    pub pads: Vec<(NavAction, PadButton)>,
}

/// O que a próxima entrada deve ser: uma tecla ou um botão do controle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureKind {
    Key,
    Pad,
}

/// Entrada capturada para o remapeamento.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Captured {
    Key(u32),
    Pad(PadButton),
}

#[derive(Default)]
struct Shared {
    binds: Bindings,
    wait: Option<CaptureKind>,
    got: Option<Captured>,
}

static SHARED: std::sync::Mutex<Option<Shared>> = std::sync::Mutex::new(None);

fn shared<R>(f: impl FnOnce(&mut Shared) -> R) -> R {
    let mut g = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Shared::default))
}

/// Define o remapeamento ativo (vale para todos os roteadores).
pub fn set_bindings(b: &Bindings) {
    shared(|s| {
        if s.binds != *b {
            s.binds = b.clone();
        }
    });
}

/// Passa a esperar a próxima tecla ou botão (a entrada não navega enquanto isso).
pub fn begin_capture(kind: CaptureKind) {
    shared(|s| {
        s.wait = Some(kind);
        s.got = None;
    });
}

pub fn cancel_capture() {
    shared(|s| {
        s.wait = None;
        s.got = None;
    });
}

pub fn capturing() -> bool {
    shared(|s| s.wait.is_some())
}

/// A entrada capturada, se já veio (encerra a captura).
pub fn take_captured() -> Option<Captured> {
    shared(|s| {
        let c = s.got.take();
        if c.is_some() {
            s.wait = None;
        }
        c
    })
}

fn offer(c: Captured) -> bool {
    shared(|s| match (s.wait, c) {
        (Some(CaptureKind::Key), Captured::Key(_)) | (Some(CaptureKind::Pad), Captured::Pad(_)) => {
            s.got = Some(c);
            s.wait = None;
            true
        }
        (Some(_), _) => true,
        (None, _) => false,
    })
}

fn key_action(vk: u32) -> Option<NavAction> {
    shared(|s| {
        if let Some((a, _)) = s.binds.keys.iter().find(|(_, k)| *k == vk) {
            return Some(*a);
        }
        let a = Key::from_vk(vk)?.action();
        (!s.binds.keys.iter().any(|(b, _)| *b == a)).then_some(a)
    })
}

fn pad_action(b: PadButton) -> Option<NavAction> {
    shared(|s| {
        if let Some((a, _)) = s.binds.pads.iter().find(|(_, x)| *x == b) {
            return Some(*a);
        }
        let a = b.action();
        (!s.binds.pads.iter().any(|(x, _)| *x == a)).then_some(a)
    })
}

/// Where an input came from; the UI shows matching button glyphs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputSource {
    #[default]
    Keyboard,
    Gamepad,
    Pointer,
}

#[derive(Clone, Copy, Debug)]
struct Held {
    dir: Direction,
    held_for: f32,
    next_fire: f32,
}

/// Vários controles ao mesmo tempo (físico + cópia virtual, aparelho com eixo preso): quem manda
/// no analógico é o último que mexeu de verdade, nunca o mais inclinado. Um eixo parado no canto
/// não segura mais a direção de ninguém.
#[derive(Debug)]
pub struct StickMux<K> {
    /// (controle, posição atual, posição da última mexida de verdade)
    pads: Vec<(K, (i16, i16), (i16, i16))>,
    active: Option<K>,
}

impl<K: Copy + PartialEq> Default for StickMux<K> {
    fn default() -> Self {
        Self { pads: Vec::new(), active: None }
    }
}

impl<K: Copy + PartialEq> StickMux<K> {
    /// Abaixo disso é ruído do analógico parado.
    const NOISE: i32 = 3000;

    pub fn set(&mut self, id: K, x: i16, y: i16) {
        let i = self.pads.iter().position(|p| p.0 == id).unwrap_or_else(|| {
            self.pads.push((id, (0, 0), (0, 0)));
            self.pads.len() - 1
        });
        let p = &mut self.pads[i];
        p.1 = (x, y);
        if (i32::from(x) - i32::from(p.2 .0)).abs() > Self::NOISE || (i32::from(y) - i32::from(p.2 .1)).abs() > Self::NOISE {
            p.2 = (x, y);
            self.active = Some(id);
        }
    }

    /// Um botão apertado também diz qual controle está na mão.
    pub fn touch(&mut self, id: K) {
        self.active = Some(id);
    }

    pub fn remove(&mut self, id: K) {
        self.pads.retain(|p| p.0 != id);
        if self.active == Some(id) {
            self.active = None;
        }
    }

    /// Posição do controle em uso (parado, se nenhum).
    pub fn value(&self) -> (i16, i16) {
        self.active.and_then(|a| self.pads.iter().find(|p| p.0 == a)).map_or((0, 0), |p| p.1)
    }
}

/// Aparelho em uso, para os ícones de botão: 0 teclado, 1..=4 famílias de controle; bit 7 = A/B trocados.
static DEVICE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// O último aparelho usado foi um controle?
pub fn pad_in_use() -> bool {
    DEVICE.load(std::sync::atomic::Ordering::Relaxed) & 0x7F != 0
}

/// Rótulo do botão (ou tecla) de `a` no aparelho usado por último. As legendas chamam na pintura.
pub fn hint(a: NavAction) -> &'static str {
    let d = DEVICE.load(std::sync::atomic::Ordering::Relaxed);
    let kind = match d & 0x7F {
        1 => PadKind::Xbox,
        2 => PadKind::PlayStation,
        3 => PadKind::Nintendo,
        4 => PadKind::Generic,
        _ => return InputSource::key_glyph(a),
    };
    let a = match (d & 0x80 != 0, a) {
        (true, NavAction::Confirm) => NavAction::Back,
        (true, NavAction::Back) => NavAction::Confirm,
        _ => a,
    };
    kind.glyph(a)
}

/// Collects raw input and produces [`NavAction`]s, including repeats for held directions.
///
/// Feed events as they arrive, then call [`poll`](Self::poll) once per frame.
/// While [`wants_tick`](Self::wants_tick) is true the app must keep ticking
/// (a direction is held), otherwise it can sleep until the next event.
pub struct InputRouter {
    pub repeat: RepeatConfig,
    pub stick: StickConfig,
    queue: Vec<NavAction>,
    held: Option<Held>,
    stick_dir: Option<Direction>,
    last_source: InputSource,
    pad_kind: PadKind,
    wheel_acc: f32,
    touch: Option<TouchTrack>,
    /// Raw left stick (x right, y down), for effects that follow it (light easter egg).
    stick_raw: (f32, f32),
    /// Right stick (y down positive): scrolls the visible rows of grid styles, like the wheel.
    right_y: f32,
    right_acc: f32,
    /// Remap: the right face button confirms and the bottom one goes back.
    swap_confirm: bool,
    /// Cards on screen take the right stick: it tilts and flips them instead of scrolling rows.
    card_mode: bool,
    /// Raw right stick (x right, y down).
    right_raw: (f32, f32),
    /// Seconds since the right stick left the centre; `None` while it rests there.
    away: Option<f32>,
    /// Pending flip: -1 up, 1 down.
    flick: Option<f32>,
}

/// A flip is a flick: from the centre to (almost) the top or bottom within this time. Slower
/// moves and circles around the edge only tilt.
const FLICK_SECS: f32 = 0.15;
const FLICK_REST: f32 = 0.25;
const FLICK_REACH: f32 = 0.85;
const FLICK_SIDE: f32 = 0.45;

impl Default for InputRouter {
    fn default() -> Self {
        Self::new()
    }
}

impl InputRouter {
    pub fn new() -> Self {
        Self {
            repeat: RepeatConfig::default(),
            stick: StickConfig::default(),
            queue: Vec::with_capacity(16),
            held: None,
            stick_dir: None,
            last_source: InputSource::Keyboard,
            pad_kind: PadKind::Xbox,
            wheel_acc: 0.0,
            touch: None,
            stick_raw: (0.0, 0.0),
            right_y: 0.0,
            right_acc: 0.0,
            swap_confirm: false,
            card_mode: false,
            right_raw: (0.0, 0.0),
            away: None,
            flick: None,
        }
    }

    pub fn set_card_mode(&mut self, on: bool) {
        self.card_mode = on;
        if on {
            (self.right_y, self.right_acc) = (0.0, 0.0);
        }
        if !on {
            self.flick = None;
        }
    }

    /// The flip asked since the last call: -1 up, 1 down.
    pub fn take_flick(&mut self) -> Option<f32> {
        self.flick.take()
    }

    pub fn last_source(&self) -> InputSource {
        self.last_source
    }

    pub fn wants_tick(&self) -> bool {
        self.held.is_some()
            || !self.queue.is_empty()
            || self.touch.is_some()
            || self.right_y != 0.0
            // The flick window is measured in frames.
            || (self.card_mode && self.away.is_some_and(|t| t <= FLICK_SECS))
    }

    pub fn pad_kind(&self) -> PadKind {
        self.pad_kind
    }

    pub fn set_pad_kind(&mut self, k: PadKind) {
        self.pad_kind = k;
        if self.last_source == InputSource::Gamepad {
            self.publish();
        }
    }

    /// O mouse não troca os ícones: valem os do último teclado ou controle.
    fn publish(&self) {
        let d = match self.last_source {
            InputSource::Pointer => return,
            InputSource::Keyboard => 0,
            InputSource::Gamepad => {
                let k = match self.pad_kind {
                    PadKind::Xbox => 1,
                    PadKind::PlayStation => 2,
                    PadKind::Nintendo => 3,
                    PadKind::Generic => 4,
                };
                k | if self.swap_confirm { 0x80 } else { 0 }
            }
        };
        DEVICE.store(d, std::sync::atomic::Ordering::Relaxed);
    }

    /// Glyph for `a` matching the last device used (controller family or keyboard).
    pub fn glyph(&self, a: NavAction) -> &'static str {
        match self.last_source {
            InputSource::Gamepad => {
                let a = match (self.swap_confirm, a) {
                    (true, NavAction::Confirm) => NavAction::Back,
                    (true, NavAction::Back) => NavAction::Confirm,
                    _ => a,
                };
                self.pad_kind.glyph(a)
            }
            _ => InputSource::key_glyph(a),
        }
    }

    /// Mouse wheel in notches (Windows: `delta / 120`), positive = away from the user.
    /// Each notch moves focus one step: wheel down = next (right), up = previous.
    pub fn wheel(&mut self, notches: f32) {
        self.last_source = InputSource::Pointer;
        self.wheel_acc += notches;
        while self.wheel_acc >= 1.0 {
            self.wheel_acc -= 1.0;
            self.queue.push(NavAction::Move(Direction::Left));
        }
        while self.wheel_acc <= -1.0 {
            self.wheel_acc += 1.0;
            self.queue.push(NavAction::Move(Direction::Right));
        }
    }

    /// Horizontal wheel / tilt (positive = right).
    pub fn hwheel(&mut self, notches: f32) {
        self.wheel(-notches);
    }

    /// Finger down on a controller touchpad (coordinates 0..1).
    pub fn touch_down(&mut self, p: TouchPoint) {
        self.last_source = InputSource::Gamepad;
        self.touch = Some(TouchTrack { start: p, last: p, consumed: (0.0, 0.0), age: 0.0 });
    }

    /// Finger moved: a horizontal swipe steps focus left/right, a vertical one up/down,
    /// one step per [`SWIPE_STEP`] of travel (like a trackpad on a console).
    pub fn touch_move(&mut self, p: TouchPoint) {
        let Some(t) = &mut self.touch else { return };
        t.last = p;
        let dx = p.x - t.start.x - t.consumed.0;
        let dy = p.y - t.start.y - t.consumed.1;
        if dx.abs() >= SWIPE_STEP && dx.abs() > dy.abs() {
            let n = (dx / SWIPE_STEP).trunc();
            t.consumed.0 += n * SWIPE_STEP;
            let dir = if n > 0.0 { Direction::Right } else { Direction::Left };
            for _ in 0..n.abs() as u32 {
                self.queue.push(NavAction::Move(dir));
            }
        } else if dy.abs() >= SWIPE_STEP * 1.6 && dy.abs() > dx.abs() {
            let n = (dy / (SWIPE_STEP * 1.6)).trunc();
            t.consumed.1 += n * SWIPE_STEP * 1.6;
            let dir = if n > 0.0 { Direction::Down } else { Direction::Up };
            for _ in 0..n.abs() as u32 {
                self.queue.push(NavAction::Move(dir));
            }
        }
    }

    pub fn touch_up(&mut self) {
        self.touch = None;
    }

    /// Current finger on the touchpad, if any.
    pub fn touch_point(&self) -> Option<TouchPoint> {
        self.touch.map(|t| t.last)
    }

    /// Raw left stick (x right, y down), -1..1.
    pub fn stick_raw(&self) -> (f32, f32) {
        self.stick_raw
    }

    fn press_action(&mut self, a: NavAction) {
        self.queue.push(a);
        if let NavAction::Move(dir) = a {
            self.held = Some(Held { dir, held_for: 0.0, next_fire: self.repeat.initial_delay });
        }
    }

    fn release_action(&mut self, a: NavAction) {
        if let (NavAction::Move(dir), Some(h)) = (a, self.held) {
            if h.dir == dir {
                self.held = None;
            }
        }
    }

    /// Key down. OS auto-repeat events must be dropped by the caller (`is_repeat`);
    /// the router does its own timing.
    pub fn key_down(&mut self, key: Key, is_repeat: bool) {
        self.last_source = InputSource::Keyboard;
        self.publish();
        if !is_repeat {
            self.press_action(key.action());
        }
    }

    pub fn key_up(&mut self, key: Key) {
        self.release_action(key.action());
    }

    /// Tecla pelo código virtual do Windows, já com o remapeamento do usuário.
    pub fn key_down_vk(&mut self, vk: u32, is_repeat: bool) {
        self.last_source = InputSource::Keyboard;
        self.publish();
        if is_repeat {
            return;
        }
        if offer(Captured::Key(vk)) {
            return;
        }
        if let Some(a) = key_action(vk) {
            self.press_action(a);
        }
    }

    pub fn key_up_vk(&mut self, vk: u32) {
        if let Some(a) = key_action(vk) {
            self.release_action(a);
        }
    }

    pub fn pad_down(&mut self, b: PadButton) {
        self.last_source = InputSource::Gamepad;
        self.publish();
        if offer(Captured::Pad(b)) {
            return;
        }
        let b = self.remap(b);
        if let Some(a) = pad_action(b) {
            self.press_action(a);
        }
    }

    pub fn pad_up(&mut self, b: PadButton) {
        let b = self.remap(b);
        if let Some(a) = pad_action(b) {
            self.release_action(a);
        }
    }

    /// Swap confirm/back between the bottom and right face buttons (user remap).
    pub fn set_swap_confirm(&mut self, on: bool) {
        self.swap_confirm = on;
        if self.last_source == InputSource::Gamepad {
            self.publish();
        }
    }

    pub fn swap_confirm(&self) -> bool {
        self.swap_confirm
    }

    fn remap(&self, b: PadButton) -> PadButton {
        match (self.swap_confirm, b) {
            (true, PadButton::South) => PadButton::East,
            (true, PadButton::East) => PadButton::South,
            _ => b,
        }
    }

    /// Raw right stick (x right, y down), -1..1.
    pub fn right_raw(&self) -> (f32, f32) {
        self.right_raw
    }

    /// Right stick, axes in -1..=1 (down positive).
    pub fn right_stick(&mut self, x: f32, y: f32) {
        let dz = |v: f32| if v.abs() < 0.12 { 0.0 } else { v };
        self.right_raw = (dz(x), dz(y));
        if x.abs().max(y.abs()) < FLICK_REST {
            self.away = None;
        } else {
            let age = *self.away.get_or_insert(0.0);
            if x.abs() >= FLICK_SIDE {
                // Went sideways first: this excursion only tilts.
                self.away = Some(f32::INFINITY);
            } else if self.card_mode && age <= FLICK_SECS && y.abs() >= FLICK_REACH {
                self.flick = Some(y.signum());
                self.away = Some(f32::INFINITY);
                self.last_source = InputSource::Gamepad;
                self.publish();
            }
        }
        if self.card_mode {
            if x.abs().max(y.abs()) >= 0.35 {
                self.last_source = InputSource::Gamepad;
            }
            (self.right_y, self.right_acc) = (0.0, 0.0);
            return;
        }
        let y = if y.abs() < 0.35 { 0.0 } else { y };
        if y != 0.0 {
            self.last_source = InputSource::Gamepad;
            if self.right_y == 0.0 {
                // First tilt: one row right away, then it keeps going while held.
                self.right_acc = y.signum();
            }
        } else {
            self.right_acc = 0.0;
        }
        self.right_y = y;
    }

    /// Rows to scroll this frame from the right stick (positive = down). Faster the further it is tilted.
    pub fn take_scroll(&mut self, dt: f32) -> i32 {
        if self.right_y == 0.0 {
            return 0;
        }
        let rate = 1.5 + (self.right_y.abs() - 0.35) / 0.65 * 2.5;
        self.right_acc += self.right_y.signum() * rate * dt.max(0.0);
        let n = self.right_acc.trunc();
        self.right_acc -= n;
        n as i32
    }

    /// Left stick, axes in -1..=1 (y down positive).
    pub fn stick(&mut self, x: f32, y: f32) {
        let dz = |v: f32| if v.abs() < 0.12 { 0.0 } else { v };
        self.stick_raw = (dz(x), dz(y));
        let mag = x.abs().max(y.abs());
        let dir = if x.abs() >= y.abs() {
            if x > 0.0 { Direction::Right } else { Direction::Left }
        } else if y > 0.0 {
            Direction::Down
        } else {
            Direction::Up
        };
        match self.stick_dir {
            None if mag >= self.stick.press => {
                self.last_source = InputSource::Gamepad;
                self.publish();
                self.stick_dir = Some(dir);
                self.press_action(NavAction::Move(dir));
            }
            Some(cur) if mag < self.stick.release => {
                self.stick_dir = None;
                self.release_action(NavAction::Move(cur));
            }
            Some(cur) if cur != dir && mag >= self.stick.press => {
                self.release_action(NavAction::Move(cur));
                self.stick_dir = Some(dir);
                self.press_action(NavAction::Move(dir));
            }
            _ => {}
        }
    }

    /// Nenhum controle segura direção: solta a repetição que veio do controle.
    pub fn release_pad_directions(&mut self) {
        if self.stick_dir.take().is_some() || (self.held.is_some() && self.last_source == InputSource::Gamepad) {
            self.held = None;
        }
    }

    /// Pointer interaction switches glyphs to pointer mode.
    pub fn pointer_moved(&mut self) {
        self.last_source = InputSource::Pointer;
    }

    /// Advances repeat timers and drains pending actions into `out` (cleared first).
    pub fn poll(&mut self, dt: f32, out: &mut Vec<NavAction>) {
        out.clear();
        out.append(&mut self.queue);
        if let Some(t) = &mut self.touch {
            t.age += dt.max(0.0);
        }
        if let Some(t) = &mut self.away {
            *t += dt.clamp(0.0, 0.05);
        }
        if let Some(h) = &mut self.held {
            h.held_for += dt.max(0.0);
            let mut fired = 0;
            while h.held_for >= h.next_fire && fired < 4 {
                out.push(NavAction::Move(h.dir));
                let step = if h.held_for >= self.repeat.accel_after { self.repeat.fast_interval } else { self.repeat.interval };
                h.next_fire += step;
                fired += 1;
            }
            if fired == 4 {
                // Long hitch: do not replay a burst, resync.
                h.next_fire = h.held_for + self.repeat.interval;
            }
        }
    }

    /// Drops held state (window lost focus, game launched).
    pub fn reset(&mut self) {
        self.queue.clear();
        self.held = None;
        self.stick_dir = None;
        self.touch = None;
        self.wheel_acc = 0.0;
        self.stick_raw = (0.0, 0.0);
        self.right_raw = (0.0, 0.0);
        self.away = None;
        self.flick = None;
        self.right_y = 0.0;
        self.right_acc = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_mode_gives_the_right_stick_to_the_cards_and_leaves_the_left_alone() {
        let mut r = InputRouter::new();
        let mut out = vec![];
        r.set_card_mode(true);
        r.right_stick(0.0, -0.6);
        r.poll(0.016, &mut out);
        r.right_stick(0.05, -1.0);
        assert_eq!(r.take_flick(), Some(-1.0));
        r.right_stick(0.0, -1.0);
        assert_eq!(r.take_flick(), None, "held: one flip only");
        assert_eq!(r.take_scroll(1.0), 0, "rows do not scroll");

        // Slow push.
        r.right_stick(0.0, 0.0);
        for k in 3..=10 {
            r.right_stick(0.0, k as f32 * 0.1);
            r.poll(0.05, &mut out);
        }
        assert_eq!(r.take_flick(), None);

        // Circle along the edge, starting sideways.
        r.right_stick(0.0, 0.0);
        for k in 0..20 {
            let a = k as f32 * 0.3;
            r.right_stick(a.cos(), a.sin());
            r.poll(0.016, &mut out);
        }
        assert_eq!(r.take_flick(), None);

        // The left stick still moves up and down.
        r.stick(0.0, -1.0);
        r.poll(0.016, &mut out);
        assert!(out.contains(&NavAction::Move(Direction::Up)));
        r.stick(0.0, 0.0);

        // Without cards the right stick scrolls again.
        r.set_card_mode(false);
        r.right_stick(0.0, 0.0);
        r.right_stick(0.0, 1.0);
        assert_eq!(r.take_scroll(0.016), 1);
        assert_eq!(r.take_flick(), None);
    }

    #[test]
    fn press_emits_once_then_repeats_after_delay() {
        let mut r = InputRouter::new();
        let mut out = vec![];
        r.key_down(Key::Right, false);
        r.poll(0.016, &mut out);
        assert_eq!(out, vec![NavAction::Move(Direction::Right)]);
        r.key_down(Key::Right, true); // OS repeat ignored
        r.poll(0.2, &mut out);
        assert!(out.is_empty());
        r.poll(0.2, &mut out); // past 0.38 s
        assert_eq!(out.len(), 1);
        r.key_up(Key::Right);
        r.poll(1.0, &mut out);
        assert!(out.is_empty());
        assert!(!r.wants_tick());
    }

    #[test]
    fn stick_has_hysteresis() {
        let mut r = InputRouter::new();
        let mut out = vec![];
        r.stick(0.6, 0.0);
        r.poll(0.0, &mut out);
        assert_eq!(out, vec![NavAction::Move(Direction::Right)]);
        r.stick(0.45, 0.0); // between release and press: still held, no new event
        r.poll(0.0, &mut out);
        assert!(out.is_empty());
        r.stick(0.1, 0.0);
        r.poll(5.0, &mut out);
        assert!(out.is_empty());
        assert_eq!(r.last_source(), InputSource::Gamepad);
    }

    #[test]
    fn wheel_and_swipe_step_focus() {
        let mut r = InputRouter::new();
        let mut out = vec![];
        r.wheel(-2.0);
        r.poll(0.0, &mut out);
        assert_eq!(out, vec![NavAction::Move(Direction::Right); 2]);
        r.touch_down(TouchPoint { x: 0.2, y: 0.5 });
        r.touch_move(TouchPoint { x: 0.55, y: 0.52 });
        r.poll(0.0, &mut out);
        assert_eq!(out, vec![NavAction::Move(Direction::Right); 2]);
        r.touch_up();
        assert!(!r.wants_tick());
    }

    #[test]
    fn swapped_confirm_follows_remap() {
        let mut r = InputRouter::new();
        r.set_swap_confirm(true);
        r.pad_down(PadButton::East);
        assert_eq!(r.glyph(NavAction::Confirm), "B");
        assert_eq!(r.glyph(NavAction::Back), "A");
    }

    #[test]
    fn glyphs_follow_device() {
        let mut r = InputRouter::new();
        r.set_pad_kind(PadKind::PlayStation);
        r.pad_down(PadButton::South);
        assert_eq!(r.glyph(NavAction::Confirm), "✕");
        r.key_down(Key::Enter, false);
        assert_eq!(r.glyph(NavAction::Confirm), "Enter");
    }

    #[test]
    fn stuck_pad_does_not_win() {
        let mut m = StickMux::<u32>::default();
        m.set(9, 32767, 0); // aparelho com o eixo preso à direita
        assert_eq!(m.value(), (32767, 0));
        m.set(1, -30000, 0); // o controle na mão vai para a esquerda
        assert_eq!(m.value(), (-30000, 0));
        m.set(1, 200, -100);
        assert_eq!(m.value(), (200, -100));
        m.set(9, 32760, 10); // ruído do preso não rouba a vez
        assert_eq!(m.value(), (200, -100));
        m.set(9, 32767, 0);
        m.touch(1); // D-pad no controle na mão
        assert_eq!(m.value(), (200, -100));
    }

    #[test]
    fn mappings() {
        assert_eq!(Key::from_vk(0x0D).map(Key::action), Some(NavAction::Confirm));
        assert_eq!(PadButton::Guide.action(), NavAction::Home);
        assert_eq!(PadButton::East.action(), NavAction::Back);
    }
}
