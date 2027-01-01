//! Busca refinada da biblioteca: digita e os resultados vêm na hora (a busca roda na thread da
//! biblioteca e leva menos de 1 ms). Entende erros de digitação, siglas ("gtav", "re4"),
//! algarismos romanos e filtros: plataforma ("ps2", "switch"), loja ("steam:", "loja:epic"),
//! emulador ("emu:eden"), engine ("engine:unity") e "pirata".

use super::fx;
use prism_library::Game;
use prism_ui::input::NavAction;
use prism_ui::motion::Spring;
use prism_ui::Direction;

use super::dialogs;
use super::edit::{draw_field, draw_picture};
use super::paint::*;
use super::service::{Cmd, LibraryService, Reply};
use super::TextField;

const TIPS: [(&str, &str); 6] = [
    ("gtav · re4 · ff7", "siglas e números como você escreve"),
    ("ps2 · switch · pc", "só uma plataforma"),
    ("steam: · loja:epic · xbox", "só de uma loja"),
    ("emu:eden · emu:pcsx2", "jogos de um emulador"),
    ("engine:unity · engine:unreal", "pela engine do jogo"),
    ("pirata", "jogos com crack ou fora de loja"),
];

/// O final de `s` que cabe em `max` de largura.
fn tail(p: &mut Painter, s: &str, st: Txt, max: f32) -> String {
    let w = p.measure("search.q.m", s, st).0;
    if w <= max {
        return s.to_string();
    }
    let n = s.chars().count();
    let mut skip = ((n as f32 * (w - max) / w) as usize).max(1);
    loop {
        let cut = format!("…{}", s.chars().skip(skip).collect::<String>());
        if skip >= n || p.measure("search.q.m", &cut, st).0 <= max {
            return cut;
        }
        skip += 1;
    }
}

pub enum Out {
    Stay,
    Closed,
    Launch(Box<Game>),
}

pub struct SearchView {
    open: bool,
    query: TextField,
    seq: u64,
    hits: Vec<(Game, u32)>,
    waiting: bool,
    cur: usize,
    top: usize,
    appear: Spring,
    out: crate::ui::paint::FadeOut,
    close_f: bool,
}

