//! Primeira abertura e o painel das mesmas opções nas Configurações.
//!
//! A primeira abertura é uma sequência de passos ([`Step`]). Hoje: "Procurando seus jogos" (o
//! scan com o estado de cada fonte, como no canvas) e "Capas automáticas" (busca online e a chave
//! opcional do SteamGridDB). O backup no Drive entra como mais um `Step`, sem mudar o resto:
//! cada passo opcional também aparece nas Configurações pela mesma tela.

use std::path::PathBuf;

use prism_ui::input::NavAction;
use prism_ui::motion::Spring;
use prism_ui::Direction;
use serde::{Deserialize, Serialize};

use super::dialogs::{self, Pick};
use super::paint::*;
use super::service::{Cmd, LibraryService, Reply};
use super::{TextField, Toast};

/// Página para gerar a chave da API do SteamGridDB (conta gratuita).
pub const SGDB_KEY_URL: &str = "https://www.steamgriddb.com/profile/preferences/api";

/// Um passo da primeira abertura.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    /// Scan das fontes, com o que cada uma achou.
    Scan,
    /// Capas online: liga/desliga e conecta o SteamGridDB (opcional).
    Art,
}

impl Step {
    /// Ordem da primeira abertura. Passos novos entram aqui.
    pub const FIRST_RUN: [Step; 2] = [Step::Scan, Step::Art];
    /// Passos que também aparecem nas Configurações.
    pub const SETTINGS: [Step; 1] = [Step::Art];

    #[allow(dead_code)]
    pub fn title(self) -> &'static str {
        match self {
            Step::Scan => "Procurando seus jogos",
            Step::Art => "Capas automáticas",
        }
    }
    fn short(self) -> &'static str {
        match self {
            Step::Scan => "Fontes de jogos",
            Step::Art => "Capas e arte",
        }
    }
}

/// O que já foi visto, gravado em `<dados>\setup.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SetupState {
    pub done: Vec<Step>,
}

impl SetupState {
    fn path() -> PathBuf {
        prism_library::Library::default_dir().join("setup.json")
    }
    pub fn load() -> Self {
        std::fs::read(Self::path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    fn save(&self) {
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let p = Self::path();
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = crate::write_whole(&p, &b);
        }
    }
    /// Passos da primeira abertura que faltam.
    pub fn pending(&self) -> Vec<Step> {
        Step::FIRST_RUN.iter().copied().filter(|s| !self.done.contains(s)).collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    FirstRun,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyState {
    Idle,
    Checking,
    Ok,
    Bad,
}

/// Controles focáveis da tela atual, em ordem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ctl {
    Continue,
    AddFolder,
    OnlineArt,
    KeyField,
    OpenSite,
    Connect,
    RemoveKey,
    Skip,
    /// Categoria da coluna das Configurações.
    Cat(usize),
}

pub struct Ctx<'a> {
    pub svc: &'a LibraryService,
    pub hwnd: isize,
}

/// Pedido para o app depois de uma ação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Out {
    Stay,
    Closed,
    /// "Adicionar jogos" nas Configurações.
    OpenAdd,
}

pub struct SetupView {
    open: bool,
    mode: Mode,
    steps: Vec<Step>,
    at: usize,
    state: SetupState,
    sources: Vec<(String, usize, f64)>,
    scanning: bool,
    games: usize,
    online_art: bool,
    has_key: bool,
    key: TextField,
    key_state: KeyState,
    focus: usize,
    ctls: Vec<Ctl>,
    toast: Toast,
    appear: Spring,
    out: crate::ui::paint::FadeOut,
    close_f: bool,
    pf: crate::ui::paint::PageFade,
    /// Tempo desde que o passo abriu (entrada em sequência dos itens).
    t: f32,
    /// Onde desenhar o gato da primeira abertura: centro e altura em px.
    badge: Option<([f32; 2], f32)>,
}

impl Default for SetupView {
    fn default() -> Self {
        Self::new()
    }
}

