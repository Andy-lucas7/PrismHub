//! Gamepad input through SDL3 (feature `sdl3`). SDL is used only for
//! gamepads here; the window and GPU stay with `prism-engine`.
//!
//! Create [`SdlGamepads`] on the UI thread and call [`SdlGamepads::pump`]
//! once per frame (or when woken) before [`InputRouter::poll`].

use crate::input::{InputRouter, PadButton, PadKind, TouchPoint};
use std::path::Path;
use sdl3::event::Event;
use sdl3::gamepad::{Axis, Button, Gamepad, GamepadType};
use sdl3::{EventPump, GamepadSubsystem, Sdl};

/// O próprio SDL3, para quem precisa de outros subsistemas (ex.: áudio) do mesmo contexto.
pub use sdl3;

const TRIGGER_PRESS: i16 = 20_000;
const TRIGGER_RELEASE: i16 = 8_000;

pub struct SdlGamepads {
    _sdl: Sdl,
    subsystem: GamepadSubsystem,
    pump: EventPump,
    pads: Vec<Gamepad>,
    left: (f32, f32),
    triggers: [bool; 2],
}

impl SdlGamepads {
    pub fn new() -> Result<Self, String> {
        // The hub must hear the controller even when a launcher window has focus.
        sdl3::hint::set("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", "1");
        // HIDAPI drivers give touchpad, gyro, LED and rumble on PlayStation/Switch pads.
        sdl3::hint::set("SDL_JOYSTICK_HIDAPI_PS5_PLAYER_LED", "1");
        sdl3::hint::set("SDL_JOYSTICK_ENHANCED_REPORTS", "1");
        let sdl = sdl3::init().map_err(|e| e.to_string())?;
        let subsystem = sdl.gamepad().map_err(|e| e.to_string())?;
        let pump = sdl.event_pump().map_err(|e| e.to_string())?;
        let mut s = Self { _sdl: sdl, subsystem, pump, pads: Vec::new(), left: (0.0, 0.0), triggers: [false; 2] };
        // SDL3 already ships the community mapping database; an extra `gamecontrollerdb.txt`
        // next to the exe or in %LOCALAPPDATA%\PrismHub adds controllers it does not know.
        let mut dirs: Vec<std::path::PathBuf> = Vec::new();
        if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
            dirs.push(d);
        }
        if let Some(d) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(Path::new(&d).join("PrismHub"));
        }
        for d in dirs {
            let f = d.join("gamecontrollerdb.txt");
            if f.is_file() {
                match s.subsystem.load_mappings(&f) {
                    Ok(n) => eprintln!("[input] {n} mapeamentos extras de {}", f.display()),
                    Err(e) => eprintln!("[input] mapeamentos de {} falharam: {e}", f.display()),
                }
            }
        }
        if let Ok(ids) = s.subsystem.gamepads() {
            for id in ids {
                if let Ok(p) = s.subsystem.open(id) {
                    s.attach(p);
                }
            }
        }
        Ok(s)
    }

    fn attach(&mut self, mut p: Gamepad) {
        // Light bar / player LED in the hub's white, like the Android app's identity.
        let _ = p.set_led(255, 255, 255);
        eprintln!("[input] controle: {} ({:?})", p.name().unwrap_or_default(), p.r#type());
        self.pads.push(p);
    }

    /// Family of the most recently connected pad, for button glyphs.
    /// Subsistema de áudio do mesmo contexto SDL (o SDL só pode ser iniciado uma vez).
    pub fn audio(&self) -> Result<sdl3::AudioSubsystem, String> {
        self._sdl.audio().map_err(|e| e.to_string())
    }

    pub fn kind(&self) -> PadKind {
        self.pads.last().map_or(PadKind::Xbox, |p| kind_of(p.r#type()))
    }

    pub fn connected(&self) -> usize {
        self.pads.len()
    }

    /// Name of the first pad (to pick Xbox / PlayStation glyphs).
    pub fn first_name(&self) -> Option<String> {
        self.pads.first().and_then(|p| p.name())
    }

    /// Light rumble for focus bumps / confirmations. Ignored if unsupported.
    pub fn rumble(&mut self, low: u16, high: u16, ms: u32) {
        for p in &mut self.pads {
            let _ = p.set_rumble(low, high, ms);
        }
    }

    /// Drains SDL events into the router. Non-blocking.
    pub fn pump(&mut self, router: &mut InputRouter) {
        while let Some(ev) = self.pump.poll_event() {
            match ev {
                Event::GamepadAdded { which, .. } => {
                    if !self.pads.iter().any(|p| p.id().ok() == Some(which)) {
                        if let Ok(p) = self.subsystem.open(which) {
                            self.attach(p);
                        }
                    }
                    router.set_pad_kind(self.kind());
                }
                Event::GamepadRemoved { which, .. } => {
                    self.pads.retain(|p| p.id().ok() != Some(which));
                    router.reset();
                    router.set_pad_kind(self.kind());
                }
                Event::GamepadTouchpadDown { finger: 0, x, y, .. } => {
                    router.touch_down(TouchPoint { x, y });
                }
                Event::GamepadTouchpadMotion { finger: 0, x, y, .. } => {
                    router.touch_move(TouchPoint { x, y });
                }
                Event::GamepadTouchpadUp { finger: 0, .. } => {
                    router.touch_up();
                }
                Event::GamepadButtonDown { which, button, .. } => {
                    if let Some(p) = self.pads.iter().find(|p| p.id().ok() == Some(which)) {
                        router.set_pad_kind(kind_of(p.r#type()));
                    }
                    if let Some(b) = map_button(button) {
                        router.pad_down(b);
                    }
                }
                Event::GamepadButtonUp { button, .. } => {
                    if let Some(b) = map_button(button) {
                        router.pad_up(b);
                    }
                }
                Event::GamepadAxisMotion { axis, value, .. } => match axis {
                    Axis::LeftX | Axis::LeftY => {
                        // Estado vivo de todos os controles (o mais inclinado vence): um controle
                        // duplicado (Steam Input, DS4Windows) parado não desfaz o outro.
                        let (mut x, mut y) = (0i16, 0i16);
                        for p in &self.pads {
                            let (px, py) = (p.axis(Axis::LeftX), p.axis(Axis::LeftY));
                            if px.unsigned_abs() > x.unsigned_abs() {
                                x = px;
                            }
                            if py.unsigned_abs() > y.unsigned_abs() {
                                y = py;
                            }
                        }
                        let _ = value;
                        self.left = ((x as f32 / 32767.0).clamp(-1.0, 1.0), (y as f32 / 32767.0).clamp(-1.0, 1.0));
                        router.stick(self.left.0, self.left.1);
                    }
                    Axis::RightY => {
                        let mut y = 0i16;
                        for p in &self.pads {
                            let py = p.axis(Axis::RightY);
                            if py.unsigned_abs() > y.unsigned_abs() {
                                y = py;
                            }
                        }
                        router.right_stick((y as f32 / 32767.0).clamp(-1.0, 1.0));
                    }
                    Axis::TriggerLeft | Axis::TriggerRight => {
                        let i = usize::from(axis == Axis::TriggerRight);
                        let b = if i == 0 { PadButton::LeftTrigger } else { PadButton::RightTrigger };
                        if !self.triggers[i] && value >= TRIGGER_PRESS {
                            self.triggers[i] = true;
                            router.pad_down(b);
                        } else if self.triggers[i] && value <= TRIGGER_RELEASE {
                            self.triggers[i] = false;
                            router.pad_up(b);
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        // Botão ou eixo solto sem evento (troca de foco, driver): se nenhum controle segura mais
        // direção nenhuma, a repetição para.
        let dpad = [Button::DPadUp, Button::DPadDown, Button::DPadLeft, Button::DPadRight];
        let active = self.pads.iter().any(|p| {
            dpad.iter().any(|b| p.button(*b))
                || p.axis(Axis::LeftX).unsigned_abs() > 11_000
                || p.axis(Axis::LeftY).unsigned_abs() > 11_000
        });
        if !active {
            router.release_pad_directions();
        }
    }
}

fn kind_of(t: GamepadType) -> PadKind {
    match t {
        GamepadType::Xbox360 | GamepadType::XboxOne => PadKind::Xbox,
        GamepadType::PS3 | GamepadType::PS4 | GamepadType::PS5 => PadKind::PlayStation,
        GamepadType::NintendoSwitchPro
        | GamepadType::NintendoSwitchJoyconLeft
        | GamepadType::NintendoSwitchJoyconRight
        | GamepadType::NintendoSwitchJoyconPair => PadKind::Nintendo,
        _ => PadKind::Generic,
    }
}

fn map_button(b: Button) -> Option<PadButton> {
    Some(match b {
        Button::South => PadButton::South,
        Button::East => PadButton::East,
        Button::West => PadButton::West,
        Button::North => PadButton::North,
        Button::DPadUp => PadButton::DpadUp,
        Button::DPadDown => PadButton::DpadDown,
        Button::DPadLeft => PadButton::DpadLeft,
        Button::DPadRight => PadButton::DpadRight,
        Button::LeftShoulder => PadButton::LeftShoulder,
        Button::RightShoulder => PadButton::RightShoulder,
        Button::Guide => PadButton::Guide,
        Button::Start => PadButton::Start,
        Button::Back => PadButton::Back,
        // Touchpad click (DualSense/DS4): the quick Home panel, like the PS button's menu.
        Button::Touchpad => PadButton::Guide,
        _ => return None,
    })
}
