//! Popup "Editar jogo" (botão do lápis nos detalhes do jogo): aba Jogo (nome, local, tirar da
//! biblioteca) e aba Capas (todos os espaços de arte com prévia, busca online e a logo sobre a
//! capa). A busca de capa é a mesma tela do Android.

use super::fx;
use prism_library::{ArtKind, ArtMatch, Game, Launch};
use prism_ui::input::NavAction;
use prism_ui::motion::Spring;
use prism_ui::Direction;
use std::path::PathBuf;

use super::dialogs::{self, Pick};
use super::paint::*;
use super::service::{Cmd, LibraryService, Reply};
use super::{shimmer, TextField, Toast};

pub struct Ctx<'a> {
    pub svc: &'a LibraryService,
    pub hwnd: isize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Item {
    Tab(usize),
    Name,
    Location,
    OpenFolder,
    Hide,
    Slot(ArtKind),
    Search,
    LogoOver,
    Reset,
}

/// Espaços de arte, na ordem em que aparecem (rótulo, para que serve, proporção largura/altura).
const SLOTS: [(ArtKind, &str, &str, f32); 5] = [
    (ArtKind::Cover, "Capa", "Grade e carrossel", 2.0 / 3.0),
    (ArtKind::Wide, "Larga", "Cartões deitados", 460.0 / 215.0),
    (ArtKind::Hero, "Fundo", "Atrás dos detalhes", 16.0 / 9.0),
    (ArtKind::Logo, "Logo", "Nome do jogo", 2.0),
    (ArtKind::Icon, "Ícone", "Listas e atalhos", 1.0),
];

const TABS: [&str; 3] = ["Jogo", "Instalação", "Capas"];

/// Linhas focáveis do popup em cada aba.
fn rows(tab: usize) -> Vec<Vec<Item>> {
    let mut v = vec![(0..TABS.len()).map(Item::Tab).collect::<Vec<_>>()];
    if tab == 0 {
        v.extend([vec![Item::Name], vec![Item::Hide]]);
    } else if tab == 1 {
        v.extend([vec![Item::Location], vec![Item::OpenFolder]]);
    } else {
        v.push(SLOTS.iter().map(|s| Item::Slot(s.0)).collect());
        v.push(vec![Item::Search, Item::LogoOver, Item::Reset]);
    }
    v
}

fn art_path(g: &Game, k: ArtKind) -> Option<&PathBuf> {
    let a = &g.art;
    match k {
        ArtKind::Cover => a.cover.as_ref(),
        ArtKind::Wide => a.wide.as_ref(),
        ArtKind::Hero => a.hero.as_ref(),
        ArtKind::Logo => a.logo.as_ref(),
        ArtKind::Icon => a.icon.as_ref(),
    }
}

/// Imagem escolhida à mão (o `set_art_file` grava com esse prefixo).
fn is_user_art(p: &std::path::Path) -> bool {
    p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("user_"))
}

fn location(g: &Game) -> String {
    match &g.launch {
        Launch::Uri(u) => u.clone(),
        Launch::Exe { path, .. } => path.display().to_string(),
        Launch::Appx { aumid } => aumid.clone(),
        Launch::Emulator { rom, .. } => rom.display().to_string(),
    }
}

enum Page {
    Main { tab: usize, row: usize, col: usize, confirm_hide: bool },
    Art { query: TextField, seq: u64, results: Option<Vec<(ArtMatch, Option<PathBuf>)>>, cur: usize, in_field: bool },
    Rename { name: TextField },
}

const fn main_page(tab: usize, row: usize, col: usize) -> Page {
    Page::Main { tab, row, col, confirm_hide: false }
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
    /// Baixando a arte escolhida na busca.
    applying: bool,
}

impl Default for EditView {
    fn default() -> Self {
        Self::new()
    }
}

