//! Modo portátil (telas de 7 a 8"), fiel ao canvas: Carrossel, Estante e Órbita, barra de ações
//! em vidro, página do jogo como folha, painel rápido e Configurações.
//!
//! O estado vive aqui; `library.rs` desenha os três estilos, `chrome.rs` o topo, a barra, a folha,
//! o painel e o splash, e `settings.rs` as configurações (que o modo tela também abre).

mod chrome;
mod library;
pub mod paint;
pub mod prefs;
pub mod settings;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use prism_library::{Game, Platform};
use prism_ui::input::NavAction;
use prism_ui::motion::Spring;

/// Pílula de seleção que troca com fade: apaga na anterior e acende na nova, sem deslizar.
pub(super) struct PillFade {
    pub prev: usize,
    pub cur: usize,
    pub t: Spring,
}

impl PillFade {
    pub fn new(i: usize) -> Self {
        Self { prev: i, cur: i, t: Spring::tactile(1.0).with_rest(0.002, 0.01) }
    }
    pub fn go(&mut self, i: usize) {
        if i != self.cur {
            self.prev = self.cur;
            self.cur = i;
            self.t.snap(0.0);
            self.t.set_target(1.0);
        }
    }
    pub fn snap(&mut self, i: usize) {
        self.prev = i;
        self.cur = i;
        self.t.snap(1.0);
    }
    /// (índice, opacidade) das duas pílulas: a que apaga e a que acende.
    pub fn parts(&self) -> [(usize, f32); 2] {
        let a = self.t.value.clamp(0.0, 1.0);
        [(self.prev, 1.0 - a), (self.cur, a)]
    }
}
use prism_ui::Direction;

use crate::system::controls;
use crate::system::radios::{self, RadioWhich, Radios};
use crate::system::{DeviceStatus, StatusMonitor};
use paint::Painter;
pub use prefs::{Family, LibraryStyle, Prefs};
pub(crate) use library::logo_overlay;
use settings::Settings;

/// Pedidos que o app resolve (o modo portátil não abre processos de jogo sozinho).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Launch(usize),
    Rescan,
    /// Abre a tela da chave do SteamGridDB e das pastas de jogos.
    Setup,
    /// Abre o menu de adicionar jogos.
    Add,
    /// Editar o visual (capa, logo, ícone) do jogo em foco.
    Edit,
}

/// Teclas cruas além do vocabulário do prism-ui.
const VK_H: u32 = 0x48;
const VK_C: u32 = 0x43;

/// Seções da folha do jogo (o canvas).
const SECTIONS: [&str; 5] = ["Visão geral", "Conquistas", "Saves", "Controle", "Início"];

pub struct Handheld {
    pub prefs: Prefs,
    status: StatusMonitor,
    pub(crate) dev: DeviceStatus,
    gpu_name: String,

    // Biblioteca.
    tab: usize,
    tabs: Vec<(String, Option<Platform>)>,
    list: Vec<usize>,
    index: usize,
    pos: Spring,
    tab_x: PillFade,
    press: Spring,
    fav_pop: Spring,

    // Fundo: arte do jogo em foco, com troca suave.
    bg_cur: Option<PathBuf>,
    bg_prev: Option<PathBuf>,
    bg_t: Spring,

    // Folha do jogo.
    sheet: bool,
    sheet_t: Spring,
    sheet_focus: usize,
    section: usize,

    // Painel rápido.
    quick: bool,
    /// Foco (seta/joystick) no botão do gato do cabeçalho.
    pub(crate) cat_focus: bool,
    /// Linha da grade (animada) que o estilo Grade mostra no topo.
    pub(crate) grid_row: f32,
    /// Foco da Grade: a capa anterior apaga e a nova acende, sem deslizar.
    pub(crate) grid_f: PillFade,
    /// Foco no topo: 0 = gato, 1..=n = abas, n+1 = botão de estilo.
    hf: Option<usize>,
    /// Foco na barra de baixo: 0 = editar, 1 = favorito, 2 = mais.
    bar: Option<usize>,
    quick_t: Spring,
    quick_focus: usize,
    volume: Option<f32>,
    brightness: Option<u8>,
    brightness_ctl: Option<controls::Brightness>,
    pending_brightness: Option<std::sync::mpsc::Receiver<Option<u8>>>,
    shutdown_armed: Option<Instant>,

    // Configurações.
    pub(crate) settings: Option<Settings>,
    settings_t: Spring,

    // Splash de abertura do jogo.
    launching: Option<(String, Instant)>,
    splash_t: Spring,
    clock: f32,

    toast: Option<(String, Instant)>,

    // Rádios (Wi-Fi e Bluetooth) lidos ao abrir o painel rápido e trocados direto.
    pub(crate) radios: Radios,
    radios_rx: Option<std::sync::mpsc::Receiver<Radios>>,
    radio_set_rx: Option<std::sync::mpsc::Receiver<(Radios, bool)>>,

    // Mouse e toque.
    drag: Option<Drag>,
    /// Posição do mouse (px da janela), para o destaque de hover.
    hover: Option<[f32; 2]>,
    hl: std::cell::Cell<[f32; 4]>,
    hl_a: std::cell::Cell<f32>,
    hl_z: std::cell::Cell<u32>,
    hl_hit: std::cell::Cell<Option<Hit>>,
    hl_t: std::cell::Cell<Option<Instant>>,
    pub(crate) drag_step: f32,
    /// Estilo em tela (só troca no meio da transição).
    shown: Option<prefs::LibraryStyle>,
    /// 0 a 1: véu escuro da troca de estilo.
    pub style_fade: f32,
}

