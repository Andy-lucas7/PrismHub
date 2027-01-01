//! Menu "Adicionar jogos": coluna fixa com as seções (Sugestões, Lojas, Emuladores, Outros hubs,
//! À mão), itens da seção à direita e a página de escolha, onde se marcam os jogos encontrados
//! dentro de uma loja, emulador, hub ou pasta. Mesma linguagem visual da sobreposição.
//!
//! Teclado e controle: ↑↓ andam, → / A entram, ← / B voltam, Y marca todos, X adiciona.

use super::fx;
use prism_library::{AddMenu, BrowseTarget, Candidate, MenuAction, MenuItem, SectionKind};
use prism_ui::input::{hint, NavAction};
use prism_ui::motion::Spring;
use prism_ui::Direction;

use super::dialogs::{self, Pick};
use super::paint::*;
use super::service::{Cmd, LibraryService, Reply};
use super::{TextField, Toast};

pub struct Ctx<'a> {
    pub svc: &'a LibraryService,
    /// Janela dona dos seletores de arquivo.
    pub hwnd: isize,
}

enum Page {
    /// Seções à esquerda, itens à direita.
    Sections,
    /// Escolher jogos dentro de uma fonte. `items = None` enquanto procura.
    Browse { target: BrowseTarget, title: String, items: Option<Vec<Candidate>>, picked: Vec<bool>, cur: usize, top: usize },
    /// Atalho por endereço (steam://, heroic://, https://...).
    Uri { title: TextField, uri: TextField, field: usize },
}

pub struct AddMenuView {
    open: bool,
    menu: Option<AddMenu>,
    sec: usize,
    item: usize,
    top: usize,
    /// Foco na coluna da direita (itens) em vez das seções.
    right: bool,
    page: Page,
    toast: Toast,
    appear: Spring,
    out: crate::ui::paint::FadeOut,
    close_f: bool,
    pf: crate::ui::paint::PageFade,
}

impl Default for AddMenuView {
    fn default() -> Self {
        Self::new()
    }
}

fn section_glyph(k: SectionKind) -> char {
    match k {
        SectionKind::Suggestions => ic::LIGHTBULB,
        SectionKind::Stores => ic::STORE,
        SectionKind::Emulators => ic::GAME,
        SectionKind::Hubs => ic::APP,
        SectionKind::Manual => ic::ADD,
    }
}

fn item_glyph(it: &MenuItem) -> char {
    match &it.action {
        MenuAction::Browse(BrowseTarget::Suggestions) => ic::LIGHTBULB,
        MenuAction::Browse(BrowseTarget::Source(k)) if k.starts_with("emu:") => ic::GAME,
        MenuAction::Browse(BrowseTarget::Source(_)) => ic::STORE,
        MenuAction::Browse(BrowseTarget::Hub(_)) => ic::APP,
        MenuAction::Browse(BrowseTarget::Folder(_)) => ic::FOLDER,
        MenuAction::PickExe => ic::APP,
        MenuAction::PickRom => ic::DISC,
        MenuAction::PickGameFolder | MenuAction::PickRomFolder => ic::FOLDER,
        MenuAction::EnterUri => ic::LINK,
        MenuAction::LocateEmulator(_) => ic::SEARCH,
    }
}

/// Resumo da seção na coluna fixa (como o canvas: "Trocar, conquistas, save e notas").
fn section_summary(s: &prism_library::MenuSection) -> String {
    let pending: usize = s.items.iter().map(|i| i.pending).sum();
    let names = |n: usize| {
        let v: Vec<&str> = s.items.iter().filter(|i| i.available).take(n).map(|i| i.label.as_str()).collect();
        let more = s.items.iter().filter(|i| i.available).count().saturating_sub(n);
        if more > 0 {
            format!("{} e mais {more}", v.join(", "))
        } else {
            v.join(", ")
        }
    };
    match s.kind {
        SectionKind::Suggestions if pending == 0 => "Nada para revisar agora".into(),
        SectionKind::Suggestions => format!("{pending} {} ser jogo", if pending == 1 { "pode" } else { "podem" }),
        SectionKind::Stores | SectionKind::Emulators => {
            let base = names(2);
            let base = if base.is_empty() { "Nenhum encontrado".to_string() } else { base };
            if pending > 0 {
                format!("{base} · {pending} fora da biblioteca")
            } else {
                base
            }
        }
        SectionKind::Hubs => "LaunchBox, Heroic e app Xbox".into(),
        SectionKind::Manual => "Exe, ROM, pasta ou endereço".into(),
    }
}

