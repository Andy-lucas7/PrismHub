//! Teclado virtual para quem está no controle: direcional escolhe, A digita, X apaga, Y dá espaço,
//! RT alterna maiúsculas, LT mostra os símbolos, Menu confirma e B fecha. O mesmo desenho serve aos
//! campos do hub, às notas da sobreposição e, numa janela própria, aos outros programas.

use prism_ui::input::{hint, NavAction};
use prism_ui::motion::Spring;
use prism_ui::Direction;

use super::paint::*;

/// Faixa de ids de clique só deste teclado (nenhuma tela chega perto).
pub const HOT: u32 = 0x4000_0000;
const HOT_PANEL: u32 = HOT + 0xFFFF;

const LETTERS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjklç", "zxcvbnm,.?"];
const SYMBOLS: [&str; 4] = ["1234567890", "@#$%&*-+=/", "()[]{}<>|\\", "!:;'\"_~^,."];
/// Última fileira: (tecla, largura em colunas).
const BOTTOM: [(Key, f32); 6] = [(Key::Shift, 1.5), (Key::Symbols, 1.5), (Key::Accent, 1.0), (Key::Space, 3.5), (Key::Del, 1.0), (Key::Enter, 1.5)];
/// Voltas de acento: a tecla troca a última letra pela seguinte da lista.
const ACCENTS: [&str; 7] = ["aáàâã", "eéê", "ií", "oóôõ", "uúü", "cç", "nñ"];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Key {
    Char(char),
    Shift,
    Symbols,
    Accent,
    Space,
    Del,
    Enter,
}

/// O que fazer com o campo.
#[derive(Debug, PartialEq)]
pub enum Press {
    None,
    Type(char),
    Del,
    /// Apaga a última letra e escreve esta no lugar.
    Swap(char),
    Enter,
    Close,
}

#[derive(Clone, Copy, PartialEq)]
enum Shift {
    Off,
    Once,
    Lock,
}

pub struct Keys {
    pub open: bool,
    row: usize,
    col: usize,
    shift: Shift,
    symbols: bool,
    last: Option<char>,
    appear: Spring,
}

impl Default for Keys {
    fn default() -> Self {
        Self { open: false, row: 1, col: 0, shift: Shift::Off, symbols: false, last: None, appear: Spring::expand(0.0) }
    }
}

impl Keys {
    pub fn show(&mut self) {
        if !self.open {
            *self = Self { open: true, appear: self.appear, ..Self::default() };
            self.appear.set_target(1.0);
        }
    }

    pub fn hide(&mut self) {
        self.open = false;
        self.appear.set_target(0.0);
    }

    pub fn focus_key(&self) -> usize {
        1 + self.row * 16 + self.col
    }

    pub fn step(&mut self, dt: f32) -> bool {
        self.appear.step(dt)
    }

    pub fn visible(&self) -> bool {
        self.open || self.appear.value > 0.01
    }

    fn rows(&self) -> [&'static str; 4] {
        if self.symbols { SYMBOLS } else { LETTERS }
    }

    fn upper(&self, c: char) -> char {
        if self.shift == Shift::Off { c } else { c.to_uppercase().next().unwrap_or(c) }
    }

    fn at(&self) -> Key {
        match self.row {
            r @ 0..=3 => Key::Char(self.rows()[r].chars().nth(self.col).unwrap_or(' ')),
            _ => BOTTOM[self.col.min(BOTTOM.len() - 1)].0,
        }
    }

    /// Centro da tecla da última fileira, em colunas (para subir e descer reto).
    fn bottom_center(i: usize) -> f32 {
        BOTTOM[..i].iter().map(|b| b.1).sum::<f32>() + BOTTOM[i].1 * 0.5
    }

