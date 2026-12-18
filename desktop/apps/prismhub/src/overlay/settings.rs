//! Preferências da sobreposição (gravadas em `<dados>\overlay.json`) e a tabela de atalhos de
//! cada emulador, que é como o painel de emulador salva e carrega estados sem hook.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::sys::vk;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Hud {
    #[default]
    Off,
    Basic,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Power {
    Quiet,
    #[default]
    Balanced,
    Turbo,
}

/// O que pode valer só para um jogo.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PerGame {
    pub hud: Option<Hud>,
    pub power: Option<Power>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlaySettings {
    pub hud: Hud,
    pub power: Power,
    pub brightness: f32,
    pub night_light: bool,
    pub night_warmth: f32,
    pub vibration: bool,
    pub swap_ab: bool,
    /// Lembrete de pausa depois de N minutos de sessão (0 = desligado).
    pub break_minutes: u32,
    #[serde(default)]
    pub games: HashMap<String, PerGame>,
    /// Últimos jogos abertos pelo hub, mais recente primeiro.
    #[serde(default)]
    pub recent: Vec<String>,
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            hud: Hud::Off,
            power: Power::Balanced,
            brightness: 1.0,
            night_light: false,
            night_warmth: 0.6,
            vibration: true,
            swap_ab: false,
            break_minutes: 120,
            games: HashMap::new(),
            recent: Vec::new(),
        }
    }
}

impl OverlaySettings {
    fn path() -> PathBuf {
        prism_library::Library::default_dir().join("overlay.json")
    }
    pub fn load() -> Self {
        std::fs::read(Self::path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let p = Self::path();
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(p, b);
        }
    }
    pub fn game(&self, id: &str) -> PerGame {
        self.games.get(id).cloned().unwrap_or_default()
    }
    pub fn game_mut(&mut self, id: &str) -> &mut PerGame {
        self.games.entry(id.to_string()).or_default()
    }
    pub fn hud_for(&self, id: Option<&str>) -> Hud {
        id.and_then(|i| self.games.get(i)).and_then(|g| g.hud).unwrap_or(self.hud)
    }
    pub fn power_for(&self, id: Option<&str>) -> Power {
        id.and_then(|i| self.games.get(i)).and_then(|g| g.power).unwrap_or(self.power)
    }
    /// Anota o jogo aberto agora no topo dos recentes.
    pub fn push_recent(&mut self, id: &str) {
        self.recent.retain(|x| x != id);
        self.recent.insert(0, id.to_string());
        self.recent.truncate(8);
        self.save();
    }
}

/// Atalhos de um emulador (teclas padrão de cada um).
#[derive(Debug, Clone, Copy)]
pub struct EmuKeys {
    pub name: &'static str,
    /// Salva no slot atual.
    pub save: &'static [u16],
    pub load: &'static [u16],
    /// Próximo slot (`None` = o emulador usa uma tecla por slot, ver `slot_keys`).
    pub next_slot: Option<&'static [u16]>,
    /// Tecla do slot N (1..=4) para salvar/carregar, quando o emulador tem uma por slot.
    pub slot_save: Option<fn(u8) -> Vec<u16>>,
    pub slot_load: Option<fn(u8) -> Vec<u16>>,
    pub fast: Option<&'static [u16]>,
    pub disc: Option<&'static [u16]>,
}

const F1: u16 = vk::F1;
const F2: u16 = vk::F1 + 1;
const F3: u16 = vk::F1 + 2;
const F4: u16 = vk::F1 + 3;
const F6: u16 = vk::F1 + 5;
const F7: u16 = vk::F1 + 6;
const F11: u16 = vk::F1 + 10;

fn dolphin_save(n: u8) -> Vec<u16> {
    vec![vk::SHIFT, vk::f(n as u16)]
}
fn dolphin_load(n: u8) -> Vec<u16> {
    vec![vk::f(n as u16)]
}

/// Atalhos padrão pelo id do emulador (`Launch::Emulator.emulator`).
pub fn emu_keys(id: &str) -> Option<EmuKeys> {
    let id = id.to_ascii_lowercase();
    let k = match id.as_str() {
        x if x.contains("retroarch") => EmuKeys {
            name: "RetroArch",
            save: &[F2],
            load: &[F4],
            next_slot: Some(&[F7]),
            slot_save: None,
            slot_load: None,
            fast: Some(&[vk::SPACE]),
            disc: None,
        },
        x if x.contains("pcsx2") => EmuKeys {
            name: "PCSX2",
            save: &[F1],
            load: &[F3],
            next_slot: Some(&[F2]),
            slot_save: None,
            slot_load: None,
            fast: Some(&[vk::TAB]),
            disc: None,
        },
        x if x.contains("dolphin") => EmuKeys {
            name: "Dolphin",
            save: &[vk::SHIFT, F1],
            load: &[F1],
            next_slot: None,
            slot_save: Some(dolphin_save),
            slot_load: Some(dolphin_load),
            fast: Some(&[vk::TAB]),
            disc: None,
        },
        x if x.contains("ppsspp") => EmuKeys {
            name: "PPSSPP",
            save: &[F2],
            load: &[F4],
            next_slot: Some(&[F3]),
            slot_save: None,
            slot_load: None,
            fast: Some(&[vk::TAB]),
            disc: None,
        },
        x if x.contains("duckstation") => EmuKeys {
            name: "DuckStation",
            save: &[vk::SHIFT, F1],
            load: &[F1],
            next_slot: None,
            slot_save: Some(dolphin_save),
            slot_load: Some(dolphin_load),
            fast: Some(&[vk::TAB]),
            disc: Some(&[vk::CTRL, F11]),
        },
        _ => return None,
    };
    let _ = F6;
    Some(k)
}
