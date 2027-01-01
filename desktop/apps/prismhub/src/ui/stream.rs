//! Tela "Transmitir": a grade de jogos para escolher o que vai para o celular e, por cima, o popup
//! que pede o código de 6 caracteres. O jogo já aberto vem primeiro, como "Jogando agora".

use prism_library::{search, Game, Picture};
use prism_ui::input::{hint, NavAction};
use prism_ui::motion::Spring;
use prism_ui::Direction;

use super::code::{self, CodeBox};
use super::edit::draw_picture;
use super::paint::*;
use super::{dialogs, TextField};
use crate::cast::{Air, Target};

const HOT_CARD: u32 = 1000;
const HOT_KEY: u32 = 100;
const HOT_CANCEL: u32 = 2;

struct Popup {
    target: Target,
    code: CodeBox,
}

pub struct StreamView {
    open: bool,
    /// Alvos na ordem da biblioteca, com o jogo aberto na frente.
    all: Vec<Target>,
    index: Vec<search::Entry>,
    list: Vec<usize>,
    query: TextField,
    cur: usize,
    cols: usize,
    row: Spring,
    appear: Spring,
    out: FadeOut,
    close_f: bool,
    popup: Option<Popup>,
    /// Popup que ainda some na tela.
    ghost: Option<Popup>,
    pop: Spring,
    /// Quem abriu ou escolheu estava no controle.
    pub pad: bool,
}

impl Default for StreamView {
    fn default() -> Self {
        Self::new()
    }
}

