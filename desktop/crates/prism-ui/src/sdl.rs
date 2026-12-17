//! Gamepad input through SDL3 (feature `sdl3`). SDL is used only for
//! gamepads here; the window and GPU stay with `prism-engine`.
//!
//! Create [`SdlGamepads`] on the UI thread and call [`SdlGamepads::pump`]
//! once per frame (or when woken) before [`InputRouter::poll`].

use crate::input::{InputRouter, PadButton};
use sdl3::event::Event;
use sdl3::gamepad::{Axis, Button, Gamepad};
use sdl3::{EventPump, GamepadSubsystem, Sdl};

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
        let sdl = sdl3::init().map_err(|e| e.to_string())?;
        let subsystem = sdl.gamepad().map_err(|e| e.to_string())?;
        let pump = sdl.event_pump().map_err(|e| e.to_string())?;
        let mut s = Self { _sdl: sdl, subsystem, pump, pads: Vec::new(), left: (0.0, 0.0), triggers: [false; 2] };
        if let Ok(ids) = s.subsystem.gamepads() {
            for id in ids {
                if let Ok(p) = s.subsystem.open(id) {
                    s.pads.push(p);
                }
            }
        }
        Ok(s)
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
                            self.pads.push(p);
                        }
                    }
                }
                Event::GamepadRemoved { which, .. } => {
                    self.pads.retain(|p| p.id().ok() != Some(which));
                    router.reset();
                }
                Event::GamepadButtonDown { button, .. } => {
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
                        let v = (value as f32 / 32767.0).clamp(-1.0, 1.0);
                        if axis == Axis::LeftX {
                            self.left.0 = v;
                        } else {
                            self.left.1 = v;
                        }
                        router.stick(self.left.0, self.left.1);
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
        _ => return None,
    })
}
