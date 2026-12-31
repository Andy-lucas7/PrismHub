//! Preferências da sobreposição (gravadas em `<dados>\overlay.json`) e a tabela de atalhos de
//! cada emulador, que é como o painel de emulador salva e carrega estados sem hook.

use std::collections::HashMap;
use std::path::PathBuf;

use prism_ui::input::PadButton;
use serde::{Deserialize, Serialize};

use super::sys::vk;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Hud {
    #[default]
    Off,
    /// Só o número de FPS.
    Fps,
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

/// Botão (ou combinação) do controle que vira uma tecla no jogo. `hold`/`button` são os nomes
/// estáveis de [`PadButton::key`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Shortcut {
    pub hold: Option<String>,
    pub button: String,
    pub key: u16,
}

impl Shortcut {
    pub fn combo(&self) -> String {
        let name = |k: &str| PadButton::from_key(k).map_or("?", PadButton::label);
        match &self.hold {
            Some(h) => format!("{} + {}", name(h), name(&self.button)),
            None => name(&self.button).to_string(),
        }
    }
    pub fn key_name(&self) -> &'static str {
        SHORTCUT_KEYS.iter().find(|k| k.0 == self.key).map_or("?", |k| k.1)
    }
}

/// Máximo de atalhos (o que cabe na tela).
pub const MAX_SHORTCUTS: usize = 4;

/// Teclas que um atalho pode mandar.
pub const SHORTCUT_KEYS: [(u16, &str); 15] = [
    (0x1B, "Esc"),
    (0x09, "Tab"),
    (0x0D, "Enter"),
    (0x20, "Espaço"),
    (0x4D, "M"),
    (0x49, "I"),
    (0x4A, "J"),
    (0x51, "Q"),
    (0x45, "E"),
    (0x52, "R"),
    (0x46, "F"),
    (0x70, "F1"),
    (0x74, "F5"),
    (0x78, "F9"),
    (0x7B, "F12"),
];

/// O que pode valer só para um jogo.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PerGame {
    pub hud: Option<Hud>,
    pub power: Option<Power>,
    /// Pausar este jogo com a sobreposição aberta (`None` = o que valer para o tipo dele).
    #[serde(default)]
    pub pause: Option<bool>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlaySettings {
    pub hud: Hud,
    pub power: Power,
    pub night_light: bool,
    pub night_warmth: f32,
    pub vibration: bool,
    pub swap_ab: bool,
    /// Pausar o jogo enquanto a sobreposição está aberta, para o controle mexer só nela.
    #[serde(default = "on")]
    pub pause: bool,
    /// Lembrete de pausa depois de N minutos de sessão (0 = desligado).
    pub break_minutes: u32,
    #[serde(default)]
    pub games: HashMap<String, PerGame>,
    /// Últimos jogos abertos pelo hub, mais recente primeiro.
    #[serde(default)]
    pub recent: Vec<String>,
    /// Volume dos microfones que só silenciam zerando, para religar como estavam.
    #[serde(default)]
    pub mic_levels: std::collections::HashMap<String, f32>,
    /// Apps abertos pela pesquisa, mais recente primeiro.
    #[serde(default)]
    pub recent_apps: Vec<String>,
    /// Atalhos do controle durante o jogo.
    #[serde(default)]
    pub shortcuts: Vec<Shortcut>,
}

fn on() -> bool {
    true
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            hud: Hud::Off,
            power: Power::Balanced,
            night_light: false,
            night_warmth: 0.6,
            vibration: true,
            swap_ab: false,
            pause: true,
            break_minutes: 120,
            games: HashMap::new(),
            recent: Vec::new(),
            shortcuts: Vec::new(),
            mic_levels: Default::default(),
            recent_apps: Vec::new(),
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
            let _ = crate::write_whole(&p, &b);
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
    /// Pausar o jogo `id`? Jogo online só a pedido: parado por muito tempo, ele perde a conexão.
    pub fn pause_for(&self, id: Option<&str>, online: bool) -> bool {
        id.and_then(|i| self.games.get(i)).and_then(|g| g.pause).unwrap_or(self.pause && !online)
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
const F7: u16 = vk::F1 + 6;
const F11: u16 = vk::F1 + 10;

fn dolphin_save(n: u8) -> Vec<u16> {
    vec![vk::SHIFT, vk::f(n as u16)]
}
fn dolphin_load(n: u8) -> Vec<u16> {
    vec![vk::f(n as u16)]
}

/// Atalhos padrão pelo id do emulador (`Launch::Emulator.emulator`).
/// O programa é um emulador conhecido.
pub fn is_emulator(f: &super::Foreground) -> bool {
    f.exe.as_ref().and_then(|e| e.file_stem()).is_some_and(|s| emu_keys(&s.to_string_lossy()).is_some())
}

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
    Some(k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pausa_por_jogo() {
        // Arquivo de antes da opção: vale o padrão, ligada.
        let mut old = serde_json::to_value(OverlaySettings::default()).unwrap();
        old.as_object_mut().unwrap().remove("pause");
        let mut s: OverlaySettings = serde_json::from_value(old).unwrap();
        assert!(s.pause_for(None, false) && s.pause_for(Some("a"), false));
        assert!(!s.pause_for(Some("a"), true));
        s.game_mut("a").pause = Some(true);
        s.game_mut("b").pause = Some(false);
        assert!(s.pause_for(Some("a"), true));
        assert!(!s.pause_for(Some("b"), false));
    }
}
