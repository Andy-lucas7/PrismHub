//! Seção Consoles (como a do Android): cada console clássico agrupado por fabricante, com o logo
//! e a contagem de jogos. Por padrão só os que você tem; o último cartão mostra todos. Abrir um
//! console lista os jogos dele.

use prism_library::{Game, Platform};
use prism_ui::input::NavAction;
use prism_ui::motion::Spring;
use prism_ui::Direction;

use super::consoles;
use super::edit::draw_picture;
use super::paint::*;

const TOGGLE: u32 = 1999;
const CARD0: u32 = 2000;

fn catalog() -> Vec<(&'static str, Platform)> {
    use Platform::*;
    vec![
        ("Nintendo", Nes),
        ("Nintendo", Snes),
        ("Nintendo", N64),
        ("Nintendo", GameCube),
        ("Nintendo", Wii),
        ("Nintendo", WiiU),
        ("Nintendo", Switch),
        ("Nintendo", Gb),
        ("Nintendo", Gbc),
        ("Nintendo", Gba),
        ("Nintendo", Nds),
        ("Nintendo", N3ds),
        ("Sony", Ps1),
        ("Sony", Ps2),
        ("Sony", Ps3),
        ("Sony", Ps4),
        ("Sony", Psp),
        ("Sony", Vita),
        ("Sega", MasterSystem),
        ("Sega", Genesis),
        ("Sega", Saturn),
        ("Sega", Dreamcast),
        ("Microsoft", Xbox),
        ("Microsoft", Xbox360),
        ("Arcade", Arcade),
    ]
}

pub enum Out {
    Stay,
    Closed,
    Launch(Game),
}

#[derive(Clone)]
struct Item {
    maker: &'static str,
    platform: Platform,
    count: usize,
}

pub struct ConsolesView {
    open: bool,
    appear: Spring,
    games: Vec<Game>,
    items: Vec<Item>,
    show_all: bool,
    /// Foco nos cartões (o último, se existir, é o alternar).
    cur: usize,
    has_toggle: bool,
    /// Console aberto e a lista dos jogos dele.
    drill: Option<Platform>,
    list: Vec<Game>,
    lcur: usize,
    ltop: usize,
    scroll: Spring,
    rects: Vec<(f32, f32, f32, f32)>,
}

impl Default for ConsolesView {
    fn default() -> Self {
        Self::new()
    }
}

