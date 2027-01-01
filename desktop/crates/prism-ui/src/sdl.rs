//! Gamepad input through SDL3 (feature `sdl3`). SDL is used only for
//! gamepads here; the window and GPU stay with `nivra`.
//!
//! Create [`SdlGamepads`] on the UI thread and call [`SdlGamepads::pump`]
//! once per frame (or when woken) before [`InputRouter::poll`].

use crate::input::{InputRouter, PadButton, PadKind, StickMux, TouchPoint};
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
    left: StickMux<u32>,
    right: StickMux<u32>,
    /// Botões apertados e quem os apertou: a cópia virtual do mesmo controle não conta de novo.
    held: Vec<(PadButton, u32)>,
    /// Botões apertados desde o último [`SdlGamepads::take_presses`] (atalhos durante o jogo).
    presses: Vec<PadButton>,
    /// Ver [`SdlGamepads::take_activity`].
    activity: bool,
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
        let mut s = Self { _sdl: sdl, subsystem, pump, pads: Vec::new(), left: StickMux::default(), right: StickMux::default(), held: Vec::new(), presses: Vec::new(), activity: false };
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

    /// Subsistema de áudio do mesmo contexto SDL (o SDL só pode ser iniciado uma vez).
    pub fn audio(&self) -> Result<sdl3::AudioSubsystem, String> {
        self._sdl.audio().map_err(|e| e.to_string())
    }

    /// Família do controle ligado por último, para os símbolos dos botões.
    pub fn kind(&self) -> PadKind {
        self.pads.last().map_or(PadKind::Xbox, |p| kind_of(p.r#type()))
    }

    /// Algum botão foi apertado desde a última chamada (não consome `take_presses`).
    pub fn take_activity(&mut self) -> bool {
        std::mem::take(&mut self.activity)
    }

    /// Botões apertados desde a última chamada, na ordem.
    pub fn take_presses(&mut self) -> Vec<PadButton> {
        std::mem::take(&mut self.presses)
    }

    pub fn is_held(&self, b: PadButton) -> bool {
        self.held.iter().any(|h| h.0 == b)
    }

    /// Algum botão ou gatilho apertado, em qualquer controle.
    pub fn any_held(&self) -> bool {
        !self.held.is_empty()
    }

    pub fn connected(&self) -> usize {
        self.pads.len()
    }

    /// Names of the connected pads.
    pub fn names(&self) -> Vec<String> {
        self.pads.iter().map(|p| p.name().unwrap_or_else(|| "Controle".into())).collect()
    }

    /// Name of the first pad (to pick Xbox / PlayStation glyphs).
    pub fn first_name(&self) -> Option<String> {
        self.pads.first().and_then(|p| p.name())
    }

    /// Battery of the first pad that has one: percent, and whether it is charging.
    pub fn battery(&self) -> Option<(u8, bool)> {
        use sdl3::joystick::PowerLevel;
        self.pads.iter().find_map(|p| {
            let i = p.power_info();
            let charging = matches!(i.state, PowerLevel::Charging | PowerLevel::Charged);
            (charging || matches!(i.state, PowerLevel::OnBattery)).then_some(())?;
            Some((u8::try_from(i.percentage).ok()?.min(100), charging))
        })
    }

    /// Light rumble for focus bumps / confirmations. Ignored if unsupported.
    pub fn rumble(&mut self, low: u16, high: u16, ms: u32) {
        for p in &mut self.pads {
            let _ = p.set_rumble(low, high, ms);
        }
    }

    /// Drains SDL events into the router. Non-blocking.
    pub fn pump(&mut self, router: &mut InputRouter) {
        let prof = std::env::var_os("PRISM_PROF").is_some();
        loop {
            let t = std::time::Instant::now();
            let ev = self.pump.poll_event();
            if prof && t.elapsed().as_millis() > 8 {
                eprintln!("[prof] SDL poll_event {} ms, antes de {ev:?}", t.elapsed().as_millis());
            }
            let Some(ev) = ev else { break };
            let (t, name) = (std::time::Instant::now(), prof.then(|| format!("{ev:?}")));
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
                    self.pads.retain(|p| p.id().ok().map(u32::from) != Some(u32::from(which)));
                    self.left.remove(which.into());
                    self.right.remove(which.into());
                    self.held.retain(|h| h.1 != u32::from(which));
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
                    if let Some(b) = map_button(button) {
                        self.button_down(router, which.into(), b);
                    }
                }
                Event::GamepadButtonUp { which, button, .. } => {
                    if let Some(b) = map_button(button) {
                        self.button_up(router, which.into(), b);
                    }
                }
                Event::GamepadAxisMotion { which, axis, value, .. } => {
                    let id: u32 = which.into();
                    let Some(p) = self.pads.iter().find(|p| p.id().ok().map(u32::from) == Some(id)) else { continue };
                    let (lx, ly, rx, ry, kind) = (p.axis(Axis::LeftX), p.axis(Axis::LeftY), p.axis(Axis::RightX), p.axis(Axis::RightY), kind_of(p.r#type()));
                    match axis {
                        Axis::LeftX | Axis::LeftY => {
                            self.left.set(id, lx, ly);
                            if lx.unsigned_abs().max(ly.unsigned_abs()) > 16_000 {
                                router.set_pad_kind(kind);
                            }
                            let (x, y) = self.left.value();
                            router.stick(norm(x), norm(y));
                        }
                        Axis::RightX | Axis::RightY => {
                            self.right.set(id, rx, ry);
                            let (x, y) = self.right.value();
                            router.right_stick(norm(x), norm(y));
                        }
                        Axis::TriggerLeft | Axis::TriggerRight => {
                            let b = if axis == Axis::TriggerRight { PadButton::RightTrigger } else { PadButton::LeftTrigger };
                            if value >= TRIGGER_PRESS && !self.held.iter().any(|h| h.0 == b) {
                                self.button_down(router, id, b);
                            } else if value <= TRIGGER_RELEASE {
                                self.button_up(router, id, b);
                            }
                        }
                    }
                }
                _ => {}
            }
            if let Some(name) = name.filter(|_| t.elapsed().as_millis() > 8) {
                eprintln!("[prof] controle: {} ms em {name}", t.elapsed().as_millis());
            }
        }
        // Botão ou eixo solto sem evento (troca de foco, driver): se o controle em uso não segura
        // mais direção nenhuma, a repetição para.
        let dpad = [Button::DPadUp, Button::DPadDown, Button::DPadLeft, Button::DPadRight];
        let (x, y) = self.left.value();
        let active = x.unsigned_abs().max(y.unsigned_abs()) > 11_000 || self.pads.iter().any(|p| dpad.iter().any(|b| p.button(*b)));
        if !active {
            router.release_pad_directions();
        }
    }

    fn button_down(&mut self, router: &mut InputRouter, id: u32, b: PadButton) {
        let kind = self.pads.iter().find(|p| p.id().ok().map(u32::from) == Some(id)).map(|p| kind_of(p.r#type()));
        if self.held.iter().any(|h| h.0 == b && h.1 != id) {
            // Cópia (Steam Input, DS4Windows): o controle de verdade é o que não se diz Xbox.
            if let Some(k) = kind.filter(|k| *k != PadKind::Xbox) {
                router.set_pad_kind(k);
            }
            return;
        }
        if let Some(k) = kind {
            router.set_pad_kind(k);
        }
        // O analógico passa a ser o deste controle antes do botão valer.
        self.left.touch(id);
        self.right.touch(id);
        let (x, y) = self.left.value();
        router.stick(norm(x), norm(y));
        self.held.push((b, id));
        self.activity = true;
        if self.presses.len() < 16 {
            self.presses.push(b);
        }
        router.pad_down(b);
    }

    fn button_up(&mut self, router: &mut InputRouter, id: u32, b: PadButton) {
        if let Some(i) = self.held.iter().position(|h| *h == (b, id)) {
            self.held.remove(i);
            router.pad_up(b);
        }
    }
}

/// Os analógicos e botões do modo mouse, lidos direto do SDL. Serve a outra thread: a que desenha para
/// a cada quadro, e o cursor não pode esperar por ela. Só existe depois de [`SdlGamepads::new`].
#[derive(Default)]
pub struct PadPointer {
    left: StickMux<u32>,
    right: StickMux<u32>,
}

/// Um instante do controle em uso. Y cresce para baixo.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointerPad {
    pub left: (f32, f32),
    pub right_y: f32,
    pub south: bool,
    pub west: bool,
    pub east: bool,
    /// Direcional: cima, baixo, esquerda, direita.
    pub dpad: [bool; 4],
}

impl PadPointer {
    pub fn read(&mut self) -> PointerPad {
        use sdl3::sys::{gamepad as g, joystick as j, stdinc::SDL_free};
        let mut out = PointerPad::default();
        // SAFETY: estas funções valem em qualquer thread. A trava mantém vivos os controles abertos por
        // `SdlGamepads` enquanto são lidos, e a lista devolvida é liberada aqui.
        unsafe {
            g::SDL_UpdateGamepads();
            j::SDL_LockJoysticks();
            let mut n = 0;
            let ids = g::SDL_GetGamepads(&mut n);
            if !ids.is_null() {
                for id in std::slice::from_raw_parts(ids, n.max(0) as usize) {
                    let pad = g::SDL_GetGamepadFromID(*id);
                    if pad.is_null() {
                        continue;
                    }
                    let key = u32::from(*id);
                    let axis = |a| g::SDL_GetGamepadAxis(pad, a);
                    self.left.set(key, axis(g::SDL_GAMEPAD_AXIS_LEFTX), axis(g::SDL_GAMEPAD_AXIS_LEFTY));
                    self.right.set(key, 0, axis(g::SDL_GAMEPAD_AXIS_RIGHTY));
                    let held = |b| g::SDL_GetGamepadButton(pad, b);
                    out.south |= held(g::SDL_GAMEPAD_BUTTON_SOUTH);
                    out.west |= held(g::SDL_GAMEPAD_BUTTON_WEST);
                    out.east |= held(g::SDL_GAMEPAD_BUTTON_EAST);
                    let dpad = [
                        g::SDL_GAMEPAD_BUTTON_DPAD_UP,
                        g::SDL_GAMEPAD_BUTTON_DPAD_DOWN,
                        g::SDL_GAMEPAD_BUTTON_DPAD_LEFT,
                        g::SDL_GAMEPAD_BUTTON_DPAD_RIGHT,
                    ];
                    for (on, b) in out.dpad.iter_mut().zip(dpad) {
                        *on |= held(b);
                    }
                }
                SDL_free(ids.cast());
            }
            j::SDL_UnlockJoysticks();
        }
        let (x, y) = self.left.value();
        out.left = (norm(x), norm(y));
        out.right_y = norm(self.right.value().1);
        out
    }
}

fn norm(v: i16) -> f32 {
    (f32::from(v) / 32767.0).clamp(-1.0, 1.0)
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
        Button::LeftStick => PadButton::LeftStick,
        Button::RightStick => PadButton::RightStick,
        _ => return None,
    })
}