/// Algo clicável na tela (registrado no desenho de cada quadro).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    /// Cobre o que está atrás (painel, barra) sem fazer nada.
    Block,
    /// Card da biblioteca (índice na lista filtrada).
    Card(usize),
    Tab(usize),
    Fav,
    More,
    Edit,
    Play,
    SheetBack,
    SheetPlay,
    SheetStore,
    Section(usize),
    QuickScrim,
    Quick(QuickItem),
    /// Slider do painel rápido: item, x e largura da trilha.
    QuickSlider(QuickItem, f32, f32),
    SetCat(usize),
    /// Botão de fechar das configurações.
    SetClose,
    SetRow(usize),
    SetOption(usize, usize),
    SetStyle(usize, usize),
    /// Botão do topo que passa para o próximo estilo da biblioteca.
    StyleCycle,
    /// Gato do canto superior esquerdo: abre o painel rápido.
    Menu,
    /// Slider das configurações: linha, x e largura da trilha.
    SetSlider(usize, f32, f32),
}

/// Arrasto em andamento (mouse com botão apertado ou dedo na tela).
struct Drag {
    start: [f32; 2],
    last_x: f32,
    last_t: Instant,
    /// Velocidade horizontal (px/s), suavizada: decide o swipe.
    vel: f32,
    hit: Option<Hit>,
    moved: bool,
    pos0: f32,
}

impl Handheld {
    pub fn new(status: StatusMonitor, gpu_name: &str) -> Self {
        let prefs = Prefs::load();
        Self {
            prefs,
            dev: status.get(),
            status,
            gpu_name: gpu_name.to_string(),
            tab: 0,
            tabs: vec![("Tudo".into(), None)],
            list: Vec::new(),
            index: 0,
            pos: Spring::carousel(0.0).with_rest(0.002, 0.01),
            tab_x: PillFade::new(0),
            press: Spring::tactile(1.0),
            fav_pop: Spring::tactile(1.0),
            bg_cur: None,
            bg_prev: None,
            bg_t: Spring::expand(1.0),
            sheet: false,
            sheet_t: Spring::expand(0.0),
            sheet_focus: 0,
            section: 0,
            quick: false,
            cat_focus: false,
            grid_row: 0.0,
            grid_f: PillFade::new(0),
            hf: None,
            bar: None,
            quick_t: Spring::expand(0.0),
            quick_focus: 0,
            volume: None,
            brightness: None,
            brightness_ctl: None,
            pending_brightness: None,
            shutdown_armed: None,
            settings: None,
            settings_t: Spring::expand(0.0),
            launching: None,
            splash_t: Spring::expand(0.0),
            clock: 0.0,
            toast: None,
            radios: Radios::default(),
            radios_rx: None,
            radio_set_rx: None,
            drag: None,
            hover: None,
            hl: std::cell::Cell::new([0.0; 4]),
            hl_a: std::cell::Cell::new(0.0),
            hl_z: std::cell::Cell::new(0),
            hl_hit: std::cell::Cell::new(None),
            hl_t: std::cell::Cell::new(None),
            drag_step: 230.0,
            shown: None,
            style_fade: 0.0,
        }
    }

    /// Tela integrada de notebook ou portátil: há bateria e a tela é pequena.
    fn auto_handheld(&self) -> bool {
        self.dev.battery.is_some() && crate::system::device::primary_diagonal_inches().is_some_and(|d| d < 17.5)
    }

    /// Estilo desenhado agora (muda no meio da transição).
    pub fn style(&self) -> prefs::LibraryStyle {
        self.shown.unwrap_or_else(|| self.prefs.wanted(self.auto_handheld()))
    }

    /// Próximo estilo da lista (vale para todas as telas).
    pub fn cycle_style(&mut self) {
        let cur = self.prefs.wanted(self.auto_handheld());
        let all = prefs::LibraryStyle::ALL;
        let i = all.iter().position(|s| *s == cur).map_or(0, |i| (i + 1) % all.len());
        self.prefs.style = Some(all[i]);
        self.prefs.save();
        crate::sfx::intent(prism_cat::sound::Sfx::Layout);
    }

    /// Anda a transição entre estilos: escurece, troca e clareia. Devolve `true` se mexeu.
    pub fn tick_style(&mut self, dt: f32) -> bool {
        let want = self.prefs.wanted(self.auto_handheld());
        let cur = *self.shown.get_or_insert(want);
        if cur != want {
            self.style_fade = (self.style_fade + dt / 0.22).min(1.0);
            if self.style_fade >= 1.0 {
                self.shown = Some(want);
            }
            return true;
        }
        if self.style_fade > 0.0 {
            self.style_fade = (self.style_fade - dt / 0.34).max(0.0);
            return true;
        }
        false
    }

    /// O modo portátil é o que aparece agora? (Carrossel, Estante e Órbita; os outros são o modo tela.)
    pub fn is_active(&self) -> bool {
        self.style().is_handheld()
    }

    /// Quem tem o foco agora (muda quando o foco anda, por qualquer entrada): base do som de mover.
    /// O primeiro número diz qual camada manda; trocar de camada não conta como mover.
    pub fn focus_key(&self) -> (u8, u64) {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let layer = if let Some(s) = &self.settings {
            s.focus_key().hash(&mut h);
            1u8
        } else if self.quick {
            self.quick_focus.hash(&mut h);
            2
        } else if self.sheet {
            (self.sheet_focus, self.section).hash(&mut h);
            3
        } else {
            (self.tab, self.index, self.hf, self.bar, self.cat_focus).hash(&mut h);
            4
        };
        (layer, h.finish())
    }

    /// Camadas abertas por cima da biblioteca (bits): abrir toca "abrir", fechar toca "voltar".
    pub fn layer_bits(&self) -> u8 {
        u8::from(self.settings.is_some()) | u8::from(self.quick) << 1 | u8::from(self.sheet) << 2
    }

