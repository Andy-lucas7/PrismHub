//! Teclado virtual para quem está no controle: direcional escolhe, A digita, X apaga, Y dá espaço,
//! RT é o Shift, LT o Ctrl e L3 o Alt (segurando ou com um toque), a tecla Win abre o Iniciar, LB/RB
//! trocam para os símbolos, Menu confirma e B fecha. O mesmo desenho serve aos campos do hub, às notas da sobreposição e, numa janela
//! própria, aos outros programas.

use prism_ui::input::{hint, NavAction, PadButton};
use prism_ui::motion::Spring;
use prism_ui::Direction;

use super::paint::*;

/// Faixa de ids de clique só deste teclado (nenhuma tela chega perto).
pub const HOT: u32 = 0x4000_0000;
const HOT_PANEL: u32 = HOT + 0xFFFF;

/// Atalhos do controle que abrem o teclado sobre qualquer programa.
pub const COMBOS: [(&str, &[PadButton]); 4] = [
    ("LB + RB + X", &[PadButton::LeftShoulder, PadButton::RightShoulder, PadButton::West]),
    ("View + X", &[PadButton::Back, PadButton::West]),
    ("L3 + R3", &[PadButton::LeftStick, PadButton::RightStick]),
    ("Desligado", &[]),
];

const LETTERS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjklç", "zxcvbnm,.?"];
const SYMBOLS: [&str; 4] = ["1234567890", "@#$%&*-+=/", "()[]{}<>|\\", "!:;'\"_~^,."];
/// Última fileira: (tecla, largura em colunas).
const BOTTOM: [(Key, f32); 9] = [
    (Key::Shift, 1.25),
    (Key::Ctrl, 1.0),
    (Key::Win, 1.0),
    (Key::Alt, 1.0),
    (Key::Symbols, 1.0),
    (Key::Accent, 1.0),
    (Key::Space, 1.5),
    (Key::Del, 1.0),
    (Key::Enter, 1.25),
];
/// Fileiras: F1 a F12, quatro de caracteres e a de baixo.
const ROWS: usize = 6;
const VK_LWIN: u16 = 0x5B;
/// Voltas de acento: a tecla troca a última letra pela seguinte da lista.
const ACCENTS: [&str; 7] = ["aáàâã", "eéê", "ií", "oóôõ", "uúü", "cç", "nñ"];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Key {
    Fun(u8),
    Char(char),
    Shift,
    Ctrl,
    Win,
    Alt,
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
    /// Tecla de verdade do Windows (F1 a F12, a tecla Win, ou algo com Ctrl ou Alt).
    Chord { vk: u16, ctrl: bool, alt: bool, shift: bool },
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Latch {
    #[default]
    Off,
    Once,
    Lock,
}

/// Shift, Ctrl ou Alt: um toque vale para a próxima tecla, dois travam; segurado no controle, vale
/// enquanto estiver apertado.
#[derive(Clone, Copy, Default)]
struct Mod {
    latch: Latch,
    held: bool,
    used: bool,
}

impl Mod {
    fn on(&self) -> bool {
        self.held || self.latch != Latch::Off
    }
    fn tap(&mut self) {
        self.latch = match self.latch {
            Latch::Off => Latch::Once,
            Latch::Once => Latch::Lock,
            Latch::Lock => Latch::Off,
        };
    }
    fn hold(&mut self, down: bool) -> bool {
        if down == self.held {
            return false;
        }
        // Soltar depois de ter digitado junto desliga; só o toque fica para a próxima tecla.
        if !down && self.used {
            self.latch = Latch::Off;
        }
        self.held = down;
        self.used = false;
        true
    }
    fn spend(&mut self) {
        if self.held {
            self.used = true;
        } else if self.latch == Latch::Once {
            self.latch = Latch::Off;
        }
    }
}

pub struct Keys {
    /// LB/RB pertencem à tela de baixo (abas da sobreposição), não aos símbolos.
    pub tabs_outside: bool,
    pub open: bool,
    row: usize,
    col: usize,
    shift: Mod,
    ctrl: Mod,
    alt: Mod,
    symbols: bool,
    last: Option<char>,
    appear: Spring,
    /// Minúscula crescendo até virar maiúscula (0 a 1).
    case: Spring,
    /// Troca de página: as letras deslizam para a direita (0 a 1).
    page: Spring,
    /// Tecla afundando depois de apertada (1 a 0).
    push: Spring,
    pushed: (usize, usize),
}

impl Default for Keys {
    fn default() -> Self {
        Self {
            tabs_outside: false,
            open: false,
            row: 2,
            col: 0,
            shift: Mod::default(),
            ctrl: Mod::default(),
            alt: Mod::default(),
            symbols: false,
            last: None,
            appear: Spring::expand(0.0),
            case: Spring::expand(0.0),
            page: Spring::expand(1.0),
            push: Spring::expand(0.0),
            pushed: (0, 0),
        }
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
        self.case.set_target(if self.shift.on() { 1.0 } else { 0.0 });
        self.appear.step(dt) | self.case.step(dt) | self.page.step(dt) | self.push.step(dt)
    }

    pub fn visible(&self) -> bool {
        self.open || self.appear.value > 0.01
    }

    /// Gatilhos e L3 segurados agora. `true` = mudou.
    pub fn hold(&mut self, shift: bool, ctrl: bool, alt: bool) -> bool {
        self.shift.hold(shift) | self.ctrl.hold(ctrl) | self.alt.hold(alt)
    }

    fn chars(symbols: bool) -> [&'static str; 4] {
        if symbols { SYMBOLS } else { LETTERS }
    }

    /// Teclas de uma fileira com a largura em colunas (são 10 por fileira).
    fn row_keys(&self, row: usize) -> Vec<(Key, f32)> {
        match row {
            0 => (1..=12).map(|n| (Key::Fun(n), 10.0 / 12.0)).collect(),
            1..=4 => Self::chars(self.symbols)[row - 1].chars().map(|c| (Key::Char(c), 1.0)).collect(),
            _ => BOTTOM.to_vec(),
        }
    }

    fn at(&self) -> Key {
        let keys = self.row_keys(self.row);
        keys[self.col.min(keys.len() - 1)].0
    }

    /// A tecla da fileira `to` mais perto da atual, para subir e descer reto.
    fn nearest(&self, to: usize) -> usize {
        let from = self.row_keys(self.row);
        let col = self.col.min(from.len() - 1);
        let x = from[..col].iter().map(|k| k.1).sum::<f32>() + from[col].1 * 0.5;
        let mut left = 0.0;
        let mut best = (f32::MAX, 0);
        for (i, (_, w)) in self.row_keys(to).into_iter().enumerate() {
            // Distância até a borda da tecla, com o centro como desempate.
            let off = (left + w * 0.5 - x).abs();
            let score = (off - w * 0.5).max(0.0) * 10.0 + off;
            if score < best.0 {
                best = (score, i);
            }
            left += w;
        }
        best.1
    }

    pub fn nav(&mut self, a: NavAction) -> Press {
        match a {
            NavAction::Back => return Press::Close,
            NavAction::Confirm => {
                self.sink(self.row, self.col);
                return self.press(self.at());
            }
            NavAction::Options => return self.press(Key::Del),
            NavAction::Favorite => return self.press(Key::Space),
            NavAction::Start => return Press::Enter,
            NavAction::PageNext => return self.press(Key::Shift),
            NavAction::PagePrev => return self.press(Key::Ctrl),
            NavAction::Dismiss => return self.press(Key::Alt),
            NavAction::TabPrev | NavAction::TabNext => return self.press(Key::Symbols),
            NavAction::Move(d) => {
                let n = self.row_keys(self.row).len();
                match d {
                    Direction::Left => self.col = (self.col + n - 1) % n,
                    Direction::Right => self.col = (self.col + 1) % n,
                    Direction::Up if self.row > 0 => (self.col, self.row) = (self.nearest(self.row - 1), self.row - 1),
                    Direction::Down if self.row + 1 < ROWS => (self.col, self.row) = (self.nearest(self.row + 1), self.row + 1),
                    _ => {}
                }
            }
            _ => {}
        }
        Press::None
    }

    fn sink(&mut self, row: usize, col: usize) {
        self.pushed = (row, col);
        self.push.snap(1.0);
        self.push.set_target(0.0);
    }

    fn spend(&mut self) {
        self.shift.spend();
        self.ctrl.spend();
        self.alt.spend();
    }

    fn chord(&mut self, vk: u16) -> Press {
        let p = Press::Chord { vk, ctrl: self.ctrl.on(), alt: self.alt.on(), shift: self.shift.on() };
        self.spend();
        self.last = None;
        p
    }

    fn press(&mut self, k: Key) -> Press {
        match k {
            Key::Fun(n) => self.chord(0x6F + n as u16),
            Key::Char(c) => {
                if (self.ctrl.on() || self.alt.on()) && c.is_ascii_alphanumeric() {
                    return self.chord(c.to_ascii_uppercase() as u16);
                }
                let c = if self.shift.on() { c.to_uppercase().next().unwrap_or(c) } else { c };
                self.spend();
                self.last = Some(c);
                Press::Type(c)
            }
            Key::Space if self.ctrl.on() || self.alt.on() => self.chord(0x20),
            Key::Del if self.ctrl.on() || self.alt.on() => self.chord(0x08),
            Key::Enter if self.ctrl.on() || self.alt.on() => self.chord(0x0D),
            Key::Win => self.chord(VK_LWIN),
            Key::Alt => {
                self.alt.tap();
                Press::None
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
                self.shift.tap();
                Press::None
            }
            Key::Ctrl => {
                self.ctrl.tap();
                Press::None
            }
            Key::Symbols => {
                self.symbols = !self.symbols;
                self.page.snap(0.0);
                self.page.set_target(1.0);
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
        (self.row, self.col) = (r.min(ROWS - 1), c);
        if !act {
            return Some(Press::None);
        }
        self.sink(self.row, self.col);
        Some(self.press(self.at()))
    }

    /// Tamanho do painel na escala `s`.
    pub fn size(s: f32) -> (f32, f32) {
        (920.0 * s, 404.0 * s)
    }

    /// Painel no pé da tela do hub, subindo ao abrir.
    pub fn draw_docked(&mut self, p: &mut Painter, z: u32, s: f32) {
        if !self.visible() {
            return;
        }
        let (w, h) = Self::size(s);
        let r = Rect::new((p.w() - w) * 0.5, p.h() - h - 28.0 * s, w, h);
        self.draw_panel(p, z, s, r, 60.0 * s);
    }

    /// Painel em `r` (a janela própria usa a janela inteira), subindo `rise` px ao abrir.
    pub fn draw_panel(&mut self, p: &mut Painter, z: u32, s: f32, r: Rect, rise: f32) {
        let k = self.appear.value.clamp(0.0, 1.0);
        let r = Rect::new(r.x, r.y + (1.0 - k) * rise, r.w, r.h);
        p.set_opacity(k);
        p.glass_alpha(z, r, 28.0 * s, 0.7);
        if self.open {
            p.hot(z, r, HOT_PANEL);
        }
        self.draw(p, z + 1, s, r);
        p.set_opacity(1.0);
    }

    fn draw(&mut self, p: &mut Painter, z: u32, s: f32, r: Rect) {
        let m = 18.0 * s;
        let gap = 8.0 * s;
        let unit = (r.w - 2.0 * m + gap) / 10.0;
        let mut y = r.y + m;
        for row in 0..ROWS {
            let kh = if row == 0 { 38.0 } else { 50.0 } * s;
            let mut x = r.x + m;
            for (i, (k, cols)) in self.row_keys(row).into_iter().enumerate() {
                let w = cols * unit - gap;
                self.key(p, z, s, Rect::new(x, y, w, kh), k, (row, i));
                x += w + gap;
            }
            y += kh + gap;
        }
        let tabs = if self.tabs_outside { "abas" } else { "símbolos" };
        let legend = format!(
            "{} digita   {} apaga   {} espaço   {} shift   {} ctrl   {} alt   {}/{} {tabs}   {} confirma   {} fecha",
            hint(NavAction::Confirm), hint(NavAction::Options), hint(NavAction::Favorite), hint(NavAction::PageNext), hint(NavAction::PagePrev), hint(NavAction::Dismiss), hint(NavAction::TabPrev), hint(NavAction::TabNext), hint(NavAction::Start), hint(NavAction::Back)
        );
        p.text(z + 1, "vk.l", &legend, Txt::new(12.5 * s, 600, TEXT3).align(Align::Center), r.x + r.w * 0.5, r.bottom() - 27.0 * s);
    }

    fn key(&self, p: &mut Painter, z: u32, s: f32, r: Rect, k: Key, at: (usize, usize)) {
        let focus = (self.row, self.col) == at && self.open;
        // Tecla apertável: branca no foco; uma já branca (modificador ligado) cresce.
        let lit = super::fx::on(("vk.f", at.0, at.1), focus);
        let (on, locked) = match k {
            Key::Shift => (self.shift.on(), self.shift.latch == Latch::Lock),
            Key::Ctrl => (self.ctrl.on(), self.ctrl.latch == Latch::Lock),
            Key::Alt => (self.alt.on(), self.alt.latch == Latch::Lock),
            Key::Symbols => (self.symbols, false),
            _ => (false, false),
        };
        let mut grow = if on { 2.0 * s * lit } else { 0.0 };
        if self.pushed == at {
            grow -= 3.0 * s * self.push.value.clamp(0.0, 1.0);
        }
        let r = Rect::new(r.x - grow, r.y - grow, r.w + 2.0 * grow, r.h + 2.0 * grow);
        if focus {
            super::fx::mark_focus(r);
        }
        let fill = if on { white(0.92) } else { super::fx::mix(white(0.09), white(1.0), lit) };
        p.panel(z + 1, r, 14.0 * s, fill, 1.0 * s, white(0.12));
        let color = if on { BLACK } else { super::fx::mix(TEXT, BLACK, lit) };
        let center = (r.x + r.w * 0.5, r.y + r.h * 0.5);
        let slot = format!("vk.{}.{}", at.0, at.1);
        match k {
            Key::Char(c) => {
                let page = self.page.value.clamp(0.0, 1.0);
                if page < 0.99 {
                    let dist = 46.0 * s;
                    let old = Self::chars(!self.symbols)[at.0 - 1].chars().nth(at.1).unwrap_or(c);
                    self.smear(p, z + 2, s, &format!("{slot}.o"), old, color, (center.0 + page * dist, center.1), 1.0 - page);
                    self.smear(p, z + 2, s, &slot, c, color, (center.0 - (1.0 - page) * dist, center.1), page);
                } else {
                    self.letter(p, z + 2, s, &slot, c, color, center, 1.0);
                }
            }
            _ => {
                let fun;
                let label: &str = match k {
                    Key::Fun(n) => {
                        fun = format!("F{n}");
                        &fun
                    }
                    Key::Shift => if locked { "SHIFT" } else { "Shift" },
                    Key::Ctrl => if locked { "CTRL" } else { "Ctrl" },
                    Key::Win => "Win",
                    Key::Alt => if locked { "ALT" } else { "Alt" },
                    Key::Symbols => if self.symbols { "abc" } else { "#+=" },
                    Key::Accent => "á ã",
                    Key::Space => "espaço",
                    Key::Del => "⌫",
                    _ => "OK",
                };
                let size = if at.0 == 0 { 14.0 } else { 18.0 };
                put(p, z + 2, &slot, label, size * s, color, center);
            }
        }
        if self.open {
            p.hot(z + 4, r, HOT + (at.0 * 16 + at.1) as u32);
        }
    }

    /// Letra no meio da troca de página: rastro na direção do movimento (borrão de velocidade).
    fn smear(&self, p: &mut Painter, z: u32, s: f32, slot: &str, c: char, color: [f32; 4], at: (f32, f32), alpha: f32) {
        let speed = (self.page.value * std::f32::consts::PI).sin().max(0.0);
        for i in 1..=3 {
            let x = at.0 - i as f32 * 6.0 * s * speed;
            self.letter(p, z, s, &format!("{slot}.{i}"), c, color, (x, at.1), alpha * speed * (0.28 - 0.06 * i as f32));
        }
        self.letter(p, z, s, slot, c, color, at, alpha * (1.0 - 0.3 * speed));
    }

    /// Caractere da tecla: com o Shift, a maiúscula cresce por cima enquanto a minúscula some.
    fn letter(&self, p: &mut Painter, z: u32, s: f32, slot: &str, c: char, color: [f32; 4], at: (f32, f32), alpha: f32) {
        let up = c.to_uppercase().next().unwrap_or(c);
        let t = if up == c { 0.0 } else { self.case.value.clamp(0.0, 1.0) };
        let fade = |a: f32| [color[0], color[1], color[2], color[3] * a * alpha];
        if t < 0.99 {
            put(p, z, slot, &c.to_string(), 19.0 * s, fade(1.0 - t), at);
        }
        if t > 0.01 {
            // Tamanho em passos de meio px: o texto é rasterizado por tamanho.
            let size = (19.0 * s * (0.6 + 0.4 * t) * 2.0).round() / 2.0;
            put(p, z, &format!("{slot}.u"), &up.to_string(), size, fade(t), at);
        }
    }
}

fn put(p: &mut Painter, z: u32, slot: &str, label: &str, size: f32, color: [f32; 4], center: (f32, f32)) {
    let st = Txt::new(size, 600, color).align(Align::Center);
    let (_, h) = p.measure(slot, label, st);
    p.text(z, slot, label, st, center.0, center.1 - h * 0.5);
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
    fn walks_between_rows() {
        let mut k = Keys::default();
        k.show();
        assert_eq!(k.nav(NavAction::Confirm), Press::Type('q'));
        k.nav(NavAction::PageNext);
        assert_eq!(k.nav(NavAction::Confirm), Press::Type('Q'));
        assert_eq!(k.nav(NavAction::Confirm), Press::Type('q'));
        for _ in 0..6 {
            k.nav(NavAction::Move(Direction::Right));
        }
        for _ in 0..4 {
            k.nav(NavAction::Move(Direction::Down));
        }
        assert_eq!(k.at(), Key::Space);
        for _ in 0..5 {
            k.nav(NavAction::Move(Direction::Up));
        }
        assert!(matches!(k.at(), Key::Fun(_)));
        assert!(matches!(k.nav(NavAction::Confirm), Press::Chord { vk: 0x70..=0x7B, ctrl: false, alt: false, shift: false }));
    }

    #[test]
    fn modifiers_tap_and_hold() {
        let mut k = Keys::default();
        k.show();
        // Um toque no Ctrl vale para uma tecla.
        k.nav(NavAction::PagePrev);
        assert_eq!(k.nav(NavAction::Confirm), Press::Chord { vk: b'Q' as u16, ctrl: true, alt: false, shift: false });
        assert_eq!(k.nav(NavAction::Confirm), Press::Type('q'));
        // Segurado, vale para todas e desliga ao soltar.
        k.hold(true, false, false);
        k.nav(NavAction::PageNext);
        assert_eq!(k.nav(NavAction::Confirm), Press::Type('Q'));
        assert_eq!(k.nav(NavAction::Confirm), Press::Type('Q'));
        k.hold(false, false, false);
        assert_eq!(k.nav(NavAction::Confirm), Press::Type('q'));
    }

    #[test]
    fn alt_and_win() {
        let mut k = Keys::default();
        k.show();
        // Um toque no L3 vale para a próxima tecla: Alt+F4.
        k.nav(NavAction::Dismiss);
        assert_eq!(k.press(Key::Fun(4)), Press::Chord { vk: 0x73, ctrl: false, alt: true, shift: false });
        assert_eq!(k.press(Key::Char('q')), Press::Type('q'));
        // Segurado, vale até soltar.
        k.hold(false, false, true);
        assert_eq!(k.press(Key::Char('d')), Press::Chord { vk: b'D' as u16, ctrl: false, alt: true, shift: false });
        k.hold(false, false, false);
        assert_eq!(k.press(Key::Char('d')), Press::Type('d'));
        // Win sozinha abre o Iniciar.
        assert_eq!(k.press(Key::Win), Press::Chord { vk: VK_LWIN, ctrl: false, alt: false, shift: false });
    }

    #[test]
    fn every_char_row_has_ten_keys() {
        assert!(LETTERS.iter().chain(&SYMBOLS).all(|r| r.chars().count() == 10));
        assert_eq!(BOTTOM.iter().map(|b| b.1).sum::<f32>(), 10.0);
    }
}
