//! Protetor de tela: com o hub parado na tela inicial pelo tempo escolhido, a mesma cobertura da
//! transmissão ([`crate::cover`]) toma a tela. Qualquer uso a tira.

use std::time::{Duration, Instant};

use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

use crate::cover::{Cover, Style, Use};

/// Escolhas das configurações: rótulo e segundos (0 = nunca).
pub const DELAYS: [(&str, u32); 9] = [
    ("Desligado", 0),
    ("30 s", 30),
    ("1 min", 60),
    ("3 min", 180),
    ("5 min", 300),
    ("10 min", 600),
    ("15 min", 900),
    ("30 min", 1800),
    ("1 h", 3600),
];

pub struct Saver {
    /// Desde quando o hub está parado na tela inicial.
    since: Instant,
    /// Relógio do Windows no último mouse ou teclado visto.
    input: u32,
    cover: Option<Cover>,
}

impl Default for Saver {
    fn default() -> Self {
        Self { since: Instant::now(), input: 0, cover: None }
    }
}

impl Saver {
    pub fn active(&self) -> bool {
        self.cover.is_some()
    }

    /// Houve uso: a contagem recomeça. `true` se o protetor estava no ar (quem usou só o tirou).
    pub fn used(&mut self) -> bool {
        self.since = Instant::now();
        self.cover.take().is_some()
    }

    /// `home`: o hub está na frente, na tela inicial. `true` quando o protetor entra ou sai.
    pub fn tick(&mut self, home: bool, delay: u32, style: Style) -> bool {
        let mut i = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        // SAFETY: estrutura com o tamanho informado.
        let input = if unsafe { GetLastInputInfo(&mut i) }.as_bool() { i.dwTime } else { self.input };
        let used = std::mem::replace(&mut self.input, input) != input;
        if !home || delay == 0 || used || self.cover.as_ref().is_some_and(Cover::dismissed) {
            return self.used();
        }
        if self.cover.is_some() || self.since.elapsed() < Duration::from_secs(delay.into()) {
            return false;
        }
        // Com a privacidade desligada, o protetor usa as Luzes.
        let style = if style == Style::Off { Style::Glow } else { style };
        self.cover = Cover::start(style, Use::Saver, || {});
        if self.cover.is_none() {
            self.since = Instant::now();
        }
        self.cover.is_some()
    }
}
