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
            let _ = std::fs::write(p, b);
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
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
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
        self.at = 0;
        self.focus = 0;
        self.appear.snap(0.0);
        self.appear.set_target(1.0);
    }

    fn step(&self) -> Option<Step> {
        self.steps.get(self.at).copied()
    }

    /// Campo de texto em foco (a janela manda os caracteres).
    pub fn wants_text(&self) -> bool {
        self.open && self.ctls.get(self.focus) == Some(&Ctl::KeyField)
    }

    pub fn animating(&mut self, dt: f32) -> bool {
        self.open && (self.appear.step(dt) | self.toast.active() | (self.scanning && self.step() == Some(Step::Scan)))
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
            if self.at >= self.steps.len() {
                self.open = false;
            }
        }
    }

    pub fn nav(&mut self, a: NavAction, cx: &Ctx) -> Out {
        if !self.open {
            return Out::Closed;
        }
        let n = self.ctls.len().max(1);
        match a {
            NavAction::Move(Direction::Up) | NavAction::Move(Direction::Left) => self.focus = self.focus.saturating_sub(1),
            NavAction::Move(Direction::Down) | NavAction::Move(Direction::Right) | NavAction::TabNext => self.focus = (self.focus + 1).min(n - 1),
            NavAction::Back => {
                if self.mode == Mode::Settings {
                    self.open = false;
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

    pub fn draw(&mut self, p: &mut Painter, z: u32) {
        if !self.open {
            return;
        }
        let s = p.s;
        let (w, h) = (p.w(), p.h());
        let k = self.appear.value.clamp(0.0, 1.0);
        p.rect(z, Rect::new(0.0, 0.0, w, h), 0.0, [0.0, 0.0, 0.0, if self.mode == Mode::FirstRun { k } else { 0.8 * k }]);
        let mut ctls = Vec::new();
        let content = if self.mode == Mode::Settings {
            let m = 48.0 * s;
            let nav = Rect::new(m, m, (420.0 * s).min(w * 0.32), h - 2.0 * m);
            p.glass(z + 1, nav, 34.0 * s);
            p.icon(z + 2, "set.logo", ic::SETTINGS, 26.0 * s, TEXT, nav.x + 38.0 * s, nav.y + 52.0 * s);
            p.text(z + 2, "set.h", "Configurações", Txt::new(30.0 * s, 700, TEXT), nav.x + 64.0 * s, nav.y + 32.0 * s);
            let cur = self.step();
            for (i, (label, st)) in settings_cats().iter().enumerate() {
                let on = st.is_some() && *st == cur;
                let b = Rect::new(nav.x + 24.0 * s, nav.y + 100.0 * s + i as f32 * 70.0 * s, nav.w - 48.0 * s, 64.0 * s);
                let id = ctls.len();
                ctls.push(Ctl::Cat(i));
                p.rect(z + 2, b, 20.0 * s, if on { white(1.0) } else { [0.0; 4] });
                if id == self.focus {
                    p.focus_ring(z + 3, b, 20.0 * s);
                }
                let fg = if on { BLACK } else { rgba(0.894, 0.894, 0.918, 1.0) };
                p.text(z + 4, &format!("set.cat.{i}"), label, Txt::new(22.0 * s, 600, fg), b.x + 22.0 * s, b.y + 17.0 * s);
                let d = match st {
                    None => "Abrir".to_string(),
                    Some(Step::Art) if self.has_key => "SteamGridDB conectado".into(),
                    Some(Step::Art) if self.online_art => "Steam e Wikipedia".into(),
                    Some(Step::Art) => "Desligadas".into(),
                    Some(Step::Scan) => format!("{} jogos", self.games),
                };
                p.text(z + 4, &format!("set.catd.{i}"), &d, Txt::new(15.0 * s, 500, if on { gray(0.0, 0.7) } else { white(0.7) }).align(Align::End), b.right() - 22.0 * s, b.y + 22.0 * s);
            }
            Rect::new(nav.right() + 56.0 * s, 72.0 * s, w - nav.right() - 56.0 * s - 96.0 * s, h - 144.0 * s)
        } else {
            Rect::new(96.0 * s, 0.0, w - 168.0 * s, h)
        };
        match self.step() {
            Some(Step::Scan) => self.draw_scan(p, z + 2, content, &mut ctls),
            Some(Step::Art) => self.draw_art(p, z + 2, content, &mut ctls),
            None => {}
        }
        if self.mode == Mode::FirstRun && self.steps.len() > 1 {
            // Pontinhos do passo atual.
            for i in 0..self.steps.len() {
                // Pontinhos do passo, no alto (não disputam espaço com os botões).
                let r = Rect::new(96.0 * s + i as f32 * 22.0 * s, 28.0 * s, if i == self.at { 28.0 } else { 10.0 } * s, 10.0 * s);
                p.rect(z + 3, r, 5.0 * s, if i == self.at { white(1.0) } else { white(0.3) });
            }
        }
        self.ctls = ctls;
        self.focus = self.focus.min(self.ctls.len().saturating_sub(1));
        self.toast.draw(p, z + 30, w * 0.5, h - 24.0 * s);
    }

    #[allow(clippy::too_many_arguments)]
    fn button(&self, p: &mut Painter, z: u32, slot: &str, label: &str, r: Rect, primary: bool, ctl: Ctl, ctls: &mut Vec<Ctl>) {
        let i = ctls.len();
        ctls.push(ctl);
        p.pill(z, slot, label, None, r, primary, i == self.focus, 17.0 * p.s);
    }

    fn draw_scan(&self, p: &mut Painter, z: u32, r: Rect, ctls: &mut Vec<Ctl>) {
        let s = p.s;
        let col_w = (520.0 * s).min(r.w * 0.46);
        let cy = r.y + r.h * 0.5;
        p.rect(z, Rect::new(r.x, cy - 170.0 * s, 60.0 * s, 60.0 * s), 16.0 * s, white(0.08));
        p.icon(z + 1, "setup.scan.i", ic::SEARCH, 28.0 * s, TEXT, r.x + 30.0 * s, cy - 140.0 * s);
        let title = if self.scanning { "Procurando seus jogos" } else { "Jogos encontrados" };
        p.text(z, "setup.scan.h", title, Txt::new(52.0 * s, 700, TEXT).wrap(col_w), r.x, cy - 90.0 * s);
        let body = if self.scanning {
            "Nada para configurar. Os jogos aparecem com arte assim que cada fonte termina.".to_string()
        } else {
            format!("{} jogos na biblioteca. Faltou algum? Adicione a pasta onde ele está.", self.games)
        };
        p.text(z, "setup.scan.p", &body, Txt::new(19.0 * s, 400, rgba(0.769, 0.769, 0.8, 1.0)).wrap(col_w), r.x, cy - 18.0 * s);
        let by = cy + 70.0 * s;
        self.button(p, z, "setup.scan.go", "Ir para a biblioteca", Rect::new(r.x, by, 240.0 * s, 52.0 * s), true, Ctl::Continue, ctls);
        self.button(p, z, "setup.scan.add", "Adicionar pasta", Rect::new(r.x + 252.0 * s, by, 200.0 * s, 52.0 * s), false, Ctl::AddFolder, ctls);

        // Fontes, à direita (como o canvas).
        let rows = self.source_rows();
        let list_w = (500.0 * s).min(r.w - col_w - 60.0 * s);
        let row_h = 72.0 * s;
        let list = Rect::new(r.right() - list_w, cy - (rows.len() as f32 * row_h) * 0.5 - 12.0 * s, list_w, rows.len() as f32 * row_h + 24.0 * s);
        p.glass(z, list, 30.0 * s);
        for (i, (name, sub, ok)) in rows.iter().enumerate() {
            let y = list.y + 12.0 * s + i as f32 * row_h;
            p.text(z + 1, &format!("setup.src.{i}.t"), name, Txt::new(19.0 * s, 600, TEXT), list.x + 26.0 * s, y + 14.0 * s);
            p.text(z + 1, &format!("setup.src.{i}.d"), sub, Txt::new(14.0 * s, 500, TEXT2), list.x + 26.0 * s, y + 41.0 * s);
            let g = if *ok { ic::ACCEPT } else { ic::CLOCK };
            p.icon(z + 1, &format!("setup.src.{i}.i"), g, 20.0 * s, if *ok { TEXT } else { TEXT3 }, list.right() - 40.0 * s, y + row_h * 0.5);
            if i + 1 < rows.len() {
                p.rect(z + 1, Rect::new(list.x + 26.0 * s, y + row_h - 1.0 * s, list.w - 52.0 * s, 1.0 * s), 0.0, white(0.1));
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

    fn draw_art(&self, p: &mut Painter, z: u32, r: Rect, ctls: &mut Vec<Ctl>) {
        let s = p.s;
        let first = self.mode == Mode::FirstRun;
        let top = if first { r.y + ((r.h - 640.0 * s) * 0.5).max(0.0) } else { r.y };
        let tw = r.w.min(980.0 * s);
        p.text(z, "setup.art.h", "Capas automáticas", Txt::new(if first { 52.0 } else { 48.0 } * s, 700, TEXT), r.x, top);
        p.text(
            z,
            "setup.art.p",
            "Jogos sem arte ganham capa, fundo e logo da internet: primeiro pela busca pública da Steam (sem conta), depois pelo SteamGridDB, se você conectar, e por fim pela Wikipedia. Enquanto isso, cada jogo usa o ícone do próprio exe.",
            Txt::new(19.0 * s, 400, rgba(0.769, 0.769, 0.8, 1.0)).wrap(tw),
            r.x,
            top + 74.0 * s,
        );
        // Interruptor geral.
        let card = Rect::new(r.x, top + 176.0 * s, tw, 88.0 * s);
        p.glass(z, card, 28.0 * s);
        p.text(z + 1, "setup.art.sw.t", "Buscar capas na internet", Txt::new(22.0 * s, 600, TEXT), card.x + 28.0 * s, card.y + 16.0 * s);
        p.text(z + 1, "setup.art.sw.d", "Só o nome do jogo é enviado, para a Steam, o SteamGridDB e a Wikipedia", Txt::new(16.0 * s, 500, TEXT2).wrap(card.w - 160.0 * s), card.x + 28.0 * s, card.y + 50.0 * s);
        let i = ctls.len();
        ctls.push(Ctl::OnlineArt);
        p.switch(z + 1, card.right() - 100.0 * s, card.y + 28.0 * s, self.online_art, i == self.focus);

        // SteamGridDB.
        let sg = Rect::new(r.x, card.bottom() + 18.0 * s, tw, 280.0 * s);
        p.glass(z, sg, 28.0 * s);
        p.cap(z + 1, "setup.sg.cap", "SteamGridDB · opcional", sg.x + 28.0 * s, sg.y + 24.0 * s);
        let st = match (self.has_key, self.key_state) {
            (_, KeyState::Checking) => "Conferindo a chave…",
            (true, _) => "Conectado. Jogos fora da Steam ganham capas limpas, fundos e logos da comunidade.",
            (false, KeyState::Bad) => "Chave recusada. Confira se copiou a chave inteira.",
            (false, _) => "Arte da comunidade para jogos que não estão na Steam (emuladores, exclusivos, piratas). Pede uma chave grátis: crie uma conta no site, gere a chave em Preferências › API e cole aqui.",
        };
        p.text(z + 1, "setup.sg.p", st, Txt::new(16.0 * s, 500, TEXT2).wrap(sg.w - 56.0 * s), sg.x + 28.0 * s, sg.y + 52.0 * s);
        if self.has_key {
            let by = sg.y + 120.0 * s;
            self.button(p, z + 1, "setup.sg.rm", "Remover chave", Rect::new(sg.x + 28.0 * s, by, 200.0 * s, 52.0 * s), false, Ctl::RemoveKey, ctls);
        } else {
            let f = Rect::new(sg.x + 28.0 * s, sg.y + 124.0 * s, sg.w - 56.0 * s, 56.0 * s);
            let fi = ctls.len();
            ctls.push(Ctl::KeyField);
            p.rect_border(z + 1, f, 16.0 * s, white(0.06), 1.0 * s, white(0.14));
            if fi == self.focus {
                p.focus_ring(z + 2, f, 16.0 * s);
            }
            let (t, c) = if self.key.text.is_empty() {
                ("Chave da API (Ctrl+V para colar)".to_string(), TEXT3)
            } else {
                // A chave aparece mascarada, só o começo e o fim.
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
            let by = f.bottom() + 18.0 * s;
            self.button(p, z + 1, "setup.sg.site", "Abrir o site da chave", Rect::new(sg.x + 28.0 * s, by, 240.0 * s, 52.0 * s), false, Ctl::OpenSite, ctls);
            self.button(p, z + 1, "setup.sg.ok", "Conectar", Rect::new(sg.x + 280.0 * s, by, 160.0 * s, 52.0 * s), !self.key.is_empty(), Ctl::Connect, ctls);
        }
        if first {
            let by = sg.bottom() + 24.0 * s;
            let has = self.has_key;
            self.button(p, z, "setup.art.go", if has { "Concluir" } else { "Continuar" }, Rect::new(r.x, by, 200.0 * s, 52.0 * s), true, Ctl::Continue, ctls);
            if !has {
                self.button(p, z, "setup.art.skip", "Pular", Rect::new(r.x + 212.0 * s, by, 140.0 * s, 52.0 * s), false, Ctl::Skip, ctls);
            }
        }
    }
}
