//! Desenho da Home PC. A página e os widgets ficam na camada de trás; o que abre por cima vai na da
//! frente, e o vidro de lá desfoca a página de verdade.
//!
//! O foco nunca anda de um item para o outro: apaga num e acende no outro.

use std::path::Path;
use std::time::{Duration, Instant};

use nivra::Font;
use prism_ui::input::NavAction as N;
use prism_ui::Direction;

use super::layout::{self, AppRef, Item, Kind, Plate, Turn, Widget};
use super::weather;
use super::pen::{grow, lerp, lerp_r, stagger, white, At, Pen, HEAD, R};
use super::{folder_rect, live, panel, rect_of, walls, zoomed, Cell, Do, Mode, PcScreen, BRIGHT, ORIGIN, Q, SLIDER, TASKS, VOLUME};
use crate::screens::tv::paint::Painter;
use crate::system::playtime;
use crate::system::radios::RadioWhich;
use crate::ui::fx;

const BACK: u32 = 10;
const HELD: u32 = 40;
const TOP: u32 = 60;
/// Camadas da frente: abaixo das telas gerais do hub.
const SHEET: u32 = 300;
const LAUNCH: u32 = 700;
/// Daqui para cima, em `swaps`, o que é das folhas (amostras de widget e cidade): não é item da grade.
pub(super) const SHEET_IDS: u32 = u32::MAX - 63;
/// Um quadro do fundo animado a cada tanto.
const WALL_EVERY: Duration = Duration::from_millis(30);
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const DAYS: [&str; 7] = ["Domingo", "Segunda", "Terça", "Quarta", "Quinta", "Sexta", "Sábado"];
const MONTHS: [&str; 12] = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];

type Ctx<'a> = Pen<'a>;

fn head(size: f32, weight: u16) -> Font {
    Font::new(HEAD, size, weight)
}

fn mid(r: R) -> [f32; 2] {
    [r.x + r.w * 0.5, r.y + r.h * 0.5]
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

fn luma(c: &[f32]) -> f32 {
    c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11
}

/// Gradiente do azulejo de um app de cor `c`. O ícone nunca some nele: um claro não fica no branco,
/// um escuro não fica no grafite, e a cor do app vem mais funda que a do desenho.
fn tile_colors(plate: Plate, c: [f32; 3]) -> ([f32; 4], [f32; 4]) {
    let lum = luma(&c);
    let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    match plate {
        Plate::White if lo < 0.8 => return ([1.0; 4], [0.9, 0.91, 0.94, 1.0]),
        Plate::Tinted if lum >= 0.2 && hi - lo > 0.12 => {
            let at = |k: f32| [c[0] / hi * k, c[1] / hi * k, c[2] / hi * k, 1.0];
            return (at(0.66), at(0.4));
        }
        _ => {}
    }
    // Grafite com um toque da cor do ícone; um ícone escuro ganha um claro.
    let (a, b) = if lum < 0.2 { ([0.96, 0.96, 0.97], [0.8, 0.81, 0.85]) } else { ([0.25, 0.255, 0.29], [0.1, 0.105, 0.13]) };
    let t = if lum < 0.2 { 0.0 } else { 0.35 };
    let mix = |g: [f32; 3], k: f32| [lerp(g[0], c[0] * k, t), lerp(g[1], c[1] * k, t), lerp(g[2], c[2] * k, t), 1.0];
    (mix(a, 0.9), mix(b, 0.5))
}

impl Pen<'_> {
    /// Ícone do app no azulejo `r`.
    fn app(&mut self, app: &AppRef, r: R, radius: f32) {
        let icon = self.icons.as_mut().and_then(|i| i.get(&app.id)).map(|i| (i.path.clone(), i.color, i.full));
        let Some((path, color, full)) = icon else {
            self.gradient(r, radius, [0.3, 0.31, 0.35, 1.0], [0.14, 0.145, 0.17, 1.0], [0.0, 1.0]);
            let first: String = app.name.chars().take(1).flat_map(char::to_uppercase).collect();
            self.text(&first, head(r.w * 0.44, 600), r.x + r.w * 0.5, r.y + r.h * 0.5, At::Mid, white(0.9));
            return;
        };
        if !full && self.plate_of == Plate::Bare {
            self.cover(&path, r, 0.0, white(1.0));
            return;
        }
        if !full {
            let (a, b) = tile_colors(self.plate_of, color);
            self.gradient(r, radius, a, b, [0.0, 1.0]);
        }
        let at = if full { r } else { grow(r, -r.w * 0.17) };
        self.cover(&path, at, if full { radius } else { 0.0 }, white(1.0));
        self.stroke(r, radius, 1.5, white(0.14));
    }

    /// Botão de vidro sobre um painel: branco e texto preto quando ligado.
    fn chip(&mut self, r: R, radius: f32, on: f32) {
        self.rect(r, radius, white(lerp(0.11, 0.94, on)));
        self.stroke(r, radius, 1.5, white(0.12 * (1.0 - on)));
    }
}

fn on_color(on: f32) -> [f32; 4] {
    let v = 1.0 - on;
    [v, v, v, 1.0]
}

impl PcScreen {
    /// Quanto `c` está em foco (180 ms para acender e para apagar).
    fn lit(&self, m: Mode, c: Cell) -> f32 {
        let on = self.mode == m && self.focus[m as usize] == c && self.launch.is_none();
        fx::on(("pc", m, c), on)
    }

    /// Botão só com ícone: com o foco nele, o nome aparece depois de um tempo.
    fn name_tip(&self, c: &Pen, m: Mode, cell: Cell, r: R, label: &'static str) {
        let s = c.on_screen(r);
        let k = c.p.k;
        let hot = self.mode == m && self.focus[m as usize] == cell && self.launch.is_none();
        crate::ui::tip::offer(("pc", m, cell), hot, [s.x * k, s.y * k, s.w * k, s.h * k], label);
    }

    fn push(&self, c: Cell) -> f32 {
        1.0 - 0.06 * fx::on(("pc.tap", c), self.pressed.is_some_and(|p| p.0 == c && p.1.elapsed().as_secs_f32() < 0.12))
    }

    fn level(&self, m: Mode) -> f32 {
        self.level[m as usize].value
    }