    /// As configurações estão abertas (por cima de qualquer modo).
    pub fn settings_open(&self) -> bool {
        self.settings.is_some() || self.settings_t.value > 0.01
    }

    pub fn open_settings(&mut self) {
        self.open_settings_at(0);
    }

    /// Abre as configurações numa categoria (1 = Biblioteca).
    pub fn open_settings_at(&mut self, cat: usize) {
        if self.settings.is_none() {
            self.settings = Some(Settings::new(&self.gpu_name).with_cat(cat));
            self.settings_t.set_target(1.0);
        }
    }

    /// Recalcula abas e a lista filtrada quando a biblioteca muda.
    pub fn sync_games(&mut self, games: &[Game]) {
        let keep = self.list.get(self.index).and_then(|&i| games.get(i)).map(|g| g.id.clone());
        let mut tabs: Vec<(String, Option<Platform>)> = vec![("Tudo".into(), None)];
        if !self.prefs.all_together {
            for g in games {
                if !tabs.iter().any(|(_, p)| p.as_ref() == Some(&g.platform)) {
                    tabs.push((g.platform.label().to_string(), Some(g.platform.clone())));
                }
            }
        }
        self.tabs = tabs;
        self.tab = self.tab.min(self.tabs.len() - 1);
        self.refilter(games);
        if let Some(id) = keep {
            if let Some(k) = self.list.iter().position(|&i| games[i].id == id) {
                self.index = k;
                self.pos.snap(k as f32);
            }
        }
    }

    fn refilter(&mut self, games: &[Game]) {
        let want = self.tabs.get(self.tab).and_then(|t| t.1.clone());
        self.list = (0..games.len()).filter(|&i| want.as_ref().is_none_or(|p| games[i].platform == *p)).collect();
        self.index = self.index.min(self.list.len().saturating_sub(1));
        self.pos.snap(self.index as f32);
    }