impl ConsolesView {
    pub fn new() -> Self {
        Self {
            open: false,
            appear: Spring::expand(0.0),
            games: Vec::new(),
            items: Vec::new(),
            show_all: false,
            cur: 0,
            has_toggle: false,
            drill: None,
            list: Vec::new(),
            lcur: 0,
            ltop: 0,
            scroll: Spring::carousel(0.0),
            rects: Vec::new(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, games: &[Game]) {
        self.open = true;
        self.games = games.to_vec();
        self.drill = None;
        self.cur = 0;
        self.scroll.snap(0.0);
        self.rebuild();
        self.appear.snap(0.0);
        self.appear.set_target(1.0);
    }

    pub fn animating(&mut self, dt: f32) -> bool {
        self.open && (self.appear.step(dt) | self.scroll.step(dt))
    }

    /// A biblioteca mudou com a tela aberta.
    pub fn set_games(&mut self, games: &[Game]) {
        if self.open {
            self.games = games.to_vec();
            self.rebuild();
            if let Some(p) = self.drill.clone() {
                self.open_console(p);
            }
        }
    }

    fn rebuild(&mut self) {
        let all: Vec<Item> = catalog()
            .into_iter()
            .map(|(maker, platform)| {
                let count = self.games.iter().filter(|g| g.platform == platform).count();
                Item { maker, platform, count }
            })
            .collect();
        let mine: Vec<Item> = all.iter().filter(|i| i.count > 0).cloned().collect();
        // Sem nenhum console (ou com todos), não há o que alternar.
        self.has_toggle = !mine.is_empty() && mine.len() != all.len();
        self.items = if mine.is_empty() || self.show_all { all } else { mine };
        let n = self.items.len() + usize::from(self.has_toggle);
        self.cur = self.cur.min(n.saturating_sub(1));
    }

    fn open_console(&mut self, p: Platform) {
        self.list = self.games.iter().filter(|g| g.platform == p).cloned().collect();
        self.lcur = self.lcur.min(self.list.len().saturating_sub(1));
        self.drill = Some(p);
    }

    pub fn focused(&self) -> Option<&Game> {
        self.drill.as_ref().and_then(|_| self.list.get(self.lcur))
    }

    fn activate(&mut self, i: usize) -> Out {
        if i == self.items.len() && self.has_toggle {
            self.show_all = !self.show_all;
            self.rebuild();
            return Out::Stay;
        }
        if let Some(it) = self.items.get(i).cloned() {
            self.lcur = 0;
            self.ltop = 0;
            self.open_console(it.platform);
        }
        Out::Stay
    }

    pub fn nav(&mut self, a: NavAction) -> Out {
        if !self.open {
            return Out::Closed;
        }
        if self.drill.is_some() {
            let n = self.list.len();
            match a {
                NavAction::Back => self.drill = None,
                NavAction::Move(Direction::Up) => self.lcur = self.lcur.saturating_sub(1),
                NavAction::Move(Direction::Down) => self.lcur = (self.lcur + 1).min(n.saturating_sub(1)),
                NavAction::PagePrev => self.lcur = self.lcur.saturating_sub(6),
                NavAction::PageNext => self.lcur = (self.lcur + 6).min(n.saturating_sub(1)),
                NavAction::Confirm => {
                    if let Some(g) = self.list.get(self.lcur) {
                        self.open = false;
                        return Out::Launch(g.clone());
                    }
                }
                _ => {}
            }
            return Out::Stay;
        }
        let n = self.items.len() + usize::from(self.has_toggle);
        match a {
            NavAction::Back => {
                self.open = false;
                return Out::Closed;
            }
            NavAction::Move(Direction::Left) => self.cur = self.cur.saturating_sub(1),
            NavAction::Move(Direction::Right) => self.cur = (self.cur + 1).min(n.saturating_sub(1)),
            NavAction::Move(d @ (Direction::Up | Direction::Down)) => {
                // Cartão mais próximo, em x, na linha de cima ou de baixo.
                if let Some(&(cx, cy, cw, _)) = self.rects.get(self.cur) {
                    let mid = cx + cw * 0.5;
                    let best = self
                        .rects
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| if d == Direction::Up { r.1 < cy - 1.0 } else { r.1 > cy + 1.0 })
                        .min_by(|(_, a), (_, b)| {
                            let da = ((a.1 - cy).abs(), (a.0 + a.2 * 0.5 - mid).abs());
                            let db = ((b.1 - cy).abs(), (b.0 + b.2 * 0.5 - mid).abs());
                            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                        });
                    if let Some((i, _)) = best {
                        self.cur = i;
                    }
                }
            }
            NavAction::Confirm => return self.activate(self.cur),
            _ => {}
        }
        Out::Stay
    }

    /// Mouse/toque: cartão (`2000 + i`), alternar, linha do console aberto (`1000 + i`) ou fechar.
    pub fn click(&mut self, id: u32, act: bool) -> Out {
        match id {
            HOT_BACK if act => return self.nav(NavAction::Back),
            1000..=1998 if self.drill.is_some() => {
                let i = (id - 1000) as usize;
                if i < self.list.len() {
                    let again = i == self.lcur;
                    self.lcur = i;
                    if act && again {
                        return self.nav(NavAction::Confirm);
                    }
                }
            }
            TOGGLE if act => return self.activate(self.items.len()),
            CARD0.. if self.drill.is_none() => {
                let i = (id - CARD0) as usize;
                if i < self.items.len() {
                    let again = i == self.cur;
                    self.cur = i;
                    if act && again {
                        return self.activate(i);
                    }
                    if act {
                        return self.activate(i);
                    }
                }
            }
            _ => {}
        }
        Out::Stay
    }

    pub fn draw(&mut self, p: &mut Painter, z: u32) {
        if !self.open {
            return;
        }
        let s = p.s;
        let (w, h) = (p.w(), p.h());
        let k = self.appear.value.clamp(0.0, 1.0);
        p.scrim(z, k, 0.5);
        p.close_button(z + 30, Rect::new(w - 48.0 * s - 52.0 * s, 48.0 * s, 52.0 * s, 52.0 * s), ic::CLOSE);
        let cw = (1100.0 * s).min(w - 96.0 * s);
        let x = (w - cw) * 0.5;
        let y0 = 52.0 * s - (1.0 - k) * 18.0 * s;
        p.glass_alpha(z, Rect::new(x - 28.0 * s, y0 - 18.0 * s, cw + 56.0 * s, h - y0 - 10.0 * s), 30.0 * s, 0.84);
        match self.drill.clone() {
            None => self.draw_overview(p, z + 2, x, y0, cw, h),
            Some(pl) => self.draw_console(p, z + 2, &pl, x, y0, cw, h),
        }
    }

    fn draw_overview(&mut self, p: &mut Painter, z: u32, x: f32, y0: f32, cw: f32, h: f32) {
        let s = p.s;
        p.text(z, "con.title", "Consoles", Txt::new(34.0 * s, 700, TEXT), x, y0);
        let sub = if self.show_all { "Todos os consoles clássicos" } else { "Os consoles que você tem emuladores ou jogos" };
        p.text(z, "con.sub", sub, Txt::new(15.0 * s, 500, TEXT2), x + 2.0 * s, y0 + 46.0 * s);
        let top = y0 + 86.0 * s;
        let bottom = h - 74.0 * s;
        let (tw, th, gap) = (190.0 * s, 112.0 * s, 14.0 * s);
        let cols = (((cw + gap) / (tw + gap)).floor() as usize).max(1);

        // Posições (sem rolagem): grupos por fabricante, cartões em linhas.
        let mut pos: Vec<(f32, f32)> = Vec::new();
        let mut labels: Vec<(&'static str, f32)> = Vec::new();
        let mut y = 0.0f32;
        let mut last = "";
        let mut col = 0usize;
        for it in &self.items {
            if it.maker != last {
                if col != 0 {
                    y += th + gap;
                }
                col = 0;
                if !last.is_empty() {
                    y += 14.0 * s;
                }
                labels.push((it.maker, y));
                y += 26.0 * s;
                last = it.maker;
            }
            pos.push((x + col as f32 * (tw + gap), y));
            col += 1;
            if col == cols {
                col = 0;
                y += th + gap;
            }
        }
        if self.has_toggle {
            if col == 0 && !self.items.is_empty() {
                // nova linha já aberta
            }
            if col == 0 && !last.is_empty() {
                y += 14.0 * s;
            } else if col != 0 {
                y += th + gap + 14.0 * s;
                col = 0;
            }
            pos.push((x, y));
        }
        // Rola para o foco ficar à vista.
        if let Some(&(_, fy)) = pos.get(self.cur) {
            let vis = bottom - top;
            let cur_off = self.scroll.target;
            if fy - cur_off < 0.0 {
                self.scroll.set_target((fy - 30.0 * s).max(0.0));
            } else if fy + th - cur_off > vis {
                self.scroll.set_target(fy + th - vis + 12.0 * s);
            }
        }
        let off = self.scroll.value;
        self.rects.clear();
        for &(ln, ly) in &labels {
            let yy = top + ly - off;
            if yy >= top - 2.0 && yy + 20.0 * s <= bottom {
                p.cap(z, &format!("con.mk.{ln}"), ln, x + 4.0 * s, yy);
            }
        }
        for (i, &(cx, cy)) in pos.iter().enumerate() {
            let r = Rect::new(cx, top + cy - off, tw, th);
            self.rects.push((r.x, cy, r.w, r.h));
            if r.y < top - 2.0 || r.bottom() > bottom + 2.0 {
                continue;
            }
            let on = i == self.cur;
            if i == self.items.len() && self.has_toggle {
                p.hot(z + 5, r, TOGGLE);
                p.rect_border(z, r, 20.0 * s, if on { white(1.0) } else { white(0.04) }, 1.5 * s, white(0.25));
                let fg = if on { BLACK } else { TEXT };
                let label = if self.show_all { "Só os meus" } else { "Mostrar todos" };
                p.text(z + 1, "con.toggle", label, Txt::new(17.0 * s, 700, fg).align(Align::Center), r.x + r.w * 0.5, r.y + r.h * 0.5 - 11.0 * s);
                continue;
            }
            let it = &self.items[i];
            p.hot(z + 5, r, CARD0 + i as u32);
            p.rect(z, r, 20.0 * s, if on { white(1.0) } else { white(0.07) });
            let key = it.platform.key().to_string();
            let lr = Rect::new(r.x + 18.0 * s, r.y + 14.0 * s, r.w - 36.0 * s, r.h - 54.0 * s);
            match consoles::logo(&key) {
                Some(path) => {
                    // Logo branco: sobre o cartão claro (foco) vira escuro.
                    p.image_contain(z + 1, &path, lr, if on { 0.0 } else { 1.0 });
                }
                None => {
                    p.text(z + 1, &format!("con.n.{i}"), it.platform.label(), Txt::new(18.0 * s, 700, if on { BLACK } else { TEXT }).align(Align::Center), r.x + r.w * 0.5, lr.y + lr.h * 0.5 - 12.0 * s);
                }
            }
            let sub = match it.count {
                0 => "Nenhum jogo".to_string(),
                1 => "1 jogo".to_string(),
                n => format!("{n} jogos"),
            };
            p.text(z + 1, &format!("con.c.{i}"), &sub, Txt::new(13.0 * s, 600, if on { gray(0.0, 0.7) } else { TEXT2 }).align(Align::Center), r.x + r.w * 0.5, r.bottom() - 28.0 * s);
            if on {
                p.focus_ring(z + 2, r, 20.0 * s);
            }
        }
        p.text(z, "con.legend", "↑↓←→ escolher    Enter abrir    Esc fechar", Txt::new(13.0 * s, 600, TEXT3), x + 4.0 * s, h - 46.0 * s);
    }

    fn draw_console(&mut self, p: &mut Painter, z: u32, pl: &Platform, x: f32, y0: f32, cw: f32, h: f32) {
        let s = p.s;
        let key = pl.key().to_string();
        if let Some(path) = consoles::logo(&key) {
            p.image_contain(z, &path, Rect::new(x, y0 - 4.0 * s, 150.0 * s, 54.0 * s), 1.0);
            p.text(z, "con.d.title", pl.label(), Txt::new(26.0 * s, 700, TEXT), x + 170.0 * s, y0 + 6.0 * s);
        } else {
            p.text(z, "con.d.title", pl.label(), Txt::new(34.0 * s, 700, TEXT), x, y0);
        }
        let list = Rect::new(x, y0 + 80.0 * s, cw, h - y0 - 80.0 * s - 70.0 * s);
        if self.list.is_empty() {
            p.text(z, "con.d.none", "Nenhum jogo deste console ainda. Ctrl+N adiciona jogos e emuladores.", Txt::new(17.0 * s, 500, TEXT2), list.x + 4.0 * s, list.y);
        } else {
            let row_h = 84.0 * s;
            let gap = 6.0 * s;
            let visible = ((list.h / (row_h + gap)).floor() as usize).max(1);
            if self.lcur < self.ltop {
                self.ltop = self.lcur;
            } else if self.lcur >= self.ltop + visible {
                self.ltop = self.lcur + 1 - visible;
            }
            for (slot, i) in (self.ltop..self.list.len().min(self.ltop + visible)).enumerate() {
                let g = &self.list[i];
                let b = Rect::new(list.x, list.y + slot as f32 * (row_h + gap), list.w, row_h);
                let on = i == self.lcur;
                p.hot(z + 5, b, 1000 + i as u32);
                if on {
                    p.rect(z, b, 20.0 * s, white(1.0));
                } else {
                    p.rect(z, b, 20.0 * s, white(0.06));
                }
                let th = Rect::new(b.x + 10.0 * s, b.y + 10.0 * s, (row_h - 20.0 * s) * 16.0 / 9.0, row_h - 20.0 * s);
                p.rect(z + 1, th, 12.0 * s, white(0.06));
                draw_picture(p, z + 2, g, th, 12.0 * s);
                let fg = if on { BLACK } else { TEXT };
                let sub = if on { gray(0.0, 0.7) } else { TEXT2 };
                p.text(z + 2, &format!("con.r.{slot}.t"), &ellipsize(&g.title, 56), Txt::new(19.0 * s, 600, fg), th.right() + 18.0 * s, b.y + 17.0 * s);
                p.text(z + 2, &format!("con.r.{slot}.d"), g.source.label(), Txt::new(14.0 * s, 500, sub), th.right() + 18.0 * s, b.y + 47.0 * s);
                if on {
                    p.text(z + 2, "con.play", "Enter  Jogar", Txt::new(14.0 * s, 700, BLACK).align(Align::End), b.right() - 22.0 * s, b.y + 32.0 * s);
                }
            }
        }
        p.text(z, "con.d.legend", "↑↓ escolher    Enter jogar    Esc volta", Txt::new(13.0 * s, 600, TEXT3), x + 4.0 * s, h - 46.0 * s);
    }
}