    fn clock_font(&self) -> &'static str {
        layout::FONTS[self.lay.look.font.min(layout::FONTS.len() - 1)]
    }

    /// O que cobre a página inteira, de 0 a 1.
    fn deep(&self) -> f32 {
        let l = self.launch.as_ref().map_or(0.0, |l| l.grow.value);
        [Mode::Folder, Mode::Apps, Mode::Add, Mode::Pics, Mode::Quick, Mode::Deck, Mode::City].into_iter().map(|m| self.level(m)).fold(l, f32::max).clamp(0.0, 1.0)
    }

    /// A página e tudo o que fica nela.
    pub fn draw_back(&mut self, p: Painter<'_>) {
        let k = p.k;
        let mut c = Pen::new(p, BACK);
        c.icons = self.icons.take();
        c.milk = self.milk();
        c.plate_of = self.lay.look.plate;
        let (deep, look, edit) = (self.deep(), self.level(Mode::Look), self.edit.value);
        let page = self.slide.value;
        c.wall = (1.09 + 0.05 * deep, [(page - 4.0) * 16.0 / 1920.0, 0.0]);
        self.draw_wall(&mut c);

        let sc = 1.0 - 0.05 * deep - 0.045 * edit * (1.0 - look) - 0.36 * look;
        let zoom = self.zoom.value;
        let g = c.with([960.0, 540.0], sc, 0.0, [-316.0 * look, 0.0], 1.0, |p| p.on_screen(zoomed(R::new(ORIGIN[0], ORIGIN[1], 174.4, 170.4), zoom)));
        self.grid = g;
        c.with([960.0, 540.0], sc, 0.0, [-316.0 * look, 0.0], 1.0, |c| {
            if edit > 0.01 {
                c.zoomed(ORIGIN, zoom, self.lay.zoom(), |c| self.draw_slots(c, edit));
            }
            let count = self.lay.pages() + usize::from(self.held.is_some());
            for i in 0..count.max(self.page + 1) {
                let d = i as f32 - page;
                if d.abs() < 0.995 {
                    self.draw_page(c, i, d);
                }
            }
        });
        c.z = TOP;
        let bar = (1.0 - look * 2.0).clamp(0.0, 1.0) * (1.0 - 0.7 * deep);
        self.draw_top(&mut c, bar);
        self.draw_dots(&mut c, page, bar);
        self.draw_home_hints(&mut c, bar * (1.0 - deep * 2.0).clamp(0.0, 1.0));
        self.k = k;
        self.hits = std::mem::take(&mut c.hits);
        self.icons = c.icons.take();
    }

    fn draw_wall(&mut self, c: &mut Ctx) {
        let look = &self.lay.look;
        let covered = self.launch.as_ref().is_some_and(|l| l.grow.value > 0.98) || [Mode::Apps, Mode::Add, Mode::Pics, Mode::Quick, Mode::Deck, Mode::City].iter().any(|m| self.level(*m) > 0.6);
        let alive = walls::moves(look.wall) && look.animated && !fx::still() && !covered;
        let gone = self.wall_at.elapsed();
        if alive && gone >= WALL_EVERY {
            // Depois de uma pausa ele continua de onde parou, sem pulo.
            self.wall_t += gone.as_secs_f32().min(0.05);
            self.wall_at = Instant::now();
        }
        if alive {
            fx::slow_frame();
        }
        let layer = |wall: usize, photo: &Option<std::path::PathBuf>, alpha: f32| walls::Layer {
            wall: wall.min(walls::PHOTO),
            t: if walls::moves(wall) { walls::start(wall) + self.wall_t } else { 0.0 },
            alpha,
            photo: match wall {
                walls::PHOTO => photo.clone(),
                walls::DESKTOP => self.desktop.clone(),
                _ => None,
            },
        };
        let mut list = Vec::with_capacity(2);
        if let Some(o) = &self.old_wall {
            list.push(layer(o.wall, &o.photo, 1.0));
        }
        let mix = self.old_wall.as_ref().map_or(1.0, |o| o.mix.clamp(0.0, 1.0));
        list.push(layer(look.wall, &look.photo, mix * mix * (3.0 - 2.0 * mix)));
        if list != self.walls_drawn || self.wall_ready.is_none() {
            self.wobble = !self.wobble;
        }
        self.wall_ready = c.wall_frame(list.clone());
        self.walls_drawn = list;
        let full = c.full();
        match self.wall_ready {
            // A cena guardada não vê o conteúdo da textura mudar: o tom muda um nada junto.
            Some(r) => c.wallpaper(r.sharp, if self.wobble { 1.0 } else { 0.999_99 }),
            None => c.rect(full, 0.0, [0.05, 0.05, 0.07, 1.0]),
        }
        c.frost = self.wall_ready.map(|r| r.frost);
        // Topo e base um pouco mais escuros: hora, dicas e rótulos legíveis em qualquer fundo.
        c.gradient(R::new(full.x, full.y, full.w, 220.0), 0.0, [0.0, 0.0, 0.0, 0.26], [0.0; 4], [0.0, 1.0]);
        c.gradient(R::new(full.x, full.y + full.h - 260.0, full.w, 260.0), 0.0, [0.0; 4], [0.0, 0.0, 0.0, 0.34], [0.0, 1.0]);
    }

    fn draw_slots(&self, c: &mut Ctx, edit: f32) {
        c.z = BACK;
        let cols = self.lay.cols();
        for i in 0..cols * self.lay.rows() {
            let r = rect_of(i % cols, i / cols, 1, 1);
            c.stroke(grow(r, -4.0), 34.0, 2.0, white(0.1 * edit));
        }
        if let Some(h) = &self.held {
            if let Some(it) = h.undo.get(h.uid) {
                let r = rect_of(h.c, h.r, it.w, it.h);
                c.rect(r, 40.0, white(0.1 * edit));
                c.stroke(r, 40.0, 3.0, white(0.5 * edit));
            }
        }
    }

    fn draw_page(&mut self, c: &mut Ctx, page: usize, d: f32) {
        let a = d.abs();
        let turn = if self.held.is_some() { Turn::Slide } else { self.lay.look.turn };
        let wide = c.full().w;
        let (lag, still) = (d * 34.0, a < 0.001);
        match turn {
            _ if still => self.draw_items(c, page, 0.0, 1.0),
            Turn::Slide => c.with([960.0, 540.0], 1.0, 0.0, [d * wide, 0.0], 1.0, |c| self.draw_items(c, page, lag, 1.0)),
            Turn::Fade => c.with([960.0, 540.0], 1.0 - 0.05 * a, 0.0, [0.0; 2], 1.0 - a * 1.7, |c| self.draw_items(c, page, 0.0, 1.0)),
            Turn::Depth => c.with([960.0, 540.0], if d < 0.0 { 1.0 + 0.45 * a } else { 1.0 - 0.3 * a }, 0.0, [0.0; 2], 1.0 - a * 1.5, |c| self.draw_items(c, page, 0.0, 1.0)),
            Turn::Cube => {
                let full = c.full();
                let hinge = if d < 0.0 { full.x + full.w } else { full.x };
                // O gato não entra em perspectiva: sai antes de o giro aparecer nele.
                let cat = 1.0 - a * 4.0;
                c.face(hinge, d * wide, d * 1.08, 1.25 - a, |c| self.draw_items(c, page, 0.0, cat));
            }
        }
    }

    fn draw_items(&mut self, c: &mut Ctx, page: usize, lag: f32, cat: f32) {
        let (zoom, ink) = (self.zoom.value, self.lay.zoom());
        c.zoomed(ORIGIN, zoom, ink, |c| self.draw_grid(c, page, lag, cat));
    }

    fn draw_grid(&mut self, c: &mut Ctx, page: usize, lag: f32, cat: f32) {
        let held = self.held.as_ref().map(|h| (h.uid, h.into));
        let live = page == self.page && self.mode == Mode::Home;
        let mut list: Vec<Item> = self.lay.items.iter().filter(|i| i.page == page).cloned().collect();
        // O que está na mão passa por cima dos outros.
        list.sort_by_key(|i| held.is_some_and(|h| h.0 == i.uid));
        let edit = self.edit.value * if fx::still() { 0.0 } else { 1.0 };
        for it in list {
            let Some(pos) = self.pos.get(&it.uid) else { continue };
            let [x, y, w, h, born] = std::array::from_fn(|i| pos[i].value);
            let r = R::new(x + lag * (it.c as f32 + it.w as f32 * 0.5 - self.lay.cols() as f32 * 0.5) * 0.45, y, w.max(8.0), h.max(8.0));
            let cell = Cell::Item(it.uid);
            if live {
                c.hits.push((c.on_screen(r), cell));
            }
            let mine = held.is_some_and(|h| h.0 == it.uid);
            let up = fx::on(("pc.held", it.uid), mine);
            let f = self.lit(Mode::Home, cell).max(up);
            let goal = fx::on(("pc.into", it.uid), held.is_some_and(|h| h.1 == Some(it.uid)));
            // Em cima de outro ícone ele fica de lado: dá para ver com quem vai se juntar.
            let aside = fx::on(("pc.aside", it.uid), mine && held.is_some_and(|h| h.1.is_some()));
            let size = match it.kind {
                Kind::Widget(Widget::Clock | Widget::Cat) => 0.04,
                Kind::Widget(_) => 0.02,
                _ => 0.12,
            };
            let sc = (1.0 + size * f + 0.08 * up - 0.18 * goal) * self.push(cell) * lerp(0.6, 1.0, born);
            let rot = ((self.beat * 6.5 + it.uid as f32 * 1.7).sin() * 0.006 * edit) * (1.0 - up);
            c.z = if mine { HELD } else { BACK };
            let pivot = if it.is_icon() { [r.x + r.w * 0.5, r.y + 58.0] } else { mid(r) };
            c.with(pivot, sc, rot, [26.0 * aside, -22.0 * aside], born, |c| match &it.kind {
                Kind::App(a) => self.draw_app(c, a, r, f),
                Kind::Folder { name, apps } => self.draw_folder_icon(c, name, apps, r, f, goal),
                Kind::Widget(w) => {
                    let full = rect_of(it.c, it.r, it.w, it.h);
                    self.drawing.set(it.uid);
                    self.draw_widget(c, *w, r, [full.w, full.h], f, self.grab == Some(it.uid), cat);
                }
            });
        }
    }

    fn draw_app(&self, c: &mut Ctx, a: &AppRef, r: R, f: f32) {
        let t = R::new(r.x + r.w * 0.5 - 52.0, r.y + 6.0, 104.0, 104.0);
        // Só o ícone: a sombra de um quadrado denunciaria um azulejo que não existe.
        if c.plate_of != Plate::Bare || c.icons.as_mut().and_then(|i| i.get(&a.id)).is_none_or(|i| i.full) {
            c.shadow(t, 30.0, 24.0 + 12.0 * f, 10.0 + 6.0 * f, 0.26 + 0.1 * f);
        }
        c.app(a, t, 30.0);
        c.ring(grow(t, 7.0), 36.0, f);
        self.draw_label(c, &a.name, r, f);
    }

    fn draw_label(&self, c: &mut Ctx, s: &str, r: R, f: f32) {
        let font = head(22.0, 500);
        let name = c.fit(s, font, 166.0);
        c.label(&name, font, r.x + r.w * 0.5, r.y + 136.0 + 4.0 * f, At::Mid, 0.88 + 0.12 * f);
    }

    fn draw_folder_icon(&self, c: &mut Ctx, name: &str, apps: &[AppRef], r: R, f: f32, goal: f32) {
        let t = grow(R::new(r.x + r.w * 0.5 - 52.0, r.y + 6.0, 104.0, 104.0), 8.0 * goal);
        c.tile(t, 30.0);
        for (i, a) in apps.iter().take(4).enumerate() {
            c.app(a, R::new(t.x + 14.0 + (i % 2) as f32 * 41.0, t.y + 14.0 + (i / 2) as f32 * 41.0, 35.0, 35.0), 10.0);
        }
        c.ring(grow(t, 7.0), 36.0, f);
        self.draw_label(c, name, r, f);
    }

    // ───────────────────────── Topo ─────────────────────────

    fn draw_top(&mut self, c: &mut Ctx, a: f32) {
        let edit = self.edit.value.clamp(0.0, 1.0);
        let live = self.mode == Mode::Home && !self.editing;
        c.with([960.0, 70.0], 1.0, 0.0, [0.0, -24.0 * edit], a * (1.0 - edit), |c| {
            let cat = R::new(96.0, 38.0, 64.0, 64.0);
            let console = R::new(176.0, 38.0, 64.0, 64.0);
            if live {
                c.hits.push((c.on_screen(cat), Cell::Cat));
                c.hits.push((c.on_screen(console), Cell::Console));
                c.hits.push((c.on_screen(TASKS), Cell::Tasks));
            }
            let f = self.lit(Mode::Home, Cell::Cat);
            c.tile(cat, 32.0);
            c.ring(grow(cat, 7.0), 39.0, f);
            self.draw_mark(c, cat);
            c.tile(TASKS, 32.0);
            c.glyph('\u{E7C4}', 28.0, mid(TASKS), white(1.0));
            c.ring(grow(TASKS, 7.0), 39.0, self.lit(Mode::Home, Cell::Tasks));

            // Console: o par do botão PC de lá, com o mesmo vidro e o mesmo foco.
            c.z = TOP;
            let f = self.lit(Mode::Home, Cell::Console);
            c.tile(console, 32.0);
            c.rect(console, 32.0, white(f));
            c.glyph('\u{E7FC}', 28.0, mid(console), on_color(f));

            for (cell, r, label) in [(Cell::Cat, cat, "Painel rápido"), (Cell::Console, console, "Modo console"), (Cell::Tasks, TASKS, "Apps abertos")] {
                self.name_tip(c, Mode::Home, cell, r, label);
            }

            // A hora só aparece aqui quando a página não tem um relógio.
            let has = self.lay.items.iter().any(|i| i.page == self.page && matches!(i.kind, Kind::Widget(Widget::Clock | Widget::Cat)));
            let show = fx::on("pc.time", !has);
            let w = c.measure(&self.clock[0], head(26.0, 600))[0];
            c.label(&self.clock[0], head(26.0, 600), 1824.0, 70.0, At::Right, show);
            let x = 1824.0 - (w + 22.0) * show - 30.0;
            self.draw_net(c, x);
            let s = c.px(x, 70.0);
            self.status_at = (s[0], s[1], c.p.k);
        });
        if edit > 0.01 {
            c.fade(a * edit, |p| {
                p.label("Editar página", head(34.0, 600), 960.0, 70.0, At::Mid, 1.0);
            });
        }
    }

    fn draw_net(&self, c: &mut Ctx, x: f32) {
        let o = c.on_screen(R::new(x, 60.0, 30.0, 22.0));
        let z = c.z;
        crate::screens::status::network_icon(&mut c.p, z, o, &self.dev, 1.36, white(1.0));
    }

    fn draw_mark(&self, c: &mut Ctx, r: R) {
        let at = c.px(r.x + r.w * 0.5, r.y + r.h * 0.5);
        let h = r.h * 0.62 * c.scale() * c.p.k;
        crate::ui::mark::set_rect(at[0], at[1], r.h * 0.5 * c.p.k);
        if let Some(a) = crate::screens::tv::MARK.get() {
            let pose = crate::ui::mark::pose(c.p.opacity);
            let z = c.z + 1;
            a.draw(c.p.canvas_at(z), z, prism_cat::CatPlacement::centered(at, h), &pose);
        }
    }

    fn draw_dots(&self, c: &mut Ctx, page: f32, a: f32) {
        let n = self.lay.pages();
        if n < 2 {
            return;
        }
        c.fade(a, |p| {
            for i in 0..n {
                let on = (1.0 - (i as f32 - page).abs()).clamp(0.0, 1.0);
                p.circle([102.0 + i as f32 * 28.0, 1028.0], 5.0 + 2.5 * on, white(0.4 + 0.6 * on));
            }
        });
    }

    fn draw_home_hints(&self, c: &mut Ctx, a: f32) {
        let held = fx::on("pc.h.held", self.held.is_some());
        let edit = fx::on("pc.h.edit", self.editing && self.held.is_none());
        let home = fx::on("pc.h.home", !self.editing && self.grab.is_none());
        let grab = fx::on("pc.h.grab", self.grab.is_some());
        if home > 0.01 {
            let open = if self.bar_of(self.focus[0]).is_some() { "Ajustar" } else { "Abrir" };
            c.hints(&[(&[N::Confirm], open), (&[N::Options], "Todos os apps"), (&[N::Dismiss], "Buscar"), (&[N::Favorite], "Editar"), (&[N::TabPrev, N::TabNext], "Páginas"), (&[N::Start], "Aparência")], a * home);
        }
        if edit > 0.01 {
            c.hints(&[(&[N::Confirm], "Pegar"), (&[N::TabPrev, N::TabNext], "Tamanho"), (&[N::Options], "Adicionar widget"), (&[N::Start], "Opções"), (&[N::Favorite], "Concluir")], a * edit);
        }
        if held > 0.01 {
            let into = self.held.as_ref().is_some_and(|h| h.into.is_some());
            if into {
                c.hints(&[(&[N::Confirm], "Juntar na pasta"), (&[N::Options], "Só trocar de lugar"), (&[N::Back], "Desfazer")], a * held);
            } else {
                c.hints(&[(&[N::Confirm], "Soltar"), (&[N::TabPrev, N::TabNext], "Outra página"), (&[N::Back], "Desfazer")], a * held);
            }
        }
        if grab > 0.01 {
            let what = match self.grab.and_then(|u| self.bar_of(Cell::Item(u))) {
                Some(BRIGHT) => "Brilho",
                Some(_) => "Volume",
                None => "Música",
            };
            c.hints(&[(&[N::Move(Direction::Up)], what), (&[N::Back], "Pronto")], a * grab);
        }
    }

    // ───────────────────────── Widgets ─────────────────────────

    /// Texto de widget: quando muda, o antigo sobe e some e o novo chega por baixo.
    #[allow(clippy::too_many_arguments)]
    fn turning(&self, p: &mut Pen, key: (u8, u8), s: &str, font: Font, x: f32, y: f32, at: At, color: [f32; 4]) {
        // O sinal na frente faz o texto vazio também ser um conteúdo.
        let mut swaps = self.swaps.borrow_mut();
        let mut first = true;
        let parts: Vec<_> = swaps.entry((self.drawing.get(), key)).or_default().show(&format!("={s}")).collect();
        let n = parts.len();
        for part in parts {
            let leaving = first && n > 1;
            first = false;
            let dy = (1.0 - part.a) * font.size * 0.35 * if leaving { -1.0 } else { 1.0 };
            let mut ink = color;
            ink[3] *= part.a;
            p.text(&part.id[1..], font, x, y + dy, at, ink);
        }
    }

    /// Símbolo que troca com a mesma transição dos textos.
    fn turning_glyph(&self, p: &mut Pen, key: (u8, u8), g: char, size: f32, c: [f32; 2], color: [f32; 4]) {
        let mut b = [0u8; 4];
        self.turning(p, key, g.encode_utf8(&mut b), Font::new(crate::ui::paint::icon_font(), size, 400), c[0], c[1], At::Mid, color);
    }

    /// Imagem de widget: a nova aparece por cima da antiga. `true` = há imagem na tela.
    fn turning_cover(&self, p: &mut Pen, key: (u8, u8), path: Option<&Path>, r: R, radius: f32) -> bool {
        let id = format!("={}", path.and_then(Path::to_str).unwrap_or_default());
        let parts: Vec<_> = self.swaps.borrow_mut().entry((self.drawing.get(), key)).or_default().show(&id).collect();
        let n = parts.len();
        let mut drawn = false;
        for (i, part) in parts.into_iter().enumerate() {
            if part.id.len() > 1 {
                // A antiga fica inteira por baixo de uma nova, para o fundo não aparecer no meio.
                let under = i == 0 && n > 1 && path.is_some();
                drawn |= p.cover(Path::new(&part.id[1..]), r, radius, white(if under { 1.0 } else { part.a }));
            }
        }
        drawn
    }

    /// Widget `w` em `r`. O conteúdo é composto no tamanho final `size` e só escala na passagem.
    fn draw_widget(&self, c: &mut Ctx, w: Widget, r: R, size: [f32; 2], f: f32, grab: bool, cat: f32) {
        // O relógio e o gato ficam soltos sobre o fundo, sem painel.
        let loose = matches!(w, Widget::Clock | Widget::Cat);
        if !loose {
            c.tile(r, 44.0);
        }
        let sc = (r.w / size[0]).min(r.h / size[1]);
        let q = R::new(r.x + (r.w - size[0]) * 0.5, r.y + (r.h - size[1]) * 0.5, size[0], size[1]);
        c.with(mid(r), sc, 0.0, [0.0; 2], 1.0, |p| match w {
            Widget::Clock => self.w_clock(p, q),
            Widget::Cat => self.w_cat(p, q, cat),
            Widget::Music => self.w_music(p, q, grab),
            Widget::Calendar => self.w_calendar(p, q),
            _ => self.w_body(p, w, q),
        });
        let on = fx::on(("pc.grab", w), grab);
        c.z += 8;
        if loose {
            // Um contorno viraria o painel que eles não têm: o foco é um traço embaixo.
            c.rect(R::new(r.x + 8.0, r.y + r.h + 1.0, 96.0, 8.0), 4.0, white(f));
        } else {
            c.ring(grow(r, 7.0), 51.0, f);
        }
        if on > 0.01 {
            c.stroke(grow(r, 14.0), 58.0, 3.0, white(0.45 * on));
        }
        c.z -= 8;
    }

    /// Os widgets que não dependem do foco nem das setas.
    fn w_body(&self, p: &mut Pen, w: Widget, r: R) {
        match w {
            Widget::Clock => self.w_clock(p, r),
            Widget::Cat => self.w_cat(p, r, 1.0),
            Widget::Music => self.w_music(p, r, false),
            Widget::Calendar => self.w_calendar(p, r),
            Widget::Volume => self.w_level(p, r, VOLUME),
            Widget::Bright => self.w_level(p, r, BRIGHT),
            Widget::Output => self.w_output(p, r),
            Widget::Played => self.w_played(p, r),
            Widget::LastGame => self.w_game(p, r),
            Widget::Pad => self.w_pad(p, r),
            Widget::System => self.w_system(p, r),
            Widget::Photo => self.w_photo(p, r),
            Widget::Weather => self.w_weather(p, r),
            Widget::Disk => self.w_disk(p, r),
            Widget::Net => self.w_net(p, r),
        }
    }

    /// A hora; na virada do minuto só os dígitos que mudaram trocam.
    fn time(&self, p: &mut Pen, font: Font, x: f32, y: f32, at: At) {
        let (new, old) = (&self.clock[0], &self.clock[1]);
        let t = self.tick.value.clamp(0.0, 1.0);
        let (mut w, mut buf) = (Vec::with_capacity(5), [0u8; 4]);
        for ch in new.chars() {
            w.push(p.measure(ch.encode_utf8(&mut buf), font)[0]);
        }
        let total: f32 = w.iter().sum();
        let mut x = match at {
            At::Left => x,
            At::Mid => x - total * 0.5,
            At::Right => x - total,
        };
        let mut before = old.chars();
        for (ch, w) in new.chars().zip(w) {
            let was = before.next().unwrap_or(ch);
            let c = x + w * 0.5;
            if was == ch || t >= 1.0 {
                p.text(ch.encode_utf8(&mut buf), font, c, y, At::Mid, white(1.0));
            } else {
                p.text(was.encode_utf8(&mut buf), font, c, y - font.size * 0.3 * t, At::Mid, white((1.0 - t * 1.6).max(0.0)));
                p.text(ch.encode_utf8(&mut buf), font, c, y + font.size * 0.3 * (1.0 - t), At::Mid, white((t * 1.6 - 0.6).max(0.0)));
            }
            x += w;
        }
    }

    fn date(&self) -> String {
        let [d, day, m] = self.day;
        format!("{}, {day} de {}", DAYS[usize::from(d.min(6))], MONTHS[usize::from(m.clamp(1, 12)) - 1])
    }

    fn w_clock(&self, p: &mut Pen, r: R) {
        let with_date = r.h > 180.0;
        // Largura dos cinco sinais na fonte: a hora vai de ponta a ponta do widget.
        let one = Font::new(self.clock_font(), 100.0, 600);
        let wide = p.measure("00:00", one)[0].max(1.0);
        let size = ((r.w - 12.0) * 100.0 / wide).min(r.h * if with_date { 0.82 } else { 1.05 }).round();
        let f = head((r.w * 0.058).clamp(20.0, 40.0).round(), 500);
        let y = r.y + r.h * 0.5 + if with_date { f.size * 0.62 } else { 0.0 };
        // Sem painel, só um escurecido largo e sem borda segura a leitura num fundo claro.
        p.shadow(grow(r, -r.h * 0.2), r.h * 0.3, r.h * 0.5, 0.0, 0.2);
        if with_date {
            let s = p.fit(&self.date(), f, r.w);
            let at = y - size * 0.5 - f.size * 0.42;
            self.turning(p, (0, 0), &s, f, r.x + 6.0, at + 2.0, At::Left, [0.0, 0.0, 0.0, 0.41]);
            self.turning(p, (0, 1), &s, f, r.x + 6.0, at, At::Left, white(0.92));
        }
        self.time(p, Font::new(self.clock_font(), size, 600), r.x + 2.0, y, At::Left);
    }

    /// O gato marca a hora com os olhos: a pupila da esquerda aponta a hora e a da direita, os
    /// minutos. A hora escrita fica embaixo, à esquerda.
    fn w_cat(&self, p: &mut Pen, r: R, a: f32) {
        let a = a.clamp(0.0, 1.0);
        let c = [r.x + r.w * 0.5, r.y + r.h * 0.45];
        let h = r.h.min(r.w) * 0.84;
        let z = p.z;
        if let Some(cat) = crate::screens::tv::MARK.get() {
            let mut pose = prism_cat::Cat::new(prism_cat::CatMode::Hero).pose();
            pose.opacity = p.p.opacity * a;
            // Os olhos dele dão lugar aos do relógio.
            pose.eye_left = pose.eye_left.then_local(prism_cat::motion::Affine::scale(0.0));
            pose.eye_right = pose.eye_right.then_local(prism_cat::motion::Affine::scale(0.0));
            let (at, px) = (p.px(c[0], c[1]), h * p.scale() * p.p.k);
            cat.draw(p.p.canvas_at(z), z, prism_cat::CatPlacement::centered(at, px), &pose);
        }
        p.z = z + 6;
        let u = h / 100.0;
        let eye = |x: f32, y: f32| [c[0] + (x - 50.0) * u, c[1] + (y - 50.0) * u];
        let turn = std::f32::consts::TAU;
        let (hour, minute) = (f32::from(self.hands[0] % 12), f32::from(self.hands[1]));
        p.fade(a, |p| {
            for (x, share, dot) in [(32.0, (hour + minute / 60.0) / 12.0, 5.5), (68.0, minute / 60.0, 3.8)] {
                p.circle(eye(x, 64.0), 14.0 * u, BLACK);
                let (s, k) = (share * turn).sin_cos();
                let reach = 13.0 - dot - 1.6;
                p.circle(eye(x + s * reach, 64.0 - k * reach), dot * u, white(1.0));
            }
            let size = (r.h * 0.13).clamp(44.0, 92.0).round();
            let font = Font::new(self.clock_font(), size, 600);
            self.time(p, font, r.x + 14.0, r.y + r.h - size * 0.55, At::Left);
        });
        p.z = z;
    }

    fn w_music(&self, p: &mut Pen, r: R, grab: bool) {
        let track = self.media.as_ref().and_then(|m| m.track.as_ref());
        let small = r.w < r.h * 1.3;
        let side = r.h - 44.0;
        let art = if small { r } else { R::new(r.x + 22.0, r.y + 22.0, side, side) };
        let radius = if small { 44.0 } else { 28.0 };
        let drawn = self.turning_cover(p, (1, 0), track.and_then(|t| t.cover.as_deref()), art, radius);
        if !drawn && !small {
            p.rect(art, radius, white(0.12));
        }
        if !drawn {
            self.turning_glyph(p, (1, 1), '\u{E8D6}', if small { 84.0 } else { 72.0 }, [art.x + art.w * 0.5, art.y + art.h * if small { 0.36 } else { 0.5 }], white(0.9));
        }
        let (title, artist, playing) = track.map_or(("Nada tocando", "", false), |t| (&t.title, &t.artist, t.playing));
        let (bx, by, gap) = music_buttons(r);
        if small {
            p.gradient(r, 44.0, [0.0; 4], [0.0, 0.0, 0.0, if drawn { 0.8 } else { 0.0 }], [0.0, 1.0]);
            let s = p.fit(title, head(26.0, 600), r.w - 48.0);
            self.turning(p, (1, 2), &s, head(26.0, 600), r.x + 24.0, r.y + r.h - 92.0, At::Left, white(1.0));
            self.controls(p, bx, by, gap, playing, grab, 26.0);
            return;
        }
        let x = art.x + art.w + 30.0;
        let room = r.x + r.w - 28.0 - x;
        let s = p.fit(title, head(36.0, 600), room);
        self.turning(p, (1, 2), &s, head(36.0, 600), x, r.y + r.h * 0.28, At::Left, white(1.0));
        let s = p.fit(artist, head(26.0, 400), room);
        self.turning(p, (1, 3), &s, head(26.0, 400), x, r.y + r.h * 0.44, At::Left, white(0.75));
        self.controls(p, bx, by, gap, playing, grab, 32.0);
    }

    /// Anterior, tocar ou pausar, próxima. Com as setas no widget, os lados acendem.
    #[allow(clippy::too_many_arguments)]
    fn controls(&self, p: &mut Pen, x: f32, y: f32, gap: f32, playing: bool, grab: bool, size: f32) {
        let on = fx::on("pc.ctl", grab);
        let side = white(0.7 + 0.3 * on);
        p.glyph('\u{E892}', size, [x - gap, y], side);
        self.turning_glyph(p, (1, 4), if playing { '\u{E769}' } else { '\u{E768}' }, size * 1.3, [x, y], white(1.0));
        p.glyph('\u{E893}', size, [x + gap, y], side);
    }

    fn w_calendar(&self, p: &mut Pen, r: R) {
        let [d, day, m] = self.day;
        let x = r.x + r.w * 0.5;
        self.turning(p, (2, 0), DAYS[usize::from(d.min(6))], head(30.0, 600), x, r.y + r.h * 0.17, At::Mid, white(0.86));
        self.turning(p, (2, 1), &day.to_string(), Font::new(self.clock_font(), 150.0, 600), x, r.y + r.h * 0.5, At::Mid, white(1.0));
        self.turning(p, (2, 2), &cap(MONTHS[usize::from(m.clamp(1, 12)) - 1]), head(28.0, 500), x, r.y + r.h * 0.84, At::Mid, white(0.86));
    }

    /// A barra em pé do volume ou do brilho.
    fn w_level(&self, p: &mut Pen, r: R, at: usize) {
        let bright = at == BRIGHT;
        let Some(v) = self.bars[at].as_ref().map(|b| b.value.clamp(0.0, 1.0)) else {
            // Ainda lendo, ou esta tela não deixa mudar.
            let missing = self.bright_rx.is_none() && bright;
            let g = if bright { '\u{E706}' } else { '\u{E74F}' };
            p.glyph(g, 44.0, [r.x + r.w * 0.5, r.y + r.h * 0.42], white(0.9));
            self.turning(p, (3, at as u8), if missing { "Sem ajuste" } else { "" }, head(24.0, 500), r.x + r.w * 0.5, r.y + r.h - 44.0, At::Mid, white(0.86));
            return;
        };
        let h = r.h * v;
        let (above, fill) = (R::new(r.x, r.y, r.w, r.h - h), R::new(r.x, r.y + r.h - h, r.w, h));
        p.rect_in(fill, r, 44.0, white(0.92));
        // Branco fora do nível e preto dentro: na divisa, cada metade do desenho tem a sua cor.
        let g = match (bright, v <= 0.004) {
            (true, _) => '\u{E706}',
            (false, true) => '\u{E74F}',
            (false, false) => '\u{E767}',
        };
        let n = format!("{:.0}", v * 100.0);
        for (part, ink) in [(above, white(1.0)), (fill, on_color(1.0))] {
            if part.h > 0.5 {
                p.within = Some(part);
                self.turning_glyph(p, (3, 2 + at as u8), g, 44.0, [r.x + r.w * 0.5, r.y + r.h - 56.0], ink);
                p.text(&n, head(36.0, 600), r.x + r.w * 0.5, r.y + 48.0, At::Mid, ink);
            }
        }
        p.within = None;
    }

    fn w_game(&self, p: &mut Pen, r: R) {
        let Some(g) = &self.last else {
            p.glyph('\u{E7FC}', 84.0, [r.x + r.w * 0.5, r.y + r.h * 0.42], white(0.9));
            p.text("Nenhum jogo ainda", head(26.0, 500), r.x + r.w * 0.5, r.y + r.h - 54.0, At::Mid, white(0.86));
            return;
        };
        self.turning_cover(p, (4, 0), g.art.as_deref(), r, 44.0);
        let low = R::new(r.x, r.y + r.h * 0.4, r.w, r.h * 0.6);
        p.gradient(low, 44.0, [0.0; 4], [0.0, 0.0, 0.0, 0.82], [0.0, 1.0]);
        let s = p.fit(&g.title, head(34.0, 600), r.w - 60.0);
        self.turning(p, (4, 1), &s, head(34.0, 600), r.x + 30.0, r.y + r.h - 78.0, At::Left, white(1.0));
        p.text("Continuar", head(25.0, 500), r.x + 30.0, r.y + r.h - 40.0, At::Left, white(0.78));
    }

    fn w_pad(&self, p: &mut Pen, r: R) {
        let c = [r.x + r.w * 0.5, r.y + r.h * 0.44];
        let radius = r.h * 0.29;
        p.stroke(R::new(c[0] - radius - 8.0, c[1] - radius - 8.0, radius * 2.0 + 16.0, radius * 2.0 + 16.0), radius + 8.0, 16.0, white(0.16));
        p.glyph('\u{E7FC}', radius * 0.86, c, white(1.0));
        let text = match self.pad {
            Some((v, plug)) => {
                p.arc(c, radius, 16.0, fx_value("pc.pad", f32::from(v) / 100.0), if v <= 15 && !plug { [1.0, 0.42, 0.36, 1.0] } else { white(1.0) });
                format!("{v}%{}", if plug { " carregando" } else { "" })
            }
            None => "Sem bateria".into(),
        };
        self.turning(p, (5, 0), &text, head(28.0, 600), c[0], r.y + r.h * 0.88, At::Mid, white(0.92));
    }

    fn w_system(&self, p: &mut Pen, r: R) {
        let now = self.live.as_ref().map(|l| l.now).unwrap_or_default();
        let rows: Vec<(&str, u8)> = [Some(("CPU", now.cpu)), now.gpu.map(|g| ("GPU", g)), Some(("Memória", now.memory))].into_iter().flatten().collect();
        // Embaixo, a temperatura da GPU e o FPS do jogo aberto.
        let foot = 52.0;
        let step = (r.h - 32.0 - foot) / rows.len() as f32;
        for (i, (name, v)) in rows.into_iter().enumerate() {
            let y = r.y + 14.0 + step * i as f32;
            p.text(name, head(26.0, 500), r.x + 34.0, y + step * 0.34, At::Left, white(0.86));
            self.turning(p, (6, i as u8), &format!("{v}%"), head(28.0, 600), r.x + r.w - 34.0, y + step * 0.34, At::Right, white(1.0));
            let bar = R::new(r.x + 34.0, y + step * 0.68, r.w - 68.0, 10.0);
            p.rect(bar, 5.0, white(0.16));
            let w = (bar.w * fx_value(("pc.sys", i), f32::from(v) / 100.0)).max(10.0);
            p.rect(R::new(bar.x, bar.y, w, 10.0), 5.0, if v >= 90 { [1.0, 0.55, 0.4, 1.0] } else { white(1.0) });
        }
        let y = r.y + r.h - 36.0;
        let temp = now.gpu_temp.map_or("GPU —°".to_string(), |t| format!("GPU {t}°"));
        self.turning(p, (6, 8), &temp, head(26.0, 600), r.x + 34.0, y, At::Left, white(0.92));
        let fps = match now.fps {
            Some(f) => format!("{f} FPS"),
            None if now.fps_denied => "FPS sem permissão".into(),
            None => "— FPS".into(),
        };
        let fps = p.fit(&fps, head(26.0, 600), r.w * 0.6);
        self.turning(p, (6, 9), &fps, head(26.0, 600), r.x + r.w - 34.0, y, At::Right, white(0.92));
    }

    /// As saídas de som, a atual acesa.
    fn w_output(&self, p: &mut Pen, r: R) {
        p.text("Saída de som", head(24.0, 500), r.x + 32.0, r.y + 40.0, At::Left, white(0.75));
        let outputs = self.live.as_ref().map(|l| &l.outputs);
        let Some(outputs) = outputs.filter(|o| !o.list.is_empty()) else {
            p.glyph('\u{E7F5}', 80.0, [r.x + r.w * 0.5, r.y + r.h * 0.55], white(0.9));
            return;
        };
        for (slot, (i, row)) in output_rows(r, outputs.list.len(), outputs.current).into_iter().enumerate() {
            let on = fx::on(("pc.out", self.drawing.get(), i), i == outputs.current);
            p.rect(row, 22.0, white(lerp(0.1, 0.94, on)));
            let name = p.fit(panel::short(&outputs.list[i].1), head(26.0, 600), row.w - 40.0);
            self.turning(p, (12, slot as u8), &name, head(26.0, 600), row.x + 20.0, row.y + row.h * 0.5, At::Left, on_color(on));
        }
    }

    fn w_played(&self, p: &mut Pen, r: R) {
        let t = playtime::summary();
        let (today, week) = (short_hours(t.today), short_hours(t.week));
        let half = (r.w - 60.0) * 0.5;
        for (i, (name, value)) in [("Hoje", today), ("7 dias", week)].into_iter().enumerate() {
            let x = r.x + 30.0 + half * i as f32;
            p.text(name, head(24.0, 500), x, r.y + 42.0, At::Left, white(0.75));
            // O número encolhe até caber inteiro: cortado ele não diz nada.
            let wide = p.measure(&value, head(54.0, 600))[0];
            let size = (54.0 * ((half - 14.0) / wide.max(1.0)).min(1.0)).floor();
            self.turning(p, (13, i as u8), &value, head(size, 600), x, r.y + r.h * 0.34, At::Left, white(1.0));
        }
        p.rect(R::new(r.x + 30.0, r.y + r.h * 0.52, r.w - 60.0, 2.0), 1.0, white(0.16));
        p.text("Mais jogado", head(22.0, 500), r.x + 30.0, r.y + r.h * 0.63, At::Left, white(0.7));
        let (title, time) = t.top.map_or_else(|| ("Nada ainda".to_string(), String::new()), |(title, s)| (title, hours(s)));
        let title = p.fit(&title, head(30.0, 600), r.w - 60.0);
        self.turning(p, (13, 2), &title, head(30.0, 600), r.x + 30.0, r.y + r.h * 0.76, At::Left, white(1.0));
        self.turning(p, (13, 3), &time, head(24.0, 500), r.x + 30.0, r.y + r.h * 0.89, At::Left, white(0.75));
    }

    fn w_photo(&self, p: &mut Pen, r: R) {
        if self.turning_cover(p, (7, 0), self.lay.picture.as_deref(), r, 44.0) {
            return;
        }
        p.glyph('\u{EB9F}', 80.0, [r.x + r.w * 0.5, r.y + r.h * 0.42], white(0.9));
        p.text("Escolher foto", head(26.0, 500), r.x + r.w * 0.5, r.y + r.h - 54.0, At::Mid, white(0.86));
    }

    fn w_weather(&self, p: &mut Pen, r: R) {
        let x = r.x + r.w * 0.5;
        let now = self.lay.city.as_ref().and(self.weather.now.as_ref());
        let Some(f) = now else {
            let text = match &self.lay.city {
                None => "Escolher cidade",
                Some(_) if self.weather.failed => "Sem resposta do clima",
                Some(_) => "Buscando o clima…",
            };
            p.glyph('\u{E753}', 80.0, [x, r.y + r.h * 0.42], white(0.9));
            self.turning(p, (8, 0), text, head(26.0, 500), x, r.y + r.h - 54.0, At::Mid, white(0.86));
            return;
        };
        let (words, g) = weather::describe(f.code, f.day);
        let wide = r.w > r.h * 1.3;
        let city = self.lay.city.as_ref().map_or("", |c| c.name.as_str());
        let city = p.fit(city, head(28.0, 600), r.w - 60.0);
        self.turning(p, (8, 1), &city, head(28.0, 600), r.x + 30.0, r.y + 46.0, At::Left, white(1.0));
        // Os três dias ficam embaixo quando há largura; no quadrado, só a máxima e a mínima.
        let y = r.y + r.h * if wide { 0.42 } else { 0.44 };
        self.turning(p, (8, 2), &format!("{}°", f.temp), Font::new(self.clock_font(), 100.0, 600), r.x + 28.0, y, At::Left, white(1.0));
        self.turning_glyph(p, (8, 3), g, 76.0, [r.x + r.w - 72.0, y], white(1.0));
        let words = p.fit(words, head(26.0, 500), r.w - 60.0);
        self.turning(p, (8, 4), &words, head(26.0, 500), r.x + 30.0, r.y + r.h * 0.62, At::Left, white(0.86));
        if !wide {
            let s = match f.days.first() {
                Some(d) => format!("Máx. {}°  Mín. {}°", d.max, d.min),
                None => format!("Sensação {}°", f.feels),
            };
            self.turning(p, (8, 5), &s, head(24.0, 500), r.x + 30.0, r.y + r.h - 44.0, At::Left, white(0.75));
            return;
        }
        let step = (r.w - 40.0) / 3.0;
        for (i, d) in f.days.iter().skip(1).take(3).enumerate() {
            let x = r.x + 20.0 + step * (i as f32 + 0.5);
            let name: String = DAYS[usize::from(d.weekday.min(6))].chars().take(3).collect();
            let line = format!("{name} {}°/{}°", d.max, d.min);
            let line = p.fit(&line, head(22.0, 500), step - 8.0);
            self.turning(p, (8, 6 + i as u8), &line, head(22.0, 500), x, r.y + r.h - 38.0, At::Mid, white(0.82));
        }
    }

    fn w_disk(&self, p: &mut Pen, r: R) {
        let disks = self.live.as_ref().map(|l| l.now.disks).unwrap_or_default();
        let list: Vec<live::Drive> = disks.into_iter().flatten().collect();
        if list.is_empty() {
            p.glyph('\u{EDA2}', 80.0, [r.x + r.w * 0.5, r.y + r.h * 0.42], white(0.9));
            p.text("Lendo os discos…", head(26.0, 500), r.x + r.w * 0.5, r.y + r.h - 54.0, At::Mid, white(0.86));
            return;
        }
        let step = (r.h - 36.0) / list.len().max(2) as f32;
        for (i, d) in list.into_iter().enumerate() {
            let y = r.y + 18.0 + step * i as f32;
            let used = 1.0 - d.free as f32 / d.total.max(1) as f32;
            p.text(&format!("{}:", d.letter), head(28.0, 600), r.x + 32.0, y + step * 0.34, At::Left, white(1.0));
            let s = p.fit(&space(d.free), head(24.0, 500), r.w - 100.0);
            self.turning(p, (9, i as u8), &s, head(24.0, 500), r.x + r.w - 32.0, y + step * 0.34, At::Right, white(0.86));
            let bar = R::new(r.x + 32.0, y + step * 0.66, r.w - 64.0, 12.0);
            p.rect(bar, 6.0, white(0.16));
            let w = (bar.w * fx_value(("pc.disk", i), (used * 100.0).round() / 100.0)).max(12.0);
            p.rect(R::new(bar.x, bar.y, w, 12.0), 6.0, if used >= 0.9 { [1.0, 0.55, 0.4, 1.0] } else { white(1.0) });
        }
    }

    fn w_net(&self, p: &mut Pen, r: R) {
        let now = self.live.as_ref().and_then(|l| l.now.net);
        let (down, up) = now.map_or(("…".into(), "…".into()), |(d, u)| (speed(d), speed(u)));
        // No baixo, os dois lado a lado; nos altos, um em cima do outro.
        let short = r.h < 200.0;
        for (i, (g, name, value)) in [('\u{E74B}', "Descendo", down), ('\u{E74A}', "Subindo", up)].into_iter().enumerate() {
            if short {
                let x = r.x + r.w * (0.5 * i as f32) + 34.0;
                p.glyph(g, 30.0, [x, r.y + r.h * 0.5], white(0.86));
                let s = p.fit(&value, head(28.0, 600), r.w * 0.5 - 66.0);
                self.turning(p, (10, i as u8), &s, head(28.0, 600), x + 26.0, r.y + r.h * 0.5, At::Left, white(1.0));
                continue;
            }
            let y = r.y + r.h * (0.3 + 0.4 * i as f32);
            p.glyph(g, 38.0, [r.x + 48.0, y], white(0.86));
            let s = p.fit(&value, head(38.0, 600), r.w - 110.0);
            self.turning(p, (10, i as u8), &s, head(38.0, 600), r.x + 84.0, y - 12.0, At::Left, white(1.0));
            p.text(name, head(22.0, 500), r.x + 84.0, y + 24.0, At::Left, white(0.7));
        }
    }

    /// A folha da cidade: o campo, o que a busca achou e de quem são os dados.
    fn draw_city(&self, c: &mut Ctx, v: f32) {
        self.sheet(c, v, 0.3);
        let e = v.min(1.0);
        c.fade(e, |p| p.text("Cidade do clima", head(60.0, 600), 960.0, 130.0, At::Mid, white(1.0)));
        let found = self.weather.found.as_ref();
        for (i, (cell, r)) in self.cells(Mode::City).into_iter().enumerate() {
            let enter = stagger(v, i, 0.04);
            self.each(c, Mode::City, cell, r, enter, 30.0, 0.02, |c, f| match cell {
                Cell::Search => {
                    c.chip(r, 38.0, 0.0);
                    self.draw_field(c, &self.town, "Nome da cidade", grow(r, -30.0), head(32.0, 500), At::Left, f);
                    c.ring(grow(r, 7.0), 45.0, f);
                }
                Cell::Town(n) => {
                    let Some(city) = found.and_then(|l| l.as_ref()).and_then(|l| l.get(n)) else { return };
                    c.rect(r, 32.0, white(lerp(0.1, 0.94, f)));
                    let ink = on_color(f);
                    let name = c.fit(&city.name, head(30.0, 600), r.w - 60.0);
                    c.text(&name, head(30.0, 600), r.x + 32.0, r.y + 28.0, At::Left, ink);
                    let mut soft = ink;
                    soft[3] = 0.66;
                    let region = c.fit(&city.region, head(22.0, 400), r.w - 60.0);
                    c.text(&region, head(22.0, 400), r.x + 32.0, r.y + 60.0, At::Left, soft);
                }
                _ => {}
            });
        }
        let state = if self.weather.searching() {
            "Procurando…"
        } else {
            match found {
                Some(None) => "A busca não respondeu. Confira a internet.",
                Some(Some(l)) if l.is_empty() => "Nenhuma cidade com esse nome",
                Some(_) => "",
                None => "Digite e aperte Enter",
            }
        };
        self.drawing.set(u32::MAX);
        c.fade(e, |p| {
            self.turning(p, (11, 0), state, head(28.0, 500), 960.0, 360.0, At::Mid, white(0.8));
            p.text("Dados de Open-Meteo.com", head(20.0, 500), 960.0, 1040.0, At::Mid, white(0.5));
        });
        c.hints(&[(&[N::Confirm], "Escolher"), (&[N::Back], "Voltar")], e);
    }

    // ───────────────────────── Por cima da página ─────────────────────────

    /// Pastas, folhas, painel rápido e a abertura de um app.
    pub fn draw_front(&mut self, p: Painter<'_>) {
        let mut c = Pen::new(p, SHEET);
        c.icons = self.icons.take();
        c.hits = std::mem::take(&mut self.hits);
        c.milk = self.milk();
        c.plate_of = self.lay.look.plate;
        if self.mode != Mode::Home {
            c.hits.clear();
        }
        for (i, m) in [Mode::Look, Mode::Folder, Mode::Apps, Mode::Add, Mode::Menu, Mode::Pics, Mode::Quick, Mode::Deck, Mode::City].into_iter().enumerate() {
            let v = self.level(m).clamp(0.0, 1.2);
            if v < 0.004 {
                continue;
            }
            c.z = SHEET + i as u32 * 40;
            match m {
                Mode::Look => self.draw_look(&mut c, v),
                Mode::Folder => self.draw_folder(&mut c, v),
                Mode::Apps => self.draw_apps(&mut c, v),
                Mode::Add => self.draw_add(&mut c, v),
                Mode::Menu => self.draw_menu(&mut c, v),
                Mode::Pics => self.draw_pics(&mut c, v),
                Mode::Deck => self.draw_deck(&mut c, v),
                Mode::City => self.draw_city(&mut c, v),
                _ => self.draw_quick(&mut c, v),
            }
        }
        self.draw_launch(&mut c);
        self.hits = std::mem::take(&mut c.hits);
        self.icons = c.icons.take();
    }

    /// O que a página atrás vira quando algo a cobre: ela mesma, bem desfocada.
    fn sheet(&self, c: &mut Ctx, v: f32, dark: f32) {
        let full = c.full();
        c.plate(full, 0.0, 90.0, dark, v);
    }

    /// Cada item da folha: entra em sequência, acende no foco e guarda onde ficou para o ponteiro.
    #[allow(clippy::too_many_arguments)]
    fn each(&self, c: &mut Ctx, m: Mode, cell: Cell, r: R, enter: f32, rise: f32, big: f32, f: impl FnOnce(&mut Ctx, f32)) {
        if enter <= 0.004 {
            return;
        }
        let mut lit = self.lit(m, cell);
        // O bloco continua aceso com o foco na seta dele.
        if let Cell::Quick(q) = cell {
            lit = lit.max(self.lit(m, Cell::More(q)));
        }
        let sc = (0.94 + 0.06 * enter) * (1.0 + big * lit) * self.push(cell);
        let live = self.mode == m && self.launch.is_none();
        c.with(mid(r), sc, 0.0, [0.0, (1.0 - enter) * rise], enter, |c| {
            if live {
                c.hits.push((c.on_screen(r), cell));
            }
            f(c, lit);
        });
    }

    fn draw_field(&self, c: &mut Ctx, field: &crate::ui::TextField, empty: &str, r: R, font: Font, at: At, lit: f32) {
        let on = self.typing;
        let text = c.fit(if field.text.is_empty() { empty } else { &field.text }, font, r.w);
        let a: f32 = if field.text.is_empty() { 0.62 } else { 1.0 };
        let y = r.y + r.h * 0.5;
        let x = if at == At::Mid { r.x + r.w * 0.5 } else { r.x };
        let w = c.measure(&text, font)[0];
        let left = if at == At::Mid { x - w * 0.5 } else { x };
        if on && field.sel && !field.text.is_empty() {
            c.rect(R::new(left - 6.0, y - font.size * 0.7, w + 12.0, font.size * 1.4), 10.0, white(0.26));
        }
        c.text(&text, font, x, y, at, white(a + (1.0 - a) * 0.5 * lit));
        if on && !field.sel {
            let end = if field.text.is_empty() { left - 4.0 } else { left + w + 5.0 };
            c.rect(R::new(end, y - font.size * 0.55, 3.0, font.size * 1.1), 1.5, white(1.0));
        }
    }

    fn draw_folder(&self, c: &mut Ctx, v: f32) {
        self.sheet(c, v, 0.16);
        let n = self.inside().len();
        let to = folder_rect(n);
        let from = self.lay.get(self.folder).map_or(to, |i| {
            let r = zoomed(rect_of(i.c, i.r, i.w, i.h), self.lay.zoom());
            R::new(r.x + r.w * 0.5 - 52.0, r.y + 6.0, 104.0, 104.0)
        });
        let r = lerp_r(from, to, v);
        c.panel(r, lerp(30.0, 56.0, v.min(1.0)), (v * 3.0).min(1.0));
        let inner = ((v - 0.35) / 0.65).clamp(0.0, 1.0);
        for (i, (cell, r)) in self.cells(Mode::Folder).into_iter().enumerate() {
            let e = stagger(inner, i, 0.04);
            match cell {
                Cell::Name => self.each(c, Mode::Folder, cell, r, e, 24.0, 0.0, |c, f| {
                    c.rect(r, 24.0, white(0.1 * f));
                    self.draw_field(c, &self.name, "Pasta", grow(r, -14.0), head(44.0, 600), At::Left, f);
                }),
                Cell::Inside(i) => self.each(c, Mode::Folder, cell, r, e, 40.0, 0.12, |c, f| {
                    if let Some(a) = self.inside().get(i) {
                        self.draw_app(c, a, r, f);
                    }
                }),
                _ => {}
            }
        }
        c.hints(&[(&[N::Confirm], "Abrir"), (&[N::Options], "Tirar da pasta"), (&[N::Favorite], "Mudar o nome"), (&[N::Back], "Voltar")], inner);
    }

    fn draw_apps(&self, c: &mut Ctx, v: f32) {
        self.sheet(c, v, 0.3);
        let e = v.min(1.0);
        c.with([960.0, 150.0], 1.0, 0.0, [0.0, (1.0 - e) * 40.0], e, |p| {
            p.text("Todos os apps", head(60.0, 600), 98.0, 150.0, At::Left, white(1.0));
        });
        let scroll = self.scroll.value * 200.0;
        let first = self.scroll.value.max(0.0) as usize * 8;
        for (cell, r) in self.cells(Mode::Apps) {
            match cell {
                Cell::Search => self.each(c, Mode::Apps, cell, r, e, 40.0, 0.02, |c, f| {
                    c.chip(r, 36.0, 0.0);
                    c.glyph('\u{E721}', 28.0, [r.x + 42.0, r.y + 36.0], white(0.9));
                    let hint = prism_ui::input::hint(N::Favorite);
                    self.draw_field(c, &self.query, "Buscar app", R::new(r.x + 76.0, r.y, r.w - 160.0, r.h), head(28.0, 500), At::Left, f);
                    if let Some((t, a)) = fx::linger("pc.apps.key", (!hint.is_empty() && !self.typing).then_some(hint)) {
                        let key = R::new(r.x + r.w - 56.0, r.y + 18.0, 36.0, 36.0);
                        c.fade(a, |c| {
                            c.key(key, 18.0);
                            c.text(&t, head(20.0, 600), key.x + 18.0, key.y + 18.0, At::Mid, white(1.0));
                        });
                    }
                    c.ring(grow(r, 7.0), 43.0, f);
                }),
                Cell::App(i) => {
                    let r = R::new(r.x, r.y - scroll, r.w, r.h);
                    // As linhas somem suaves embaixo do título e das dicas.
                    let edge = ((r.y - 170.0) / 80.0).clamp(0.0, 1.0) * (1.0 - (r.y - 780.0) / 80.0).clamp(0.0, 1.0);
                    if edge <= 0.004 {
                        continue;
                    }
                    let Some(a) = self.found.get(i).and_then(|&a| self.apps.get(a)).map(super::as_ref) else { continue };
                    let enter = stagger(v, i.saturating_sub(first) / 2, 0.03) * edge;
                    self.each(c, Mode::Apps, cell, r, enter, 60.0, 0.12, |c, f| self.draw_app(c, &a, r, f));
                }
                _ => {}
            }
        }
        let none = if self.apps.is_empty() { "Lendo os apps do PC…" } else { "Nenhum app com esse nome" };
        if let Some((t, a)) = fx::linger("pc.apps.none", self.found.is_empty().then_some(none)) {
            c.text(&t, head(34.0, 500), 960.0, 560.0, At::Mid, white(0.8 * e * a));
        }
        c.hints(&[(&[N::Confirm], "Abrir"), (&[N::Options], "Pôr na home"), (&[N::Favorite], "Buscar"), (&[N::TabPrev, N::TabNext], "Pular linhas"), (&[N::Back], "Voltar")], e);
    }

    fn draw_deck(&self, c: &mut Ctx, v: f32) {
        self.sheet(c, v, 0.34);
        let e = v.min(1.0);
        c.with([960.0, 150.0], 1.0, 0.0, [0.0, (1.0 - e) * 40.0], e, |p| {
            p.text("Apps abertos", head(60.0, 600), 98.0, 150.0, At::Left, white(1.0));
        });
        self.deck.draw(c, e, self.mode == Mode::Deck);
        c.hints(&[(&[N::Confirm], "Abrir"), (&[N::Options], "Fechar app"), (&[N::TabPrev, N::TabNext], "Passar"), (&[N::Back], "Voltar")], e);
    }

    fn draw_look(&self, c: &mut Ctx, v: f32) {
        let slide = (1.0 - v) * 760.0;
        c.with([0.0; 2], 1.0, 0.0, [slide, 0.0], 1.0, |c| self.look_panel(c, v));
        c.hints(&[(&[N::Confirm], "Usar"), (&[N::Back], "Voltar")], 0.0);
    }

    fn look_panel(&self, c: &mut Ctx, v: f32) {
        let r = R::new(1216.0, 40.0, 656.0, 1000.0);
        c.panel(r, 56.0, v.min(1.0));
        c.text("Aparência", head(44.0, 600), 1258.0, 92.0, At::Left, white(1.0));
        for (s, y) in [("Fundo", 136.0), ("Fonte do relógio", 428.0), ("Troca de página", 598.0), ("Ícones", 704.0), ("Vidro", 810.0), ("Tamanho", 916.0)] {
            c.text(s, head(24.0, 600), 1258.0, y, At::Left, white(0.66));
        }
        let look = &self.lay.look;
        let thumbs = walls::thumbs(&mut c.p);
        for (i, (cell, r)) in self.cells(Mode::Look).into_iter().enumerate() {
            self.each(c, Mode::Look, cell, r, stagger(v, i, 0.03), 26.0, 0.05, |c, f| match cell {
                Cell::Wall(w) => {
                    if let Some((id, uv)) = thumbs {
                        c.texture(id, r, uv[w], 22.0, white(1.0));
                    }
                    let on = fx::on(("pc.wall", w), look.wall == w);
                    c.gradient(r, 22.0, [0.0; 4], [0.0, 0.0, 0.0, 0.5], [0.0, 1.0]);
                    c.text(walls::NAMES[w], head(19.0, 600), r.x + 14.0, r.y + r.h - 18.0, At::Left, white(0.95));
                    if on > 0.01 {
                        c.circle([r.x + r.w - 20.0, r.y + 20.0], 11.0, white(on));
                        c.glyph('\u{E73E}', 13.0, [r.x + r.w - 20.0, r.y + 20.0], [0.0, 0.0, 0.0, on]);
                    }
                    c.ring(grow(r, 6.0), 28.0, f);
                }
                _ => {
                    let (on, name, font) = match cell {
                        Cell::Animated(a) => ((walls::moves(look.wall) && look.animated) == a, if a { "Animado" } else { "Parado" }, HEAD),
                        Cell::Photo => (look.wall == walls::PHOTO, "Foto…", HEAD),
                        Cell::Desktop => (look.wall == walls::DESKTOP, "Do Windows", HEAD),
                        Cell::Font(i) => (look.font == i, layout::FONTS[i], layout::FONTS[i]),
                        Cell::Turn(i) => (look.turn == Turn::ALL[i].0, Turn::ALL[i].1, HEAD),
                        Cell::Glass(i) => (look.glass == i, layout::GLASS[i].0, HEAD),
                        Cell::Plate(i) => (look.plate == Plate::ALL[i].0, Plate::ALL[i].1, HEAD),
                        Cell::Scale(i) => (look.scale == i, layout::SCALES[i].0, HEAD),
                        _ => (false, "", HEAD),
                    };
                    let on = fx::on(("pc.set", cell), on);
                    c.chip(r, 27.0, on);
                    c.text(name, Font::new(font, 23.0, 600), r.x + r.w * 0.5, r.y + r.h * 0.5, At::Mid, on_color(on));
                    c.ring(grow(r, 6.0), 33.0, f);
                }
            });
        }
    }

    fn draw_menu(&self, c: &mut Ctx, v: f32) {
        let r = self.menu_rect();
        let name = match self.focused_item().map(|i| &i.kind) {
            Some(Kind::App(a)) => a.name.as_str(),
            Some(Kind::Folder { name, .. }) => name,
            Some(Kind::Widget(w)) => w.label(),
            None => "Página",
        };
        let e = v.min(1.0);
        c.with(mid(r), 0.88 + 0.12 * v, 0.0, [0.0, (1.0 - e) * 20.0], 1.0, |c| {
            c.panel(r, 44.0, e);
            c.fade(e, |p| {
                let s = p.fit(name, head(28.0, 600), r.w - 64.0);
                p.text(&s, head(28.0, 600), r.x + 32.0, r.y + 44.0, At::Left, white(1.0));
            });
            for (i, (cell, r)) in self.cells(Mode::Menu).into_iter().enumerate() {
                let Cell::Do(d) = cell else { continue };
                let (g, s) = match d {
                    Do::Move => ('\u{E7C2}', "Mover"),
                    Do::Bigger => ('\u{E740}', "Aumentar"),
                    Do::Smaller => ('\u{E73F}', "Diminuir"),
                    Do::Rename => ('\u{E70F}', "Mudar o nome"),
                    Do::Photo => ('\u{EB9F}', "Escolher foto"),
                    Do::City => ('\u{E707}', "Escolher cidade"),
                    Do::Look => ('\u{E790}', "Aparência"),
                    Do::Remove => ('\u{E74D}', "Tirar da home"),
                };
                self.each(c, Mode::Menu, cell, r, stagger(v, i, 0.05), 18.0, 0.0, |c, f| {
                    c.rect(r, 28.0, white(lerp(0.08, 0.94, f)));
                    let ink = on_color(f);
                    c.glyph(g, 26.0, [r.x + 38.0, r.y + r.h * 0.5], ink);
                    c.text(s, head(26.0, 500), r.x + 74.0, r.y + r.h * 0.5, At::Left, ink);
                });
            }
        });
    }

    fn draw_add(&self, c: &mut Ctx, v: f32) {
        self.sheet(c, v, 0.26);
        let e = v.min(1.0);
        c.fade(e, |p| {
            p.text("Adicionar widget", head(60.0, 600), 96.0, 130.0, At::Left, white(1.0));
        });
        for (i, (cell, r)) in self.cells(Mode::Add).into_iter().enumerate() {
            let Cell::New(w) = cell else { continue };
            // Cada um é composto no tamanho em que nasce e encolhe até caber na casa.
            let (cw, ch) = w.start();
            let full = rect_of(0, 0, cw, ch);
            let sc = (r.w / full.w).min(r.h / full.h).min(1.0);
            let q = R::new(r.x + (r.w - full.w) * 0.5, r.y + (r.h - full.h) * 0.5, full.w, full.h);
            let shown = grow(q, 0.0);
            let shown = R::new(mid(r)[0] - shown.w * sc * 0.5, mid(r)[1] - shown.h * sc * 0.5, shown.w * sc, shown.h * sc);
            self.each(c, Mode::Add, cell, r, stagger(v, i, 0.025), 70.0, 0.04, |c, f| {
                if w != Widget::Cat {
                    c.rect(shown, 44.0 * sc, white(0.13));
                    c.stroke(shown, 44.0 * sc, 1.5, white(0.16));
                }
                self.drawing.set(SHEET_IDS + i as u32);
                c.with(mid(r), sc, 0.0, [0.0; 2], 1.0, |c| self.w_body(c, w, q));
                c.z += 8;
                c.ring(grow(shown, 7.0), 44.0 * sc + 7.0, f);
                c.z -= 8;
                c.text(w.label(), head(26.0, 500), r.x + r.w * 0.5, r.y + r.h + 28.0, At::Mid, white(0.86 + 0.14 * f));
            });
        }
        c.hints(&[(&[N::Confirm], "Adicionar"), (&[N::Back], "Voltar")], e);
    }

    fn draw_pics(&self, c: &mut Ctx, v: f32) {
        self.sheet(c, v, 0.3);
        let e = v.min(1.0);
        c.fade(e, |p| {
            p.text(if self.pics_wall { "Foto de fundo" } else { "Foto do widget" }, head(60.0, 600), 96.0, 150.0, At::Left, white(1.0));
        });
        let scroll = self.pics_scroll.value * 236.0;
        for (cell, r) in self.cells(Mode::Pics) {
            match cell {
                Cell::File => self.each(c, Mode::Pics, cell, r, e, 40.0, 0.02, |c, f| {
                    c.chip(r, 36.0, 0.0);
                    c.text("Outro arquivo…", head(28.0, 500), r.x + r.w * 0.5, r.y + r.h * 0.5, At::Mid, white(1.0));
                    c.ring(grow(r, 7.0), 43.0, f);
                }),
                Cell::Pic(i) => {
                    let r = R::new(r.x, r.y - scroll, r.w, r.h);
                    let edge = ((r.y - 130.0) / 100.0).clamp(0.0, 1.0) * (1.0 - (r.y - 800.0) / 120.0).clamp(0.0, 1.0);
                    if edge <= 0.004 {
                        continue;
                    }
                    self.each(c, Mode::Pics, cell, r, stagger(v, i % 15, 0.03) * edge, 60.0, 0.05, |c, f| {
                        c.rect(r, 30.0, white(0.1));
                        c.cover(&self.pics[i], r, 30.0, white(1.0));
                        c.ring(grow(r, 7.0), 37.0, f);
                    });
                }
                _ => {}
            }
        }
        let none = if self.pics_rx.is_some() { "Procurando imagens…" } else { "Nenhuma imagem em Imagens" };
        if let Some((t, a)) = fx::linger("pc.pics.none", self.pics.is_empty().then_some(none)) {
            c.text(&t, head(34.0, 500), 960.0, 560.0, At::Mid, white(0.8 * e * a));
        }
        c.hints(&[(&[N::Confirm], "Usar"), (&[N::TabPrev, N::TabNext], "Pular linhas"), (&[N::Back], "Voltar")], e);
    }

    // ───────────────────────── Painel rápido ─────────────────────────

    fn draw_quick(&self, c: &mut Ctx, v: f32) {
        self.sheet(c, v, 0.24);
        let e = v.min(1.0);
        let notes = crate::ui::notices();
        c.fade((e * 2.0 - 1.0).max(0.0), |p| {
            self.time(p, Font::new(self.clock_font(), 150.0, 600), 756.0, 200.0, At::Left);
            p.text(&self.date(), head(32.0, 500), 764.0, 312.0, At::Left, white(0.82));
            if let Some((t, a)) = fx::linger("pc.notes.none", notes.is_empty().then_some("Nenhuma notificação")) {
                p.text(&t, head(28.0, 500), 764.0, 400.0, At::Left, white(0.6 * a));
            }
        });
        for (i, (cell, r)) in self.cells(Mode::Quick).into_iter().enumerate() {
            let enter = stagger(v, i, 0.03);
            self.each(c, Mode::Quick, cell, r, enter, -60.0, 0.03, |c, f| match cell {
                Cell::Note(n) => {
                    c.chip(r, 40.0, 0.0);
                    if let Some((text, at)) = notes.get(n) {
                        c.circle([r.x + 62.0, r.y + 66.0], 34.0, white(0.14));
                        c.glyph('\u{EA8F}', 28.0, [r.x + 62.0, r.y + 66.0], white(1.0));
                        let s = c.fit(text, head(27.0, 500), r.w - 150.0);
                        c.text(&s, head(27.0, 500), r.x + 118.0, r.y + 50.0, At::Left, white(1.0));
                        c.text(&ago(*at), head(22.0, 400), r.x + 118.0, r.y + 88.0, At::Left, white(0.66));
                    }
                    c.ring(grow(r, 7.0), 47.0, f);
                }
                Cell::Quick(q) => self.quick_item(c, q, r, f),
                _ => {}
            });
        }
        let caption = if let Cell::Quick(q) | Cell::More(q) = self.focus[Mode::Quick as usize] {
            let more = matches!(self.focus[Mode::Quick as usize], Cell::More(_));
            let armed = self.armed.is_some_and(|a| a.0 == q);
            let s = match q {
                Q::Wifi if more => "Ver as redes",
                Q::Bluetooth if more => "Ver os aparelhos",
                Q::Wifi => "Wi-Fi",
                Q::Bluetooth => "Bluetooth",
                Q::Cast => "Transmitir",
                Q::Search => "Buscar",
                Q::Look => "Aparência",
                Q::Settings => "Configurações",
                Q::Bright => "Brilho",
                Q::Volume => "Volume",
                Q::Music => "Música",
                Q::Game => "Último jogo",
                Q::Pad => "Controle",
                Q::Output => "Trocar a saída de som",
                Q::Energy => "Trocar o modo de energia",
                Q::Mic if self.muted == Some(true) => "Ligar o microfone",
                Q::Mic => "Silenciar o microfone",
                Q::Files => "Explorador de Arquivos",
                Q::Tasks => "Gerenciador de Tarefas",
                Q::Windows => "Configurações do Windows",
                Q::Lock => "Bloquear",
                Q::Sleep if armed => "Aperte de novo para suspender",
                Q::Restart if armed => "Aperte de novo para reiniciar",
                Q::Off if armed => "Aperte de novo para desligar",
                Q::Sleep => "Suspender",
                Q::Restart => "Reiniciar",
                Q::Off => "Desligar",
            };
            Some(s)
        } else {
            None
        };
        if let Some((t, a)) = fx::linger("pc.quick.name", caption) {
            c.text(&t, head(30.0, 600), 96.0, 1028.0, At::Left, white(e * a));
        }
        let note = matches!(self.focus[Mode::Quick as usize], Cell::Note(_));
        let bar = self.bar_of(self.focus[Mode::Quick as usize]);
        let list = match self.focus[Mode::Quick as usize] {
            Cell::Quick(Q::Wifi) => Some("Redes"),
            Cell::Quick(Q::Bluetooth) => Some("Aparelhos"),
            _ => None,
        };
        if matches!(self.focus[Mode::Quick as usize], Cell::More(_)) {
            c.hints(&[(&[N::Confirm], "Abrir"), (&[N::Back], "Voltar")], e);
        } else if let Some(at) = bar {
            let mute: &[(&[N], &str)] = &[(&[N::Confirm], "Mudo"), (&[N::Move(Direction::Left)], "Ajustar"), (&[N::Back], "Voltar")];
            c.hints(&mute[usize::from(at == BRIGHT)..], e);
        } else if let Some(list) = list {
            c.hints(&[(&[N::Confirm], "Usar"), (&[N::Options], list), (&[N::TabPrev, N::TabNext], "Faixa"), (&[N::Back], "Voltar")], e);
        } else {
            c.hints(&[(&[N::Confirm], if note { "Dispensar" } else { "Usar" }), (&[N::TabPrev, N::TabNext], "Faixa"), (&[N::Back], "Voltar")], e);
        }
    }

    /// Bloco Wi-Fi/Bluetooth: o botão liga e desliga; a seta é um botão dentro dele, que abre a lista.
    #[allow(clippy::too_many_arguments)]
    fn radio_pill(&self, c: &mut Ctx, q: Q, r: R, g: char, name: &str, state: &str, on: f32) {
        const ARROW: f32 = 68.0;
        let y = r.y + r.h * 0.5;
        c.chip(r, 64.0, on);
        let zone = R::new(r.right() - ARROW, r.y, ARROW, r.h);
        let lit = self.lit(Mode::Quick, Cell::More(q));
        c.arrow_shade(r, 64.0, zone, lit);
        c.glyph('\u{E76C}', 22.0, [zone.x + zone.w * 0.5, y], on_color(on));
        c.glyph(g, 30.0, [r.x + 38.0, y], on_color(on));
        c.text(name, head(23.0, 600), r.x + 66.0, y - 16.0, At::Left, on_color(on));
        let font = head(19.0, 400);
        let mut ink = on_color(on);
        ink[3] = 0.66;
        let s = c.fit(state, font, zone.x - r.x - 66.0);
        c.text(&s, font, r.x + 66.0, y + 18.0, At::Left, ink);
        if self.mode == Mode::Quick && self.launch.is_none() {
            c.hits.push((c.on_screen(zone), Cell::More(q)));
        }
    }

    fn quick_item(&self, c: &mut Ctx, q: Q, r: R, f: f32) {
        let m = mid(r);
        let radius = match q {
            Q::Wifi | Q::Bluetooth => 64.0,
            Q::Bright | Q::Volume => 58.0,
            Q::Music | Q::Game => 44.0,
            _ => 64.0,
        };
        match q {
            Q::Wifi | Q::Bluetooth => {
                let (on, name, g, which) = if q == Q::Wifi {
                    (self.radios.wifi, "Wi-Fi", '\u{E701}', RadioWhich::Wifi)
                } else {
                    (self.radios.bluetooth, "Bluetooth", '\u{E702}', RadioWhich::Bluetooth)
                };
                let t = fx::on(("pc.radio", which == RadioWhich::Wifi), on == Some(true));
                let state = match on {
                    Some(true) => "Ligado",
                    Some(false) => "Desligado",
                    None => "Ver opções",
                };
                self.radio_pill(c, q, r, g, name, state, t);
            }
            Q::Music => {
                c.chip(r, radius, 0.0);
                self.w_music(c, r, false);
            }
            Q::Game => {
                c.chip(r, radius, 0.0);
                self.w_game(c, r);
            }
            Q::Pad => {
                let text = match self.pad {
                    Some((v, true)) => format!("{v}%, carregando"),
                    Some((v, _)) => format!("{v}%"),
                    None => "Sem bateria".into(),
                };
                pill(c, r, '\u{E7FC}', "Controle", &text, 0.0);
            }
            Q::Output => {
                let name = self.outputs.list.get(self.outputs.current).map_or("Nenhuma", |o| panel::short(&o.1));
                pill(c, r, '\u{E7F5}', "Saída de som", name, 0.0);
            }
            Q::Energy => pill(c, r, '\u{E945}', "Energia", self.energy.as_ref().map_or("", |e| e.label()), 0.0),
            Q::Mic => {
                let on = self.muted == Some(false);
                let t = fx::on("pc.mic", on);
                pill(c, r, if on { '\u{E720}' } else { '\u{F781}' }, "Microfone", if on { "Ligado" } else { "Mudo" }, t);
            }
            Q::Files => pill(c, r, '\u{E8B7}', "Arquivos", "Explorador", 0.0),
            Q::Tasks => {
                let cpu = self.live.as_ref().map_or(0, |l| l.now.cpu);
                pill(c, r, '\u{E9D9}', "Tarefas", &format!("CPU {cpu}%"), 0.0);
            }
            Q::Windows => pill(c, r, '\u{E770}', "Windows", "Ajustes", 0.0),
            Q::Bright | Q::Volume => {
                c.chip(r, radius, 0.0);
                let raw = self.bars[if q == Q::Volume { VOLUME } else { BRIGHT }].as_ref().map_or(0.0, |b| b.value);
                let v = raw.clamp(0.0, 1.0);
                let bar = R::new(r.x + SLIDER.1, m[1] - 17.0, SLIDER.2, 34.0);
                c.rect(bar, 17.0, white(0.16));
                c.rect(R::new(bar.x, bar.y, (bar.w * v).max(34.0), 34.0), 17.0, white(0.96));
                let g = match q {
                    Q::Bright => '\u{E706}',
                    _ if v <= 0.004 => '\u{E74F}',
                    _ => '\u{E767}',
                };
                c.glyph(g, 32.0, [r.x + r.w - 52.0, m[1]], white(1.0));
            }
            _ => {
                let armed = fx::on(("pc.arm", q), self.armed.is_some_and(|a| a.0 == q));
                c.chip(r, radius, 0.0);
                c.rect(r, radius, [0.95, 0.26, 0.22, 0.9 * armed]);
                let g = match q {
                    Q::Cast => '\u{EC15}',
                    Q::Search => '\u{E721}',
                    Q::Look => '\u{E790}',
                    Q::Settings => '\u{E713}',
                    Q::Lock => '\u{E72E}',
                    Q::Sleep => '\u{E708}',
                    Q::Restart => '\u{E72C}',
                    _ => '\u{E7E8}',
                };
                c.glyph(g, 42.0, m, white(1.0));
                let label = match q {
                    Q::Cast => "Transmitir para o celular",
                    Q::Search => "Buscar",
                    Q::Look => "Aparência",
                    Q::Settings => "Configurações",
                    Q::Lock => "Bloquear",
                    Q::Sleep => "Suspender",
                    Q::Restart => "Reiniciar",
                    _ => "Desligar",
                };
                self.name_tip(c, Mode::Quick, Cell::Quick(q), r, label);
            }
        }
        c.z += 2;
        c.ring(grow(r, 7.0), radius + 7.0, f);
        c.z -= 2;
    }

    // ───────────────────────── Abrir um app ─────────────────────────

    /// O azulejo cresce na cor do ícone até cobrir a tela, e o app abre por cima.
    fn draw_launch(&self, c: &mut Ctx) {
        let Some(l) = &self.launch else { return };
        let t = l.grow.value.clamp(0.0, 1.0);
        c.z = LAUNCH;
        c.hits.clear();
        let color = c.icons.as_mut().and_then(|i| i.get(&l.app.id)).map_or([0.2, 0.21, 0.24], |i| i.color);
        let (a, b) = tile_colors(self.lay.look.plate, color);
        let off = c.full();
        let from = R::new(l.from.x + off.x, l.from.y + off.y, l.from.w, l.from.h);
        let to = off;
        let r = lerp_r(from, to, t);
        c.fade((t * 5.0).min(1.0), |p| p.gradient(r, lerp(30.0, 0.0, t), a, b, [0.0, 1.0]));
        let side = lerp(104.0, 190.0, t);
        let m = mid(r);
        c.fade((t * 5.0).min(1.0), |c| c.app(&l.app, R::new(m[0] - side * 0.5, m[1] - side * 0.5 - 30.0 * t, side, side), side * 0.29));
        let ink = if luma(&a) > 0.6 { [0.0, 0.0, 0.0, 1.0] } else { white(1.0) };
        c.fade(t * 3.0 - 2.0, |p| {
            p.text(&l.app.name, head(40.0, 600), 960.0, 540.0 + 130.0, At::Mid, ink);
        });
    }
}