    pub fn nav(&mut self, a: NavAction) -> Press {
        match a {
            NavAction::Back => return Press::Close,
            NavAction::Confirm => return self.press(self.at()),
            NavAction::Options => return self.press(Key::Del),
            NavAction::Favorite => return self.press(Key::Space),
            NavAction::Start => return Press::Enter,
            NavAction::PageNext => return self.press(Key::Shift),
            NavAction::PagePrev => return self.press(Key::Symbols),
            NavAction::Move(d) => {
                let n = if self.row < 4 { 10 } else { BOTTOM.len() };
                match d {
                    Direction::Left => self.col = (self.col + n - 1) % n,
                    Direction::Right => self.col = (self.col + 1) % n,
                    Direction::Up if self.row == 4 => {
                        self.col = Self::bottom_center(self.col) as usize;
                        self.row = 3;
                    }
                    Direction::Up => self.row = self.row.saturating_sub(1),
                    Direction::Down if self.row == 3 => {
                        let x = self.col as f32 + 0.5;
                        let gap = |i: &usize| ((Self::bottom_center(*i) - x).abs() - BOTTOM[*i].1 * 0.5).max(0.0);
                        self.col = (0..BOTTOM.len()).min_by(|a, b| gap(a).total_cmp(&gap(b))).unwrap_or(0);
                        self.row = 4;
                    }
                    Direction::Down => self.row = (self.row + 1).min(4),
                }
            }
            _ => {}
        }
        Press::None
    }

    fn press(&mut self, k: Key) -> Press {
        match k {
            Key::Char(c) => {
                let c = self.upper(c);
                if self.shift == Shift::Once {
                    self.shift = Shift::Off;
                }
                self.last = Some(c);
                Press::Type(c)
            }
            Key::Space => {
                self.last = None;
                Press::Type(' ')
            }
            Key::Del => {
                self.last = None;
                Press::Del
            }
            Key::Shift => {
                self.shift = match self.shift {
                    Shift::Off => Shift::Once,
                    Shift::Once => Shift::Lock,
                    Shift::Lock => Shift::Off,
                };
                Press::None
            }
            Key::Symbols => {
                self.symbols = !self.symbols;
                Press::None
            }
            Key::Accent => match self.last.and_then(accent) {
                Some(c) => {
                    self.last = Some(c);
                    Press::Swap(c)
                }
                None => Press::None,
            },
            Key::Enter => Press::Enter,
        }
    }

    /// Clique numa área deste teclado. `None` = a área não é dele.
    pub fn click(&mut self, id: u32, act: bool) -> Option<Press> {
        if id < HOT {
            return None;
        }
        if id == HOT_PANEL {
            return Some(Press::None);
        }
        let (r, c) = (((id - HOT) / 16) as usize, ((id - HOT) % 16) as usize);
        (self.row, self.col) = (r.min(4), c);
        Some(if act { self.press(self.at()) } else { Press::None })
    }

    /// Tamanho do painel na escala `s`.
    pub fn size(s: f32) -> (f32, f32) {
        (860.0 * s, 356.0 * s)
    }

    /// Painel no pé da tela do hub, subindo ao abrir.
    pub fn draw_docked(&mut self, p: &mut Painter, z: u32, s: f32) {
        if !self.visible() {
            return;
        }
        let k = self.appear.value.clamp(0.0, 1.0);
        let (w, h) = Self::size(s);
        let r = Rect::new((p.w() - w) * 0.5, p.h() - h - 28.0 * s + (1.0 - k) * 60.0 * s, w, h);
        p.set_opacity(k);
        p.glass_alpha(z, r, 28.0 * s, 0.92);
        if self.open {
            p.hot(z, r, HOT_PANEL);
        }
        self.draw(p, z + 1, s, r);
        p.set_opacity(1.0);
    }

