//! "Editar jogo" (X no jogo em foco): buscar capa online, voltar à arte automática, trocar
//! uma imagem por um arquivo, renomear e esconder. A busca de capa é a mesma tela do Android:
//! campo com o nome do jogo, resultados da Steam (e do SteamGridDB com chave) com miniatura.

use prism_library::{ArtMatch, Game};
use prism_ui::input::NavAction;
use prism_ui::motion::Spring;
use prism_ui::Direction;
use std::path::PathBuf;

use super::dialogs::{self, Pick};
use super::paint::*;
use super::service::{Cmd, LibraryService, Reply};
use super::{TextField, Toast};

pub struct Ctx<'a> {
    pub svc: &'a LibraryService,
    pub hwnd: isize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Opt {
    SearchArt,
    PickCover,
    ResetArt,
    LogoOver,
    Rename,
    Hide,
}

const OPTS: [(Opt, char, &str, &str); 6] = [
    (Opt::SearchArt, ic::SEARCH, "Buscar capa online", "Steam, SteamGridDB e Wikipedia"),
    (Opt::PickCover, ic::FOLDER, "Escolher imagem do PC", "Uma capa vertical (png, jpg ou webp)"),
    (Opt::ResetArt, ic::BACK, "Voltar à arte automática", "Desfaz as escolhas de arte"),
    (Opt::LogoOver, ic::EDIT, "Logo sobre a capa", "Mostra o nome ou a logo do jogo por cima"),
    (Opt::Rename, ic::EDIT, "Renomear", "O nome que aparece no hub"),
    (Opt::Hide, ic::WARN, "Tirar da biblioteca", "Não volta no próximo scan"),
];

