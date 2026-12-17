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
    /// Guide / Home key: quick panel.
    Home,
    /// Start: settings.
    Start,
    /// Back/View button, F1: help/tutorial.
    Help,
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
            Key::Home => Home,
            Key::F1 => Help,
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
}

impl PadButton {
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
}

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
        }
    }

    pub fn last_source(&self) -> InputSource {
        self.last_source
    }

    pub fn wants_tick(&self) -> bool {
        self.held.is_some() || !self.queue.is_empty()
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
        if !is_repeat {
            self.press_action(key.action());
        }
    }

    pub fn key_up(&mut self, key: Key) {
        self.release_action(key.action());
    }

    pub fn pad_down(&mut self, b: PadButton) {
        self.last_source = InputSource::Gamepad;
        self.press_action(b.action());
    }

    pub fn pad_up(&mut self, b: PadButton) {
        self.release_action(b.action());
    }

    /// Left stick, axes in -1..=1 (y down positive).
    pub fn stick(&mut self, x: f32, y: f32) {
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

    /// Pointer interaction switches glyphs to pointer mode.
    pub fn pointer_moved(&mut self) {
        self.last_source = InputSource::Pointer;
    }

    /// Advances repeat timers and drains pending actions into `out` (cleared first).
    pub fn poll(&mut self, dt: f32, out: &mut Vec<NavAction>) {
        out.clear();
        out.append(&mut self.queue);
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn mappings() {
        assert_eq!(Key::from_vk(0x0D).map(Key::action), Some(NavAction::Confirm));
        assert_eq!(PadButton::Guide.action(), NavAction::Home);
        assert_eq!(PadButton::East.action(), NavAction::Back);
    }
}