/// Categorias das Configurações: "Adicionar jogos" e um item por passo opcional.
fn settings_cats() -> Vec<(&'static str, Option<Step>)> {
    let mut v: Vec<(&'static str, Option<Step>)> = vec![("Adicionar jogos", None)];
    v.extend(Step::SETTINGS.iter().map(|s| (s.short(), Some(*s))));
    v
}

impl SetupView {
    pub fn new() -> Self {
        Self {
            open: false,
            mode: Mode::FirstRun,
            steps: Vec::new(),
            at: 0,
            state: SetupState::load(),
            sources: Vec::new(),
            scanning: true,
            games: 0,
            online_art: true,
            has_key: false,
            key: TextField::new(64),
            key_state: KeyState::Idle,
            focus: 0,
            ctls: Vec::new(),
            toast: Toast::default(),
            appear: Spring::expand(0.0),
            out: Default::default(),
            close_f: false,
            pf: Default::default(),
            t: 0.0,
            badge: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Foco atual, para o som de mover.
    pub fn focus_key(&self) -> u64 {
        super::focus_hash(&[self.at, self.focus])
    }

    /// Abre a primeira abertura se ainda há passos não vistos. `true` = abriu.
    pub fn open_first_run_if_needed(&mut self) -> bool {
        let pending = self.state.pending();
        if pending.is_empty() {
            return false;
        }
        self.mode = Mode::FirstRun;
        self.steps = pending;
        self.start();
        true
    }

    /// Configurações: a coluna de categorias e o painel do passo escolhido.
    pub fn open_settings(&mut self, svc: &LibraryService) {
        self.mode = Mode::Settings;
        self.steps = Step::SETTINGS.to_vec();
        self.start();
        self.focus = 0;
        svc.send(Cmd::Sources);
    }

    fn start(&mut self) {
        self.open = true;
        self.out.cancel();
        self.at = 0;
        self.focus = 0;
        self.appear.snap(0.0);
        self.appear.set_target(1.0);
        self.t = 0.0;
    }

    /// Gato da primeira abertura (centro, altura) se o passo atual mostra um.
    pub fn badge(&self) -> Option<([f32; 2], f32)> {
        if self.open { self.badge } else { None }
    }

    fn step(&self) -> Option<Step> {
        self.steps.get(self.at).copied()
    }

    /// Campo de texto em foco (a janela manda os caracteres).
    pub fn wants_text(&self) -> bool {
        self.open && self.ctls.get(self.focus) == Some(&Ctl::KeyField)
    }

    pub fn animating(&mut self, dt: f32) -> bool {
        if !self.open {
            return self.out.step(dt);
        }
        self.t += dt;
        self.appear.step(dt) | self.toast.active() | (self.t < 2.2) | (self.mode == Mode::FirstRun) | (self.scanning && self.step() == Some(Step::Scan))
    }

    /// Mouse/toque: `100 + índice` é um controle da tela; `act` = clique (executa).
    pub fn click(&mut self, id: u32, act: bool, cx: &Ctx) -> Out {
        if !self.open {
            return Out::Closed;
        }
        if id == HOT_BACK {
            return if act { self.nav(NavAction::Back, cx) } else { Out::Stay };
        }
        if id >= 100 {
            let i = (id - 100) as usize;
            if i < self.ctls.len() {
                self.focus = i;
                if act {
                    return self.nav(NavAction::Confirm, cx);
                }
            }
        }
        Out::Stay
    }

    pub fn on_reply(&mut self, r: &Reply) {
        match r {
            Reply::Games { games, scanning } => {
                self.games = games.len();
                self.scanning = *scanning;
            }
            Reply::Sources(s) => {
                self.sources = s.clone();
                self.scanning = false;
            }
            Reply::Config(c) => {
                self.online_art = c.online_art;
                self.has_key = c.steamgriddb_key.is_some();
            }
            Reply::SgdbKey { ok, set } => {
                self.key_state = if *ok { KeyState::Ok } else { KeyState::Bad };
                if *ok {
                    self.has_key = *set;
                    self.key.clear();
                    self.toast.show(if *set { "SteamGridDB conectado: buscando capas" } else { "Chave removida" });
                } else {
                    self.toast.show("O SteamGridDB recusou a chave (ou estamos sem internet)");
                }
            }
            Reply::Done(m) if self.open => self.toast.show(m.clone()),
            _ => {}
        }
    }

    pub fn char_in(&mut self, c: char, cx: &Ctx) {
        if !self.wants_text() {
            return;
        }
        if c == '\u{16}' {
            if let Some(t) = dialogs::clipboard_text(cx.hwnd) {
                self.key.paste(t.trim());
            }
        } else if !c.is_whitespace() {
            self.key.push(c);
        }
        self.key_state = KeyState::Idle;
    }

    pub fn backspace(&mut self, word: bool) {
        if self.wants_text() {
            if word {
                self.key.clear();
            } else {
                self.key.backspace();
            }
        }
    }

    fn finish_step(&mut self) {
        if let Some(st) = self.step() {
            if !self.state.done.contains(&st) {
                self.state.done.push(st);
                self.state.save();
            }
        }
        if self.mode == Mode::FirstRun {
            self.at += 1;
            self.focus = 0;
            self.t = 0.0;
            if self.at >= self.steps.len() {
                self.open = false;
                self.out.start();
            }
        }
    }

    pub fn nav(&mut self, a: NavAction, cx: &Ctx) -> Out {
        if !self.open {
            return Out::Closed;
        }
        let n = self.ctls.len().max(1);
        if self.close_f {
            match a {
                NavAction::Confirm => {
                    self.close_f = false;
                    return self.nav(NavAction::Back, cx);
                }
                NavAction::Move(Direction::Down) | NavAction::Back => self.close_f = false,
                _ => {}
            }
            return Out::Stay;
        }
        if a == NavAction::Move(Direction::Up) && self.focus == 0 && self.mode == Mode::Settings {
            self.close_f = true;
            return Out::Stay;
        }
        match a {
            NavAction::Move(Direction::Up) | NavAction::Move(Direction::Left) => self.focus = self.focus.saturating_sub(1),
            NavAction::Move(Direction::Down) | NavAction::Move(Direction::Right) | NavAction::TabNext => self.focus = (self.focus + 1).min(n - 1),
            NavAction::Back => {
                if self.mode == Mode::Settings {
                    self.open = false;
                    self.out.start();
                } else {
                    self.finish_step(); // pular
                }
            }
            NavAction::Confirm => {
                let Some(c) = self.ctls.get(self.focus).copied() else { return Out::Stay };
                match c {
                    Ctl::Continue | Ctl::Skip => self.finish_step(),
                    Ctl::AddFolder => {
                        if let Some(p) = dialogs::pick(cx.hwnd, Pick::Folder, "Escolha uma pasta com jogos") {
                            cx.svc.send(Cmd::AddGameFolder(p));
                            self.scanning = true;
                        }
                    }
                    Ctl::OnlineArt => {
                        self.online_art = !self.online_art;
                        cx.svc.send(Cmd::SetOnlineArt(self.online_art));
                    }
                    Ctl::KeyField => self.focus = (self.focus + 1).min(n - 1),
                    Ctl::OpenSite => {
                        if let Err(e) = crate::launch::shell_open(SGDB_KEY_URL) {
                            self.toast.show(e);
                        }
                    }
                    Ctl::Connect => {
                        if self.key.is_empty() {
                            self.toast.show("Cole a chave no campo (Ctrl+V)");
                        } else {
                            self.key_state = KeyState::Checking;
                            cx.svc.send(Cmd::SetSgdbKey(Some(self.key.text.trim().to_string())));
                        }
                    }
                    Ctl::RemoveKey => {
                        self.key_state = KeyState::Checking;
                        cx.svc.send(Cmd::SetSgdbKey(None));
                    }
                    Ctl::Cat(i) => match settings_cats().get(i) {
                        Some((_, None)) => {
                            self.open = false;
                            self.out.start();
                            return Out::OpenAdd;
                        }
                        Some((_, Some(st))) => {
                            self.at = self.steps.iter().position(|s| s == st).unwrap_or(0);
                            self.focus = self.ctls.iter().position(|c| !matches!(c, Ctl::Cat(_))).unwrap_or(0);
                        }
                        None => {}
                    },
                }
            }
            _ => {}
        }
        if self.open {
            Out::Stay
        } else {
            Out::Closed
        }
    }

    // ───────────────────────── Desenho ─────────────────────────

    /// Entrada em sequência: (opacidade, deslocamento em px) do item `i`.
    fn rise(&self, i: f32, s: f32) -> (f32, f32) {
        let u = ((self.t - 0.1 * i) / 0.55).clamp(0.0, 1.0);
        let e = 1.0 - (1.0 - u).powi(3);
        (e, (1.0 - e) * 30.0 * s)
    }

    pub fn draw(&mut self, p: &mut Painter, z: u32) {
        self.draw_page(p, z);
        crate::ui::paint::set_fade(1.0);
    }

    fn draw_page(&mut self, p: &mut Painter, z: u32) {
        if !self.open {
            self.badge = None;
            if !self.out.active() {
                return;
            }
        }
        let real_s = p.s;
        let (w, h) = (p.w(), p.h());
        // Em janelas baixas o conteúdo inteiro encolhe para caber.
        let need = if self.mode == Mode::Settings { 800.0 } else { 820.0 };
        let fit = (h / (need * real_s)).clamp(0.55, 1.0);
        let k = if self.open { self.appear.value.clamp(0.0, 1.0) } else { self.out.level() };
        let first = self.mode == Mode::FirstRun;
        // Na primeira abertura o fundo é preto: os cartões não desfocam o hub que está por baixo.
        let saved_glass = if first { p.glass.take() } else { None };
        p.flat_tint = if first { Some(0.9) } else { None };
        if first {
            p.rect(z, Rect::new(0.0, 0.0, w, h), 0.0, [0.0, 0.0, 0.0, k]);
            // Brilho suave atrás do texto, como o protótipo (gradiente radial branco 7%).
            let glow = Rect::new(-w * 0.1, h * 0.1, w * 0.8, h * 0.8);
            p.radial(z, glow, white(0.07 * k), white(0.0));
        } else {
            p.scrim(z, k, 0.3);
            crate::ui::paint::set_fade(k);
            crate::ui::paint::set_close_focus(self.close_f);
            p.close_button(z + 30, Rect::new(w - 48.0 * real_s - 52.0 * real_s, 48.0 * real_s, 52.0 * real_s, 52.0 * real_s), ic::CLOSE);
            crate::ui::paint::set_fade(self.pf.level(self.at as u32) * k);
        }
        p.s = real_s * fit;
        let s = p.s;
        let mut ctls = Vec::new();
        self.badge = None;
        let content = if self.mode == Mode::Settings {
            let m = 48.0 * real_s;
            let nav = Rect::new(m, m, (420.0 * s).min(w * 0.32), h - 2.0 * m);
            p.glass(z + 1, nav, 34.0 * s);
            p.icon(z + 2, "set.logo", ic::GAME, 26.0 * s, TEXT, nav.x + 38.0 * s, nav.y + 46.0 * s);
            p.text(z + 2, "set.h", "Arte e pastas", Txt::new(30.0 * s, 700, TEXT), nav.x + 70.0 * s, nav.y + 28.0 * s);
            let cur = self.step();
            for (i, (label, st)) in settings_cats().iter().enumerate() {
                let on = st.is_some() && *st == cur;
                let b = Rect::new(nav.x + 24.0 * s, nav.y + 100.0 * s + i as f32 * 70.0 * s, nav.w - 48.0 * s, 64.0 * s);
                let id = ctls.len();
                ctls.push(Ctl::Cat(i));
                p.hot(z + 6, b, 100 + id as u32);
                // Só um item parece selecionado: o foco do teclado fica no mesmo item aberto.
                let focused = id == self.focus;
                let t = crate::ui::fx::on(("set.cat", i), on);
                p.rect(z + 2, b, 20.0 * s, white(t));
                if focused {
                    p.mark(b);
                }
                if focused && !on {
                    p.focus_ring_fill(z + 3, b, 20.0 * s, 0.1);
                }
                let fg = crate::ui::fx::mix(rgba(0.894, 0.894, 0.918, 1.0), BLACK, t);
                p.text(z + 4, &format!("set.cat.{i}"), label, Txt::new(21.0 * s, 600, fg), b.x + 22.0 * s, b.y + 10.0 * s);
                let d = match st {
                    None => "Procurar e adicionar".to_string(),
                    Some(Step::Art) if self.has_key => "SteamGridDB conectado".into(),
                    Some(Step::Art) if self.online_art => "Steam e Wikipedia".into(),
                    Some(Step::Art) => "Desligadas".into(),
                    Some(Step::Scan) => format!("{} {}", self.games, if self.games == 1 { "jogo" } else { "jogos" }),
                };
                p.text(z + 4, &format!("set.catd.{i}"), &d, Txt::new(14.0 * s, 500, crate::ui::fx::mix(white(0.7), gray(0.0, 0.7), t)), b.x + 22.0 * s, b.y + 37.0 * s);
            }
            Rect::new(nav.right() + 56.0 * real_s, 72.0 * real_s, w - nav.right() - 56.0 * real_s - 96.0 * real_s, h - 144.0 * real_s)
        } else {
            Rect::new(96.0 * real_s, 0.0, w - 192.0 * real_s, h)
        };
        match self.step() {
            Some(Step::Scan) => self.draw_scan(p, z + 2, content, &mut ctls),
            Some(Step::Art) => self.draw_art(p, z + 2, content, &mut ctls),
            None => {}
        }
        if first && self.steps.len() > 1 {
            for i in 0..self.steps.len() {
                let r = Rect::new(96.0 * real_s + i as f32 * 22.0 * s, 28.0 * s, if i == self.at { 28.0 } else { 10.0 } * s, 10.0 * s);
                p.rect(z + 3, r, 5.0 * s, if i == self.at { white(1.0) } else { white(0.3) });
            }
        }
        self.ctls = ctls;
        self.focus = self.focus.min(self.ctls.len().saturating_sub(1));
        p.s = real_s;
        if first {
            p.glass = saved_glass;
            p.flat_tint = None;
        }
        self.toast.draw(p, z + 30, w * 0.5, h - 24.0 * real_s);
    }

    #[allow(clippy::too_many_arguments)]
    fn button(&self, p: &mut Painter, z: u32, slot: &str, label: &str, r: Rect, primary: bool, ctl: Ctl, ctls: &mut Vec<Ctl>) {
        let i = ctls.len();
        ctls.push(ctl);
        p.hot(z + 6, r, 100 + i as u32);
        p.pill(z, slot, label, None, r, primary, i == self.focus, 17.0 * p.s);
    }

    fn draw_scan(&mut self, p: &mut Painter, z: u32, r: Rect, ctls: &mut Vec<Ctl>) {
        let s = p.s;
        let col_w = (520.0 * s).min(r.w * 0.46);
        let title = if self.scanning { "Procurando seus jogos" } else { "Jogos encontrados" };
        let body = if self.scanning {
            "Nada para configurar. Os jogos aparecem com arte assim que cada fonte termina.".to_string()
        } else {
            format!("{} jogos na biblioteca. Faltou algum? Adicione a pasta onde ele está.", self.games)
        };
        let tst = Txt::new(52.0 * s, 700, TEXT).wrap(col_w);
        let bst = Txt::new(19.0 * s, 400, rgba(0.769, 0.769, 0.8, 1.0)).wrap(col_w);
        let (_, th) = p.measure("setup.scan.h", title, tst);
        let (_, bh) = p.measure("setup.scan.p", &body, bst);
        let total = 96.0 * s + 26.0 * s + th + 22.0 * s + bh + 34.0 * s + 52.0 * s;
        let mut y = r.y + ((r.h - total) * 0.5).max(40.0 * s);
        let mut idx = 0.0;
        let mut next = |me: &Self| {
            idx += 1.0;
            me.rise(idx, s)
        };
        // Gato à esquerda do texto, como no protótipo.
        let (a, dy) = self.rise(0.0, s);
        self.badge = Some(([r.x + 48.0 * s, y + 48.0 * s + dy], 96.0 * s));
        let _ = a;
        y += 96.0 * s + 26.0 * s;
        let (a, dy) = next(self);
        p.text(z, "setup.scan.h", title, Txt { color: fa(TEXT, a), ..tst }, r.x, y + dy);
        y += th + 22.0 * s;
        let (a, dy) = next(self);
        p.text(z, "setup.scan.p", &body, Txt { color: fa(bst.color, a), ..bst }, r.x, y + dy);
        y += bh + 34.0 * s;
        let (_, dy) = next(self);
        self.button(p, z, "setup.scan.go", "Ir para a biblioteca", Rect::new(r.x, y + dy, 240.0 * s, 52.0 * s), true, Ctl::Continue, ctls);
        self.button(p, z, "setup.scan.add", "Adicionar pasta", Rect::new(r.x + 252.0 * s, y + dy, 200.0 * s, 52.0 * s), false, Ctl::AddFolder, ctls);

        // Fontes, à direita (como o canvas), entrando uma a uma.
        let rows = self.source_rows();
        let list_w = (500.0 * s).min(r.w - col_w - 60.0 * s);
        let row_h = 72.0 * s;
        let lh = (rows.len() as f32 * row_h + 24.0 * s).min(r.h - 40.0 * s);
        let list_dy = self.rise(1.0, s).1;
        let list = Rect::new(r.right() - list_w, r.y + (r.h - lh) * 0.5 + list_dy, list_w, lh);
        p.glass(z, list, 30.0 * s);
        for (i, (name, sub, ok)) in rows.iter().enumerate() {
            let (a, rdy) = self.rise(2.0 + i as f32 * 0.7, s);
            let y = list.y + 12.0 * s + i as f32 * row_h + rdy * 0.4;
            if y + row_h > list.bottom() {
                break;
            }
            p.text(z + 1, &format!("setup.src.{i}.t"), name, Txt::new(19.0 * s, 600, fa(TEXT, a)), list.x + 26.0 * s, y + 14.0 * s);
            p.text(z + 1, &format!("setup.src.{i}.d"), sub, Txt::new(14.0 * s, 500, fa(TEXT2, a)), list.x + 26.0 * s, y + 41.0 * s);
            let g = if *ok { ic::ACCEPT } else { ic::CLOCK };
            p.icon(z + 1, &format!("setup.src.{i}.i"), g, 20.0 * s, fa(if *ok { TEXT } else { TEXT3 }, a), list.right() - 40.0 * s, y + row_h * 0.5);
            if i + 1 < rows.len() {
                p.rect(z + 1, Rect::new(list.x + 26.0 * s, y + row_h - 1.0 * s, list.w - 52.0 * s, 1.0 * s), 0.0, white(0.1 * a));
            }
        }
    }

    /// Linhas da lista de fontes: nome, resumo, pronto.
    fn source_rows(&self) -> Vec<(String, String, bool)> {
        let label = |k: &str| -> String {
            match k {
                "steam" => "Steam".into(),
                "steam-shortcut" => "Atalhos da Steam".into(),
                "epic" => "Epic Games".into(),
                "gog" => "GOG".into(),
                "xbox" => "Xbox App".into(),
                "ea" => "EA app".into(),
                "ubisoft" => "Ubisoft Connect".into(),
                "battlenet" => "Battle.net".into(),
                "itch" => "itch.io".into(),
                "amazon" => "Amazon Games".into(),
                "riot" => "Riot".into(),
                "rockstar" => "Rockstar".into(),
                "hoyoplay" => "HoYoPlay".into(),
                "exe" => "Jogos avulsos".into(),
                k if k.starts_with("emu:") => format!("Emulador {}", &k[4..]),
                k => k.to_string(),
            }
        };
        let plural = |n: usize| if n == 1 { "1 jogo".to_string() } else { format!("{n} jogos") };
        if self.sources.is_empty() {
            return vec![("Lojas, emuladores e pastas".into(), "procurando".into(), false)];
        }
        let mut found: Vec<(String, String, bool)> = self.sources.iter().filter(|(_, n, _)| *n > 0).map(|(k, n, _)| (label(k), plural(*n), true)).collect();
        let none: Vec<String> = self.sources.iter().filter(|(_, n, _)| *n == 0).map(|(k, _, _)| label(k)).collect();
        found.truncate(6);
        if !none.is_empty() {
            let names = none.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
            found.push((names, "nada instalado".into(), true));
        }
        found
    }


    fn draw_art(&mut self, p: &mut Painter, z: u32, r: Rect, ctls: &mut Vec<Ctl>) {
        let s = p.s;
        let first = self.mode == Mode::FirstRun;
        let two = r.w >= 860.0 * s;
        let gap = 48.0 * s;
        let (lx, lw, rx, rw) = if two { (r.x, r.w * 0.45, r.x + r.w * 0.45 + gap, r.w * 0.55 - gap) } else { (r.x, r.w.min(980.0 * s), r.x, r.w.min(980.0 * s)) };

        // ── Coluna do texto: por que ──
        let title = "Capas e arte dos jogos";
        let why = "O PrismHub já busca capas sozinho, na Steam e na Wikipedia. O SteamGridDB é um banco gratuito de arte feita pela comunidade: cobre o que a Steam não tem, como jogos de emulador, Epic, GOG e antigos, com capa vertical, fundo largo e logo em boa qualidade.";
        let tst = Txt::new(if first { 46.0 } else { 40.0 } * s, 700, TEXT).wrap(lw);
        let wst = Txt::new(18.0 * s, 400, rgba(0.769, 0.769, 0.8, 1.0)).wrap(lw);
        let (_, th) = p.measure("setup.art.h", title, tst);
        let (_, wh) = p.measure("setup.art.p", why, wst);
        let badge_h = if first && two { 88.0 * s + 22.0 * s } else { 0.0 };
        let sw_h = 84.0 * s;
        let btn_h = if first { 52.0 * s + 28.0 * s } else { 0.0 };
        let left_h = badge_h + th + 16.0 * s + wh + 26.0 * s + sw_h + btn_h;
        let right_h = if self.has_key { 300.0 * s } else { 520.0 * s };
        let stacked_h = left_h + 22.0 * s + right_h;
        let total = if two { left_h.max(right_h) } else { stacked_h };
        let top = r.y + ((r.h - total) * 0.5).max(if first { 40.0 * s } else { 0.0 });

        let mut idx = 0.0;
        let mut y = top;
        if badge_h > 0.0 {
            let (_, dy) = self.rise(0.0, s);
            self.badge = Some(([lx + 44.0 * s, y + 44.0 * s + dy], 88.0 * s));
            y += badge_h;
        }
        idx += 1.0;
        let (a, dy) = self.rise(idx, s);
        p.text(z, "setup.art.h", title, Txt { color: fa(TEXT, a), ..tst }, lx, y + dy);
        y += th + 16.0 * s;
        idx += 1.0;
        let (a, dy) = self.rise(idx, s);
        p.text(z, "setup.art.p", why, Txt { color: fa(wst.color, a), ..wst }, lx, y + dy);
        y += wh + 26.0 * s;
        // Interruptor geral.
        idx += 1.0;
        let (a, dy) = self.rise(idx, s);
        let card = Rect::new(lx, y + dy, lw, sw_h);
        p.glass(z, card, 26.0 * s);
        p.text(z + 1, "setup.art.sw.t", "Buscar capas na internet", Txt::new(19.0 * s, 600, fa(TEXT, a)), card.x + 24.0 * s, card.y + 16.0 * s);
        p.text(z + 1, "setup.art.sw.d", "Só o nome do jogo é enviado", Txt::new(14.0 * s, 500, fa(TEXT2, a)), card.x + 24.0 * s, card.y + 46.0 * s);
        let i = ctls.len();
        ctls.push(Ctl::OnlineArt);
        p.hot(z + 6, card, 100 + i as u32);
        p.switch(z + 1, card.right() - 84.0 * s, card.y + (card.h - 32.0 * s) * 0.5, self.online_art, i == self.focus);
        y += sw_h + 26.0 * s;

        // ── Cartão do SteamGridDB: como ──
        let (sx, sy, sw) = if two { (rx, top + ((total - right_h) * 0.5).max(0.0), rw) } else { (rx, y - 4.0 * s, rw) };
        idx += 1.0;
        let (a, dy) = self.rise(idx, s);
        let sg = Rect::new(sx, sy + dy, sw, right_h);
        p.glass(z, sg, 30.0 * s);
        let pad = 30.0 * s;
        p.cap(z + 1, "setup.sg.cap", "SteamGridDB · opcional", sg.x + pad, sg.y + 26.0 * s);
        let mut yy = sg.y + 60.0 * s;
        let steps: [(&str, &str); 3] = [
            ("Crie uma conta grátis", "É só entrar com Steam, Discord ou e-mail no site."),
            ("Gere a sua chave", "Em Preferências › API, copie a chave da API."),
            ("Cole aqui e conecte", "A chave fica só neste PC e é conferida na hora."),
        ];
        if self.has_key {
            p.icon(z + 1, "setup.sg.ok.i", ic::ACCEPT, 30.0 * s, fa(TEXT, a), sg.x + pad + 15.0 * s, yy + 18.0 * s);
            p.text(z + 1, "setup.sg.ok.t", "Conectado", Txt::new(24.0 * s, 700, fa(TEXT, a)), sg.x + pad + 48.0 * s, yy);
            let msg = match self.key_state {
                KeyState::Checking => "Conferindo a chave…",
                _ => "Jogos fora da Steam agora ganham capas limpas, fundos e logos da comunidade.",
            };
            p.text(z + 1, "setup.sg.ok.d", msg, Txt::new(16.0 * s, 500, fa(TEXT2, a)).wrap(sg.w - 2.0 * pad), sg.x + pad, yy + 46.0 * s);
            let by = sg.y + 190.0 * s;
            self.button(p, z + 1, "setup.sg.site", "Abrir o site do SteamGridDB", Rect::new(sg.x + pad, by, 270.0 * s, 52.0 * s), false, Ctl::OpenSite, ctls);
            self.button(p, z + 1, "setup.sg.rm", "Remover chave", Rect::new(sg.x + pad + 282.0 * s, by, 190.0 * s, 52.0 * s), false, Ctl::RemoveKey, ctls);
        } else {
            for (n, (t, d)) in steps.iter().enumerate() {
                let (sa, sdy) = self.rise(idx + 0.8 + n as f32 * 0.7, s);
                let cy = yy + sdy * 0.5;
                let c = Rect::new(sg.x + pad, cy + 2.0 * s, 34.0 * s, 34.0 * s);
                p.rect(z + 1, c, 17.0 * s, white(0.14 * sa));
                p.text(z + 2, &format!("setup.sg.n{n}"), &(n + 1).to_string(), Txt::new(17.0 * s, 700, fa(TEXT, sa)).align(Align::Center), c.x + c.w * 0.5, c.y + 6.0 * s);
                p.text(z + 1, &format!("setup.sg.s{n}.t"), t, Txt::new(18.0 * s, 600, fa(TEXT, sa)), c.right() + 16.0 * s, cy);
                p.text(z + 1, &format!("setup.sg.s{n}.d"), d, Txt::new(14.0 * s, 500, fa(TEXT2, sa)).wrap(sg.w - 2.0 * pad - 52.0 * s), c.right() + 16.0 * s, cy + 26.0 * s);
                yy += 66.0 * s;
            }
            let site = Rect::new(sg.x + pad, yy + 6.0 * s, 300.0 * s, 52.0 * s);
            self.button(p, z + 1, "setup.sg.site", "Abrir o site do SteamGridDB", site, true, Ctl::OpenSite, ctls);
            let f = Rect::new(sg.x + pad, site.bottom() + 20.0 * s, sg.w - 2.0 * pad, 56.0 * s);
            let fi = ctls.len();
            ctls.push(Ctl::KeyField);
            p.hot(z + 6, f, 100 + fi as u32);
            p.rect_border(z + 1, f, 16.0 * s, white(0.06), 1.0 * s, white(0.14));
            if fi == self.focus {
                p.focus_ring(z + 2, f, 16.0 * s);
            }
            let (t, c) = if self.key.text.is_empty() {
                ("Chave da API (Ctrl+V para colar)".to_string(), TEXT3)
            } else {
                let k = &self.key.text;
                let n = k.chars().count();
                let shown = if n > 8 { format!("{}…{}", k.chars().take(4).collect::<String>(), k.chars().skip(n - 4).collect::<String>()) } else { "•".repeat(n) };
                (shown, TEXT)
            };
            let (tw2, _) = p.text(z + 2, "setup.sg.f", &t, Txt::new(18.0 * s, 500, c), f.x + 18.0 * s, f.y + 15.0 * s);
            if fi == self.focus {
                let cx = if self.key.text.is_empty() { f.x + 18.0 * s } else { f.x + 20.0 * s + tw2 };
                p.rect(z + 3, Rect::new(cx, f.y + 14.0 * s, 2.0 * s, 28.0 * s), 1.0 * s, white(1.0));
            }
            let st = match self.key_state {
                KeyState::Checking => "Conferindo a chave…",
                KeyState::Bad => "Chave recusada. Confira se copiou a chave inteira.",
                _ => "",
            };
            let cy2 = f.bottom() + 16.0 * s;
            self.button(p, z + 1, "setup.sg.ok", "Conectar", Rect::new(sg.x + pad, cy2, 160.0 * s, 52.0 * s), !self.key.is_empty(), Ctl::Connect, ctls);
            if !st.is_empty() {
                p.text(z + 1, "setup.sg.st", st, Txt::new(14.0 * s, 500, TEXT2), sg.x + pad + 176.0 * s, cy2 + 16.0 * s);
            }
        }
        if first {
            let (_, dy) = self.rise(idx + 0.5, s);
            let by = if two { top + left_h - 52.0 * s } else { sg.bottom() + 24.0 * s } + dy;
            let has = self.has_key;
            self.button(p, z, "setup.art.go", if has { "Concluir" } else { "Continuar" }, Rect::new(lx, by, 200.0 * s, 52.0 * s), true, Ctl::Continue, ctls);
            if !has {
                self.button(p, z, "setup.art.skip", "Pular", Rect::new(lx + 212.0 * s, by, 140.0 * s, 52.0 * s), false, Ctl::Skip, ctls);
            }
        }
    }
}

/// A cor com a opacidade multiplicada por `a` (entrada gradual).
fn fa(c: [f32; 4], a: f32) -> [f32; 4] {
    [c[0], c[1], c[2], c[3] * a]
}