/// Botão largo do painel: símbolo, nome e estado. `on` = ligado, em branco.
fn pill(c: &mut Pen, r: R, g: char, name: &str, state: &str, on: f32) {
    let y = r.y + r.h * 0.5;
    // Os estreitos levam o símbolo e as letras menores.
    let (icon, text, sizes) = if r.w < 240.0 { (46.0, 78.0, [30.0, 23.0, 19.0]) } else { (58.0, 98.0, [36.0, 26.0, 21.0]) };
    c.chip(r, 64.0, on);
    c.glyph(g, sizes[0], [r.x + icon, y], on_color(on));
    c.text(name, head(sizes[1], 600), r.x + text, y - 16.0, At::Left, on_color(on));
    let mut ink = on_color(on);
    ink[3] = 0.66;
    let font = head(sizes[2], 400);
    let state = c.fit(state, font, r.w - text - 22.0);
    c.text(&state, font, r.x + text, y + 18.0, At::Left, ink);
}

/// Espaço livre como se fala: "412 GB livres", "1,8 TB livres".
fn space(gb: u32) -> String {
    if gb >= 1000 {
        format!("{:.1} TB livres", f64::from(gb) / 1024.0).replace('.', ",")
    } else {
        format!("{gb} GB livres")
    }
}

/// Bytes por segundo em KB/s ou MB/s, com vírgula.
fn speed(bytes: u32) -> String {
    let kb = f64::from(bytes) / 1024.0;
    if kb >= 1000.0 {
        format!("{:.1} MB/s", kb / 1024.0).replace('.', ",")
    } else {
        format!("{kb:.0} KB/s")
    }
}