impl StreamView {
    pub fn new() -> Self {
        Self {
            open: false,
            all: Vec::new(),
            index: Vec::new(),
            list: Vec::new(),
            query: TextField::new(60),
            cur: 0,
            cols: 6,
            row: Spring::carousel(0.0).with_rest(0.002, 0.01),
            appear: Spring::expand(0.0),
            out: FadeOut::default(),
            close_f: false,
            popup: None,
            ghost: None,
            pop: Spring::expand(0.0),
            pad: false,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn wants_text(&self) -> bool {
        self.open
    }

    /// A grade aceita digitar para buscar (o popup tem o próprio teclado).
    pub fn wants_keyboard(&self) -> bool {
        self.open && self.popup.is_none()
    }

    pub fn focus_key(&self) -> u64 {
        super::focus_hash(&[self.cur, usize::from(self.close_f), usize::from(self.popup.is_some()), self.popup.as_ref().map_or(0, |p| p.code.focus_key())])
    }

    pub fn popup_open(&self) -> bool {
        self.popup.is_some()
    }

    pub fn open(&mut self, games: &[Game], playing: Option<Target>) {
        self.open = true;
        self.out.cancel();
        self.appear.snap(0.0);
        self.appear.set_target(1.0);
        self.query.clear();
        self.popup = None;
        self.ghost = None;
        self.pop.snap(0.0);
        self.close_f = false;
        self.set_games(games, playing);
        self.cur = 0;
        self.row.snap(0.0);
    }

    pub fn set_games(&mut self, games: &[Game], playing: Option<Target>) {
        let now = playing.as_ref().and_then(|t| t.game.as_ref()).map(|g| g.id.clone());
        let rest = games.iter().filter(|g| Some(&g.id) != now.as_ref()).map(|g| Target { title: g.title.clone(), game: Some(g.clone()), hwnd: 0 });
        self.all = playing.into_iter().chain(rest).collect();
        self.index = self.all.iter().filter_map(|t| t.game.as_ref()).map(search::index).collect();
        self.filter();
    }

    fn filter(&mut self) {
        self.list = if self.query.is_empty() {
            (0..self.all.len()).collect()
        } else {
            let games: Vec<Game> = self.all.iter().filter_map(|t| t.game.clone()).collect();
            let mut have: Vec<_> = games.iter().map(|g| g.platform.clone()).collect();
            have.dedup();
            // Alvo sem jogo (programa solto) só existe na frente: desloca o índice.
            let skip = self.all.len() - games.len();
            search::run(&search::parse(&self.query.text, &have), &games, &self.index).into_iter().map(|h| h.index + skip).collect()
        };
        self.cur = self.cur.min(self.list.len().saturating_sub(1));
    }

    pub fn close(&mut self) {
        if self.open {
            self.open = false;
            self.popup = None;
            self.out.start();
        }
    }

    /// O alvo do popup aberto: é o que o PC anuncia.
    pub fn asking(&self) -> Option<Target> {
        self.popup.as_ref().filter(|_| self.open).map(|p| p.target.clone())
    }

    pub fn code(&mut self) -> Option<&mut CodeBox> {
        self.popup.as_mut().filter(|_| self.open).map(|p| &mut p.code)
    }

    fn choose(&mut self) {
        if let Some(t) = self.list.get(self.cur).and_then(|&i| self.all.get(i)).cloned() {
            self.ghost = None;
            self.popup = Some(Popup { target: t, code: CodeBox::new(self.pad) });
            self.pop.snap(0.0);
            self.pop.set_target(1.0);
        }
    }

    fn cancel(&mut self) {
        self.ghost = self.popup.take();
        self.pop.set_target(0.0);
    }

    pub fn char_in(&mut self, c: char, hwnd: isize) {
        if let Some(p) = &mut self.popup {
            if c == '\u{16}' {
                if let Some(t) = dialogs::clipboard_text(hwnd) {
                    p.code.paste(&t);
                }
            } else {
                p.code.key = None;
                p.code.push(c);
            }
            return;
        }
        let changed = if c == '\u{16}' { dialogs::clipboard_text(hwnd).is_some_and(|t| self.query.paste(&t)) } else { self.query.push(c) };
        if changed {
            self.cur = 0;
            self.filter();
        }
    }

    pub fn backspace(&mut self, word: bool) {
        if let Some(p) = &mut self.popup {
            if word {
                p.code.clear();
            } else {
                p.code.push(code::DEL);
            }
        } else if if word { self.query.delete_word() } else { self.query.backspace() } {
            self.cur = 0;
            self.filter();
        }
    }

    pub fn nav(&mut self, a: NavAction) {
        if let Some(p) = &mut self.popup {
            if p.code.nav(a) == code::Out::Close {
                self.cancel();
            }
            return;
        }
        let (n, cols) = (self.list.len(), self.cols.max(1));
        if self.close_f {
            match a {
                NavAction::Confirm | NavAction::Back => self.close(),
                NavAction::Move(Direction::Down) => self.close_f = false,
                _ => {}
            }
            return;
        }
        let last = n.saturating_sub(1);
        match a {
            NavAction::Back | NavAction::Home => self.close(),
            NavAction::Move(Direction::Up) if self.cur < cols => self.close_f = true,
            NavAction::Move(Direction::Up) => self.cur -= cols,
            NavAction::Move(Direction::Down) if self.cur / cols < last / cols => self.cur = (self.cur + cols).min(last),
            NavAction::Move(Direction::Left) => self.cur = self.cur.saturating_sub(1),
            NavAction::Move(Direction::Right) => self.cur = (self.cur + 1).min(last),
            NavAction::PagePrev | NavAction::TabPrev => self.cur = self.cur.saturating_sub(cols * 3),
            NavAction::PageNext | NavAction::TabNext => self.cur = (self.cur + cols * 3).min(last),
            NavAction::Confirm => self.choose(),
            _ => {}
        }
    }

    pub fn click(&mut self, id: u32, act: bool) {
        if let Some(p) = &mut self.popup {
            match id {
                HOT_BACK | HOT_CANCEL if act => self.cancel(),
                HOT_KEY..=0x3FF => {
                    if let Some(c) = char::from_u32(id - HOT_KEY).filter(|_| act) {
                        p.code.key = None;
                        p.code.push(c);
                    }
                }
                _ => {}
            }
            return;
        }
        match id {
            HOT_BACK if act => self.close(),
            HOT_CARD.. => {
                let i = (id - HOT_CARD) as usize;
                if i < self.list.len() {
                    self.cur = i;
                    self.close_f = false;
                    if act {
                        self.choose();
                    }
                }
            }
            _ => {}
        }
    }

    pub fn animating(&mut self, dt: f32) -> bool {
        if !self.open {
            return self.out.step(dt);
        }
        let mut m = self.appear.step(dt) | self.pop.step(dt) | self.row.step(dt);
        if self.popup.is_none() && self.pop.value < 0.02 {
            self.ghost = None;
        }
        if let Some(p) = &mut self.popup {
            m |= p.code.step(dt);
        }
        m
    }

    pub fn draw(&mut self, p: &mut Painter, z: u32, air: &Air) {
        if !self.open && !self.out.active() {
            return;
        }
        let s = p.s;
        let (w, h) = (p.w(), p.h());
        let k = if self.open { self.appear.value.clamp(0.0, 1.0) } else { self.out.level() };
        let pop = self.pop.value.clamp(0.0, 1.0);
        p.scrim(z, k, 0.95);
        p.set_opacity(k);
        let popup_on = self.popup.is_some();
        set_close_focus(self.close_f && !popup_on);
        let m = 64.0 * s;
        p.close_button(z + 30, Rect::new(w - 48.0 * s - 52.0 * s, 48.0 * s, 52.0 * s, 52.0 * s), ic::CLOSE);
        let y0 = 44.0 * s - (1.0 - k) * 20.0 * s;
        p.text(z + 20, "st.t", "Transmitir para o celular", Txt::new(30.0 * s, 700, TEXT), m, y0);
        p.text(z + 20, "st.s", "Escolha o jogo. O celular na mesma rede mostra o código.", Txt::new(15.0 * s, 500, TEXT2), m, y0 + 42.0 * s);

        // Busca à direita do título: digitar já filtra.
        let fw = (420.0 * s).min(w * 0.32);
        let f = Rect::new(w - 48.0 * s - 52.0 * s - 20.0 * s - fw, 48.0 * s, fw, 52.0 * s);
        p.panel(z + 20, f, 26.0 * s, white(0.07), 1.0 * s, white(0.16));
        p.icon(z + 21, "st.q.i", ic::SEARCH, 18.0 * s, TEXT2, f.x + 26.0 * s, f.y + f.h * 0.5);
        let (t, c) = if self.query.text.is_empty() { ("Buscar", TEXT3) } else { (self.query.text.as_str(), TEXT) };
        let (tw, _) = p.mid(z + 21, "st.q", &ellipsize(t, 34), Txt::new(17.0 * s, 500, c), f.x + 48.0 * s, f.y + f.h * 0.5);
        if !self.query.text.is_empty() {
            p.rect(z + 21, Rect::new(f.x + 50.0 * s + tw, f.y + 15.0 * s, 2.0 * s, 22.0 * s), s, white(0.9));
        }

        self.draw_grid(p, z + 2, Rect::new(m, 132.0 * s, w - 2.0 * m, h - 132.0 * s - 60.0 * s), k, popup_on);

        let vk = if super::on_pad() { format!("{} teclado    ", hint(NavAction::Favorite)) } else { String::new() };
        let keys = format!("{} transmitir    {vk}{} fechar", hint(NavAction::Confirm), hint(NavAction::Back));
        p.text(z + 20, "st.k", &keys, Txt::new(13.0 * s, 600, TEXT3), m, h - 40.0 * s);
        p.set_opacity(1.0);
        if pop > 0.01 {
            self.draw_popup(p, z + 40, air, pop * k);
        }
    }

    fn draw_grid(&mut self, p: &mut Painter, z: u32, a: Rect, k: f32, covered: bool) {
        let s = p.s;
        let none = if self.query.is_empty() { "Nenhum jogo na biblioteca ainda." } else { "Nenhum jogo com esse nome." };
        if let Some((t, fade)) = super::fx::linger("st.none", self.list.is_empty().then_some(none)) {
            p.text(z, "st.none", &t, Txt::new(17.0 * s, 500, super::fx::fade(TEXT2, fade)), a.x, a.y + 8.0 * s);
        }
        if self.list.is_empty() {
            return;
        }
        let gap = 22.0 * s;
        let cols = (((a.w + gap) / (150.0 * s + gap)).round() as usize).clamp(3, 12);
        self.cols = cols;
        let cw = (a.w - gap * (cols - 1) as f32) / cols as f32;
        let ph = cw * 1.5;
        let ch = ph + 52.0 * s;
        let step = ch + gap;
        let rows = self.list.len().div_ceil(cols);
        let fit = a.h / step;
        // A linha do foco fica à vista; a fileira anterior aparece pela metade quando há espaço.
        let max = (rows as f32 - fit + gap / step).max(0.0);
        let cr = (self.cur / cols) as f32;
        let t = self.row.target_or(cr, fit).min(max).max(0.0);
        self.row.set_target(t);
        let top = self.row.value;
        let first = top.floor().max(0.0) as usize;
        let lastr = ((top + fit).ceil() as usize + 1).min(rows);
        for r in first..lastr {
            let y = a.y + (r as f32 - top) * step;
            // Linha que passa por baixo do título ou da legenda some aos poucos.
            let over = ((a.y - y) / (ch * 0.45)).max((y + ch - a.bottom()) / (ch * 0.45)).clamp(0.0, 1.0);
            let o = (1.0 - over) * k;
            if o < 0.02 {
                continue;
            }
            p.set_opacity(o);
            for c in 0..cols {
                let i = r * cols + c;
                let Some(t) = self.list.get(i).and_then(|&n| self.all.get(n)) else { break };
                let b = Rect::new(a.x + c as f32 * (cw + gap), y, cw, ph);
                if over < 0.6 && !covered {
                    p.hot(z + 5, Rect::new(b.x, b.y, cw, ch), HOT_CARD + i as u32);
                }
                let rad = 18.0 * s;
                p.panel(z, b, rad, white(0.06), 1.0 * s, white(0.10));
                let pic = t.game.as_ref().is_some_and(|g| poster(p, z + 1, g, b, rad));
                if !pic {
                    p.icon(z + 1, &format!("st.{i}.i"), ic::GAME, 34.0 * s, TEXT3, b.x + b.w * 0.5, b.y + b.h * 0.5);
                }
                if t.hwnd != 0 {
                    let tag = Rect::new(b.x + 10.0 * s, b.y + 10.0 * s, 132.0 * s, 28.0 * s);
                    p.rect(z + 3, tag, 14.0 * s, white(1.0));
                    p.mid(z + 4, "st.now", "Jogando agora", Txt::new(13.0 * s, 700, BLACK).align(Align::Center), tag.x + tag.w * 0.5, tag.y + tag.h * 0.5);
                }
                let on = i == self.cur && !self.close_f;
                if on {
                    if covered {
                        p.mark(b);
                    } else {
                        p.focus_ring(z + 4, b, rad);
                    }
                }
                let slot = format!("st.{i}.t");
                let st = Txt::new(15.0 * s, 600, if on { TEXT } else { TEXT2 });
                let mut n = t.title.chars().count().min((cw / (6.0 * s)) as usize).max(4);
                let mut name = ellipsize(&t.title, n);
                while n > 4 && p.measure(&slot, &name, st).0 > cw - 2.0 * s {
                    n -= 1;
                    name = ellipsize(&t.title, n);
                }
                p.text(z + 1, &slot, &name, st, b.x + 2.0 * s, b.bottom() + 12.0 * s);
            }
        }
        p.set_opacity(k);
    }

    fn draw_popup(&mut self, p: &mut Painter, z: u32, air: &Air, k: f32) {
        let live = self.popup.is_some();
        let Some(pp) = self.popup.as_mut().or(self.ghost.as_mut()) else { return };
        let s = p.s;
        let (w, h) = (p.w(), p.h());
        p.rect(z, Rect::new(0.0, 0.0, w, h), 0.0, [0.0, 0.0, 0.0, 0.55 * k]);
        p.set_opacity(k);
        let cw = 560.0 * s;
        let art_w = 250.0 * s;
        let pad = 36.0 * s;
        let body = CodeBox::height(s, cw) + 104.0 * s;
        let r = Rect::new(0.0, 0.0, art_w + cw + pad * 3.0, body + pad * 2.0);
        let r = Rect::new((w - r.w) * 0.5, (h - r.h) * 0.5 + (1.0 - k) * 26.0 * s, r.w, r.h);
        p.glass_alpha(z + 1, r, 34.0 * s, 0.90);

        let a = Rect::new(r.x + pad, r.y + pad, art_w, art_w * 1.5);
        p.rect(z + 2, a, 22.0 * s, white(0.06));
        let pic = pp.target.game.as_ref().is_some_and(|g| poster(p, z + 3, g, a, 22.0 * s));
        if !pic {
            p.icon(z + 3, "st.p.i", ic::GAME, 48.0 * s, TEXT3, a.x + a.w * 0.5, a.y + a.h * 0.5);
        }
        p.text(z + 3, "st.p.g", &pp.target.title, Txt::new(17.0 * s, 700, TEXT).wrap(art_w), a.x, a.bottom() + 14.0 * s);

        let x = a.right() + pad;
        p.text(z + 3, "st.p.t", "Código do celular", Txt::new(28.0 * s, 700, TEXT), x, r.y + pad);
        p.text(z + 3, "st.p.d", "No celular, abra o PrismHub e toque no card do jogo.", Txt::new(15.0 * s, 500, TEXT2), x, r.y + pad + 42.0 * s);
        let d = 44.0 * s;
        let close = Rect::new(r.right() - pad * 0.6 - d, r.y + pad * 0.6, d, d);
        p.rect(z + 3, close, d * 0.5, white(0.10));
        p.icon(z + 4, "st.p.x", ic::CLOSE, 16.0 * s, TEXT, close.x + d * 0.5, close.y + d * 0.5);
        let keys = pp.code.draw(p, z + 3, s, (x, r.y + pad + 88.0 * s), cw, air);
        if live {
            p.hot(z + 8, close, HOT_CANCEL);
            for (kr, c) in keys {
                p.hot(z + 8, kr, HOT_KEY + c as u32);
            }
        }
        p.set_opacity(1.0);
    }
}

/// Capa como na home: sem logo impressa, leva a logo do jogo por cima, embaixo e com o fundo
/// escurecido (o nome já está sob o card).
fn poster(p: &mut Painter, z: u32, g: &Game, r: Rect, radius: f32) -> bool {
    let drew = cover(p, z, g, r, radius);
    if drew && crate::screens::handheld::logo_overlay(g) {
        if let Some(logo) = g.art.logo.as_deref() {
            let shade = Rect::new(r.x, r.y + r.h * 0.45, r.w, r.h * 0.55);
            p.gradient(z, shade, radius, [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.62], [0.0, 1.0]);
            let at = Rect::new(r.x + r.w * 0.11, r.bottom() - 16.0 * p.s - r.h * 0.2, r.w * 0.78, r.h * 0.2);
            p.image_contain(z + 1, logo, at, 1.0);
        }
    }
    drew
}

/// Capa 2:3 cortada ao centro; ícone solto fica centrado num fundo.
fn cover(p: &mut Painter, z: u32, g: &Game, r: Rect, radius: f32) -> bool {
    if let Some(path) = super::procedural::cover(g) {
        return p.image_cover(z, &path, r, radius, 1.0);
    }
    match g.art.picture() {
        Some(Picture::Cover(path) | Picture::Wide(path)) => p.image_cover(z, path, r, radius, 1.0),
        _ => draw_picture(p, z, g, r, radius),
    }
}

trait KeepInView {
    fn target_or(&self, row: f32, fit: f32) -> f32;
}

impl KeepInView for Spring {
    /// Menor rolagem que deixa a linha inteira à vista, com um pedaço das vizinhas quando cabem duas.
    fn target_or(&self, row: f32, fit: f32) -> f32 {
        let pad = if fit >= 2.0 { ((fit - 1.0) * 0.5).min(0.35) } else { 0.0 };
        let t = self.target;
        if row - pad < t {
            row - pad
        } else if row + 1.0 + pad > t + fit {
            row + 1.0 + pad - fit
        } else {
            t
        }
    }
}