impl AddMenuView {
    pub fn new() -> Self {
        Self {
            open: false,
            menu: None,
            sec: 0,
            item: 0,
            top: 0,
            right: false,
            page: Page::Sections,
            toast: Toast::default(),
            appear: Spring::expand(0.0),
            out: Default::default(),
            close_f: false,
            pf: Default::default(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Foco atual, para o som de mover.
    pub fn focus_key(&self) -> u64 {
        match &self.page {
            Page::Sections => super::focus_hash(&[0, self.sec, self.item, usize::from(self.right), self.top]),
            Page::Browse { cur, .. } => super::focus_hash(&[1, *cur]),
            Page::Uri { field, .. } => super::focus_hash(&[2, *field]),
        }
    }

    /// Página com campo de texto: a janela manda os caracteres para cá.
    pub fn wants_text(&self) -> bool {
        self.open && matches!(self.page, Page::Uri { .. })
    }

    pub fn open(&mut self, svc: &LibraryService) {
        self.open = true;
        self.out.cancel();
        self.page = Page::Sections;
        self.right = false;
        self.appear.snap(0.0);
        self.appear.set_target(1.0);
        svc.send(Cmd::Menu);
    }

    pub fn close(&mut self) {
        if self.open {
            self.out.start();
        }
        self.open = false;
        self.page = Page::Sections;
    }

    /// Animação em curso (pede outro quadro).
    pub fn step(&mut self, dt: f32) -> bool {
        if self.open {
            self.appear.step(dt) | self.toast.moving()
        } else {
            self.out.step(dt)
        }
    }

    pub fn on_reply(&mut self, r: &Reply) {
        match r {
            Reply::Menu(m) => {
                self.menu = Some(m.clone());
                self.clamp();
            }
            Reply::Browse(t, items) => {
                if let Page::Browse { target, items: slot, picked, cur, top, .. } = &mut self.page {
                    if target == t {
                        // Sugestões e exe avulsos começam desmarcados; o resto começa marcado.
                        let pre = !matches!(t, BrowseTarget::Suggestions | BrowseTarget::Source(_) if matches!(t, BrowseTarget::Suggestions) || matches!(t, BrowseTarget::Source(k) if k == "exe"));
                        *picked = items.iter().map(|c| pre && !c.in_library).collect();
                        *slot = Some(items.clone());
                        *cur = 0;
                        *top = 0;
                    }
                }
            }
            Reply::Done(msg) if self.open => self.toast.show(msg.clone()),
            _ => {}
        }
    }

    fn sections(&self) -> &[prism_library::MenuSection] {
        self.menu.as_ref().map_or(&[], |m| m.sections.as_slice())
    }

    fn clamp(&mut self) {
        let n = self.sections().len();
        self.sec = self.sec.min(n.saturating_sub(1));
        let k = self.sections().get(self.sec).map_or(0, |s| s.items.len());
        self.item = self.item.min(k.saturating_sub(1));
    }

    pub fn char_in(&mut self, c: char, cx: &Ctx) {
        if let Page::Uri { title, uri, field } = &mut self.page {
            let f = if *field == 0 { title } else { uri };
            if c == '\u{16}' {
                if let Some(t) = dialogs::clipboard_text(cx.hwnd) {
                    f.paste(&t);
                }
            } else {
                f.push(c);
            }
        }
    }

    pub fn backspace(&mut self, word: bool) {
        if let Page::Uri { title, uri, field } = &mut self.page {
            let f = if *field == 0 { title } else { uri };
            if word {
                f.delete_word();
            } else {
                f.backspace();
            }
        }
    }

    /// Mouse/toque: `act` = clique (executa); sem ele só move o foco (passar o mouse).
    pub fn click(&mut self, id: u32, act: bool, cx: &Ctx) {
        if !self.open {
            return;
        }
        match id {
            HOT_BACK if act => {
                self.nav(NavAction::Back, cx);
            }
            100..=199 => {
                let i = (id - 100) as usize;
                if matches!(self.page, Page::Sections) {
                    let again = i == self.sec && !self.right;
                    self.pick_section(i);
                    self.right = false;
                    if act && again {
                        self.nav(NavAction::Confirm, cx);
                    }
                }
            }
            1000.. => {
                let i = (id - 1000) as usize;
                match &mut self.page {
                    Page::Sections => {
                        let n = self.menu.as_ref().and_then(|m| m.sections.get(self.sec)).map_or(0, |s| s.items.len());
                        if i < n {
                            self.right = true;
                            self.item = i;
                            if act {
                                self.nav(NavAction::Confirm, cx);
                            }
                        }
                    }
                    Page::Browse { cur, .. } => {
                        *cur = i;
                        if act {
                            self.nav(NavAction::Confirm, cx);
                        }
                    }
                    Page::Uri { .. } => {}
                }
            }
            20 if act => {
                self.nav(NavAction::Options, cx);
            }
            21 if act => {
                self.nav(NavAction::Start, cx);
            }
            30 | 31 => {
                if let Page::Uri { field, .. } = &mut self.page {
                    *field = (id - 30) as usize;
                }
            }
            _ => {}
        }
    }

    /// Aplica uma ação de navegação. Devolve `false` se o menu fechou.
    pub fn nav(&mut self, a: NavAction, cx: &Ctx) -> bool {
        if !self.open {
            return false;
        }
        if self.close_f {
            match a {
                NavAction::Confirm | NavAction::Back => {
                    self.close_f = false;
                    self.close();
                }
                NavAction::Move(Direction::Down) => self.close_f = false,
                _ => {}
            }
            return self.open;
        }
        let top = match &self.page {
            Page::Sections => if self.right { self.item == 0 } else { self.sec == 0 },
            _ => false,
        };
        if a == NavAction::Move(Direction::Up) && top {
            self.close_f = true;
            return true;
        }
        match &mut self.page {
            Page::Sections => self.nav_sections(a, cx),
            Page::Browse { .. } => self.nav_browse(a, cx),
            Page::Uri { .. } => self.nav_uri(a, cx),
        }
        self.open
    }

    fn nav_sections(&mut self, a: NavAction, cx: &Ctx) {
        let n_sec = self.sections().len();
        let n_items = self.sections().get(self.sec).map_or(0, |s| s.items.len());
        match a {
            NavAction::Back => {
                if self.right {
                    self.right = false;
                } else {
                    self.close();
                }
            }
            NavAction::Move(Direction::Up) if !self.right => self.pick_section(self.sec.saturating_sub(1)),
            NavAction::Move(Direction::Down) if !self.right => self.pick_section((self.sec + 1).min(n_sec.saturating_sub(1))),
            NavAction::TabPrev => self.pick_section(self.sec.saturating_sub(1)),
            NavAction::TabNext => self.pick_section((self.sec + 1).min(n_sec.saturating_sub(1))),
            NavAction::Move(Direction::Right) | NavAction::Confirm if !self.right => {
                if n_items > 0 {
                    self.right = true;
                    self.item = self.item.min(n_items - 1);
                }
            }
            NavAction::Move(Direction::Left) if self.right => self.right = false,
            NavAction::Move(Direction::Up) => self.item = self.item.saturating_sub(1),
            NavAction::Move(Direction::Down) => self.item = (self.item + 1).min(n_items.saturating_sub(1)),
            NavAction::Confirm => {
                let Some(it) = self.sections().get(self.sec).and_then(|s| s.items.get(self.item)).cloned() else { return };
                self.run_item(&it, cx);
            }
            _ => {}
        }
    }

    fn pick_section(&mut self, i: usize) {
        if i != self.sec {
            self.sec = i;
            self.item = 0;
            self.top = 0;
        }
    }

    fn run_item(&mut self, it: &MenuItem, cx: &Ctx) {
        match &it.action {
            MenuAction::Browse(t) => self.browse(t.clone(), it.label.clone(), cx),
            MenuAction::PickExe => {
                if let Some(p) = dialogs::pick(cx.hwnd, Pick::Exe, "Escolha o executável do jogo") {
                    cx.svc.send(Cmd::AddExe(p));
                }
            }
            MenuAction::PickRom => {
                if let Some(p) = dialogs::pick(cx.hwnd, Pick::Rom, "Escolha a ROM ou imagem de disco") {
                    cx.svc.send(Cmd::AddRom(p));
                }
            }
            MenuAction::PickGameFolder => {
                if let Some(p) = dialogs::pick(cx.hwnd, Pick::Folder, "Escolha uma pasta com jogos") {
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string());
                    self.browse(BrowseTarget::Folder(p), name, cx);
                }
            }
            MenuAction::PickRomFolder => {
                if let Some(p) = dialogs::pick(cx.hwnd, Pick::Folder, "Escolha a pasta das ROMs") {
                    self.toast.show("Procurando ROMs na pasta…");
                    cx.svc.send(Cmd::AddRomFolder(p));
                }
            }
            MenuAction::EnterUri => {
                self.page = Page::Uri { title: TextField::new(80), uri: TextField::new(400), field: 0 };
            }
            MenuAction::LocateEmulator(id) => {
                let t = format!("Onde está o {}?", it.label);
                if let Some(exe) = dialogs::pick(cx.hwnd, Pick::Exe, &t) {
                    cx.svc.send(Cmd::LocateEmulator { id: id.clone(), exe });
                }
            }
        }
    }

    fn browse(&mut self, target: BrowseTarget, title: String, cx: &Ctx) {
        cx.svc.send(Cmd::Browse(target.clone()));
        self.page = Page::Browse { target, title, items: None, picked: Vec::new(), cur: 0, top: 0 };
    }

    fn nav_browse(&mut self, a: NavAction, cx: &Ctx) {
        let Page::Browse { target, items, picked, cur, .. } = &mut self.page else { return };
        let n = items.as_ref().map_or(0, Vec::len);
        match a {
            NavAction::Back | NavAction::Move(Direction::Left) => {
                self.page = Page::Sections;
                self.right = true;
            }
            NavAction::Move(Direction::Up) => *cur = cur.saturating_sub(1),
            NavAction::Move(Direction::Down) => *cur = (*cur + 1).min(n.saturating_sub(1)),
            NavAction::PagePrev => *cur = cur.saturating_sub(8),
            NavAction::PageNext => *cur = (*cur + 8).min(n.saturating_sub(1)),
            NavAction::Confirm => {
                if let (Some(v), Some(p)) = (items.as_ref(), picked.get_mut(*cur)) {
                    if v.get(*cur).is_some_and(|c| !c.in_library) {
                        *p = !*p;
                    }
                }
            }
            NavAction::Favorite => {
                // Marca todos; se já estavam todos marcados, desmarca.
                if let Some(v) = items.as_ref() {
                    let all = v.iter().zip(picked.iter()).all(|(c, p)| c.in_library || *p);
                    for (c, p) in v.iter().zip(picked.iter_mut()) {
                        *p = !all && !c.in_library;
                    }
                }
            }
            NavAction::Options => {
                let chosen: Vec<Candidate> = items
                    .as_ref()
                    .map(|v| v.iter().zip(picked.iter()).filter(|(_, p)| **p).map(|(c, _)| c.clone()).collect())
                    .unwrap_or_default();
                if chosen.is_empty() {
                    self.toast.show("Marque pelo menos um jogo com A");
                } else {
                    cx.svc.send(Cmd::Add(chosen));
                    self.page = Page::Sections;
                    self.right = true;
                }
            }
            NavAction::Start => {
                if let BrowseTarget::Folder(p) = target {
                    cx.svc.send(Cmd::AddGameFolder(p.clone()));
                    self.page = Page::Sections;
                    self.right = true;
                }
            }
            _ => {}
        }
    }

    fn nav_uri(&mut self, a: NavAction, cx: &Ctx) {
        let Page::Uri { title, uri, field } = &mut self.page else { return };
        match a {
            NavAction::Back => {
                self.page = Page::Sections;
                self.right = true;
            }
            NavAction::Move(Direction::Up) => *field = 0,
            NavAction::Move(Direction::Down) | NavAction::TabNext => *field = 1,
            NavAction::Confirm if *field == 0 => *field = 1,
            NavAction::Confirm => {
                if title.is_empty() || uri.is_empty() {
                    self.toast.show("Preencha o nome e o endereço");
                    return;
                }
                cx.svc.send(Cmd::AddUri { title: title.text.trim().to_string(), uri: uri.text.trim().to_string() });
                self.page = Page::Sections;
                self.right = true;
            }
            _ => {}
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
        let s = p.s;
        let (w, h) = (p.w(), p.h());
        let k = if self.open { self.appear.value.clamp(0.0, 1.0) } else { self.out.level() };
        p.scrim(z, k, 0.3);
        p.set_opacity(k);
        crate::ui::paint::set_close_focus(self.close_f);
        p.close_button(z + 30, Rect::new(w - 48.0 * s - 52.0 * s, 48.0 * s, 52.0 * s, 52.0 * s), ic::CLOSE);
        // O fade de página só vale para o conteúdo: trocar de seção não pisca os painéis, e a
        // coluna da esquerda fica estável (só entra e sai com a tela).
        let key = match &self.page {
            Page::Sections => 10,
            Page::Browse { .. } => 1,
            Page::Uri { .. } => 2,
        };
        let page_fade = self.pf.level(key) * k;
        p.set_opacity(k);

        let m = 48.0 * s;
        let col_w = (540.0 * s).min(w * 0.38);
        let slide = (1.0 - k) * 28.0 * s;
        let aside = Rect::new(m - slide, m, col_w, h - 2.0 * m);
        p.glass_alpha(z + 1, aside, 32.0 * s, 0.6);
        self.draw_aside(p, z + 2, aside);

        p.set_opacity(page_fade);
        let main = Rect::new(aside.right() + 32.0 * s + slide, m, w - aside.right() - 32.0 * s - m, h - 2.0 * m);
        match &self.page {
            Page::Sections => self.draw_items(p, z + 2, main),
            Page::Browse { .. } => self.draw_browse(p, z + 2, main),
            Page::Uri { .. } => self.draw_uri(p, z + 2, main),
        }
        self.toast.draw(p, z + 20, w * 0.5, h - 24.0 * s);
    }

    fn draw_aside(&self, p: &mut Painter, z: u32, r: Rect) {
        let s = p.s;
        let pad = 28.0 * s;
        let x = r.x + pad;
        let inner = r.w - 2.0 * pad;
        p.icon(z, "add.logo", ic::ADD, 26.0 * s, TEXT, x + 17.0 * s, r.y + pad + 17.0 * s);
        p.text(z, "add.h1", "Adicionar jogos", Txt::new(24.0 * s, 700, TEXT), x + 48.0 * s, r.y + pad);
        let mut y = r.y + pad + 60.0 * s;
        if let Some((t, a)) = super::fx::linger("add.loading", self.menu.is_none().then_some("Lendo lojas e emuladores…")) {
            p.text(z, "add.loading", &t, Txt::new(15.0 * s, 500, super::fx::fade(TEXT2, a)), x, y);
        }
        let focus_left = matches!(self.page, Page::Sections) && !self.right;
        for (i, sec) in self.sections().iter().enumerate() {
            let on = i == self.sec;
            let b = Rect::new(x, y, inner, 80.0 * s);
            let t = fx::on(("add.sec", i), on);
            p.rect(z, b, 20.0 * s, fx::mix(white(0.06), white(1.0), t));
            p.hot(z + 4, b, 100 + i as u32);
            if on && focus_left {
                p.mark(b);
            }
            let fg = fx::mix(TEXT, BLACK, t);
            let sub = fx::mix(white(0.72), gray(0.0, 0.72), t);
            p.icon(z + 2, &format!("add.sec.{i}.i"), section_glyph(sec.kind), 22.0 * s, fg, b.x + 30.0 * s, b.y + b.h * 0.5);
            p.text(z + 2, &format!("add.sec.{i}.t"), &sec.title, Txt::new(19.0 * s, 700, fg), b.x + 58.0 * s, b.y + 16.0 * s);
            let summary = ellipsize(&section_summary(sec), 46);
            p.text(z + 2, &format!("add.sec.{i}.d"), &summary, Txt::new(13.0 * s, 500, sub), b.x + 58.0 * s, b.y + 46.0 * s);
            let pending: usize = sec.items.iter().map(|i| i.pending).sum();
            if pending > 0 && sec.kind != SectionKind::Manual {
                let label = pending.to_string();
                let st = Txt::new(13.0 * s, 700, if on { white(1.0) } else { BLACK });
                let (tw, _) = p.measure(&format!("add.sec.{i}.n"), &label, st);
                let bw = (tw + 18.0 * s).max(28.0 * s);
                let br = Rect::new(b.right() - bw - 16.0 * s, b.y + b.h * 0.5 - 14.0 * s, bw, 28.0 * s);
                p.rect(z + 2, br, 14.0 * s, if on { BLACK } else { white(1.0) });
                p.mid(z + 3, &format!("add.sec.{i}.n"), &label, st.align(Align::Center), br.x + bw * 0.5, br.y + br.h * 0.5);
            }
            y += 86.0 * s;
        }
        let [ok, back, fav, opt] = [NavAction::Confirm, NavAction::Back, NavAction::Favorite, NavAction::Options].map(hint);
        let legend = match self.page {
            Page::Sections if self.right => format!("↑↓ itens    {ok} abrir    ← seções    {back} voltar"),
            Page::Sections => format!("↑↓ seções    → / {ok} itens    {back} fechar"),
            Page::Browse { .. } => format!("{ok} marcar    {fav} todos    {opt} adicionar    {back} voltar"),
            Page::Uri { .. } => "Enter próximo / adicionar    Ctrl+V colar    Esc voltar".to_string(),
        };
        p.text(z, "add.legend", &legend, Txt::new(13.0 * s, 600, TEXT3), x, r.bottom() - pad - 16.0 * s);
    }

    fn draw_items(&mut self, p: &mut Painter, z: u32, r: Rect) {
        let s = p.s;
        let Some(sec) = self.sections().get(self.sec).cloned() else { return };
        p.text(z, "add.main.h", &sec.title, Txt::new(36.0 * s, 700, TEXT), r.x + 6.0 * s, r.y + 6.0 * s);
        let card = Rect::new(r.x, r.y + 64.0 * s, r.w, r.h - 64.0 * s);
        p.glass(z, card, 24.0 * s);
        let row_h = 76.0 * s;
        let gap = 6.0 * s;
        let pad = 14.0 * s;
        let visible = (((card.h - 2.0 * pad) / (row_h + gap)).floor() as usize).max(1);
        if self.item < self.top {
            self.top = self.item;
        } else if self.item >= self.top + visible {
            self.top = self.item + 1 - visible;
        }
        if let Some((t, a)) = super::fx::linger("add.empty", sec.items.is_empty().then_some("Nada aqui por enquanto.")) {
            p.text(z + 1, "add.empty", &t, Txt::new(16.0 * s, 500, super::fx::fade(TEXT2, a)), card.x + 24.0 * s, card.y + 24.0 * s);
        }
        for (slot, i) in (self.top..sec.items.len().min(self.top + visible)).enumerate() {
            let it = &sec.items[i];
            let y = card.y + pad + slot as f32 * (row_h + gap);
            let b = Rect::new(card.x + pad, y, card.w - 2.0 * pad, row_h);
            let on = self.right && i == self.item;
            p.hot(z + 5, b, 1000 + i as u32);
            let t = fx::on(("add.it", i), on);
            if i == self.item && t < 1.0 {
                p.rect(z + 1, b, 18.0 * s, white(0.06));
            }
            if t > 0.0 {
                p.rect(z + 1, b, 18.0 * s, white(t));
            }
            if on {
                p.mark(b);
            }
            let dim = if it.available { 1.0 } else { 0.78 };
            let fg = fx::mix(white(dim), BLACK, t);
            let sub = fx::mix([0.706, 0.706, 0.737, dim], gray(0.0, 0.7), t);
            let ib = Rect::new(b.x + 14.0 * s, b.y + (row_h - 44.0 * s) * 0.5, 44.0 * s, 44.0 * s);
            p.rect(z + 2, ib, 12.0 * s, if on { gray(0.0, 0.08) } else { white(0.08) });
            // Emulador: o logo real do console que ele roda, não o ícone do emulador.
            let console = it
                .id
                .strip_prefix("emu:")
                .and_then(prism_library::emu::profile)
                .and_then(|pr| pr.platforms().into_iter().find_map(|pl| crate::ui::consoles::logo(pl.key())));
            let drew = if let Some(l) = console {
                p.image_contain(z + 3, &l, Rect::new(ib.x + 5.0 * s, ib.y + 5.0 * s, ib.w - 10.0 * s, ib.h - 10.0 * s), if on { 0.05 } else { dim })
            } else {
                let store = match &it.action {
                    MenuAction::Browse(BrowseTarget::Source(k)) if !k.starts_with("emu:") && it.icon.is_none() => crate::ui::consoles::store_icon(k),
                    _ => None,
                };
                if let Some(path) = store {
                    p.image_contain(z + 3, &path, Rect::new(ib.x + 8.0 * s, ib.y + 8.0 * s, ib.w - 16.0 * s, ib.h - 16.0 * s), if on { 0.05 } else { dim })
                } else {
                it.icon.as_ref().is_some_and(|path| p.image_cover(z + 3, path, Rect::new(ib.x + 3.0 * s, ib.y + 3.0 * s, ib.w - 6.0 * s, ib.h - 6.0 * s), 9.0 * s, dim))
                }
            };
            let is_store = matches!(&it.action, MenuAction::Browse(BrowseTarget::Source(k)) if !k.starts_with("emu:"));
            if !drew && is_store {
                // Loja sem ícone do iniciador: a sigla do nome, em vez de um glifo genérico.
                let words: Vec<&str> = it.label.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
                let mono: String = if words.len() >= 2 && words[0].chars().count() <= 3 { words[0].to_uppercase() } else { words.first().map(|w| w.chars().take(1).collect::<String>().to_uppercase()).unwrap_or_default() };
                let st = Txt::new(20.0 * s, 800, fg);
                let (tw, th) = p.measure(&format!("add.it.{slot}.m"), &mono, st);
                p.text(z + 3, &format!("add.it.{slot}.m"), &mono, st, ib.x + (ib.w - tw) * 0.5, ib.y + (ib.h - th) * 0.5);
            } else if !drew {
                p.icon(z + 3, &format!("add.it.{slot}.i"), item_glyph(it), 20.0 * s, fg, ib.x + ib.w * 0.5, ib.y + ib.h * 0.5);
            }
            p.text(z + 3, &format!("add.it.{slot}.t"), &ellipsize(&it.label, 48), Txt::new(17.0 * s, 600, fg), ib.right() + 16.0 * s, b.y + 15.0 * s);
            let detail = it.detail.clone();
            p.text(z + 3, &format!("add.it.{slot}.d"), &ellipsize(&detail, 70), Txt::new(13.0 * s, 500, sub), ib.right() + 16.0 * s, b.y + 43.0 * s);
            if it.pending > 0 {
                let label = format!("{} {}", it.pending, if it.pending == 1 { "novo" } else { "novos" });
                let st = Txt::new(13.0 * s, 700, if on { white(1.0) } else { BLACK });
                let (tw, _) = p.measure(&format!("add.it.{slot}.n"), &label, st);
                let br = Rect::new(b.right() - tw - 36.0 * s, b.y + row_h * 0.5 - 14.0 * s, tw + 20.0 * s, 28.0 * s);
                p.rect(z + 3, br, 14.0 * s, if on { BLACK } else { white(1.0) });
                p.mid(z + 4, &format!("add.it.{slot}.n"), &label, st, br.x + 10.0 * s, br.y + br.h * 0.5);
            }
        }
        scrollbar(p, z + 2, card, self.top, visible, sec.items.len());
    }

    fn draw_browse(&mut self, p: &mut Painter, z: u32, r: Rect) {
        let s = p.s;
        let Page::Browse { title, items, picked, cur, top, target } = &mut self.page else { return };
        p.text(z, "add.main.h", &ellipsize(title, 40), Txt::new(36.0 * s, 700, TEXT), r.x + 6.0 * s, r.y + 6.0 * s);
        let n_pick = picked.iter().filter(|p| **p).count();
        let sub = match items {
            None => "Procurando jogos…".to_string(),
            Some(v) if v.is_empty() => "Nenhum jogo encontrado aqui.".to_string(),
            Some(v) => {
                let fora = v.iter().filter(|c| !c.in_library).count();
                {
                    let pl = |n: usize, a: &str, b: &str| if n == 1 { a.to_string() } else { b.to_string() };
                    format!("{} {} · {fora} fora da biblioteca · {n_pick} {}", v.len(), pl(v.len(), "encontrado", "encontrados"), pl(n_pick, "marcado", "marcados"))
                }
            }
        };
        p.text(z, "add.main.sub", &sub, Txt::new(15.0 * s, 500, TEXT2), r.x + 6.0 * s, r.y + 54.0 * s);

        let footer = 72.0 * s;
        let card = Rect::new(r.x, r.y + 90.0 * s, r.w, r.h - 90.0 * s - footer);
        p.glass(z, card, 24.0 * s);
        let row_h = 64.0 * s;
        let gap = 4.0 * s;
        let pad = 12.0 * s;
        let visible = (((card.h - 2.0 * pad) / (row_h + gap)).floor() as usize).max(1);
        if *cur < *top {
            *top = *cur;
        } else if *cur >= *top + visible {
            *top = *cur + 1 - visible;
        }
        if let Some(v) = items.as_ref() {
            for (slot, i) in (*top..v.len().min(*top + visible)).enumerate() {
                let c = &v[i];
                let y = card.y + pad + slot as f32 * (row_h + gap);
                let b = Rect::new(card.x + pad, y, card.w - 2.0 * pad, row_h);
                let on = i == *cur;
                p.hot(z + 5, b, 1000 + i as u32);
                let t = fx::on(("add.c", i), on);
                if t > 0.0 {
                    p.rect(z + 1, b, 16.0 * s, white(t));
                }
                if on {
                    p.mark(b);
                }
                let dim = if c.in_library { 0.5 } else { 1.0 };
                let fg = fx::mix(white(dim), BLACK, t);
                let subc = fx::mix([0.706, 0.706, 0.737, dim], gray(0.0, 0.7), t);
                let checked = picked.get(i).copied().unwrap_or(false) || c.in_library;
                // Marcar e desmarcar: os dois ícones se cruzam.
                let m = fx::on(("add.c.k", i), checked);
                for (glyph, a, tag) in [(ic::CHECK_OFF, 1.0 - m, "k"), (ic::CHECK_ON, m, "kk")] {
                    if a > 0.0 {
                        p.icon(z + 2, &format!("add.c.{slot}.{tag}"), glyph, 22.0 * s, [fg[0], fg[1], fg[2], fg[3] * a], b.x + 28.0 * s, b.y + row_h * 0.5);
                    }
                }
                p.text(z + 2, &format!("add.c.{slot}.t"), &ellipsize(&c.game.title, if c.in_library || c.game.confidence < 100 { 34 } else { 52 }), Txt::new(17.0 * s, 600, fg), b.x + 56.0 * s, b.y + 10.0 * s);
                let mut meta = if c.game.platform.key() == "pc" { c.game.source.label().to_string() } else { format!("{} · {}", c.game.platform.label(), c.game.source.label()) };
                if !c.note.is_empty() {
                    meta.push_str(" · ");
                    meta.push_str(&c.note);
                }
                p.text(z + 2, &format!("add.c.{slot}.d"), &ellipsize(&meta, 84), Txt::new(13.0 * s, 500, subc), b.x + 56.0 * s, b.y + 37.0 * s);
                if c.in_library {
                    p.mid(z + 2, &format!("add.c.{slot}.l"), "Já na biblioteca", Txt::new(13.0 * s, 600, subc).align(Align::End), b.right() - 18.0 * s, b.y + row_h * 0.5);
                } else if c.game.confidence < 100 {
                    let conf = format!("{}%", c.game.confidence);
                    p.mid(z + 2, &format!("add.c.{slot}.l"), &conf, Txt::new(13.0 * s, 600, subc).align(Align::End), b.right() - 18.0 * s, b.y + row_h * 0.5);
                }
            }
            scrollbar(p, z + 2, card, *top, visible, v.len());
        }
        // Rodapé: adicionar os marcados (X) e, para pastas, vigiar (Start).
        let by = card.bottom() + 16.0 * s;
        let label = if n_pick == 0 { "Adicionar".to_string() } else { format!("Adicionar {n_pick}") };
        let addr = Rect::new(r.x, by, 240.0 * s, 52.0 * s);
        p.pill(z + 1, "add.btn.add", &label, Some(ic::ADD), addr, n_pick > 0, false, 16.0 * s);
        p.hot(z + 5, addr, 20);
        p.mid(z + 1, "add.btn.addk", hint(NavAction::Options), Txt::new(13.0 * s, 700, TEXT3), r.x + 252.0 * s, by + 26.0 * s);
        if matches!(target, BrowseTarget::Folder(_)) {
            let wr = Rect::new(r.x + 290.0 * s, by, 260.0 * s, 52.0 * s);
            p.pill(z + 1, "add.btn.watch", "Vigiar esta pasta", Some(ic::FOLDER), wr, false, false, 16.0 * s);
            p.hot(z + 5, wr, 21);
            p.mid(z + 1, "add.btn.watchk", hint(NavAction::Start), Txt::new(13.0 * s, 700, TEXT3), r.x + 562.0 * s, by + 26.0 * s);
        }
    }

    fn draw_uri(&self, p: &mut Painter, z: u32, r: Rect) {
        let s = p.s;
        let Page::Uri { title, uri, field } = &self.page else { return };
        p.text(z, "add.main.h", "Atalho por endereço", Txt::new(36.0 * s, 700, TEXT), r.x + 6.0 * s, r.y + 6.0 * s);
        p.text(
            z,
            "add.main.sub",
            "Para jogos que abrem por link: steam://rungameid/…, heroic://launch/…, uplay://, um site.",
            Txt::new(15.0 * s, 500, TEXT2).wrap(r.w - 12.0 * s),
            r.x + 6.0 * s,
            r.y + 54.0 * s,
        );
        let card = Rect::new(r.x, r.y + 110.0 * s, r.w, 260.0 * s);
        p.glass(z, card, 24.0 * s);
        let fields = [("Nome", &title.text, "Ex.: Hollow Knight"), ("Endereço", &uri.text, "steam://rungameid/367520")];
        for (i, (label, value, hint)) in fields.iter().enumerate() {
            let y = card.y + 22.0 * s + i as f32 * 116.0 * s;
            p.cap(z + 1, &format!("add.uri.{i}.c"), label, card.x + 24.0 * s, y);
            let b = Rect::new(card.x + 20.0 * s, y + 26.0 * s, card.w - 40.0 * s, 56.0 * s);
            p.panel(z + 1, b, 16.0 * s, white(0.06), 1.0 * s, white(0.14));
            p.hot(z + 5, b, 30 + i as u32);
            if i == *field {
                p.focus_ring(z + 2, b, 16.0 * s);
            }
            let (text, color) = if value.is_empty() { (hint.to_string(), TEXT3) } else { (value.to_string(), TEXT) };
            let (tw, _) = p.mid(z + 2, &format!("add.uri.{i}.v"), &ellipsize(&text, 70), Txt::new(18.0 * s, 500, color), b.x + 18.0 * s, b.y + b.h * 0.5);
            if i == *field {
                let cx = if value.is_empty() { b.x + 18.0 * s } else { b.x + 20.0 * s + tw };
                p.rect(z + 3, Rect::new(cx, b.y + 14.0 * s, 2.0 * s, 28.0 * s), 1.0 * s, white(1.0));
            }
        }
    }
}

/// Barra de rolagem fina à direita de `r` quando há mais itens que cabem.
pub fn scrollbar(p: &mut Painter, z: u32, r: Rect, top: usize, visible: usize, total: usize) {
    if total <= visible || total == 0 {
        return;
    }
    let s = p.s;
    let track = Rect::new(r.right() - 8.0 * s, r.y + 16.0 * s, 3.0 * s, r.h - 32.0 * s);
    let frac = visible as f32 / total as f32;
    let pos = top as f32 / (total - visible) as f32;
    let th = (track.h * frac).max(24.0 * s);
    let thumb = Rect::new(track.x, track.y + (track.h - th) * pos, track.w, th);
    p.rect(z, track, 1.5 * s, white(0.08));
    p.rect(z + 1, thumb, 1.5 * s, white(0.5));
}