    pub fn draw(&mut self, p: &mut Painter, z: u32, s: f32, r: Rect) {
        let m = 18.0 * s;
        let gap = 8.0 * s;
        let kh = 52.0 * s;
        let kw = (r.w - 2.0 * m - 9.0 * gap) / 10.0;
        let rows = self.rows();
        for (ri, row) in rows.iter().enumerate() {
            for (ci, c) in row.chars().enumerate() {
                let k = Rect::new(r.x + m + ci as f32 * (kw + gap), r.y + m + ri as f32 * (kh + gap), kw, kh);
                self.key(p, z, s, k, &self.upper(c).to_string(), false, (ri, ci));
            }
        }
        let y = r.y + m + 4.0 * (kh + gap);
        let mut x = r.x + m;
        for (i, (k, cols)) in BOTTOM.into_iter().enumerate() {
            let w = cols * kw + (cols - 1.0) * gap;
            let (label, on) = match k {
                Key::Shift => (if self.shift == Shift::Lock { "ABC" } else { "Abc" }, self.shift != Shift::Off),
                Key::Symbols => (if self.symbols { "abc" } else { "#+=" }, self.symbols),
                Key::Accent => ("á ã", false),
                Key::Space => ("espaço", false),
                Key::Del => ("⌫", false),
                _ => ("OK", false),
            };
            self.key(p, z, s, Rect::new(x, y, w, kh), label, on, (4, i));
            x += w + gap;
        }
        let legend = format!(
            "{} digita    {} apaga    {} espaço    {} maiúsculas    {} símbolos    {} confirma    {} fecha",
            hint(NavAction::Confirm), hint(NavAction::Options), hint(NavAction::Favorite), hint(NavAction::PageNext), hint(NavAction::PagePrev), hint(NavAction::Start), hint(NavAction::Back)
        );
        p.text(z + 1, "vk.l", &legend, Txt::new(12.5 * s, 600, TEXT3).align(Align::Center), r.x + r.w * 0.5, r.bottom() - 27.0 * s);
    }

    #[allow(clippy::too_many_arguments)]
    fn key(&self, p: &mut Painter, z: u32, s: f32, r: Rect, label: &str, on: bool, at: (usize, usize)) {
        let focus = (self.row, self.col) == at && self.open;
        // Tecla apertável: branca no foco; uma já branca (maiúsculas ligada) cresce.
        let lit = super::fx::on(("vk.f", at.0, at.1), focus);
        let r = if on { Rect::new(r.x - 2.0 * s * lit, r.y - 2.0 * s * lit, r.w + 4.0 * s * lit, r.h + 4.0 * s * lit) } else { r };
        if focus {
            super::fx::mark_focus(r);
        }
        let fill = if on { white(0.92) } else { super::fx::mix(white(0.09), white(1.0), lit) };
        p.panel(z + 1, r, 14.0 * s, fill, 1.0 * s, white(0.12));
        let slot = format!("vk.{}.{}", at.0, at.1);
        let st = Txt::new(19.0 * s, 600, if on { BLACK } else { super::fx::mix(TEXT, BLACK, lit) }).align(Align::Center);
        let (_, th) = p.measure(&slot, label, st);
        p.text(z + 2, &slot, label, st, r.x + r.w * 0.5, r.y + (r.h - th) * 0.5);
        if self.open {
            p.hot(z + 4, r, HOT + (at.0 * 16 + at.1) as u32);
        }
    }
}

fn accent(c: char) -> Option<char> {
    let low = c.to_lowercase().next()?;
    let next = ACCENTS.iter().find_map(|v| {
        let i = v.chars().position(|x| x == low)?;
        v.chars().nth((i + 1) % v.chars().count())
    })?;
    if c.is_uppercase() { next.to_uppercase().next() } else { Some(next) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_cycle_and_keep_case() {
        assert_eq!(accent('a'), Some('á'));
        assert_eq!(accent('ã'), Some('a'));
        assert_eq!(accent('O'), Some('Ó'));
        assert_eq!(accent('k'), None);
    }

    #[test]
    fn walks_between_letters_and_the_last_row() {
        let mut k = Keys::default();
        k.show();
        assert_eq!(k.nav(NavAction::Confirm), Press::Type('q'));
        k.nav(NavAction::PageNext);
        assert_eq!(k.nav(NavAction::Confirm), Press::Type('Q'));
        assert_eq!(k.nav(NavAction::Confirm), Press::Type('q'));
        for _ in 0..5 {
            k.nav(NavAction::Move(Direction::Right));
        }
        for _ in 0..4 {
            k.nav(NavAction::Move(Direction::Down));
        }
        assert_eq!(k.at(), Key::Space);
        k.nav(NavAction::Move(Direction::Up));
        assert_eq!(k.nav(NavAction::Confirm), Press::Type('n'));
    }

    #[test]
    fn every_row_has_ten_keys() {
        assert!(LETTERS.iter().chain(&SYMBOLS).all(|r| r.chars().count() == 10));
        assert_eq!(BOTTOM.iter().map(|b| b.1).sum::<f32>(), 10.0);
    }
}