    pub fn focused<'g>(&self, games: &'g [Game]) -> Option<&'g Game> {
        self.list.get(self.index).and_then(|&i| games.get(i))
    }

    /// Teclas cruas: H abre o painel rápido, C as configurações.
    pub fn raw_key(&mut self, vk: u32) -> bool {
        match vk {
            VK_H if self.settings.is_none() && !self.sheet => {
                self.set_quick(!self.quick);
                true
            }
            VK_C if self.settings.is_none() => {
                self.open_settings();
                true
            }
            _ => false,
        }
    }

    fn set_quick(&mut self, open: bool) {
        self.quick = open;
        self.quick_t.set_target(if open { 1.0 } else { 0.0 });
        if open {
            self.quick_focus = 0;
            self.shutdown_armed = None;
            // Volume e brilho são lidos ao abrir (o brilho custa ~0,5 s: numa thread).
            self.volume = controls::volume();
            if self.radio_set_rx.is_none() {
                self.radios_rx = Some(radios::read());
            }
            if self.brightness_ctl.is_none() {
                self.brightness_ctl = Some(controls::Brightness::start());
                let (tx, rx) = std::sync::mpsc::channel();
                let _ = std::thread::Builder::new()
                    .name("prismhub-read-brightness".into())
                    .spawn(move || {
                        let _ = tx.send(controls::read_brightness());
                    });
                self.pending_brightness = Some(rx);
            }
        }
    }

    fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    /// Ação de navegação (teclado, controle). Pode pedir algo ao app.
    pub fn action(&mut self, a: NavAction, games: &[Game]) -> Option<Command> {
        if let Some(s) = &mut self.settings {
            let out = s.action(a, &mut self.prefs, &self.status, &mut self.dev, games);
            match out {
                settings::Outcome::Stay => {}
                settings::Outcome::Close => {
                    self.prefs.save();
                    self.settings = None;
                    self.settings_t.set_target(0.0);
                    self.sync_games(games);
                }
                settings::Outcome::Rescan => return Some(Command::Rescan),
                settings::Outcome::Setup => return Some(Command::Setup),
                settings::Outcome::Add => return Some(Command::Add),
                settings::Outcome::PrefsChanged => {
                    self.prefs.save();
                    self.sync_games(games);
                }
            }
            return None;
        }
        if self.launching.is_some() {
            return None;
        }
        if self.quick {
            return self.quick_action(a);
        }
        if self.sheet {
            return self.sheet_action(a);
        }
        if self.hf.is_some() {
            return self.header_action(a, games);
        }
        if self.bar.is_some() {
            return self.bar_action(a, games);
        }
        if self.style() == prefs::LibraryStyle::Gallery && !self.list.is_empty() {
            let cols = library::GRID_COLS;
            match a {
                NavAction::Move(Direction::Up) if self.index >= cols => {
                    self.index -= cols;
                    self.pos.set_target(self.index as f32);
                    return None;
                }
                NavAction::Move(Direction::Down) if (self.index / cols + 1) * cols < self.list.len() => {
                    self.index = (self.index + cols).min(self.list.len() - 1);
                    self.pos.set_target(self.index as f32);
                    return None;
                }
                _ => {}
            }
        }
        if !self.list.is_empty() {
            match a {
                NavAction::Move(Direction::Up) => {
                    self.set_header_focus(Some(if self.tabs.len() > 1 { 1 + self.tab } else { 0 }));
                    return None;
                }
                NavAction::Move(Direction::Down) => {
                    self.bar = Some(0);
                    return None;
                }
                _ => {}
            }
        }
        match a {
            NavAction::Move(Direction::Left) => self.step_focus(-1),
            NavAction::Move(Direction::Right) => self.step_focus(1),
            NavAction::PagePrev => self.step_focus(-5),
            NavAction::PageNext => self.step_focus(5),
            NavAction::TabPrev | NavAction::TabNext if self.tabs.len() > 1 => {
                let n = self.tabs.len();
                self.tab = if a == NavAction::TabNext { (self.tab + 1) % n } else { (self.tab + n - 1) % n };
                self.index = 0;
                self.refilter(games);
                self.tab_x.go(self.tab);
            }
            NavAction::Confirm if !self.list.is_empty() => {
                self.press.snap(0.96);
                self.press.set_target(1.0);
                return Some(Command::Launch(usize::MAX));
            }
            NavAction::Options if !self.list.is_empty() => {
                self.press.snap(0.96);
                self.press.set_target(1.0);
                self.open_sheet();
            }
            NavAction::Favorite => self.toggle_favorite(games),
            NavAction::Home => self.set_quick(true),
            NavAction::Start => self.open_settings(),
            _ => {}
        }
        None
    }

    fn set_header_focus(&mut self, f: Option<usize>) {
        if self.cat_focus && f != Some(0) {
            crate::ui::mark::focus_left();
        }
        self.hf = f;
        self.cat_focus = f == Some(0);
    }

    /// Setas no topo: gato, abas e botão de estilo.
    fn header_action(&mut self, a: NavAction, games: &[Game]) -> Option<Command> {
        let Some(i) = self.hf else { return None };
        let last = self.tabs.len() + 1;
        match a {
            NavAction::Move(Direction::Left) => self.set_header_focus(Some(i.saturating_sub(1))),
            NavAction::Move(Direction::Right) => self.set_header_focus(Some((i + 1).min(last))),
            NavAction::Move(Direction::Down) | NavAction::Back => self.set_header_focus(None),
            NavAction::Move(Direction::Up) => {}
            NavAction::Confirm | NavAction::Options => {
                if i == 0 {
                    self.set_header_focus(None);
                    self.set_quick(true);
                } else if i == last {
                    self.cycle_style();
                } else if i - 1 != self.tab && i - 1 < self.tabs.len() {
                    self.tab = i - 1;
                    self.index = 0;
                    self.refilter(games);
                    self.tab_x.go(self.tab);
                }
            }
            _ => {
                self.set_header_focus(None);
                return self.action(a, games);
            }
        }
        None
    }

    /// Setas na barra de baixo: editar, favorito e mais.
    fn bar_action(&mut self, a: NavAction, games: &[Game]) -> Option<Command> {
        let Some(i) = self.bar else { return None };
        match a {
            NavAction::Move(Direction::Left) => self.bar = Some(i.saturating_sub(1)),
            NavAction::Move(Direction::Right) => self.bar = Some((i + 1).min(2)),
            NavAction::Move(Direction::Up) | NavAction::Back => self.bar = None,
            NavAction::Move(Direction::Down) => {}
            NavAction::Confirm | NavAction::Options => match i {
                0 => return Some(Command::Edit),
                1 => self.toggle_favorite(games),
                _ => self.open_sheet(),
            },
            _ => {
                self.bar = None;
                return self.action(a, games);
            }
        }
        None
    }

    fn step_focus(&mut self, d: i32) {
        if self.list.is_empty() {
            return;
        }
        let n = self.list.len() as i32;
        let next = (self.index as i32 + d).clamp(0, n - 1) as usize;
        if next == self.index {
            // Fim da fileira: um empurrão elástico em vez de nada.
            self.pos.impulse(d.signum() as f32 * 2.2);
            return;
        }
        self.index = next;
        self.pos.set_target(next as f32);
    }

    fn open_sheet(&mut self) {
        self.sheet = true;
        self.sheet_focus = 0;
        self.section = 0;
        self.sheet_t.set_target(1.0);
    }

    fn close_sheet(&mut self) {
        self.sheet = false;
        self.sheet_t.set_target(0.0);
    }

    fn toggle_favorite(&mut self, games: &[Game]) {
        let Some(g) = self.focused(games) else { return };
        let id = g.id.clone();
        if !self.prefs.favorites.remove(&id) {
            self.prefs.favorites.insert(id);
        }
        self.prefs.save();
        self.fav_pop.snap(1.35);
        self.fav_pop.set_target(1.0);
    }

    fn play(&mut self, games: &[Game]) -> Option<Command> {
        let &i = self.list.get(self.index)?;
        let g = games.get(i)?;
        self.launching = Some((g.title.clone(), Instant::now()));
        self.splash_t.set_target(1.0);
        self.close_sheet();
        Some(Command::Launch(i))
    }

    fn sheet_action(&mut self, a: NavAction) -> Option<Command> {
        match a {
            NavAction::Back => self.close_sheet(),
            NavAction::Move(Direction::Left) => self.sheet_focus = self.sheet_focus.saturating_sub(1),
            NavAction::Move(Direction::Right) => self.sheet_focus = (self.sheet_focus + 1).min(1),
            NavAction::TabPrev | NavAction::Move(Direction::Up) if self.section > 0 => self.section -= 1,
            NavAction::TabNext | NavAction::Move(Direction::Down) => self.section = (self.section + 1).min(SECTIONS.len() - 1),
            NavAction::Confirm => {
                self.press.snap(0.96);
                self.press.set_target(1.0);
                if self.sheet_focus == 0 {
                    return Some(Command::Launch(usize::MAX)); // resolvido em `resolve`
                }
                self.toast("Este jogo abre só por esta loja");
            }
            _ => {}
        }
        None
    }

    /// Itens do painel rápido, na ordem do foco.
    fn quick_items(&self) -> Vec<QuickItem> {
        let mut v = vec![QuickItem::Wifi, QuickItem::Bluetooth];
        v.push(if self.dev.power_mode.is_some() { QuickItem::Power } else { QuickItem::Settings });
        v.push(QuickItem::NightLight);
        if self.volume.is_some() {
            v.push(QuickItem::Volume);
        }
        if self.brightness.is_some() {
            v.push(QuickItem::Brightness);
        }
        v.extend([QuickItem::Suspend, QuickItem::Desktop, QuickItem::Shutdown]);
        v
    }

    fn quick_action(&mut self, a: NavAction) -> Option<Command> {
        let items = self.quick_items();
        let cur = items.get(self.quick_focus).copied().unwrap_or(QuickItem::Wifi);
        match a {
            NavAction::Back | NavAction::Home => self.set_quick(false),
            NavAction::Move(dir) => {
                let tiles = 4usize;
                let sliders: Vec<usize> = items.iter().enumerate().filter(|(_, x)| x.is_slider()).map(|(i, _)| i).collect();
                let buttons = items.len() - 3;
                let f = self.quick_focus;
                match (dir, cur.is_slider()) {
                    (Direction::Left | Direction::Right, true) => {
                        let step = if dir == Direction::Right { 0.05 } else { -0.05 };
                        self.nudge_slider(cur, step);
                    }
                    (Direction::Left, false) if f < tiles && f % 2 == 1 => self.quick_focus -= 1,
                    (Direction::Right, false) if f < tiles && f % 2 == 0 => self.quick_focus += 1,
                    (Direction::Left, false) if f > buttons => self.quick_focus -= 1,
                    (Direction::Right, false) if f >= buttons && f + 1 < items.len() => self.quick_focus += 1,
                    (Direction::Down, _) => {
                        self.quick_focus = if f < 2 {
                            f + 2
                        } else if f < tiles {
                            sliders.first().copied().unwrap_or(buttons)
                        } else if cur.is_slider() {
                            sliders.iter().copied().find(|&s| s > f).unwrap_or(buttons)
                        } else {
                            f
                        };
                    }
                    (Direction::Up, _) => {
                        self.quick_focus = if f >= buttons {
                            sliders.last().copied().unwrap_or(2)
                        } else if cur.is_slider() {
                            sliders.iter().rev().copied().find(|&s| s < f).unwrap_or(2)
                        } else if f >= 2 {
                            f - 2
                        } else {
                            f
                        };
                    }
                    _ => {}
                }
            }
            NavAction::Confirm => {
                self.press.snap(0.95);
                self.press.set_target(1.0);
                match cur {
                    QuickItem::Wifi => match self.radios.wifi {
                        Some(on) => self.toggle_radio(RadioWhich::Wifi, !on),
                        None => controls::open_windows_settings("network-wifi"),
                    },
                    QuickItem::Bluetooth => match self.radios.bluetooth {
                        Some(on) => self.toggle_radio(RadioWhich::Bluetooth, !on),
                        None => controls::open_windows_settings("bluetooth"),
                    },
                    QuickItem::NightLight => controls::open_windows_settings("nightlight"),
                    QuickItem::Settings => {
                        self.set_quick(false);
                        self.open_settings();
                    }
                    QuickItem::Power => {
                        if let Some(m) = self.dev.power_mode {
                            if self.status.set_power_mode(m.next()) {
                                self.dev = self.status.get();
                            } else {
                                self.toast("O Windows não deixou trocar o modo de energia");
                            }
                        }
                    }
                    QuickItem::Volume | QuickItem::Brightness => {}
                    QuickItem::Suspend => {
                        self.set_quick(false);
                        controls::suspend();
                    }
                    QuickItem::Desktop => {
                        self.set_quick(false);
                        controls::go_to_desktop();
                    }
                    QuickItem::Shutdown => match self.shutdown_armed {
                        Some(t) if t.elapsed() < Duration::from_secs(4) => controls::shutdown(),
                        _ => {
                            self.shutdown_armed = Some(Instant::now());
                            self.toast("Aperte de novo para desligar");
                        }
                    },
                }
            }
            _ => {}
        }
        None
    }

    fn nudge_slider(&mut self, item: QuickItem, step: f32) {
        match item {
            QuickItem::Volume => {
                let v = (self.volume.unwrap_or(0.5) + step).clamp(0.0, 1.0);
                if controls::set_volume(v) {
                    self.volume = Some(v);
                }
            }
            QuickItem::Brightness => {
                let b = (self.brightness.unwrap_or(50) as f32 + step * 100.0).clamp(0.0, 100.0) as u8;
                self.brightness = Some(b);
                if let Some(c) = &self.brightness_ctl {
                    c.set(b);
                }
            }
            _ => {}
        }
    }

    // ───────────── Mouse e toque ─────────────

    fn topmost(hits: &[(u32, paint::Rect, Hit)], x: f32, y: f32) -> Option<Hit> {
        let mut best: Option<(u32, Hit)> = None;
        for (z, r, h) in hits {
            if x >= r.x && x <= r.right() && y >= r.y && y <= r.bottom() && best.is_none_or(|(bz, _)| *z >= bz) {
                best = Some((*z, *h));
            }
        }
        best.map(|(_, h)| h)
    }

    /// Botão do mouse (ou dedo) desceu em (x, y), px da janela.
    pub fn pointer_down(&mut self, x: f32, y: f32, hits: &[(u32, paint::Rect, Hit)], games: &[Game]) -> Option<Command> {
        let hit = Self::topmost(hits, x, y);
        self.drag = Some(Drag { start: [x, y], last_x: x, last_t: Instant::now(), vel: 0.0, hit, moved: false, pos0: self.pos.value });
        // Sliders respondem já no toque e seguem o dedo.
        match hit {
            Some(Hit::QuickSlider(item, tx, tw)) => self.set_slider(item, (x - tx) / tw.max(1.0)),
            Some(h @ Hit::SetSlider(..)) => return self.settings_click(h, x, games),
            _ => {}
        }
        None
    }

    /// Descarta um arrasto cujo soltar se perdeu (botão solto fora da janela ou sob outra tela),
    /// para que mover o mouse sem botão não arraste a fileira.
    pub fn cancel_drag(&mut self) {
        if let Some(d) = self.drag.take() {
            if d.moved && !self.list.is_empty() {
                let max = (self.list.len() - 1) as f32;
                let target = self.pos.value.round().clamp(0.0, max);
                self.index = target as usize;
                self.pos.set_target(target);
            }
        }
    }

    pub fn pointer_move(&mut self, x: f32, y: f32, games: &[Game]) -> Option<Command> {
        if self.hover.is_none_or(|[hx, hy]| (hx - x).abs() + (hy - y).abs() > 3.0) && (self.hf.is_some() || self.bar.is_some()) {
            self.set_header_focus(None);
            self.bar = None;
        }
        self.hover = Some([x, y]);
        let modal = self.settings.is_some() || self.quick || self.sheet;
        let step = self.drag_step.max(1.0);
        let Some(d) = &mut self.drag else { return None };
        let now = Instant::now();
        let dt = now.duration_since(d.last_t).as_secs_f32().max(1e-3);
        d.vel = d.vel * 0.6 + (x - d.last_x) / dt * 0.4;
        d.last_x = x;
        d.last_t = now;
        let (dx, dy) = (x - d.start[0], y - d.start[1]);
        if !d.moved && dx.hypot(dy) > 10.0 {
            d.moved = true;
        }
        match d.hit {
            Some(Hit::QuickSlider(item, tx, tw)) => {
                self.set_slider(item, (x - tx) / tw.max(1.0));
                None
            }
            Some(h @ Hit::SetSlider(..)) => self.settings_click(h, x, games),
            Some(Hit::Card(_)) | None if !modal && d.moved && !self.list.is_empty() => {
                // A fileira segue o dedo (com resistência nas pontas).
                let max = (self.list.len() - 1) as f32;
                let raw = d.pos0 - dx / step;
                let p = if raw < 0.0 { raw * 0.35 } else if raw > max { max + (raw - max) * 0.35 } else { raw };
                self.pos.snap(p);
                None
            }
            _ => None,
        }
    }

    pub fn pointer_up(&mut self, x: f32, _y: f32, games: &[Game]) -> Option<Command> {
        let d = self.drag.take()?;
        if d.moved {
            let modal = self.settings.is_some() || self.quick || self.sheet;
            if matches!(d.hit, Some(Hit::Card(_)) | None) && !modal && !self.list.is_empty() {
                // Swipe: a velocidade empurra alguns jogos além de onde o dedo soltou.
                let max = (self.list.len() - 1) as f32;
                let fling = (d.vel / self.drag_step.max(1.0) * 0.18).clamp(-6.0, 6.0);
                let target = (self.pos.value - fling).round().clamp(0.0, max);
                self.index = target as usize;
                self.pos.set_target(target);
            }
            return None;
        }
        let hit = d.hit?;
        self.click(hit, x, games)
    }

    /// Roda do mouse: `notches` > 0 = para cima / para trás.
    pub fn wheel(&mut self, notches: f32, games: &[Game]) -> Option<Command> {
        let down = notches < 0.0;
        if let Some(s) = &mut self.settings {
            let out = s.wheel(down, &mut self.prefs, &self.status, &mut self.dev, games);
            return self.settings_outcome(out, games);
        }
        if self.quick {
            let item = self.quick_items().get(self.quick_focus).copied();
            if let Some(item) = item.filter(|i| i.is_slider()) {
                self.nudge_slider(item, if down { -0.05 } else { 0.05 });
            }
            return None;
        }
        if self.sheet {
            self.section = if down { (self.section + 1).min(SECTIONS.len() - 1) } else { self.section.saturating_sub(1) };
            return None;
        }
        self.step_focus(if down { 1 } else { -1 });
        None
    }

    fn click(&mut self, hit: Hit, x: f32, games: &[Game]) -> Option<Command> {
        use prism_cat::sound::Sfx;
        match hit {
            // Sem som próprio: cobre o fundo, ou é arrasto/foco (o foco já soa quando muda).
            Hit::Block | Hit::Card(_) | Hit::QuickSlider(..) | Hit::SetSlider(..) => {}
            Hit::Tab(_) | Hit::SetCat(_) | Hit::Section(_) => crate::sfx::intent(Sfx::Section),
            Hit::Fav | Hit::StyleCycle => crate::sfx::intent(Sfx::Layout),
            Hit::SheetBack | Hit::SetClose | Hit::QuickScrim => crate::sfx::intent(Sfx::Back),
            _ => crate::sfx::intent(Sfx::Select),
        }
        if self.launching.is_some() {
            return None;
        }
        self.press.snap(0.96);
        self.press.set_target(1.0);
        match hit {
            Hit::Block => None,
            Hit::Card(k) => {
                if k == self.index {
                    return Some(Command::Launch(usize::MAX));
                } else {
                    self.index = k.min(self.list.len().saturating_sub(1));
                    self.pos.set_target(self.index as f32);
                }
                None
            }
            Hit::Tab(i) => {
                if i != self.tab && i < self.tabs.len() {
                    self.tab = i;
                    self.index = 0;
                    self.refilter(games);
                    self.tab_x.go(i);
                }
                None
            }
            Hit::Fav => {
                self.toggle_favorite(games);
                None
            }
            Hit::More => {
                self.open_sheet();
                None
            }
            Hit::Menu => {
                self.set_quick(true);
                None
            }
            Hit::StyleCycle => {
                self.cycle_style();
                None
            }
            Hit::Edit => Some(Command::Edit),
            Hit::Play | Hit::SheetPlay => Some(Command::Launch(usize::MAX)),
            Hit::SheetBack => {
                self.close_sheet();
                None
            }
            Hit::SheetStore => {
                self.sheet_focus = 1;
                self.sheet_action(NavAction::Confirm)
            }
            Hit::Section(i) => {
                self.section = i.min(SECTIONS.len() - 1);
                None
            }
            Hit::QuickScrim => {
                self.set_quick(false);
                None
            }
            Hit::Quick(item) => {
                if let Some(i) = self.quick_items().iter().position(|x| *x == item) {
                    self.quick_focus = i;
                    return self.quick_action(NavAction::Confirm);
                }
                None
            }
            Hit::QuickSlider(item, tx, tw) => {
                self.set_slider(item, (x - tx) / tw.max(1.0));
                None
            }
            h @ (Hit::SetClose | Hit::SetCat(_) | Hit::SetRow(_) | Hit::SetOption(..) | Hit::SetStyle(..) | Hit::SetSlider(..)) => self.settings_click(h, x, games),
        }
    }

    fn settings_click(&mut self, hit: Hit, x: f32, games: &[Game]) -> Option<Command> {
        let s = self.settings.as_mut()?;
        let out = s.click(hit, x, &mut self.prefs, &self.status, &mut self.dev, games);
        self.settings_outcome(out, games)
    }

    fn settings_outcome(&mut self, out: settings::Outcome, games: &[Game]) -> Option<Command> {
        match out {
            settings::Outcome::Stay => None,
            settings::Outcome::Close => {
                self.prefs.save();
                self.settings = None;
                self.settings_t.set_target(0.0);
                self.sync_games(games);
                None
            }
            settings::Outcome::Rescan => Some(Command::Rescan),
            settings::Outcome::Setup => Some(Command::Setup),
            settings::Outcome::Add => Some(Command::Add),
            settings::Outcome::PrefsChanged => {
                self.prefs.save();
                self.sync_games(games);
                None
            }
        }
    }

    /// Liga/desliga o rádio já na tela (otimista); a thread confirma com o estado real.
    fn toggle_radio(&mut self, which: RadioWhich, on: bool) {
        if self.radio_set_rx.is_some() {
            return;
        }
        match which {
            RadioWhich::Wifi => self.radios.wifi = Some(on),
            RadioWhich::Bluetooth => self.radios.bluetooth = Some(on),
        }
        self.radios_rx = None;
        self.radio_set_rx = Some(radios::set(which, on));
    }

    fn set_slider(&mut self, item: QuickItem, v: f32) {
        let v = v.clamp(0.0, 1.0);
        if let Some(i) = self.quick_items().iter().position(|x| *x == item) {
            self.quick_focus = i;
        }
        let cur = match item {
            QuickItem::Volume => self.volume.unwrap_or(0.0),
            _ => self.brightness.unwrap_or(0) as f32 / 100.0,
        };
        self.nudge_slider(item, v - cur);
    }

    /// O app abriu (ou não) o jogo pedido em `Command::Launch`.
    pub fn launch_result(&mut self, result: Result<(), String>) {
        if let Err(e) = result {
            self.launching = None;
            self.splash_t.set_target(0.0);
            self.toast(format!("Não abriu: {e}"));
        }
    }

    /// Traduz `Launch(usize::MAX)` (Jogar na folha) para o índice real do jogo.
    pub fn resolve(&mut self, cmd: Command, games: &[Game]) -> Option<Command> {
        match cmd {
            Command::Launch(usize::MAX) => self.play(games),
            Command::Launch(i) => {
                if let Some(g) = games.get(i) {
                    self.launching = Some((g.title.clone(), Instant::now()));
                    self.splash_t.set_target(1.0);
                }
                Some(Command::Launch(i))
            }
            other => Some(other),
        }
    }

    /// Avança molas e relógios. `true` = ainda animando (pedir outro quadro).
    pub fn step(&mut self, dt: f32) -> bool {
        self.clock += dt;
        let new_dev = self.status.get();
        let mut moving = new_dev != self.dev;
        self.dev = new_dev;
        if let Some(rx) = &self.radios_rx {
            moving = true;
            if let Ok(r) = rx.try_recv() {
                self.radios = r;
                self.radios_rx = None;
            }
        }
        if let Some(rx) = &self.radio_set_rx {
            moving = true;
            if let Ok((r, ok)) = rx.try_recv() {
                self.radios = r;
                self.radio_set_rx = None;
                if !ok {
                    self.toast("O Windows não deixou mudar esse rádio");
                }
            }
        }
        if let Some(rx) = &self.pending_brightness {
            if let Ok(b) = rx.try_recv() {
                self.brightness = b;
                self.pending_brightness = None;
                moving = true;
            }
        }
        let rm = self.prefs.reduced_motion;
        for s in [
            &mut self.pos,
            &mut self.tab_x.t,
            &mut self.grid_f.t,
            &mut self.press,
            &mut self.fav_pop,
            &mut self.bg_t,
            &mut self.sheet_t,
            &mut self.quick_t,
            &mut self.settings_t,
            &mut self.splash_t,
        ] {
            if rm {
                s.snap(s.target);
            } else {
                moving |= s.step(dt);
            }
        }
        if let Some(st) = &mut self.settings {
            moving |= st.step(dt, rm);
        }
        // Splash: some depois de 1,8 s (o jogo já está subindo por cima).
        if let Some((_, t)) = &self.launching {
            moving = true;
            if t.elapsed() > Duration::from_millis(1800) {
                self.launching = None;
                self.splash_t.set_target(0.0);
            }
        }
        if let Some((_, t)) = &self.toast {
            moving = true;
            if t.elapsed() > Duration::from_millis(2600) {
                self.toast = None;
            }
        }
        if self.shutdown_armed.is_some_and(|t| t.elapsed() > Duration::from_secs(4)) {
            self.shutdown_armed = None;
        }
        moving
    }

    /// Desenha o modo portátil inteiro (ou só as configurações, se o modo tela as abriu).
    pub fn draw(&mut self, p: &mut Painter<'_>, games: &[Game], scanning: bool, scale: f32) {
        library::UI_SCALE.store(self.prefs.ui_scale.to_bits(), std::sync::atomic::Ordering::Relaxed);
        if self.is_active() {
            library::draw(self, p, games, scanning, scale);
            chrome::draw(self, p, games, scale);
        }
        if self.settings_open() {
            let t = self.settings_t.value.clamp(0.0, 1.0);
            if let Some(s) = &mut self.settings {
                s.draw(p, &self.prefs, &self.dev, games, t, scale);
            }
        }
        self.draw_highlight(p);
    }

    /// Destaque único e animado: segue o foco do teclado/controle ou o botão sob o mouse,
    /// apagando no botão atual e acendendo no próximo (fade, sem deslizar).
    fn draw_highlight(&self, p: &mut Painter<'_>) {
        let now = Instant::now();
        let dt = self.hl_t.get().map_or(0.016, |t| now.duration_since(t).as_secs_f32()).clamp(0.001, 0.1);
        self.hl_t.set(Some(now));
        let u = (p.size().1 / 800.0).max(0.5);
        let mut target: Option<(u32, paint::Rect, Hit)> = None;
        if !(self.sheet || self.quick || self.settings_open()) {
            let want = if let Some(i) = self.hf {
                if i == 0 { None } else if i == self.tabs.len() + 1 { Some(Hit::StyleCycle) } else { Some(Hit::Tab(i - 1)) }
            } else {
                self.bar.map(|i| [Hit::Edit, Hit::Fav, Hit::More][i.min(2)])
            };
            if let Some(want) = want {
                target = p.hits.iter().filter(|(_, _, h)| *h == want).max_by_key(|(z, _, _)| *z).map(|(z, r, _)| (*z, *r, want));
            }
        }
        if target.is_none() && self.hf.is_none() && self.bar.is_none() {
            if let Some([x, y]) = self.hover.filter(|_| !self.drag.as_ref().is_some_and(|d| d.moved)) {
                let mut best: Option<(u32, paint::Rect, Hit)> = None;
                for (z, r, h) in p.hits.iter() {
                    if x >= r.x && x <= r.right() && y >= r.y && y <= r.bottom() && best.is_none_or(|(bz, _, _)| *z >= bz) {
                        best = Some((*z, *r, *h));
                    }
                }
                if let Some((hz, r, h)) = best {
                    let button = matches!(
                        h,
                        Hit::Tab(_) | Hit::Fav | Hit::More | Hit::Edit | Hit::StyleCycle | Hit::Menu | Hit::SheetBack | Hit::SheetStore | Hit::Section(_)
                            | Hit::Quick(_) | Hit::SetCat(_) | Hit::SetClose | Hit::SetRow(_) | Hit::SetOption(..) | Hit::SetStyle(..)
                    );
                    if button {
                        target = Some((hz, r, h));
                    }
                }
            }
        }
        let k = 1.0 - (-dt * 20.0).exp();
        let mut cur = self.hl.get();
        let mut alpha = self.hl_a.get();
        let mut z = self.hl_z.get();
        let mut hit = self.hl_hit.get();
        match target {
            Some((tz, r, h)) => {
                if hit != Some(h) && alpha > 0.02 {
                    // Outro botão: apaga aqui primeiro, na mesma velocidade em que acende lá.
                    alpha -= alpha * k;
                    if alpha <= 0.02 {
                        alpha = 0.0;
                    }
                } else {
                    // A posição só vale aqui: o mesmo botão movendo (rolagem) acompanha sem fade.
                    cur = [r.x, r.y, r.w, r.h];
                    z = tz;
                    hit = Some(h);
                    alpha += (1.0 - alpha) * k;
                }
            }
            None => alpha -= alpha * k,
        }
        self.hl_hit.set(hit);
        self.hl.set(cur);
        self.hl_a.set(alpha);
        self.hl_z.set(z);
        if alpha < 0.02 {
            return;
        }
        let r = paint::Rect::new(cur[0], cur[1], cur[2], cur[3]);
        let radius = if r.w < r.h * 3.5 { r.h.min(r.w) * 0.5 } else { 14.0 * u };
        p.rect(z + 2, r, radius, [1.0, 1.0, 1.0, 0.13 * alpha]);
        p.stroke(z + 3, r, radius, 1.5 * u, [1.0, 1.0, 1.0, 0.5 * alpha]);
    }

    /// Arte de fundo do jogo em foco (hero, larga ou capa).
    fn background_art(g: &Game) -> Option<PathBuf> {
        let a = &g.art;
        [&a.hero, &a.wide, &a.cover].into_iter().flatten().find(|p| is_image(p)).cloned().or_else(|| crate::ui::procedural::wide(g))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickItem {
    Wifi,
    Bluetooth,
    Power,
    Settings,
    NightLight,
    Volume,
    Brightness,
    Suspend,
    Desktop,
    Shutdown,
}

impl QuickItem {
    fn is_slider(self) -> bool {
        matches!(self, QuickItem::Volume | QuickItem::Brightness)
    }
}

pub(crate) fn is_image(p: &std::path::Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp"))
}

/// Capa vertical (ou o que houver) para os cards.
pub(crate) fn cover_art(g: &Game) -> Option<PathBuf> {
    let a = &g.art;
    [&a.cover, &a.wide, &a.hero, &a.icon].into_iter().flatten().find(|p| is_image(p)).cloned().or_else(|| crate::ui::procedural::cover(g))
}

/// Arte larga para a Órbita e a folha.
pub(crate) fn wide_art(g: &Game) -> Option<PathBuf> {
    let a = &g.art;
    [&a.hero, &a.wide, &a.cover].into_iter().flatten().find(|p| is_image(p)).cloned().or_else(|| crate::ui::procedural::wide(g))
}