/// Um valor de 0 a 1 que passa suave ao novo número, em passos de 1%.
fn fx_value(id: impl std::hash::Hash, v: f32) -> f32 {
    fx::anim(id, v)
}

fn ago(at: Instant) -> String {
    match at.elapsed().as_secs() / 60 {
        0 => "Agora".into(),
        m @ 1..=59 => format!("Há {m} min"),
        m => format!("Há {} h", m / 60),
    }
}

/// As linhas do widget de saída em `r`: a posição na lista e o lugar. Cabem três; com mais, a
/// janela acompanha a atual.
pub(super) fn output_rows(r: R, count: usize, current: usize) -> Vec<(usize, R)> {
    const SHOWN: usize = 3;
    let first = current.saturating_sub(1).min(count.saturating_sub(SHOWN));
    let step = (r.h - 76.0 - 18.0) / SHOWN as f32;
    (first..count.min(first + SHOWN)).enumerate().map(|(slot, i)| (i, R::new(r.x + 20.0, r.y + 72.0 + step * slot as f32, r.w - 40.0, step - 10.0))).collect()
}

/// Tempo jogado: "45 min", "3 h 5 min".
fn hours(secs: u32) -> String {
    let m = secs / 60;
    match (m / 60, m % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// O mesmo para os números grandes: "45 min", "3h05".
fn short_hours(secs: u32) -> String {
    match (secs / 3600, secs / 60 % 60) {
        (0, m) => format!("{m} min"),
        (h, m) => format!("{h}h{m:02}"),
    }
}

/// Onde ficam os botões do widget de música em `r`: o do meio e o passo até os lados.
pub(super) fn music_buttons(r: R) -> (f32, f32, f32) {
    if r.w < r.h * 1.3 {
        return (r.x + r.w * 0.5, r.y + r.h - 44.0, 74.0);
    }
    let x = r.x + 22.0 + (r.h - 44.0) + 30.0;
    let room = r.x + r.w - 28.0 - x;
    (x + room.min(260.0) * 0.5, r.y + r.h * 0.74, (room * 0.5).min(90.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lista_de_saidas_acompanha_a_atual() {
        let r = R::new(0.0, 0.0, 500.0, 330.0);
        let at = |count, current| output_rows(r, count, current).into_iter().map(|o| o.0).collect::<Vec<_>>();
        assert_eq!(at(2, 1), [0, 1]);
        assert_eq!(at(5, 0), [0, 1, 2]);
        assert_eq!(at(5, 4), [2, 3, 4]);
        assert!(output_rows(r, 5, 2).iter().all(|(_, row)| row.y + row.h <= r.h));
        assert_eq!((short_hours(3 * 3600 + 5 * 60), short_hours(45 * 60)), ("3h05".into(), "45 min".into()));
        assert_eq!((hours(59), hours(45 * 60), hours(3600), hours(3 * 3600 + 5 * 60)), ("0 min".into(), "45 min".into(), "1 h".into(), "3 h 5 min".into()));
    }

    #[test]
    fn velocidade_e_espaco_em_palavras() {
        assert_eq!(speed(0), "0 KB/s");
        assert_eq!(speed(840 * 1024), "840 KB/s");
        assert_eq!(speed(1_258_291), "1,2 MB/s");
        assert_eq!(space(412), "412 GB livres");
        assert_eq!(space(1843), "1,8 TB livres");
    }

    #[test]
    fn os_botoes_de_musica_ficam_dentro() {
        for (w, h) in [(2, 2), (3, 2), (4, 2)] {
            let r = super::rect_of(0, 0, w, h);
            let (x, y, gap) = music_buttons(r);
            // O desenho de cada botão (32 de largura) cabe inteiro e não encosta no vizinho.
            assert!(x - gap - 16.0 >= r.x && x + gap + 16.0 <= r.x + r.w && gap > 40.0 && y < r.y + r.h, "{w}x{h}");
        }
    }

    #[test]
    fn o_icone_nunca_some_no_fundo() {
        let far = |plate, c: [f32; 3]| {
            let (a, b) = tile_colors(plate, c);
            (luma(&c) - (luma(&a) + luma(&b)) * 0.5).abs()
        };
        for plate in [Plate::Graphite, Plate::White, Plate::Tinted] {
            // Branco, preto, verde e o azul do Discord.
            for c in [[0.98, 0.98, 0.98], [0.05, 0.05, 0.05], [0.11, 0.84, 0.38], [0.35, 0.4, 0.95]] {
                assert!(far(plate, c) > 0.12, "{plate:?} {c:?}");
            }
        }
    }
}