/// Painéis da aba "Editar" dos detalhes (rótulo, valor, nota), na mesma ordem de `OPTS`.
pub fn actions(g: &Game, confirm_hide: bool) -> [(&'static str, &'static str, &'static str); 6] {
    let lit = crate::screens::handheld::logo_overlay(g);
    [
        ("Capa", "Buscar online", "Steam e SteamGridDB"),
        ("Capa", "Do PC", "Escolher uma imagem"),
        ("Arte", "Automática", "Desfaz suas escolhas"),
        ("Logo na capa", if lit { "Ligada" } else { "Desligada" }, "Logo sobre a capa"),
        ("Nome", "Renomear", "Como aparece no hub"),
        ("Biblioteca", if confirm_hide { "Confirmar?" } else { "Tirar" }, "Não volta no scan"),
    ]
}

/// Posição do liga/desliga da logo em `actions`.
pub const LOGO_ACTION: usize = 3;
/// Posição de "tirar da biblioteca" em `actions` (pede confirmação).
pub const HIDE_ACTION: usize = 5;

enum Page {
    Menu { cur: usize, confirm_hide: bool },
    Art { query: TextField, seq: u64, results: Option<Vec<(ArtMatch, Option<PathBuf>)>>, cur: usize, in_field: bool },
    Rename { name: TextField },
}

pub struct EditView {
    open: bool,
    game: Option<Game>,
    page: Page,
    toast: Toast,
    appear: Spring,
    out: crate::ui::paint::FadeOut,
    seq: u64,
    close_f: bool,
    pf: crate::ui::paint::PageFade,
    /// Aberta direto numa subtela pelos detalhes do jogo: sair dela volta para os detalhes.
    direct: bool,
}

impl Default for EditView {
    fn default() -> Self {
        Self::new()
    }
}

impl EditView {
    pub fn new() -> Self {
        Self { open: false, game: None, page: Page::Menu { cur: 0, confirm_hide: false }, toast: Toast::default(), appear: Spring::expand(0.0), out: Default::default(), seq: 0, close_f: false, pf: Default::default(), direct: false }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Foco atual, para o som de mover.
    pub fn focus_key(&self) -> u64 {
        match &self.page {
            Page::Menu { cur, .. } => super::focus_hash(&[0, *cur]),
            Page::Art { cur, in_field, .. } => super::focus_hash(&[1, *cur, usize::from(*in_field)]),
            Page::Rename { .. } => super::focus_hash(&[2]),
        }
    }

    /// Executa a ação `k` de `actions` (chamada pela aba Editar dos detalhes).
    pub fn run(&mut self, game: Game, k: usize, cx: &Ctx) {
        let Some(&(opt, ..)) = OPTS.get(k) else { return };
        match opt {
            Opt::SearchArt | Opt::Rename => {
                self.open(game);
                self.page = Page::Menu { cur: k, confirm_hide: false };
                self.nav(NavAction::Confirm, cx);
                self.direct = true;
            }
            Opt::PickCover => {
                if let Some(p) = dialogs::pick(cx.hwnd, Pick::Image, "Escolha a capa do jogo") {
                    cx.svc.send(Cmd::SetArtFile { id: game.id.clone(), file: p });
                }
            }
            Opt::ResetArt => {
                prism_library::art::set_logo_override(&game.id, None);
                cx.svc.send(Cmd::ResetArt(game.id.clone()));
            }
            Opt::LogoOver => {
                let now = crate::screens::handheld::logo_overlay(&game);
                prism_library::art::set_logo_override(&game.id, Some(!now));
            }
            Opt::Hide => cx.svc.send(Cmd::Hide(game.id.clone())),
        }
    }

    fn close(&mut self) {
        self.open = false;
        self.out.start();
    }

    pub fn open(&mut self, game: Game) {
        self.direct = false;
        self.game = Some(game);
        self.page = Page::Menu { cur: 0, confirm_hide: false };
        self.open = true;
        self.out.cancel();
        self.appear.snap(0.0);
        self.appear.set_target(1.0);
    }

    pub fn wants_text(&self) -> bool {
        self.open && matches!(&self.page, Page::Art { in_field: true, .. } | Page::Rename { .. })
    }

    pub fn animating(&mut self, dt: f32) -> bool {
        if self.open {
            self.appear.step(dt) | self.toast.active()
        } else {
            self.out.step(dt)
        }
    }

    pub fn on_reply(&mut self, r: &Reply) {
        match r {
            Reply::ArtResults { seq, items } => {
                if let Page::Art { seq: want, results, cur, .. } = &mut self.page {
                    if seq == want {
                        *results = Some(items.clone());
                        *cur = 0;
                    }
                }
            }
            Reply::Games { games, .. } => {
                // Mantém o jogo em edição atualizado (nome e arte novos).
                if let Some(g) = self.game.as_ref().and_then(|g| games.iter().find(|x| x.id == g.id || x.also_in.contains(&g.id))) {
                    self.game = Some(g.clone());
                }
            }
            Reply::Done(m) if self.open => self.toast.show(m.clone()),
            _ => {}
        }
    }

    fn send_search(&mut self, svc: &LibraryService) {
        self.seq += 1;
        if let Page::Art { query, seq, results, .. } = &mut self.page {
            *seq = self.seq;
            *results = None;
            svc.send(Cmd::ArtSearch { seq: self.seq, query: query.text.trim().to_string() });
        }
    }

    pub fn char_in(&mut self, c: char, cx: &Ctx) {
        let f = match &mut self.page {
            Page::Art { query, in_field: true, .. } => query,
            Page::Rename { name } => name,
            _ => return,
        };
        if c == '\u{16}' {
            if let Some(t) = dialogs::clipboard_text(cx.hwnd) {
                f.paste(&t);
            }
        } else {
            f.push(c);
        }
    }

    pub fn backspace(&mut self, word: bool) {
        let f = match &mut self.page {
            Page::Art { query, in_field: true, .. } => query,
            Page::Rename { name } => name,
            _ => return,
        };
        if word {
            f.delete_word();
        } else {
            f.backspace();
        }
    }

    /// Mouse/toque: `act` = clique, sem ele só move o foco.
    pub fn click(&mut self, id: u32, act: bool, cx: &Ctx) {
        if !self.open {
            return;
        }
        if id == HOT_BACK {
            if act {
                self.nav(NavAction::Back, cx);
            }
            return;
        }
        let mut confirm = false;
        match &mut self.page {
            Page::Menu { cur, confirm_hide } => {
                if (100..100 + OPTS.len() as u32).contains(&id) {
                    let i = (id - 100) as usize;
                    if *cur != i {
                        *cur = i;
                        *confirm_hide = false;
                    }
                    confirm = act;
                }
            }
            Page::Art { cur, in_field, results, .. } => {
                if id == 200 {
                    *in_field = true;
                } else if id >= 1000 {
                    let i = (id - 1000) as usize;
                    if i < results.as_ref().map_or(0, Vec::len) {
                        *cur = i;
                        *in_field = false;
                        confirm = act;
                    }
                }
            }
            Page::Rename { .. } => {}
        }
        if confirm {
            self.nav(NavAction::Confirm, cx);
        }
    }

    pub fn nav(&mut self, a: NavAction, cx: &Ctx) {
        if !self.open {
            return;
        }
        let Some(game) = self.game.clone() else {
            self.open = false;
            self.out.start();
            return;
        };
        if self.close_f {
            match a {
                NavAction::Confirm | NavAction::Back => {
                    self.close_f = false;
                    self.open = false;
                    self.out.start();
                }
                NavAction::Move(Direction::Down) => self.close_f = false,
                _ => {}
            }
            return;
        }
        let at_top = match &self.page {
            Page::Menu { cur, .. } => *cur == 0,
            Page::Art { in_field, .. } => *in_field,
            _ => true,
        };
        if a == NavAction::Move(Direction::Up) && at_top {
            self.close_f = true;
            return;
        }
        match &mut self.page {
            Page::Menu { cur, confirm_hide } => match a {
                NavAction::Back => {
                    self.open = false;
                    self.out.start();
                }
                NavAction::Move(Direction::Up) => {
                    *cur = cur.saturating_sub(1);
                    *confirm_hide = false;
                }
                NavAction::Move(Direction::Down) => {
                    *cur = (*cur + 1).min(OPTS.len() - 1);
                    *confirm_hide = false;
                }
                NavAction::Confirm => match OPTS[*cur].0 {
                    Opt::SearchArt => {
                        let mut q = TextField::new(80);
                        q.paste(&game.title);
                        self.page = Page::Art { query: q, seq: 0, results: None, cur: 0, in_field: false };
                        self.send_search(cx.svc);
                    }
                    Opt::PickCover => {
                        if let Some(p) = dialogs::pick(cx.hwnd, Pick::Image, "Escolha a capa do jogo") {
                            cx.svc.send(Cmd::SetArtFile { id: game.id.clone(), file: p });
                        }
                    }
                    Opt::ResetArt => {
                        prism_library::art::set_logo_override(&game.id, None);
                        cx.svc.send(Cmd::ResetArt(game.id.clone()));
                    }
                    Opt::LogoOver => {
                        let now = crate::screens::handheld::logo_overlay(&game);
                        prism_library::art::set_logo_override(&game.id, Some(!now));
                        self.toast.show(if now { "Logo sobre a capa: desligada" } else { "Logo sobre a capa: ligada" }.to_string());
                    }
                    Opt::Rename => {
                        let mut n = TextField::new(80);
                        n.paste(&game.title);
                        self.page = Page::Rename { name: n };
                    }
                    Opt::Hide => {
                        if *confirm_hide {
                            cx.svc.send(Cmd::Hide(game.id.clone()));
                            self.open = false;
                            self.out.start();
                        } else {
                            *confirm_hide = true;
                        }
                    }
                },
                _ => {}
            },
            Page::Art { results, cur, in_field, .. } => {
                let n = results.as_ref().map_or(0, Vec::len);
                match a {
                    NavAction::Back if *in_field => *in_field = false,
                    NavAction::Back if self.direct => self.close(),
                    NavAction::Back => self.page = Page::Menu { cur: 0, confirm_hide: false },
                    NavAction::Confirm if *in_field => {
                        *in_field = false;
                        self.send_search(cx.svc);
                    }
                    NavAction::Move(Direction::Up) if *cur < 2 => *in_field = true,
                    NavAction::Move(Direction::Up) => *cur -= 2,
                    NavAction::Move(Direction::Left) => *cur = cur.saturating_sub(1),
                    NavAction::Move(Direction::Down) if *in_field => *in_field = false,
                    NavAction::Move(Direction::Down) => *cur = (*cur + 2).min(n.saturating_sub(1)),
                    NavAction::Move(Direction::Right) => *cur = (*cur + 1).min(n.saturating_sub(1)),
                    NavAction::Options => *in_field = true,
                    NavAction::Confirm => {
                        if let Some((m, _)) = results.as_ref().and_then(|v| v.get(*cur)) {
                            cx.svc.send(Cmd::ApplyArt { id: game.id.clone(), choice: m.clone() });
                            self.toast.show(format!("Baixando a arte de {}…", m.name));
                            self.page = Page::Menu { cur: 0, confirm_hide: false };
                            if self.direct {
                                self.close();
                            }
                        }
                    }
                    _ => {}
                }
            }
            Page::Rename { name } => match a {
                NavAction::Back if self.direct => self.close(),
                NavAction::Back => self.page = Page::Menu { cur: 4, confirm_hide: false },
                NavAction::Confirm => {
                    if !name.is_empty() {
                        cx.svc.send(Cmd::Rename { id: game.id.clone(), title: name.text.trim().to_string() });
                    }
                    self.page = Page::Menu { cur: 4, confirm_hide: false };
                    if self.direct {
                        self.close();
                    }
                }
                _ => {}
            },
        }
    }

    // ───────────────────────── Desenho ─────────────────────────

    pub fn draw(&mut self, p: &mut Painter, z: u32) {
        self.draw_page(p, z);
        crate::ui::paint::set_fade(1.0);
    }

    fn draw_page(&mut self, p: &mut Painter, z: u32) {
        if !self.open && !self.out.active() {
            return;
        }
        let Some(game) = self.game.clone() else { return };
        let s = p.s;
        let (w, h) = (p.w(), p.h());
        let k = if self.open { self.appear.value.clamp(0.0, 1.0) } else { self.out.level() };
        p.scrim(z, k, 0.3);
        crate::ui::paint::set_fade(k);
        crate::ui::paint::set_close_focus(self.close_f);
        p.close_button(z + 30, Rect::new(w - 48.0 * s - 52.0 * s, 48.0 * s, 52.0 * s, 52.0 * s), ic::CLOSE);
        let key = match &self.page {
            Page::Menu { .. } => 0,
            Page::Art { .. } => 1,
            _ => 2,
        };
        crate::ui::paint::set_fade(self.pf.level(key) * k);
        let m = 48.0 * s;
        let col_w = (440.0 * s).min(w * 0.34);
        let aside = Rect::new(m, m, col_w, h - 2.0 * m);
        p.glass_alpha(z + 1, aside, 32.0 * s, 0.93);

        // Arte atual do jogo no topo da coluna.
        // A imagem cede altura para as cinco opções caberem sempre dentro do painel.
        let rows_h = OPTS.len() as f32 * 60.0 * s;
        let pic_h = ((aside.w - 56.0 * s) * 9.0 / 16.0).min(aside.h - 28.0 * s - 96.0 * s - rows_h - 20.0 * s).max(60.0 * s);
        let pic = Rect::new(aside.x + 28.0 * s, aside.y + 28.0 * s, aside.w - 56.0 * s, pic_h);
        p.rect(z + 2, pic, 20.0 * s, white(0.06));
        draw_picture(p, z + 3, &game, pic, 20.0 * s);
        p.text(z + 2, "edit.title", &ellipsize(&game.title, 34), Txt::new(24.0 * s, 700, TEXT), aside.x + 28.0 * s, pic.bottom() + 18.0 * s);
        let meta = if game.platform.key() == "pc" { game.source.label().to_string() } else { format!("{} · {}", game.platform.label(), game.source.label()) };
        p.text(z + 2, "edit.meta", &meta, Txt::new(14.0 * s, 500, TEXT2), aside.x + 28.0 * s, pic.bottom() + 54.0 * s);

        let main = Rect::new(aside.right() + 32.0 * s, m, w - aside.right() - 32.0 * s - m, h - 2.0 * m);
        match &self.page {
            Page::Menu { cur, confirm_hide } => {
                let mut y = pic.bottom() + 96.0 * s;
                let step = ((aside.bottom() - 20.0 * s - y) / OPTS.len() as f32).clamp(52.0 * s, 78.0 * s);
                for (i, (opt, glyph, label, detail)) in OPTS.iter().enumerate() {
                    let on = i == *cur;
                    let b = Rect::new(aside.x + 24.0 * s, y, aside.w - 48.0 * s, step - 6.0 * s);
                    p.rect(z + 2, b, 20.0 * s, if on { white(1.0) } else { white(0.06) });
                    p.hot(z + 5, b, 100 + i as u32);
                    let fg = if on { BLACK } else { TEXT };
                    p.icon(z + 3, &format!("edit.o.{i}.i"), *glyph, 20.0 * s, fg, b.x + 30.0 * s, b.y + b.h * 0.5);
                    let (l, d) = if *opt == Opt::Hide && *confirm_hide && on {
                        ("Confirmar: tirar da biblioteca", "A de novo para confirmar, B cancela")
                    } else if *opt == Opt::LogoOver {
                        (*label, if crate::screens::handheld::logo_overlay(&game) { "Ligada: a logo aparece sobre a capa" } else { "Desligada: só a capa" })
                    } else {
                        (*label, *detail)
                    };
                    p.text(z + 3, &format!("edit.o.{i}.t"), l, Txt::new(18.0 * s, 600, fg), b.x + 58.0 * s, b.y + b.h * 0.5 - 23.0 * s);
                    p.text(z + 3, &format!("edit.o.{i}.d"), d, Txt::new(13.0 * s, 500, if on { gray(0.0, 0.7) } else { white(0.7) }), b.x + 58.0 * s, b.y + b.h * 0.5 + 6.0 * s);
                    if *opt == Opt::LogoOver {
                        // Botão liga/desliga: o estado fica visível sem ler o texto.
                        let lit = crate::screens::handheld::logo_overlay(&game);
                        let tr = Rect::new(b.right() - 20.0 * s - 52.0 * s, b.y + (b.h - 28.0 * s) * 0.5, 52.0 * s, 28.0 * s);
                        let (track, knob) = if lit { (rgba(0.30, 0.78, 0.45, 1.0), white(1.0)) } else if on { (gray(0.0, 0.25), white(1.0)) } else { (white(0.22), white(0.9)) };
                        p.rect(z + 3, tr, 14.0 * s, track);
                        let kx = if lit { tr.right() - 24.0 * s } else { tr.x + 4.0 * s };
                        p.rect(z + 4, Rect::new(kx, tr.y + 4.0 * s, 20.0 * s, 20.0 * s), 10.0 * s, knob);
                    }
                    y += step;
                }
            }
            Page::Art { query, results, cur, in_field, .. } => {
                p.glass_alpha(z + 1, Rect::new(main.x - 20.0 * s, main.y - 10.0 * s, main.w + 40.0 * s, main.h + 20.0 * s), 32.0 * s, 0.84);
                self.draw_art(p, z + 2, main, query, results.as_deref(), *cur, *in_field)
            }
            Page::Rename { name } => {
                p.text(z + 2, "edit.rn.h", "Renomear", Txt::new(36.0 * s, 700, TEXT), main.x + 6.0 * s, main.y + 6.0 * s);
                let f = Rect::new(main.x, main.y + 80.0 * s, main.w.min(760.0 * s), 60.0 * s);
                draw_field(p, z + 2, "edit.rn.f", f, &name.text, "Nome do jogo", true);
                p.text(z + 2, "edit.rn.k", "Enter salva    Esc volta", Txt::new(13.0 * s, 600, TEXT3), main.x + 6.0 * s, f.bottom() + 16.0 * s);
            }
        }
        self.toast.draw(p, z + 30, w * 0.5, h - 24.0 * s);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_art(&self, p: &mut Painter, z: u32, r: Rect, query: &TextField, results: Option<&[(ArtMatch, Option<PathBuf>)]>, cur: usize, in_field: bool) {
        let s = p.s;
        p.text(z, "edit.art.h", "Qual jogo é este?", Txt::new(36.0 * s, 700, TEXT), r.x + 6.0 * s, r.y + 6.0 * s);
        let f = Rect::new(r.x, r.y + 64.0 * s, r.w, 60.0 * s);
        draw_field(p, z, "edit.art.f", f, &query.text, "Nome do jogo", in_field);
        p.hot(z + 5, f, 200);
        let grid = Rect::new(r.x, f.bottom() + 20.0 * s, r.w, r.bottom() - f.bottom() - 60.0 * s);
        match results {
            None => {
                p.text(z, "edit.art.st", "Buscando na Steam…", Txt::new(16.0 * s, 500, TEXT2), grid.x + 6.0 * s, grid.y);
            }
            Some([]) => {
                p.text(z, "edit.art.st", "Nada encontrado. Tente o nome em inglês ou sem o subtítulo.", Txt::new(16.0 * s, 500, TEXT2), grid.x + 6.0 * s, grid.y);
            }
            Some(v) => {
                // Grade de 2 colunas com a miniatura larga (460×215) e o nome.
                let cols = 2usize;
                let gap = 16.0 * s;
                let cw = (grid.w - gap) / cols as f32;
                let th = cw * 215.0 / 460.0;
                let ch = th + 56.0 * s;
                // Lista rolável: a linha do cursor sempre fica à vista.
                let vis_rows = (((grid.h + gap) / (ch + gap)).floor() as usize).max(1);
                let total_rows = v.len().div_ceil(cols);
                let first = (cur / cols + 1).saturating_sub(vis_rows).min(total_rows.saturating_sub(vis_rows));
                if total_rows > vis_rows {
                    let th_h = grid.h * vis_rows as f32 / total_rows as f32;
                    let y = grid.y + (grid.h - th_h) * first as f32 / (total_rows - vis_rows) as f32;
                    p.rect(z + 4, Rect::new(grid.right() + 6.0 * s, y, 4.0 * s, th_h), 2.0 * s, white(0.35));
                }
                for (i, (m, thumb)) in v.iter().enumerate() {
                    let (c, rw) = (i % cols, i / cols);
                    if rw < first || rw >= first + vis_rows {
                        continue;
                    }
                    let b = Rect::new(grid.x + c as f32 * (cw + gap), grid.y + (rw - first) as f32 * (ch + gap), cw, ch);
                    let on = !in_field && i == cur;
                    p.hot(z + 5, b, 1000 + i as u32);
                    p.glass(z, b, 20.0 * s);
                    let ti = Rect::new(b.x + 8.0 * s, b.y + 8.0 * s, b.w - 16.0 * s, th - 8.0 * s);
                    p.rect(z + 1, ti, 14.0 * s, white(0.05));
                    if let Some(t) = thumb {
                        // Fundo escurecido + imagem inteira (sem cortar o título da arte).
                        p.image_cover(z + 2, t, ti, 14.0 * s, 0.3);
                        p.image_contain(z + 3, t, ti, 1.0);
                    } else {
                        // Sem miniatura: a inicial do jogo no lugar do card em branco.
                        let ini: String = m.name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default();
                        p.text(z + 2, &format!("edit.r.{i}.i"), &ini, Txt::new(54.0 * s, 700, TEXT3), ti.x + ti.w * 0.5 - 18.0 * s, ti.y + ti.h * 0.5 - 36.0 * s);
                    }
                    if on {
                        p.focus_ring(z + 3, b, 20.0 * s);
                    }
                    let src = match (m.steam_appid, m.sgdb_id) {
                        _ if m.wiki.is_some() => "Wikipédia",
                        (Some(_), Some(_)) => "Steam + SteamGridDB",
                        (Some(_), None) => "Steam",
                        _ => "SteamGridDB",
                    };
                    let name = match m.year {
                        Some(y) => format!("{} ({y})", m.name),
                        None => m.name.clone(),
                    };
                    p.text(z + 2, &format!("edit.r.{i}.t"), &ellipsize(&name, 40), Txt::new(16.0 * s, 600, TEXT), b.x + 14.0 * s, ti.bottom() + 10.0 * s);
                    p.text(z + 2, &format!("edit.r.{i}.s"), src, Txt::new(12.0 * s, 500, TEXT3), b.x + 14.0 * s, ti.bottom() + 32.0 * s);
                }
            }
        }
        p.text(z, "edit.art.k", "A aplica    X edita o nome    B volta", Txt::new(13.0 * s, 600, TEXT3), r.x + 6.0 * s, r.bottom() - 18.0 * s);
    }
}

/// Campo de texto com cursor.
pub fn draw_field(p: &mut Painter, z: u32, slot: &str, f: Rect, value: &str, hint: &str, focus: bool) {
    let s = p.s;
    p.rect_border(z, f, 16.0 * s, white(0.06), 1.0 * s, white(0.14));
    if focus {
        p.focus_ring(z + 1, f, 16.0 * s);
    }
    let (t, c) = if value.is_empty() { (hint, TEXT3) } else { (value, TEXT) };
    let (tw, th) = p.text(z + 2, slot, t, Txt::new(19.0 * s, 500, c), f.x + 18.0 * s, f.y + (f.h - 26.0 * s) * 0.5);
    if focus {
        let cx = if value.is_empty() { f.x + 18.0 * s } else { f.x + 20.0 * s + tw };
        let ch = th.max(24.0 * s);
        p.rect(z + 3, Rect::new(cx, f.y + (f.h - ch) * 0.5, 2.0 * s, ch), 1.0 * s, white(1.0));
    }
}

/// Melhor imagem do jogo em `r`: capa/arte cortada ao centro, ou o ícone centrado num fundo.
pub fn draw_picture(p: &mut Painter, z: u32, g: &Game, r: Rect, radius: f32) -> bool {
    match g.art.picture() {
        Some(prism_library::Picture::Cover(path)) | Some(prism_library::Picture::Wide(path)) => {
            let ok = p.image_cover(z, path, r, radius, 0.3);
            p.image_contain(z + 1, path, r, 1.0);
            ok
        }
        Some(prism_library::Picture::Icon(path)) => {
            let s = p.s;
            p.gradient(z, r, radius, rgba(0.16, 0.17, 0.23, 1.0), rgba(0.06, 0.06, 0.09, 1.0), [0.0, 1.0]);
            let side = (r.w.min(r.h) * 0.5).min(128.0 * s);
            let ir = Rect::new(r.x + (r.w - side) * 0.5, r.y + (r.h - side) * 0.5, side, side);
            p.image_cover(z + 1, path, ir, 0.0, 1.0)
        }
        None => false,
    }
}