impl EditView {
    pub fn new() -> Self {
        Self { open: false, game: None, page: main_page(0, 0, 0), toast: Toast::default(), appear: Spring::expand(0.0), out: Default::default(), seq: 0, close_f: false, pf: Default::default(), applying: false }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Foco atual, para o som de mover.
    pub fn focus_key(&self) -> u64 {
        match &self.page {
            Page::Main { tab, row, col, .. } => super::focus_hash(&[0, *tab, *row, *col]),
            Page::Art { cur, in_field, .. } => super::focus_hash(&[1, *cur, usize::from(*in_field)]),
            Page::Rename { .. } => super::focus_hash(&[2]),
        }
    }

    pub fn open(&mut self, game: Game) {
        self.game = Some(game);
        self.page = main_page(0, 1, 0);
        self.close_f = false;
        self.applying = false;
        self.open = true;
        self.out.cancel();
        self.appear.snap(0.0);
        self.appear.set_target(1.0);
    }

    fn close(&mut self) {
        self.open = false;
        self.out.start();
    }

    /// Faz o que o item focado manda.
    fn activate(&mut self, item: Item, game: &Game, cx: &Ctx) {
        match item {
            Item::Tab(t) => self.page = main_page(t, 0, t),
            Item::Name => {
                let mut n = TextField::new(80);
                n.paste(&game.title);
                self.page = Page::Rename { name: n };
            }
            Item::Location => {
                let pick = if matches!(game.launch, Launch::Emulator { .. }) { Pick::Rom } else { Pick::Exe };
                if let Some(file) = dialogs::pick(cx.hwnd, pick, "Onde está o jogo") {
                    cx.svc.send(Cmd::SetLocation { id: game.id.clone(), file });
                }
            }
            Item::OpenFolder => {
                if let Some(d) = &game.install_dir {
                    if let Err(e) = crate::launch::shell_open(&d.display().to_string()) {
                        self.toast.show(format!("Não abriu: {e}"));
                    }
                } else {
                    self.toast.show("A loja não informou a pasta deste jogo".to_string());
                }
            }
            Item::Hide => {
                if let Page::Main { confirm_hide, .. } = &mut self.page {
                    if *confirm_hide {
                        cx.svc.send(Cmd::Hide(game.id.clone()));
                        self.close();
                    } else {
                        *confirm_hide = true;
                    }
                }
            }
            Item::Slot(kind) => {
                if let Some(file) = dialogs::pick(cx.hwnd, Pick::Image, "Escolha a imagem") {
                    cx.svc.send(Cmd::SetArtFile { id: game.id.clone(), kind, file });
                }
            }
            Item::Search => {
                let mut q = TextField::new(80);
                q.paste(&game.title);
                self.page = Page::Art { query: q, seq: 0, results: None, cur: 0, in_field: false };
                self.send_search(cx.svc);
            }
            Item::LogoOver => {
                let now = crate::screens::handheld::logo_overlay(game);
                prism_library::art::set_logo_override(&game.id, Some(!now));
            }
            Item::Reset => {
                prism_library::art::set_logo_override(&game.id, None);
                cx.svc.send(Cmd::ResetArt(game.id.clone()));
            }
        }
    }

    pub fn wants_text(&self) -> bool {
        self.open && matches!(&self.page, Page::Art { in_field: true, .. } | Page::Rename { .. })
    }

    pub fn animating(&mut self, dt: f32) -> bool {
        if self.open {
            self.appear.step(dt) | self.toast.moving()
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
            Reply::Done(m) if self.open => {
                self.applying = false;
                self.toast.show(m.clone());
            }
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
            Page::Main { tab, row, col, confirm_hide } => {
                let grid = rows(*tab);
                if (150..160).contains(&id) {
                    if act {
                        if let (Some(g), Some(s)) = (&self.game, SLOTS.get((id - 150) as usize)) {
                            cx.svc.send(Cmd::ClearArt { id: g.id.clone(), kind: s.0 });
                        }
                    }
                } else if id >= 100 {
                    let flat = grid.iter().enumerate().flat_map(|(r, v)| (0..v.len()).map(move |c| (r, c))).nth((id - 100) as usize);
                    if let Some((r, c)) = flat {
                        if (*row, *col) != (r, c) {
                            (*row, *col) = (r, c);
                            *confirm_hide = false;
                        }
                        confirm = act;
                    }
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
            Page::Main { row, .. } => *row == 0,
            Page::Art { in_field, .. } => *in_field,
            _ => true,
        };
        if a == NavAction::Move(Direction::Up) && at_top {
            self.close_f = true;
            return;
        }
        match &mut self.page {
            Page::Main { tab, row, col, .. } => {
                let (tab, mut r, mut c) = (*tab, *row, *col);
                let grid = rows(tab);
                let item = grid[r][c.min(grid[r].len() - 1)];
                match a {
                    NavAction::Back => self.close(),
                    NavAction::TabPrev | NavAction::TabNext => {
                        let t = (tab + if a == NavAction::TabNext { 1 } else { TABS.len() - 1 }) % TABS.len();
                        self.page = main_page(t, 0, t);
                    }
                    NavAction::Options => {
                        if let Item::Slot(kind) = item {
                            cx.svc.send(Cmd::ClearArt { id: game.id.clone(), kind });
                        }
                    }
                    NavAction::Confirm => self.activate(item, &game, cx),
                    NavAction::Move(d) => {
                        match d {
                            Direction::Up => r = r.saturating_sub(1),
                            Direction::Down => r = (r + 1).min(grid.len() - 1),
                            Direction::Left => c = c.saturating_sub(1),
                            Direction::Right => c += 1,
                        }
                        self.page = main_page(tab, r, c.min(grid[r].len() - 1));
                    }
                    _ => {}
                }
            }
            Page::Art { results, cur, in_field, .. } => {
                let n = results.as_ref().map_or(0, Vec::len);
                match a {
                    NavAction::Back if *in_field => *in_field = false,
                    NavAction::Back => self.page = main_page(2, 2, 0),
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
                            self.applying = true;
                            self.toast.show(format!("Baixando a arte de {}…", m.name));
                            self.page = main_page(2, 2, 0);
                        }
                    }
                    _ => {}
                }
            }
            Page::Rename { name } => match a {
                NavAction::Back => self.page = main_page(0, 1, 0),
                NavAction::Confirm => {
                    if !name.is_empty() {
                        cx.svc.send(Cmd::Rename { id: game.id.clone(), title: name.text.trim().to_string() });
                    }
                    self.page = main_page(0, 1, 0);
                }
                _ => {}
            },
        }
    }

    /// Quanto do popup está na tela (0 a 1), para a busca de trás dar lugar a ele.
    pub fn level(&self) -> f32 {
        if self.game.is_none() {
            0.0
        } else if self.open {
            self.appear.value.clamp(0.0, 1.0)
        } else if self.out.active() {
            self.out.level()
        } else {
            0.0
        }
    }

    // ───────────────────────── Desenho ─────────────────────────

    pub fn draw(&mut self, p: &mut Painter, z: u32) {
        self.draw_page(p, z);
        p.set_opacity(1.0);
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
        p.set_opacity(k);
        crate::ui::paint::set_close_focus(self.close_f);
        p.close_button(z + 30, Rect::new(w - 48.0 * s - 52.0 * s, 48.0 * s, 52.0 * s, 52.0 * s), ic::CLOSE);
        let key = match &self.page {
            Page::Main { .. } => 0,
            Page::Art { .. } => 1,
            _ => 2,
        };
        // Popup central.
        let pw = (1040.0 * s).min(w - 96.0 * s);
        let ph = (640.0 * s).min(h - 96.0 * s);
        let pop = Rect::new((w - pw) * 0.5, (h - ph) * 0.5, pw, ph);
        p.glass_alpha(z + 1, pop, 32.0 * s, 0.93);
        // Só o conteúdo faz a transição entre subtelas; o vidro do popup fica parado.
        p.set_opacity(self.pf.level(key as u32) * k);
        let main = Rect::new(pop.x + 36.0 * s, pop.y + 30.0 * s, pop.w - 72.0 * s, pop.h - 60.0 * s);
        match &self.page {
            Page::Main { tab, row, col, confirm_hide } => self.draw_main(p, z + 2, main, &game, *tab, (*row, *col), *confirm_hide),
            Page::Art { query, results, cur, in_field, .. } => self.draw_art(p, z + 2, main, query, results.as_deref(), *cur, *in_field),
            Page::Rename { name } => {
                p.text(z + 2, "edit.rn.h", "Renomear", Txt::new(28.0 * s, 700, TEXT), main.x, main.y);
                let f = Rect::new(main.x, main.y + 70.0 * s, main.w, 60.0 * s);
                draw_field(p, z + 2, "edit.rn.f", f, &name.text, "Nome do jogo", true);
                p.text(z + 2, "edit.rn.k", "Enter salva    Esc volta", Txt::new(13.0 * s, 600, TEXT3), main.x, f.bottom() + 16.0 * s);
            }
        }
        self.toast.draw(p, z + 30, w * 0.5, h - 24.0 * s);
    }

    fn draw_main(&self, p: &mut Painter, z: u32, r: Rect, game: &Game, tab: usize, focus: (usize, usize), confirm_hide: bool) {
        let s = p.s;
        p.text(z, "edit.title", &ellipsize(&game.title, 44), Txt::new(28.0 * s, 700, TEXT), r.x, r.y);
        let grid = rows(tab);
        let mut flat = 0u32;
        for (ri, row) in grid.iter().enumerate() {
            for (ci, item) in row.iter().enumerate() {
                let on = focus == (ri, ci) && !self.close_f;
                let id = 100 + flat;
                flat += 1;
                let slot = format!("edit.m.{tab}.{ri}.{ci}");
                match *item {
                    Item::Tab(t) => {
                        let b = Rect::new(r.x + t as f32 * 152.0 * s, r.y + 52.0 * s, 140.0 * s, 44.0 * s);
                        let sel = fx::on(("edit.tab", t), t == tab);
                        if sel < 1.0 {
                            p.panel(z, b, 22.0 * s, white(0.09), 1.5 * s, white(0.28));
                        }
                        if sel > 0.0 {
                            p.rect(z, b, 22.0 * s, white(sel));
                        }
                        if on {
                            p.focus_ring(z + 1, b, 22.0 * s);
                        }
                        p.text(z + 1, &slot, TABS[t], Txt::new(17.0 * s, 600, fx::mix(TEXT, BLACK, sel)).align(Align::Center), b.x + b.w * 0.5, b.y + 10.0 * s);
                        p.hot(z + 5, b, id);
                    }
                    Item::Slot(kind) => {
                        let k = SLOTS.iter().position(|x| x.0 == kind).unwrap_or(0);
                        let (_, label, use_, ratio) = SLOTS[k];
                        let cw = (r.w - 4.0 * 14.0 * s) / 5.0;
                        let b = Rect::new(r.x + ci as f32 * (cw + 14.0 * s), r.y + 120.0 * s, cw, 272.0 * s);
                        let lit = fx::on(("edit.slot", k), on);
                        p.panel(z, b, 20.0 * s, fx::mix(white(0.05), white(1.0), lit), 1.5 * s, white(0.24));
                        if on {
                            p.mark(b);
                        }
                        // A prévia na proporção real do espaço, dentro de uma área fixa.
                        let area = Rect::new(b.x + 10.0 * s, b.y + 10.0 * s, b.w - 20.0 * s, 160.0 * s);
                        let vw = area.w.min(area.h * ratio);
                        let vh = vw / ratio;
                        let v = Rect::new(area.x + (area.w - vw) * 0.5, area.y + (area.h - vh) * 0.5, vw, vh);
                        p.rect(z + 1, v, 10.0 * s, fx::mix(white(0.06), gray(0.0, 0.08), lit));
                        let path = art_path(game, kind);
                        match path {
                            Some(path) => {
                                p.image_contain(z + 2, path, v, 1.0);
                            }
                            None => {
                                p.text(z + 2, &format!("{slot}.e"), "Vazio", Txt::new(14.0 * s, 500, fx::mix(TEXT3, gray(0.0, 0.6), lit)).align(Align::Center), v.x + v.w * 0.5, v.y + v.h * 0.5 - 9.0 * s);
                            }
                        }
                        if self.applying || shimmer::is_fetching(&game.id) {
                            shimmer::over(p, z + 3, v, 10.0 * s, 0.2);
                        }
                        p.text(z + 2, &slot, label, Txt::new(17.0 * s, 600, fx::mix(TEXT, BLACK, lit)), b.x + 12.0 * s, b.y + 178.0 * s);
                        p.text(z + 2, &format!("{slot}.u"), use_, Txt::new(12.0 * s, 500, fx::mix(TEXT2, gray(0.0, 0.7), lit)), b.x + 12.0 * s, b.y + 204.0 * s);
                        let user = path.is_some_and(|p| is_user_art(p));
                        // Botão visível em cada espaço; "Limpar" só existe quando há escolha sua.
                        let verb = if path.is_some() { "Trocar" } else { "Escolher" };
                        let w = if user { (b.w - 28.0 * s) * 0.5 } else { b.w - 20.0 * s };
                        let go = Rect::new(b.x + 10.0 * s, b.bottom() - 42.0 * s, w, 32.0 * s);
                        p.rect(z + 3, go, 16.0 * s, fx::mix(white(1.0), BLACK, lit));
                        p.text(z + 4, &format!("{slot}.s"), verb, Txt::new(14.0 * s, 700, fx::mix(BLACK, TEXT, lit)).align(Align::Center), go.x + go.w * 0.5, go.y + 7.0 * s);
                        p.hot(z + 5, b, id);
                        if user {
                            let x = Rect::new(go.right() + 8.0 * s, go.y, w, go.h);
                            p.panel(z + 3, x, 16.0 * s, fx::mix(white(0.09), gray(0.0, 0.08), lit), 1.5 * s, fx::mix(white(0.28), gray(0.0, 0.3), lit));
                            p.text(z + 4, &format!("{slot}.x"), "Limpar", Txt::new(14.0 * s, 600, fx::mix(TEXT, BLACK, lit)).align(Align::Center), x.x + x.w * 0.5, x.y + 7.0 * s);
                            p.hot(z + 6, x, 150 + k as u32);
                        }
                    }
                    Item::Name | Item::Location | Item::OpenFolder | Item::Hide => {
                        let b = Rect::new(r.x, r.y + 120.0 * s + (ri - 1) as f32 * 96.0 * s, r.w, 82.0 * s);
                        let (label, value) = match item {
                            Item::Name => ("Nome", game.title.clone()),
                            Item::Location => ("Localização", location(game)),
                            Item::OpenFolder => {
                                let size = game.size.map(|b| format!(" · {:.1} GB", b as f64 / 1e9)).unwrap_or_default();
                                let dir = game.install_dir.as_ref().map_or_else(|| "Pasta não informada pela loja".into(), |d| d.display().to_string());
                                ("Abrir pasta de instalação", format!("{dir}{size}"))
                            }
                            _ if confirm_hide => ("Confirmar: tirar da biblioteca", "Toque de novo para confirmar".to_string()),
                            _ => ("Tirar da biblioteca", "Não volta no próximo scan".to_string()),
                        };
                        let sel = fx::on(("edit.row", tab, ri, ci), on);
                        if sel < 1.0 {
                            p.panel(z, b, 20.0 * s, white(0.08), 1.5 * s, white(0.28));
                        }
                        if sel > 0.0 {
                            p.rect(z, b, 20.0 * s, white(sel));
                        }
                        if on {
                            p.mark(b);
                        }
                        let fg = fx::mix(TEXT, BLACK, sel);
                        // Pílula com o verbo: diz que a linha é um botão e o que ele faz.
                        let verb = match item {
                            Item::Name => "Renomear",
                            Item::Location => "Alterar",
                            Item::OpenFolder => "Abrir",
                            _ if confirm_hide => "Confirmar",
                            _ => "Tirar",
                        };
                        let pill = Rect::new(b.right() - 148.0 * s, b.y + (b.h - 40.0 * s) * 0.5, 128.0 * s, 40.0 * s);
                        p.rect(z + 1, pill, 20.0 * s, fx::mix(white(1.0), BLACK, sel));
                        p.text(z + 2, &format!("{slot}.b"), verb, Txt::new(15.0 * s, 700, fx::mix(BLACK, TEXT, sel)).align(Align::Center), pill.x + pill.w * 0.5, pill.y + 10.0 * s);
                        p.text(z + 1, &slot, label, Txt::new(18.0 * s, 600, fg), b.x + 24.0 * s, b.y + 16.0 * s);
                        p.text(z + 1, &format!("{slot}.v"), &ellipsize(&value, 90), Txt::new(14.0 * s, 500, fx::mix(white(0.7), gray(0.0, 0.7), sel)), b.x + 24.0 * s, b.y + 46.0 * s);
                        p.hot(z + 5, b, id);
                    }
                    Item::Search | Item::LogoOver | Item::Reset => {
                        let cw = (r.w - 2.0 * 14.0 * s) / 3.0;
                        let b = Rect::new(r.x + ci as f32 * (cw + 14.0 * s), r.y + 412.0 * s, cw, 60.0 * s);
                        let sel = fx::on(("edit.act", tab, ri, ci), on);
                        if sel < 1.0 {
                            p.panel(z, b, 16.0 * s, white(0.09), 1.5 * s, white(0.28));
                        }
                        if sel > 0.0 {
                            p.rect(z, b, 16.0 * s, white(sel));
                        }
                        if on {
                            p.mark(b);
                        }
                        let fg = fx::mix(TEXT, BLACK, sel);
                        let (label, glyph) = match item {
                            Item::Search => ("Buscar capa online", Some(ic::SEARCH)),
                            Item::LogoOver => ("Logo sobre a capa", None),
                            _ => ("Restaurar automática", Some(ic::BACK)),
                        };
                        let tx = if let Some(g) = glyph {
                            p.icon(z + 1, &format!("{slot}.i"), g, 19.0 * s, fg, b.x + 34.0 * s, b.y + b.h * 0.5);
                            b.x + 60.0 * s
                        } else {
                            b.x + 22.0 * s
                        };
                        p.text(z + 1, &slot, label, Txt::new(17.0 * s, 600, fg), tx, b.y + 18.0 * s);
                        if *item == Item::LogoOver {
                            let lit = crate::screens::handheld::logo_overlay(game);
                            let tr = Rect::new(b.right() - 70.0 * s, b.y + 16.0 * s, 52.0 * s, 28.0 * s);
                            let l = fx::on("edit.logo", lit);
                            let off = fx::mix(white(0.28), gray(0.0, 0.35), sel);
                            p.rect(z + 1, tr, 14.0 * s, fx::mix(off, rgba(0.30, 0.78, 0.45, 1.0), l));
                            let kx = tr.x + 4.0 * s + (tr.w - 28.0 * s) * l;
                            p.rect(z + 2, Rect::new(kx, tr.y + 4.0 * s, 20.0 * s, 20.0 * s), 10.0 * s, white(1.0));
                        }
                        p.hot(z + 5, b, id);
                    }
                }
            }
        }
        let [ok, back, opt, l, r_] = [NavAction::Confirm, NavAction::Back, NavAction::Options, NavAction::TabPrev, NavAction::TabNext].map(prism_ui::input::hint);
        let hint = if tab == 2 { format!("{ok} escolhe imagem    {opt} limpa    {l}/{r_} troca de aba    {back} fecha") } else { format!("{ok} altera    {l}/{r_} troca de aba    {back} fecha") };
        p.text(z, "edit.k", &hint, Txt::new(13.0 * s, 600, TEXT3), r.x, r.bottom() - 16.0 * s);
    }

    fn draw_art(&self, p: &mut Painter, z: u32, r: Rect, query: &TextField, results: Option<&[(ArtMatch, Option<PathBuf>)]>, cur: usize, in_field: bool) {
        let s = p.s;
        p.text(z, "edit.art.h", "Qual jogo é este?", Txt::new(28.0 * s, 700, TEXT), r.x + 6.0 * s, r.y + 6.0 * s);
        let f = Rect::new(r.x, r.y + 64.0 * s, r.w, 60.0 * s);
        draw_field(p, z, "edit.art.f", f, &query.text, "Nome do jogo", in_field);
        p.hot(z + 5, f, 200);
        let grid = Rect::new(r.x, f.bottom() + 20.0 * s, r.w, r.bottom() - f.bottom() - 60.0 * s);
        // Grade de 2 colunas com a miniatura larga (460×215) e o nome.
        let cols = 2usize;
        let gap = 16.0 * s;
        let cw = (grid.w - gap) / cols as f32;
        let th = cw * 215.0 / 460.0;
        let ch = th + 56.0 * s;
        let vis_rows = (((grid.h + gap) / (ch + gap)).floor() as usize).max(1);
        let cell = |c: usize, row: usize| Rect::new(grid.x + c as f32 * (cw + gap), grid.y + row as f32 * (ch + gap), cw, ch);
        let thumb_box = |b: Rect| Rect::new(b.x + 8.0 * s, b.y + 8.0 * s, b.w - 16.0 * s, th - 8.0 * s);
        match results {
            None => {
                let st = Txt::new(16.0 * s, 500, TEXT2);
                let (tw, lh) = p.measure("edit.art.st", "Buscando na Steam…", st);
                let x = grid.right() - tw;
                p.text(z, "edit.art.st", "Buscando na Steam…", st, x, r.y + 16.0 * s);
                shimmer::sparkles(p, z, [x - 20.0 * s, r.y + 16.0 * s + lh * 0.5], 18.0 * s, TEXT2);
                // No lugar exato dos resultados, para nada pular quando eles chegam.
                for i in 0..vis_rows * cols {
                    let b = cell(i % cols, i / cols);
                    p.glass(z, b, 20.0 * s);
                    let ti = thumb_box(b);
                    shimmer::skeleton(p, z + 1, ti, 14.0 * s);
                    shimmer::skeleton(p, z + 1, Rect::new(b.x + 14.0 * s, ti.bottom() + 13.0 * s, cw * 0.6, 13.0 * s), 6.5 * s);
                    shimmer::skeleton(p, z + 1, Rect::new(b.x + 14.0 * s, ti.bottom() + 34.0 * s, cw * 0.3, 9.0 * s), 4.5 * s);
                }
            }
            Some([]) => {
                p.text(z, "edit.art.st", "Nada encontrado. Tente o nome em inglês ou sem o subtítulo.", Txt::new(16.0 * s, 500, TEXT2), grid.x + 6.0 * s, grid.y);
            }
            Some(v) => {
                // Lista rolável: a linha do cursor sempre fica à vista.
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
                    let b = cell(c, rw - first);
                    let on = !in_field && i == cur;
                    p.hot(z + 5, b, 1000 + i as u32);
                    p.glass(z, b, 20.0 * s);
                    let ti = thumb_box(b);
                    p.rect(z + 1, ti, 14.0 * s, white(0.05));
                    if let Some(t) = thumb {
                        // Fundo escurecido + imagem inteira (sem cortar o título da arte).
                        p.image_cover(z + 2, t, ti, 14.0 * s, 0.3);
                        p.image_contain(z + 3, t, ti, 1.0);
                    } else {
                        // Sem miniatura: a inicial do jogo no lugar do card em branco.
                        let ini: String = m.name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default();
                        p.text(z + 2, &format!("edit.r.{i}.i"), &ini, Txt::new(54.0 * s, 700, TEXT3).align(Align::Center), ti.x + ti.w * 0.5, ti.y + ti.h * 0.5 - 36.0 * s);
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
        p.text(z, "edit.art.k", &format!("{} aplica    {} edita o nome    {} volta", prism_ui::input::hint(NavAction::Confirm), prism_ui::input::hint(NavAction::Options), prism_ui::input::hint(NavAction::Back)), Txt::new(13.0 * s, 600, TEXT3), r.x + 6.0 * s, r.bottom() - 18.0 * s);
    }
}

/// Campo de texto com cursor.
pub fn draw_field(p: &mut Painter, z: u32, slot: &str, f: Rect, value: &str, hint: &str, focus: bool) {
    let s = p.s;
    p.panel(z, f, 16.0 * s, white(0.06), 1.0 * s, white(0.14));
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
/// Capa como ícone: a arte sem logo no fundo e a logo para pôr no centro. `None` se o jogo não
/// tem as duas (aí vale a capa como está).
pub fn card_art(g: &Game) -> Option<(&std::path::Path, &std::path::Path)> {
    fn ok(p: &Option<std::path::PathBuf>) -> Option<&std::path::Path> {
        p.as_deref().filter(|p| prism_library::art::is_image(p))
    }
    let logo = ok(&g.art.logo)?;
    // Com "logo por cima" a capa já é limpa; senão só o herói é garantidamente sem logo.
    let clean = if crate::screens::handheld::logo_overlay(g) { ok(&g.art.cover).or_else(|| ok(&g.art.hero)) } else { ok(&g.art.hero) };
    Some((clean?, logo))
}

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