impl Default for SearchView {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchView {
    pub fn new() -> Self {
        Self { open: false, query: TextField::new(80), seq: 0, hits: Vec::new(), waiting: false, cur: 0, top: 0, appear: Spring::expand(0.0), out: Default::default(), close_f: false }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Foco atual, para o som de mover.
    pub fn focus_key(&self) -> u64 {
        super::focus_hash(&[self.cur])
    }

    /// A busca sempre recebe o teclado enquanto aberta.
    pub fn wants_text(&self) -> bool {
        self.open
    }

    pub fn open(&mut self) {
        self.open = true;
        // Cada busca começa vazia.
        self.query = TextField::new(80);
        self.seq += 1;
        self.hits.clear();
        self.waiting = false;
        self.close_f = false;
        self.out.cancel();
        self.appear.snap(0.0);
        self.appear.set_target(1.0);
        self.cur = 0;
        self.top = 0;
    }

    pub fn animating(&mut self, dt: f32) -> bool {
        if self.open {
            self.appear.step(dt)
        } else {
            self.out.step(dt)
        }
    }

    fn changed(&mut self, svc: &LibraryService) {
        self.seq += 1;
        self.cur = 0;
        self.top = 0;
        if self.query.is_empty() {
            self.hits.clear();
            self.waiting = false;
        } else {
            self.waiting = true;
            svc.send(Cmd::Search { seq: self.seq, query: self.query.text.clone() });
        }
    }

    pub fn on_reply(&mut self, r: &Reply, svc: &LibraryService) {
        match r {
            Reply::Search { seq, hits } if *seq == self.seq => {
                self.hits = hits.clone();
                self.waiting = false;
            }
            // Biblioteca mudou (scan terminou, jogo adicionado): refaz a busca aberta.
            Reply::Games { .. } if self.open && !self.query.is_empty() => {
                let keep = self.cur;
                self.changed(svc);
                self.cur = keep;
            }
            _ => {}
        }
    }

    pub fn char_in(&mut self, c: char, hwnd: isize, svc: &LibraryService) {
        let changed = if c == '\u{16}' { dialogs::clipboard_text(hwnd).is_some_and(|t| self.query.paste(&t)) } else { self.query.push(c) };
        if changed {
            self.changed(svc);
        }
    }

    pub fn backspace(&mut self, word: bool, svc: &LibraryService) {
        let changed = if word { self.query.delete_word() } else { self.query.backspace() };
        if changed {
            self.changed(svc);
        }
    }

    pub fn nav(&mut self, a: NavAction) -> Out {
        if !self.open {
            return Out::Closed;
        }
        let n = self.hits.len();
        if self.close_f {
            match a {
                NavAction::Confirm | NavAction::Back => {
                    self.close_f = false;
                    self.open = false;
                    self.out.start();
                    return Out::Closed;
                }
                NavAction::Move(Direction::Down) => self.close_f = false,
                _ => {}
            }
            return Out::Stay;
        }
        if a == NavAction::Move(Direction::Up) && self.cur == 0 {
            self.close_f = true;
            return Out::Stay;
        }
        match a {
            NavAction::Back => {
                self.open = false;
                self.out.start();
                return Out::Closed;
            }
            NavAction::Move(Direction::Up) => self.cur = self.cur.saturating_sub(1),
            NavAction::Move(Direction::Down) => self.cur = (self.cur + 1).min(n.saturating_sub(1)),
            NavAction::PagePrev => self.cur = self.cur.saturating_sub(6),
            NavAction::PageNext => self.cur = (self.cur + 6).min(n.saturating_sub(1)),
            NavAction::Confirm => {
                if let Some((g, _)) = self.hits.get(self.cur) {
                    self.open = false;
                    self.out.start();
                    return Out::Launch(Box::new(g.clone()));
                }
            }
            _ => {}
        }
        Out::Stay
    }

    /// Mouse/toque numa linha (`1000 + índice`) ou no botão de fechar.
    pub fn click(&mut self, id: u32, act: bool) -> Out {
        match id {
            HOT_BACK if act => return self.nav(NavAction::Back),
            1000.. => {
                let i = (id - 1000) as usize;
                if i < self.hits.len() {
                    let again = i == self.cur;
                    self.cur = i;
                    if act && again {
                        return self.nav(NavAction::Confirm);
                    }
                }
            }
            _ => {}
        }
        Out::Stay
    }

    /// Jogo em foco na lista (para o "Editar jogo" abrir dali).
    pub fn focused(&self) -> Option<&Game> {
        self.hits.get(self.cur).map(|(g, _)| g)
    }

    /// `veil`: quanto o popup Editar já cobre a busca (1 = some por inteiro, sem borda dupla).
    pub fn draw(&mut self, p: &mut Painter, z: u32, veil: f32) {
        if !self.open && !self.out.active() {
            return;
        }
        let s = p.s;
        let (w, h) = (p.w(), p.h());
        let k = if self.open { self.appear.value.clamp(0.0, 1.0) } else { self.out.level() };
        p.scrim(z, k, 0.45);
        if veil > 0.99 {
            return;
        }
        p.set_opacity(k * (1.0 - veil));
        crate::ui::paint::set_close_focus(self.close_f);
        p.close_button(z + 30, Rect::new(w - 48.0 * s - 52.0 * s, 64.0 * s, 52.0 * s, 52.0 * s), ic::CLOSE);
        // Sobra dos dois lados para o X não cair em cima do campo.
        let cw = (980.0 * s).min(w - 232.0 * s);
        let x = (w - cw) * 0.5;
        let y0 = 64.0 * s - (1.0 - k) * 20.0 * s;
        let f = Rect::new(x, y0, cw, 68.0 * s);
        // Placa escura de vidro atrás de tudo: texto legível sobre qualquer fundo.
        p.glass_alpha(z, Rect::new(x - 28.0 * s, y0 - 22.0 * s, cw + 56.0 * s, h - y0 - 10.0 * s), 30.0 * s, 0.84);
        p.glass(z + 1, f, 20.0 * s);
        p.icon(z + 3, "search.i", ic::SEARCH, 22.0 * s, TEXT2, f.x + 30.0 * s, f.y + f.h * 0.5);
        let inner = Rect::new(f.x, f.y, f.w, f.h);
        draw_field(p, z + 1, "search.f", Rect::new(inner.x + 0.0, inner.y, inner.w, inner.h), "", "", false);
        // Texto deslocado para caber o ícone.
        let shown = if self.query.text.is_empty() { "Buscar jogos, plataformas, lojas…" } else { self.query.text.as_str() };
        let color = if self.query.text.is_empty() { TEXT3 } else { TEXT };
        // Texto maior que o campo: aparece o final, onde se está digitando.
        let shown = tail(p, shown, Txt::new(22.0 * s, 500, color), f.w - 58.0 * s - 28.0 * s);
        let (tw, th) = p.mid(z + 3, "search.q", &shown, Txt::new(22.0 * s, 500, color), f.x + 58.0 * s, f.y + f.h * 0.5);
        let cx = if self.query.text.is_empty() { f.x + 58.0 * s } else { f.x + 60.0 * s + tw };
        if self.query.sel && !self.query.text.is_empty() {
            p.rect(z + 2, Rect::new(f.x + 56.0 * s, f.y + 16.0 * s, tw + 6.0 * s, th.max(30.0 * s) + 4.0 * s), 6.0 * s, [0.35, 0.55, 1.0, 0.45]);
        }
        p.rect(z + 4, Rect::new(cx, f.y + 18.0 * s, 2.0 * s, th.max(30.0 * s)), 1.0 * s, white(1.0));
        p.focus_ring(z + 2, f, 16.0 * s);

        let list = Rect::new(x, f.bottom() + 24.0 * s, cw, h - f.bottom() - 24.0 * s - 64.0 * s);
        // As dicas, o aviso e os resultados trocam em fade: o que sai ainda é desenhado.
        let tips = super::fx::on("search.tips", self.query.is_empty());
        if tips > 0.01 {
            let outer = p.opacity;
            p.set_opacity(outer * tips);
            p.cap(z + 1, "search.tips.cap", "Dá para buscar assim", list.x + 6.0 * s, list.y);
            for (i, (ex, what)) in TIPS.iter().enumerate() {
                let y = list.y + 34.0 * s + i as f32 * 52.0 * s;
                p.text(z + 1, &format!("search.tip.{i}.e"), ex, Txt::new(18.0 * s, 600, TEXT), list.x + 6.0 * s, y);
                p.text(z + 1, &format!("search.tip.{i}.d"), what, Txt::new(15.0 * s, 500, TEXT2), list.x + 360.0 * s, y + 2.0 * s);
            }
            p.set_opacity(outer);
        }
        let msg = if self.waiting { "Buscando…" } else { "Nenhum jogo com esse nome. Tente parte do nome ou uma sigla." };
        let none = !self.query.is_empty() && self.hits.is_empty();
        if let Some((t, a)) = super::fx::linger("search.none", none.then_some(msg)) {
            p.text(z + 1, "search.none", &t, Txt::new(17.0 * s, 500, super::fx::fade(TEXT2, a)), list.x + 6.0 * s, list.y);
        }
        if !self.query.is_empty() && !self.hits.is_empty() {
            let count = format!("{} {}", self.hits.len(), if self.hits.len() == 1 { "jogo" } else { "jogos" });
            p.cap(z + 1, "search.count", &count, list.x + 6.0 * s, list.y);
            let row_h = 84.0 * s;
            let gap = 6.0 * s;
            let area = Rect::new(list.x, list.y + 30.0 * s, list.w, list.h - 30.0 * s);
            let visible = ((area.h / (row_h + gap)).floor() as usize).max(1);
            if self.cur < self.top {
                self.top = self.cur;
            } else if self.cur >= self.top + visible {
                self.top = self.cur + 1 - visible;
            }
            for (slot, i) in (self.top..self.hits.len().min(self.top + visible)).enumerate() {
                let (g, _) = &self.hits[i];
                let b = Rect::new(area.x, area.y + slot as f32 * (row_h + gap), area.w, row_h);
                let on = i == self.cur;
                p.hot(z + 5, b, 1000 + i as u32);
                let t = fx::on(("search.row", i), on);
                if t < 1.0 {
                    p.glass(z + 1, b, 20.0 * s);
                }
                if t > 0.0 {
                    p.rect(z + 1, b, 20.0 * s, white(t));
                }
                if on {
                    p.mark(b);
                }
                let th = Rect::new(b.x + 10.0 * s, b.y + 10.0 * s, (row_h - 20.0 * s) * 16.0 / 9.0, row_h - 20.0 * s);
                p.rect(z + 2, th, 12.0 * s, white(0.06));
                if !draw_picture(p, z + 3, g, th, 12.0 * s) {
                    p.icon(z + 3, &format!("search.r.{slot}.ph"), ic::GAME, 22.0 * s, TEXT3, th.x + th.w * 0.5, th.y + th.h * 0.5);
                }
                let fg = fx::mix(TEXT, BLACK, t);
                let sub = fx::mix(TEXT2, gray(0.0, 0.7), t);
                p.text(z + 2, &format!("search.r.{slot}.t"), &ellipsize(&g.title, 56), Txt::new(19.0 * s, 600, fg), th.right() + 18.0 * s, b.y + 17.0 * s);
                let mut meta = if g.platform.key() == "pc" { g.source.label().to_string() } else { format!("{} · {}", g.platform.label(), g.source.label()) };
                if let Some(e) = &g.engine {
                    meta.push_str(" · ");
                    meta.push_str(e);
                }
                p.text(z + 2, &format!("search.r.{slot}.d"), &meta, Txt::new(14.0 * s, 500, sub), th.right() + 18.0 * s, b.y + 47.0 * s);
                let play = super::fx::on(("search.play", slot), on);
                if play > 0.01 {
                    let ink = super::fx::fade(BLACK, play);
                    p.mid(z + 2, &format!("search.r.{slot}.play"), &format!("{}  Jogar", prism_ui::input::hint(NavAction::Confirm)), Txt::new(14.0 * s, 700, ink).align(Align::End), b.right() - 22.0 * s, b.y + b.h * 0.5);
                }
            }
            super::add_menu::scrollbar(p, z + 2, area, self.top, visible, self.hits.len());
        }
        p.text(z + 1, "search.legend", &format!("↑↓ escolher    {} jogar    {} editar    {}{} fechar", prism_ui::input::hint(prism_ui::input::NavAction::Confirm), prism_ui::input::hint(prism_ui::input::NavAction::Options), if super::on_pad() { format!("{} teclado    ", prism_ui::input::hint(prism_ui::input::NavAction::Favorite)) } else { String::new() }, prism_ui::input::hint(prism_ui::input::NavAction::Back)), Txt::new(13.0 * s, 600, TEXT3), x + 6.0 * s, h - 58.0 * s);
    }
}
