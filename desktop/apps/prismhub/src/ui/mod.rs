//! Telas novas do hub, em módulos próprios: menu de adicionar, busca, editar jogo (com a busca
//! de capa), primeira abertura / configurações e a base de desenho.
//! A sobreposição durante o jogo fica em `crate::overlay`.

pub mod add_menu;
pub mod star;
pub mod mark;
pub mod baked;
pub mod card_color;
pub mod code;
pub mod consoles;
pub mod dialogs;
pub mod edit;
pub mod fx;
pub mod goo;
pub mod ink;
pub mod keys;
pub mod knob;
pub mod later;
pub mod net;
pub mod netmenu;
pub mod paint;
pub mod procedural;
pub mod search;
pub mod service;
pub mod setup;
pub mod shimmer;
pub mod stream;
pub mod tip;

use std::time::{Duration, Instant};

/// Campo de texto de uma linha (busca, endereço, nota).
#[derive(Debug, Clone, Default)]
pub struct TextField {
    pub text: String,
    pub max: usize,
    /// Ctrl+A: todo o texto marcado (digitar troca, Backspace apaga).
    pub sel: bool,
}

impl TextField {
    pub fn new(max: usize) -> Self {
        Self { text: String::new(), max, sel: false }
    }
    /// Caractere digitado (WM_CHAR). Controles são ignorados. `true` = mudou.
    pub fn push(&mut self, c: char) -> bool {
        if c == '\u{01}' {
            self.sel = !self.text.is_empty();
            return true;
        }
        if c.is_control() {
            return false;
        }
        if self.sel {
            self.text.clear();
            self.sel = false;
        }
        if self.text.chars().count() >= self.max {
            return false;
        }
        self.text.push(c);
        true
    }
    pub fn backspace(&mut self) -> bool {
        if std::mem::take(&mut self.sel) {
            self.text.clear();
            return true;
        }
        self.text.pop().is_some()
    }
    /// Apagar a palavra inteira (Ctrl+Backspace).
    pub fn delete_word(&mut self) -> bool {
        if std::mem::take(&mut self.sel) {
            self.text.clear();
            return true;
        }
        let t = self.text.trim_end();
        let cut = t.rfind(' ').map_or(0, |i| i + 1);
        let changed = cut != self.text.len();
        self.text.truncate(cut);
        changed
    }
    pub fn paste(&mut self, s: &str) -> bool {
        let mut changed = false;
        for c in s.chars() {
            changed |= self.push(c);
        }
        changed
    }
    pub fn clear(&mut self) {
        self.sel = false;
        self.text.clear();
    }
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }
}

/// As dicas de tecla estão mostrando botões de controle.
pub fn on_pad() -> bool {
    use prism_ui::input::{hint, NavAction};
    hint(NavAction::Confirm) != prism_ui::input::InputSource::key_glyph(NavAction::Confirm)
}

/// Junta números numa chave de foco (só precisa mudar quando o foco muda).
pub fn focus_hash(parts: &[usize]) -> u64 {
    parts.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, p| (h ^ *p as u64).wrapping_mul(0x0000_0100_0000_01b3))
}

/// Quanto o aviso leva para sumir.
const FADE_OUT: Duration = Duration::from_millis(350);

/// Últimos avisos mostrados, do mais novo ao mais antigo, para o painel da Home PC.
static NOTICES: std::sync::Mutex<std::collections::VecDeque<(String, Instant)>> = std::sync::Mutex::new(std::collections::VecDeque::new());
const MAX_NOTICES: usize = 12;

pub fn notices() -> Vec<(String, Instant)> {
    NOTICES.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect()
}

pub fn dismiss_notice(at: Instant) {
    NOTICES.lock().unwrap_or_else(|e| e.into_inner()).retain(|n| n.1 != at);
}

fn keep_notice(text: &str) {
    let mut n = NOTICES.lock().unwrap_or_else(|e| e.into_inner());
    // O mesmo aviso repetido só muda de hora.
    n.retain(|(t, _)| t != text);
    n.push_front((text.to_string(), Instant::now()));
    n.truncate(MAX_NOTICES);
}

/// Aviso curto no rodapé ("3 jogos adicionados"), some sozinho.
#[derive(Debug, Default)]
pub struct Toast {
    text: String,
    until: Option<Instant>,
    since: Option<Instant>,
}

impl Toast {
    pub fn show(&mut self, text: impl Into<String>) {
        self.text = text.into();
        keep_notice(&self.text);
        // Trocar o texto de um aviso que já está à mostra não o apaga.
        if !self.active() {
            self.since = Some(Instant::now());
        }
        self.until = Some(Instant::now() + Duration::from_millis(2600));
    }
    /// Texto e opacidade (0..1) para desenhar agora.
    pub fn current(&self) -> Option<(&str, f32)> {
        let until = self.until?;
        let left = until.saturating_duration_since(Instant::now()).as_secs_f32();
        if left <= 0.0 {
            return None;
        }
        let shown = self.since.map_or(1.0, |t| t.elapsed().as_secs_f32() / 0.16);
        Some((&self.text, (left / FADE_OUT.as_secs_f32()).min(shown).min(1.0)))
    }
    pub fn active(&self) -> bool {
        self.current().is_some()
    }

    /// Entrando ou saindo. Parado à mostra, marca o quadro em que começa a sair.
    pub fn moving(&self) -> bool {
        match (self.current(), self.until) {
            (Some((_, a)), Some(until)) if a >= 1.0 => {
                fx::frame_at(until - FADE_OUT);
                false
            }
            (shown, _) => shown.is_some(),
        }
    }

    pub fn draw(&self, p: &mut paint::Painter, z: u32, cx: f32, bottom: f32) {
        use paint::*;
        let Some((text, a)) = self.current() else { return };
        let s = p.s;
        let st = Txt::new(15.0 * s, 600, white(a));
        let (tw, _) = p.measure("toast", text, st);
        let r = Rect::new(cx - tw * 0.5 - 22.0 * s, bottom - 52.0 * s, tw + 44.0 * s, 44.0 * s);
        p.panel(z, r, 22.0 * s, rgba(28.0 / 255.0, 28.0 / 255.0, 34.0 / 255.0, 0.92 * a), 1.0 * s, white(0.14 * a));
        p.mid(z + 1, "toast", text, st, r.x + 22.0 * s, r.y + r.h * 0.5);
    }
}
