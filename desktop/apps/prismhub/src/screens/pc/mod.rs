//! Home PC: páginas de ícones e widgets com todos os apps do computador, para usar da TV só com o
//! controle. O desenho fica em `view`; aqui ficam o estado e o que cada botão faz.
//!
//! Só existe enquanto está à vista: fora dela não há textura, medição nem quadro.

mod deck;
mod icons;
mod layout;
mod live;
mod media;
mod panel;
mod pen;
mod view;
pub mod walls;
mod weather;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use prism_library::Game;
use prism_ui::input::NavAction;
use prism_ui::motion::Spring;
use prism_ui::Direction;

use crate::overlay::apps::{self, App};
use crate::system::audio::Endpoints;
use crate::system::controls::{self, Brightness};
use crate::system::radios::{self, RadioWhich, Radios};
use crate::system::DeviceStatus;
use crate::ui::{fx, TextField};
use layout::{AppRef, Item, Kind, Layout, Plate, Turn, Widget, MAX_PAGES};
use panel::{Change, Energy};
use pen::R;

/// Fontes do relógio que o hub ainda não tinha.
pub const FONT_FILES: [&[u8]; 2] =
    [include_bytes!("../../../assets/fonts/space-grotesk-600.ttf"), include_bytes!("../../../assets/fonts/jetbrains-mono-600.ttf")];

/// A troca entre Console e PC: borra, troca no pico e volta.
const VEIL_IN: f32 = 0.12;
const VEIL_OUT: f32 = 0.16;
const WALL_FADE: f32 = 0.65;
/// Um app que não tomou a frente nesse tempo não vai cobrir o hub: a abertura sai.
const LAUNCH_WAIT: f32 = 6.0;
/// O segundo aperto de Desligar, Reiniciar e Suspender vale por isto.
const CONFIRM: f32 = 3.0;
/// Apps mudam pouco: a lista é relida ao voltar depois disto.
const APPS_FRESH: Duration = Duration::from_secs(120);
const PAD_EVERY: Duration = Duration::from_secs(30);
const MAX_PICTURES: usize = 80;
/// Quanto um dente da roda, uma seta ou um passo do analógico muda no brilho e no volume.
const NOTCH: f32 = 0.05;
/// Avisos à vista no painel rápido.
const NOTES: usize = 3;
/// Lugares em `bars`.
const BRIGHT: usize = 0;
const VOLUME: usize = 1;
/// Largura da casa do brilho e do volume no painel, e o começo e o tamanho da barra nela.
const SLIDER: (f32, f32, f32) = (572.0, 47.0, 424.0);
/// O botão dos apps abertos, depois do gato e do Console.
const TASKS: R = R::new(256.0, 38.0, 64.0, 64.0);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum Mode {
    Home,
    Folder,
    Apps,
    Look,
    Menu,
    Add,
    Pics,
    Quick,
    /// Os apps abertos, em cartas.
    Deck,
    /// A cidade do widget de clima.
    City,
}

const MODES: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum Do {
    Move,
    Bigger,
    Smaller,
    Rename,
    Photo,
    /// A cidade do clima.
    City,
    Look,
    Remove,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum Q {
    Wifi,
    Bluetooth,
    Cast,
    Search,
    Look,
    Settings,
    Bright,
    Volume,
    Music,
    Game,
    Pad,
    Output,
    Energy,
    Mic,
    Files,
    Tasks,
    Windows,
    Lock,
    Sleep,
    Restart,
    Off,
}

/// Tudo o que pode ter o foco.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum Cell {
    Cat,
    Console,
    Item(u32),
    Name,
    Inside(usize),
    Search,
    App(usize),
    Wall(usize),
    Photo,
    Desktop,
    Animated(bool),
    Font(usize),
    Turn(usize),
    Glass(usize),
    Plate(usize),
    Scale(usize),
    Do(Do),
    New(Widget),
    File,
    Pic(usize),
    Quick(Q),
    /// A seta dentro do bloco Wi-Fi/Bluetooth: abre a lista.
    More(Q),
    Note(usize),
    /// O botão dos apps abertos, a carta de um deles e o X dela (pela janela).
    Tasks,
    Card(isize),
    CardClose(isize),
    /// Uma cidade achada na busca do clima.
    Town(usize),
}

/// O que a tela pede ao app.
pub enum Request {
    Game(String),
    Settings,
    Stream,
    Net(RadioWhich),
    /// Silenciar (ou religar) os microfones.
    Mute(bool),
    Toast(String),
    /// Escolher uma imagem pela janela do Windows.
    PickImage,
}

/// Item na mão durante a edição.
struct Held {
    uid: u32,
    /// Como estava antes de pegar.
    undo: Layout,
    page: usize,
    c: i32,
    r: i32,
    /// Ícone embaixo dele: soltar agora junta os dois.
    into: Option<u32>,
}

struct Launch {
    from: R,
    app: AppRef,
    at: Instant,
    grow: Spring,
    /// O app já tomou a frente.
    gone: bool,
}

pub(crate) struct LastGame {
    id: String,
    title: String,
    art: Option<PathBuf>,
}

/// Fundo que está saindo, durante a troca.
struct OldWall {
    wall: usize,
    photo: Option<PathBuf>,
    mix: f32,
}

pub struct PcScreen {
    pub shown: bool,
    deck: deck::Deck,
    want: bool,
    /// 0 a 1: desfoque da troca com o Console.
    pub veil: f32,
    lay: Layout,
    mode: Mode,
    focus: [Cell; MODES],
    level: [Spring; MODES],
    editing: bool,
    edit: Spring,
    /// Escala da página à vista, a caminho da escolhida.
    zoom: Spring,
    page: usize,
    slide: Spring,
    /// Lugar de cada item na tela (x, y, largura, altura) e o quanto ele já apareceu.
    pos: HashMap<u32, [Spring; 5]>,
    held: Option<Held>,
    /// Widget que ficou com as setas (volume, música).
    grab: Option<u32>,
    folder: u32,
    name: TextField,
    /// O teclado de tela foi pedido (busca ou nome da pasta).
    typing: bool,
    /// Campo da cidade do clima, e o que já foi procurado nele.
    town: TextField,
    searched: String,
    weather: weather::Weather,
    /// Textos e imagens dos widgets que trocam com transição, por widget e lugar nele. Dois widgets
    /// iguais cortam o mesmo texto em pontos diferentes: com um lugar só, trocariam sem parar.
    swaps: RefCell<HashMap<(u32, (u8, u8)), fx::Swap>>,
    /// Widget sendo desenhado agora, para `swaps`.
    drawing: std::cell::Cell<u32>,
    apps: Vec<App>,
    apps_rx: Option<mpsc::Receiver<Vec<App>>>,
    apps_at: Option<Instant>,
    query: TextField,
    found: Vec<usize>,
    scroll: Spring,
    pics: Vec<PathBuf>,
    pics_rx: Option<mpsc::Receiver<Vec<PathBuf>>>,
    pics_scroll: Spring,
    /// A imagem escolhida vai para o fundo (e não para o widget).
    pics_wall: bool,
    /// A imagem que o Windows usa de papel de parede, lida ao entrar.
    desktop: Option<PathBuf>,
    icons: Option<icons::Icons>,
    live: Option<live::Live>,
    media: Option<media::Media>,
    last: Option<LastGame>,
    pad: Option<(u8, bool)>,
    pad_at: Option<Instant>,
    radios: Radios,
    radios_rx: Option<mpsc::Receiver<Radios>>,
    radio_rx: Option<mpsc::Receiver<(Radios, bool)>>,
    bright: Option<Brightness>,
    bright_rx: Option<mpsc::Receiver<Option<u8>>>,
    volume_rx: Option<mpsc::Receiver<Option<f32>>>,
    /// Brilho e volume do painel, de 0 a 1.
    bars: [Option<Spring>; 2],
    /// Volume de antes do mudo.
    loud: f32,
    /// Barra que o ponteiro está arrastando, e se ela já segue o dedo.
    drag: Option<(Cell, bool)>,
    /// Último lugar do ponteiro, em px.
    mouse: (f32, f32),
    outputs: Endpoints,
    energy: Option<Energy>,
    /// Microfones mudos? `None` = não há nenhum.
    pub muted: Option<bool>,
    panel_rx: Option<mpsc::Receiver<panel::State>>,
    armed: Option<(Q, Instant)>,
    launch: Option<Launch>,
    old_wall: Option<OldWall>,
    wall_t: f32,
    wall_at: Instant,
    walls_drawn: Vec<walls::Layer>,
    wobble: bool,
    wall_ready: Option<walls::Ready>,
    /// Hora mostrada, a de antes e a passagem entre elas.
    clock: [String; 2],
    tick: Spring,
    /// Dia da semana, dia e mês; hora e minuto dos olhos do gato.
    day: [u16; 3],
    hands: [u16; 2],
    beat: f32,
    pub dev: DeviceStatus,
    /// Onde começam a rede e a hora (x, centro y, unidade), em px.
    pub status_at: (f32, f32, f32),
    k: f32,
    /// Primeira casa da grade na tela, com o passo entre elas.
    grid: R,
    hits: Vec<(R, Cell)>,
    pressed: Option<(Cell, Instant)>,
    requests: Vec<Request>,
    dirty: bool,
    front: bool,
}

fn rect_of(c: i32, r: i32, w: i32, h: i32) -> R {
    R::new(96.0 + c as f32 * 174.4, 132.0 + r as f32 * 170.4, w as f32 * 174.4 - 16.0, h as f32 * 170.4 - 16.0)
}

/// O canto da grade: a página encolhe em volta dele.
const ORIGIN: [f32; 2] = [96.0, 132.0];

/// Onde um lugar da grade cai na tela com a página em `zoom`.
fn zoomed(r: R, zoom: f32) -> R {
    R::new(ORIGIN[0] + (r.x - ORIGIN[0]) * zoom, ORIGIN[1] + (r.y - ORIGIN[1]) * zoom, r.w * zoom, r.h * zoom)
}

fn bar(v: f32) -> Spring {
    Spring::tactile(v).with_rest(0.002, 0.01)
}

fn folder_rect(apps: usize) -> R {
    let rows = apps.div_ceil(4).max(1) as f32;
    let h = 176.0 + rows * 184.0;
    R::new(530.0, 540.0 - h * 0.5, 860.0, h)
}

impl PcScreen {
    pub fn new() -> Self {
        let level = || Spring::expand(0.0).with_rest(0.002, 0.02);
        Self {
            shown: false,
            deck: deck::Deck::default(),
            want: false,
            veil: 0.0,
            lay: Layout::default(),
            mode: Mode::Home,
            focus: [Cell::Console, Cell::Inside(0), Cell::App(0), Cell::Wall(0), Cell::Do(Do::Move), Cell::New(Widget::Clock), Cell::Pic(0), Cell::Quick(Q::Wifi), Cell::Card(0), Cell::Search],
            level: std::array::from_fn(|_| level()),
            editing: false,
            edit: level(),
            zoom: Spring::expand(1.0).with_rest(0.001, 0.01),
            page: 0,
            slide: Spring::carousel(0.0).with_rest(0.001, 0.01),
            pos: HashMap::new(),
            held: None,
            grab: None,
            folder: 0,
            name: TextField::new(24),
            typing: false,
            town: TextField::new(40),
            searched: String::new(),
            weather: Default::default(),
            swaps: Default::default(),
            drawing: Default::default(),
            apps: Vec::new(),
            apps_rx: None,
            apps_at: None,
            query: TextField::new(40),
            found: Vec::new(),
            scroll: Spring::carousel(0.0).with_rest(0.002, 0.01),
            pics: Vec::new(),
            pics_rx: None,
            pics_scroll: Spring::carousel(0.0).with_rest(0.002, 0.01),
            pics_wall: false,
            desktop: None,
            icons: None,
            live: None,
            media: None,
            last: None,
            pad: None,
            pad_at: None,
            radios: Radios::default(),
            radios_rx: None,
            radio_rx: None,
            bright: None,
            bright_rx: None,
            volume_rx: None,
            bars: [None, None],
            loud: 0.5,
            drag: None,
            mouse: (-1.0, -1.0),
            outputs: Endpoints::default(),
            energy: None,
            muted: None,
            panel_rx: None,
            armed: None,
            launch: None,
            old_wall: None,
            wall_t: 0.0,
            wall_at: Instant::now(),
            walls_drawn: Vec::new(),
            wobble: false,
            wall_ready: None,
            clock: Default::default(),
            tick: Spring::expand(1.0).with_rest(0.004, 0.02),
            day: [0, 1, 1],
            hands: [0, 0],
            beat: 0.0,
            dev: DeviceStatus::default(),
            status_at: (0.0, 0.0, 0.0),
            k: 1.0,
            grid: R::new(96.0, 132.0, 174.4, 170.4),
            hits: Vec::new(),
            pressed: None,
            requests: Vec::new(),
            dirty: false,
            front: true,
        }
    }

    // ───────────────────────── Entrar e sair ─────────────────────────

    /// Pede a troca com o Console; ela acontece no pico do desfoque.
    pub fn go(&mut self, on: bool) {
        if self.want == on {
            return;
        }
        self.want = on;
        crate::sfx::intent(prism_cat::sound::Sfx::Section);
        if on {
            self.open();
        }
    }

    fn open(&mut self) {
        if !self.lay.seeded && self.lay.items.is_empty() {
            self.lay = Layout::load();
        }
        self.zoom.snap(self.lay.zoom());
        if self.lay.look.wall == walls::DESKTOP {
            self.desktop = controls::wallpaper();
            if self.desktop.is_none() {
                self.lay.look.wall = 0;
            }
        }
        // Quem chega cai num app, não nas abas.
        if self.focused_item().is_none_or(|i| i.page != self.page) {
            self.focus[0] = self.first_item();
        }
        if self.apps_rx.is_none() && self.apps_at.is_none_or(|t| t.elapsed() > APPS_FRESH) {
            self.apps_rx = Some(apps::read());
        }
        self.icons.get_or_insert_with(icons::Icons::start);
        self.live.get_or_insert_with(live::Live::start);
        self.media.get_or_insert_with(media::Media::start);
        self.pad_at = None;
        self.wall_at = Instant::now();
    }

    fn turn(&mut self, dt: f32) -> bool {
        if self.want != self.shown {
            // A troca espera um quadro já todo preto: montar a tela nova custa mais que os outros, e assim o
            // quadro que atrasa é igual ao anterior.
            if self.veil >= 1.0 || fx::still() {
                self.veil = 1.0;
                self.shown = self.want;
                self.settle_modes();
                if !self.shown {
                    self.rest();
                }
            } else {
                self.veil = (self.veil + dt / VEIL_IN).min(1.0);
            }
            return true;
        }
        if self.veil > 0.0 {
            self.veil = if fx::still() { 0.0 } else { (self.veil - dt / VEIL_OUT).max(0.0) };
            return true;
        }
        false
    }

    /// Fecha tudo o que estava aberto, sem animar (a página não está à vista).
    fn settle_modes(&mut self) {
        self.finish_edit();
        self.mode = Mode::Home;
        self.typing = false;
        self.launch = None;
        for l in &mut self.level {
            l.snap(0.0);
        }
        self.edit.snap(0.0);
    }

    /// Fora da tela: ninguém mede nem escuta nada.
    fn rest(&mut self) {
        self.save();
        self.walls_drawn.clear();
        self.wall_ready = None;
        self.deck.close();
        self.rest_watch();
    }

    fn rest_watch(&mut self) {
        if let Some(l) = &mut self.live {
            l.want(live::Want::default());
        }
        if let Some(m) = &mut self.media {
            m.watch(false);
        }
    }

    fn save(&mut self) {
        if std::mem::take(&mut self.dirty) {
            self.lay.save();
        }
    }

    // ───────────────────────── Quadro ─────────────────────────

    /// Respostas das threads. `true` = redesenhar.
    pub fn poll(&mut self, front: bool) -> bool {
        if !self.want && !self.shown {
            return false;
        }
        // Com outro programa na frente nada é medido; ao voltar, um quadro religa o que a página usa.
        let turned = std::mem::replace(&mut self.front, front) != front;
        if !front {
            if turned {
                self.rest_watch();
            }
            return turned;
        }
        let mut any = turned;
        if let Some(rx) = &self.apps_rx {
            let done = loop {
                match rx.try_recv() {
                    Ok(list) => {
                        any = true;
                        self.apps_at = Some(Instant::now());
                        self.apps = list;
                    }
                    Err(e) => break e == mpsc::TryRecvError::Disconnected,
                }
            };
            if done {
                self.apps_rx = None;
            }
            if any {
                self.got_apps();
            }
        }
        any |= self.icons.as_mut().is_some_and(|i| i.poll());
        any |= self.live.as_mut().is_some_and(|l| l.poll());
        any |= self.follow_volume();
        if self.live.as_mut().is_some_and(|l| std::mem::take(&mut l.refused)) {
            self.toast("O Windows não deixou trocar a saída");
        }
        any |= self.media.as_mut().is_some_and(|m| m.poll());
        if self.weather.poll() {
            if self.mode == Mode::City && matches!(self.weather.found, Some(Some(ref l)) if !l.is_empty()) && !self.typing {
                self.set_focus(Cell::Town(0));
            }
            any = true;
        }
        if let Some(r) = self.radios_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.radios = r;
            self.radios_rx = None;
            any = true;
        }
        if let Some((r, ok)) = self.radio_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.radios = r;
            self.radio_rx = None;
            if !ok {
                self.toast("O Windows não deixou mudar isso");
            }
            any = true;
        }
        if let Some(v) = self.volume_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.volume_rx = None;
            self.show_volume(v);
            any = true;
        }
        if let Some(b) = self.bright_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.bright_rx = None;
            self.bars[0] = b.map(|v| bar(f32::from(v) / 100.0));
            any = true;
        }
        if let Some(s) = self.panel_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.panel_rx = None;
            // Com outra saída, o volume é o dela.
            self.read_volume();
            (self.outputs, self.energy, self.muted) = (s.outputs, s.energy, s.muted);
            if !s.ok {
                self.toast("O Windows não deixou mudar isso");
            }
            any = true;
        }
        if let Some(list) = self.pics_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.pics_rx = None;
            self.pics = list;
            any = true;
        }
        any
    }

    fn got_apps(&mut self) {
        if !self.lay.seeded && !self.apps.is_empty() {
            let pick = apps::suggestions(&self.apps, &[], 14);
            let refs: Vec<AppRef> = pick.iter().filter_map(|&i| self.apps.get(i)).map(as_ref).collect();
            self.lay.seed(&refs);
            self.dirty = true;
            self.save();
            self.focus[0] = self.first_item();
        }
        self.search();
    }

    fn search(&mut self) {
        self.found = apps::search(&self.apps, &self.query.text);
        self.scroll.set_target(0.0);
        self.focus[Mode::Apps as usize] = if self.found.is_empty() { Cell::Search } else { Cell::App(0) };
    }

    /// Anda as molas e o que tem hora marcada. `front` = o hub é o programa da frente.
    pub fn step(&mut self, dt: f32, front: bool, pad: impl FnOnce() -> Option<(u8, bool)>, last: Option<&Game>) -> bool {
        let mut moving = self.turn(dt);
        moving |= self.step_deck(dt, front);
        if !self.shown {
            return moving;
        }
        let still = fx::still();
        let go = |s: &mut Spring| {
            if still {
                s.snap(s.target);
                return false;
            }
            s.step(dt)
        };
        for (i, l) in self.level.iter_mut().enumerate() {
            l.set_target(if i > 0 && i == self.mode as usize { 1.0 } else { 0.0 });
            moving |= go(l);
        }
        self.edit.set_target(if self.editing { 1.0 } else { 0.0 });
        self.zoom.set_target(self.lay.zoom());
        moving |= go(&mut self.zoom);
        moving |= go(&mut self.edit) | go(&mut self.slide) | go(&mut self.scroll) | go(&mut self.pics_scroll) | go(&mut self.tick);
        for b in self.bars.iter_mut().flatten() {
            moving |= go(b);
        }
        let merging = self.held.as_ref().filter(|h| h.into.is_some()).map(|h| (h.uid, h.c, h.r));
        for it in &self.lay.items {
            let mut r = rect_of(it.c, it.r, it.w, it.h);
            if let Some((_, c, y)) = merging.filter(|m| m.0 == it.uid) {
                r = rect_of(c, y, 1, 1);
            }
            let to = [r.x, r.y, r.w, r.h, 1.0];
            let p = self.pos.entry(it.uid).or_insert_with(|| std::array::from_fn(|i| Spring::expand(to[i]).with_rest(if i < 4 { 0.3 } else { 0.003 }, if i < 4 { 2.0 } else { 0.02 })));
            for (s, t) in p.iter_mut().zip(to) {
                s.set_target(t);
                moving |= go(s);
            }
        }
        if self.pos.len() > self.lay.items.len() {
            self.pos.retain(|uid, _| self.lay.items.iter().any(|i| i.uid == *uid));
            self.swaps.get_mut().retain(|(uid, _), _| *uid >= view::SHEET_IDS || self.lay.items.iter().any(|i| i.uid == *uid));
        }
        if let Some(o) = &mut self.old_wall {
            o.mix += dt / WALL_FADE;
            moving = true;
            if o.mix >= 1.0 || still {
                self.old_wall = None;
            }
        }
        if let Some(l) = &mut self.launch {
            moving |= go(&mut l.grow);
            l.gone |= !front;
            let late = l.at.elapsed().as_secs_f32() > LAUNCH_WAIT;
            if (l.gone && front) || (late && !l.gone) {
                l.grow.set_target(0.0);
                moving = true;
            } else if !l.gone {
                fx::frame_at(l.at + Duration::from_secs_f32(LAUNCH_WAIT + 0.05));
            }
            if l.grow.target == 0.0 && l.grow.value < 0.01 {
                self.launch = None;
                moving = true;
            }
        }
        if let Some((_, at)) = self.armed {
            if at.elapsed().as_secs_f32() >= CONFIRM {
                self.armed = None;
                moving = true;
            } else {
                fx::frame_at(at + Duration::from_secs_f32(CONFIRM + 0.02));
            }
        }
        if self.pressed.is_some_and(|(_, at)| at.elapsed().as_secs_f32() > 0.2) {
            self.pressed = None;
        }
        moving |= self.pressed.is_some();
        self.beat += dt;
        // Os itens balançam de leve na edição; meia taxa de quadros basta.
        if self.editing && !still {
            fx::slow_frame();
        }
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        let time = format!("{:02}:{:02}", t.wHour, t.wMinute);
        if self.clock[0] != time {
            self.clock[1] = std::mem::replace(&mut self.clock[0], time);
            self.tick.snap(if self.clock[1].is_empty() { 1.0 } else { 0.0 });
            self.tick.set_target(1.0);
            moving = true;
        }
        self.day = [t.wDayOfWeek, t.wDay, t.wMonth];
        self.hands = [t.wHour, t.wMinute];
        fx::frame_at(Instant::now() + Duration::from_millis(u64::from(60 - t.wSecond.min(59)) * 1000 - u64::from(t.wMilliseconds.min(999)) + 20));

        let seen = |w: Widget| self.lay.items.iter().any(|i| i.page == self.page && i.kind == Kind::Widget(w));
        let quick = self.mode == Mode::Quick;
        let adding = self.mode == Mode::Add;
        let want = live::Want {
            system: seen(Widget::System) || quick || adding,
            volume: seen(Widget::Volume) || quick,
            disks: seen(Widget::Disk) || adding,
            net: seen(Widget::Net) || adding,
            outputs: seen(Widget::Output) || adding,
        };
        // O tempo de jogo muda de minuto em minuto.
        if seen(Widget::Played) || adding {
            fx::frame_at(Instant::now() + Duration::from_secs(30));
        }
        let (sky, shine) = (seen(Widget::Weather) || adding, seen(Widget::Bright) || adding);
        let (music, pad_seen) = (seen(Widget::Music) || quick || self.mode == Mode::Add, seen(Widget::Pad) || quick || self.mode == Mode::Add);
        if let Some(l) = self.live.as_mut().filter(|_| front) {
            l.want(want);
        }
        if let Some(m) = self.media.as_mut().filter(|_| front) {
            m.watch(music);
        }
        if let Some(city) = self.lay.city.as_ref().filter(|_| sky && front) {
            fx::frame_at(self.weather.want(city));
        }
        if shine && front && self.bright.is_none() {
            self.start_brightness();
        }
        if pad_seen {
            if self.pad_at.is_none_or(|t| t.elapsed() >= PAD_EVERY) {
                self.pad = pad();
                self.pad_at = Some(Instant::now());
            }
            fx::frame_at(self.pad_at.unwrap_or_else(Instant::now) + PAD_EVERY);
        }
        if last.map(|g| (&g.id, &g.title)) != self.last.as_ref().map(|l| (&l.id, &l.title)) {
            self.last = last.map(|g| LastGame {
                id: g.id.clone(),
                title: g.title.clone(),
                art: [&g.art.hero, &g.art.wide, &g.art.cover].into_iter().flatten().next().cloned().or_else(|| crate::ui::procedural::wide(g)),
            });
        }
        moving
    }

    // ───────────────────────── O que está na tela ─────────────────────────

    fn foc(&self) -> Cell {
        self.focus[self.mode as usize]
    }

    fn set_focus(&mut self, c: Cell) {
        if self.mode == Mode::Home && self.focus[0] == Cell::Cat && c != Cell::Cat {
            crate::ui::mark::focus_left();
        }
        self.focus[self.mode as usize] = c;
    }

    fn focused_item(&self) -> Option<&Item> {
        match self.focus[0] {
            Cell::Item(uid) => self.lay.get(uid),
            _ => None,
        }
    }

    fn first_item(&self) -> Cell {
        self.lay.items.iter().filter(|i| i.page == self.page).min_by_key(|i| (!i.is_icon(), i.r, i.c)).map_or(Cell::Cat, |i| Cell::Item(i.uid))
    }

    fn inside(&self) -> &[AppRef] {
        match self.lay.get(self.folder).map(|i| &i.kind) {
            Some(Kind::Folder { apps, .. }) => apps,
            _ => &[],
        }
    }

    fn todo(&self) -> Vec<Do> {
        let Some(it) = self.focused_item() else { return vec![Do::Look] };
        match &it.kind {
            Kind::App(_) => vec![Do::Move, Do::Look, Do::Remove],
            Kind::Folder { .. } => vec![Do::Move, Do::Rename, Do::Look, Do::Remove],
            Kind::Widget(Widget::Photo) => vec![Do::Move, Do::Bigger, Do::Smaller, Do::Photo, Do::Look, Do::Remove],
            Kind::Widget(Widget::Weather) => vec![Do::Move, Do::Bigger, Do::Smaller, Do::City, Do::Look, Do::Remove],
            Kind::Widget(w) if w.sizes().len() > 1 => vec![Do::Move, Do::Bigger, Do::Smaller, Do::Look, Do::Remove],
            Kind::Widget(_) => vec![Do::Move, Do::Look, Do::Remove],
        }
    }

    /// Onde fica o menu de opções: ao lado do item em foco.
    fn menu_rect(&self) -> R {
        let h = 88.0 + self.todo().len() as f32 * 76.0;
        let r = self.focused_item().map_or(R::new(750.0, 300.0, 0.0, 0.0), |i| zoomed(rect_of(i.c, i.r, i.w, i.h), self.lay.zoom()));
        let x = if r.x + r.w + 460.0 < 1880.0 { r.x + r.w + 28.0 } else { (r.x - 448.0).max(40.0) };
        R::new(x, (r.y + r.h * 0.5 - h * 0.5).clamp(40.0, 1040.0 - h), 420.0, h)
    }

    /// O que recebe foco em cada tela, com o lugar de cada um. As listas longas vêm sem a rolagem.
    fn cells(&self, m: Mode) -> Vec<(Cell, R)> {
        let mut out = Vec::new();
        match m {
            Mode::Home => {
                if !self.editing {
                    out.push((Cell::Cat, R::new(96.0, 38.0, 64.0, 64.0)));
                    out.push((Cell::Console, R::new(176.0, 38.0, 64.0, 64.0)));
                    out.push((Cell::Tasks, TASKS));
                }
                out.extend(self.lay.items.iter().filter(|i| i.page == self.page).map(|i| (Cell::Item(i.uid), zoomed(rect_of(i.c, i.r, i.w, i.h), self.lay.zoom()))));
            }
            // O baralho se move: o ponteiro usa o que foi desenhado e as setas, `nav_deck`.
            Mode::Deck => {}
            Mode::Folder => {
                let n = self.inside().len();
                let f = folder_rect(n);
                out.push((Cell::Name, R::new(f.x + 52.0, f.y + 34.0, f.w - 104.0, 72.0)));
                out.extend((0..n).map(|i| (Cell::Inside(i), R::new(f.x + 60.0 + (i % 4) as f32 * 192.0, f.y + 140.0 + (i / 4) as f32 * 184.0, 158.0, 154.0))));
            }
            Mode::Apps => {
                out.push((Cell::Search, R::new(1304.0, 114.0, 520.0, 72.0)));
                out.extend((0..self.found.len()).map(|i| (Cell::App(i), R::new(98.0 + (i % 8) as f32 * 224.0, 270.0 + (i / 8) as f32 * 200.0, 158.0, 154.0))));
            }
            Mode::Look => {
                let (x, y) = (1216.0 + 40.0, 48.0);
                out.extend((0..8).map(|i| (Cell::Wall(i), R::new(x + (i % 4) as f32 * 146.0, y + 110.0 + (i / 4) as f32 * 94.0, 132.0, 82.0))));
                for (c, at, w) in [(Cell::Animated(true), 0.0, 128.0), (Cell::Animated(false), 140.0, 116.0), (Cell::Desktop, 268.0, 176.0), (Cell::Photo, 456.0, 104.0)] {
                    out.push((c, R::new(x + at, y + 298.0, w, 54.0)));
                }
                out.extend((0..4).map(|i| (Cell::Font(i), R::new(x + (i % 2) as f32 * 288.0, y + 402.0 + (i / 2) as f32 * 64.0, 272.0, 54.0))));
                let mut row = |y: f32, wide: [f32; 4], c: fn(usize) -> Cell| {
                    let mut x = x;
                    for (i, w) in wide.into_iter().enumerate() {
                        out.push((c(i), R::new(x, y, w, 54.0)));
                        x += w + 12.0;
                    }
                };
                row(y + 572.0, [118.0, 130.0, 170.0, 106.0], Cell::Turn);
                row(y + 678.0, [138.0, 118.0, 114.0, 154.0], Cell::Plate);
                out.extend((0..3).map(|i| (Cell::Glass(i), R::new(x + i as f32 * 192.0, y + 784.0, 176.0, 54.0))));
                out.extend((0..layout::SCALES.len()).map(|i| (Cell::Scale(i), R::new(x + i as f32 * 144.0, y + 890.0, 132.0, 54.0))));
            }
            Mode::Menu => {
                let r = self.menu_rect();
                out.extend(self.todo().into_iter().enumerate().map(|(i, d)| (Cell::Do(d), R::new(r.x + 16.0, r.y + 78.0 + i as f32 * 76.0, 388.0, 66.0))));
            }
            Mode::Add => {
                out.extend(Widget::ALL.iter().enumerate().map(|(i, w)| {
                    (Cell::New(*w), R::new(62.0 + (i % 5) as f32 * 364.0, 176.0 + (i / 5) as f32 * 282.0, 340.0, 220.0))
                }));
            }
            Mode::City => {
                out.push((Cell::Search, R::new(560.0, 210.0, 800.0, 76.0)));
                let n = self.weather.found.as_ref().and_then(|f| f.as_ref()).map_or(0, Vec::len);
                out.extend((0..n).map(|i| (Cell::Town(i), R::new(560.0, 320.0 + i as f32 * 100.0, 800.0, 84.0))));
            }
            Mode::Pics => {
                out.push((Cell::File, R::new(1304.0, 114.0, 520.0, 72.0)));
                out.extend((0..self.pics.len()).map(|i| (Cell::Pic(i), R::new(96.0 + (i % 5) as f32 * 350.0, 250.0 + (i / 5) as f32 * 236.0, 328.0, 212.0))));
            }
            Mode::Quick => {
                let mut q = |c: Q, x: f32, y: f32, w: f32, h: f32| out.push((Cell::Quick(c), R::new(x, y, w, h)));
                q(Q::Wifi, 96.0, 136.0, 276.0, 128.0);
                q(Q::Bluetooth, 392.0, 136.0, 276.0, 128.0);
                q(Q::Music, 96.0, 284.0, 276.0, 276.0);
                for (i, c) in [Q::Cast, Q::Search, Q::Look, Q::Settings].into_iter().enumerate() {
                    q(c, 392.0 + (i % 2) as f32 * 148.0, 284.0 + (i / 2) as f32 * 148.0, 128.0, 128.0);
                }
                let mut y = 580.0;
                for (i, c) in [Q::Bright, Q::Volume].into_iter().enumerate() {
                    if self.bars[i].is_some() {
                        q(c, 96.0, y, SLIDER.0, 116.0);
                        y += 136.0;
                    }
                }
                for (i, c) in [Q::Lock, Q::Sleep, Q::Restart, Q::Off].into_iter().enumerate() {
                    q(c, 96.0 + i as f32 * 148.0, y, 128.0, 128.0);
                }
                for (i, c) in [Q::Files, Q::Tasks, Q::Windows].into_iter().enumerate() {
                    q(c, 760.0 + i as f32 * 226.0, 852.0, 208.0, 128.0);
                }
                let mut y = 136.0;
                for (c, has) in [(Q::Output, !self.outputs.list.is_empty()), (Q::Energy, self.energy.is_some()), (Q::Mic, self.muted.is_some()), (Q::Pad, self.pad.is_some())] {
                    if has {
                        q(c, 1460.0, y, 364.0, 128.0);
                        y += 148.0;
                    }
                }
                if self.last.is_some() {
                    q(Q::Game, 1460.0, y, 364.0, (980.0 - y).min(280.0));
                }
                let notes = crate::ui::notices().len().min(NOTES);
                out.extend((0..notes).map(|i| (Cell::Note(i), R::new(760.0, 372.0 + i as f32 * 148.0, 660.0, 132.0))));
            }
        }
        out
    }

    // ───────────────────────── Consultas do app ─────────────────────────

    /// A página sem nada aberto nem na mão.
    pub fn at_root(&self) -> bool {
        self.shown && self.mode == Mode::Home && !self.editing && self.launch.is_none() && self.grab.is_none()
    }

    /// Foco nas abas do topo? O valor diz se está na última.
    pub fn header_end(&self) -> Option<bool> {
        if self.mode != Mode::Home || self.editing || self.launch.is_some() {
            return None;
        }
        match self.focus[0] {
            Cell::Tasks => Some(true),
            Cell::Cat | Cell::Console => Some(false),
            _ => None,
        }
    }

    pub fn wants_text(&self) -> bool {
        self.shown && self.launch.is_none() && (matches!(self.mode, Mode::Apps | Mode::City) || (self.mode == Mode::Folder && self.typing))
    }

    /// O teclado de tela deve abrir agora.
    pub fn asks_keys(&self) -> bool {
        self.shown && self.typing && self.wants_text()
    }

    /// O teclado de tela fechou.
    pub fn typed(&mut self) {
        self.typing = false;
        if self.mode == Mode::City {
            self.search_city();
        }
        if self.mode == Mode::Folder {
            let text = self.name.text.trim().to_string();
            if let Some(Item { kind: Kind::Folder { name, .. }, .. }) = self.lay.get_mut(self.folder) {
                if !text.is_empty() && *name != text {
                    *name = text;
                    self.dirty = true;
                }
            }
            self.save();
        }
    }

    fn field(&mut self) -> &mut TextField {
        match self.mode {
            Mode::Folder => &mut self.name,
            Mode::City => &mut self.town,
            _ => &mut self.query,
        }
    }

    pub fn char_in(&mut self, c: char, owner: isize) {
        let changed = match c {
            '\r' | '\n' => {
                if matches!(self.mode, Mode::Folder | Mode::City) {
                    self.typed();
                }
                return;
            }
            '\u{16}' => crate::ui::dialogs::clipboard_text(owner).is_some_and(|t| self.field().paste(&t)),
            c => self.field().push(c),
        };
        if changed && self.mode == Mode::Apps {
            self.search();
        }
    }

    pub fn backspace(&mut self, word: bool) {
        let f = self.field();
        let changed = if word { f.delete_word() } else { f.backspace() };
        if changed && self.mode == Mode::Apps {
            self.search();
        }
    }

    /// Camadas abertas (bits), para os sons de abrir e fechar.
    pub fn layer_bits(&self) -> u32 {
        if !self.shown {
            return 0;
        }
        u32::from(self.mode != Mode::Home) | u32::from(self.editing) << 1 | u32::from(self.held.is_some()) << 2 | u32::from(self.launch.is_some()) << 3
    }

    pub fn focus_key(&self) -> (u8, u64) {
        let at = self.held.as_ref().map(|h| (h.page, h.c, h.r));
        (self.mode as u8, fx::key((self.foc(), self.page, at)))
    }

    /// Lugar do item em foco, em px (o portal do jogo cresce dele).
    pub fn focused_px(&self) -> Option<(f32, f32, f32, f32)> {
        let f = self.foc();
        self.hits.iter().rev().find(|(_, c)| *c == f).map(|(r, _)| (r.x * self.k, r.y * self.k, r.w * self.k, r.h * self.k))
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    fn toast(&mut self, text: impl Into<String>) {
        self.requests.push(Request::Toast(text.into()));
    }

    // ───────────────────────── Abrir telas ─────────────────────────

    pub fn open_quick(&mut self) {
        if !self.shown || self.launch.is_some() {
            return;
        }
        if self.mode == Mode::Quick {
            self.mode = Mode::Home;
            return;
        }
        self.finish_edit();
        self.typing = false;
        self.mode = Mode::Quick;
        self.radios_rx = Some(radios::read());
        self.read_volume();
        if self.panel_rx.is_none() {
            self.panel_rx = Some(panel::run(None));
        }
        self.start_brightness();
        crate::ui::mark::wink();
    }

    /// Abre o controle do brilho e pede o de agora, que chega em `poll`.
    fn start_brightness(&mut self) {
        if self.bright.is_none() {
            self.bright = Some(Brightness::start());
        }
        if self.bright_rx.is_none() {
            let (tx, rx) = mpsc::channel();
            let _ = std::thread::Builder::new().name("prismhub-brilho".into()).spawn(move || {
                let _ = tx.send(controls::read_brightness());
            });
            self.bright_rx = Some(rx);
        }
    }

    // ───────────────────────── Apps abertos ─────────────────────────

    fn open_deck(&mut self) {
        self.finish_edit();
        self.typing = false;
        self.grab = None;
        self.deck.open();
        self.mode = Mode::Deck;
        crate::sfx::intent(prism_cat::sound::Sfx::Open);
    }

    fn nav_deck(&mut self, a: NavAction) {
        match a {
            NavAction::Move(Direction::Right | Direction::Down) | NavAction::TabNext => self.deck.next(),
            NavAction::Move(Direction::Left | Direction::Up) | NavAction::TabPrev => self.deck.prev(),
            NavAction::Confirm => {
                if let Some(h) = self.deck.front() {
                    self.switch_to(h);
                }
            }
            // X no controle e Delete no teclado.
            NavAction::Options | NavAction::Dismiss => {
                if let Some(h) = self.deck.front() {
                    self.deck.close_app(h);
                }
            }
            NavAction::Back => self.mode = Mode::Home,
            _ => {}
        }
    }

    /// Vai para o app: o hub fica atrás, na página.
    fn switch_to(&mut self, hwnd: isize) {
        crate::sfx::intent(prism_cat::sound::Sfx::Enter);
        self.mode = Mode::Home;
        crate::overlay::sys::focus_window(hwnd);
    }

    fn step_deck(&mut self, dt: f32, front: bool) -> bool {
        let open = self.mode == Mode::Deck;
        // Fechado e já sumido da tela: solta a lista e as miniaturas.
        if !open && self.level[Mode::Deck as usize].value < 0.004 {
            self.deck.close();
            return false;
        }
        let moving = self.deck.step(dt, front && open);
        for e in self.deck.take_errors() {
            self.toast(e);
        }
        // O foco acompanha a carta da frente (o som de navegar sai daí).
        if let Some(h) = self.deck.front() {
            self.focus[Mode::Deck as usize] = Cell::Card(h);
        }
        moving
    }

    /// O hub dormiu: as miniaturas das cartas saem da memória de vídeo e são lidas de novo ao voltar.
    /// O hub dorme com a página aberta: as cartas saem e ninguém mais mede nem escuta. O próximo quadro
    /// pede tudo de novo.
    pub fn doze(&mut self) {
        self.deck.close();
        self.rest_watch();
    }

    pub fn take_thumb(&mut self) -> Option<(isize, crate::overlay::sys::Frame)> {
        self.deck.take_thumb()
    }

    pub fn put_thumb(&mut self, hwnd: isize, id: nivra::compositor::TextureId, w: u32, h: u32) {
        self.deck.put_thumb(hwnd, id, w, h);
    }

    pub fn take_dead_thumbs(&mut self) -> Vec<nivra::compositor::TextureId> {
        self.deck.take_dead()
    }

    /// A folha da cidade do clima, já pronta para digitar.
    fn open_city(&mut self) {
        self.town.clear();
        self.searched.clear();
        self.weather.clear_search();
        self.mode = Mode::City;
        self.focus[Mode::City as usize] = Cell::Search;
        self.typing = true;
    }

    fn search_city(&mut self) {
        let q = self.town.text.trim().to_string();
        if q.chars().count() >= 2 && q != self.searched {
            self.weather.search(&q);
            self.searched = q;
        }
    }

    pub fn open_search(&mut self, type_now: bool) {
        if self.launch.is_some() {
            return;
        }
        self.finish_edit();
        self.query.clear();
        self.mode = Mode::Apps;
        self.typing = type_now;
        self.search();
        self.scroll.snap(0.0);
    }

    fn open_pics(&mut self, wall: bool) {
        self.pics_wall = wall;
        self.mode = Mode::Pics;
        self.focus[Mode::Pics as usize] = Cell::Pic(0);
        self.pics_scroll.snap(0.0);
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new().name("prismhub-fotos".into()).spawn(move || {
            let _ = tx.send(pictures());
        });
        self.pics_rx = Some(rx);
    }

    /// Imagem escolhida (na lista ou pela janela do Windows).
    pub fn set_picture(&mut self, path: PathBuf) {
        if self.pics_wall {
            self.swap_wall(walls::PHOTO, Some(path));
            self.mode = Mode::Look;
        } else {
            self.lay.picture = Some(path);
            self.mode = Mode::Home;
        }
        self.dirty = true;
        self.save();
    }

    fn swap_wall(&mut self, wall: usize, photo: Option<PathBuf>) {
        let l = &mut self.lay.look;
        if l.wall == wall && (wall != walls::PHOTO || l.photo == photo) {
            return;
        }
        self.old_wall = Some(OldWall { wall: l.wall, photo: l.photo.clone(), mix: 0.0 });
        l.wall = wall;
        if photo.is_some() {
            l.photo = photo;
        }
        self.dirty = true;
    }

    fn launch(&mut self, app: &AppRef) {
        let from = self.focused_px().map_or(R::new(900.0, 480.0, 120.0, 120.0), |(x, y, w, h)| R::new(x / self.k, y / self.k, w / self.k, h / self.k));
        let res = match self.apps.iter().find(|a| a.id == app.id) {
            Some(a) => a.launch(),
            None => crate::launch::shell_open(&icons::shell_name(&app.id)),
        };
        match res {
            Ok(()) => {
                crate::sfx::intent(prism_cat::sound::Sfx::Enter);
                let mut grow = Spring::expand(0.0).with_rest(0.002, 0.02);
                grow.set_target(1.0);
                self.typing = false;
                self.launch = Some(Launch { from, app: app.clone(), at: Instant::now(), grow, gone: false });
            }
            Err(_) => self.toast(format!("{} não abriu", app.name)),
        }
    }

    fn uri(&mut self, target: &str, what: &str) {
        if crate::launch::shell_open(target).is_err() {
            self.toast(format!("{what} não abriu"));
        }
    }

    // ───────────────────────── Botões ─────────────────────────

    pub fn nav(&mut self, a: NavAction) {
        if let Some(l) = &mut self.launch {
            if a == NavAction::Back {
                l.grow.set_target(0.0);
            }
            return;
        }
        if matches!(a, NavAction::Home | NavAction::Help) {
            return self.open_quick();
        }
        // LT e RT trocam entre Console e PC; no teclado, PgUp e PgDn passam as páginas.
        if self.mode == Mode::Home && self.held.is_none() && matches!(a, NavAction::PagePrev | NavAction::PageNext) {
            let next = a == NavAction::PageNext;
            if !crate::ui::on_pad() {
                self.flip(if next { 1 } else { -1 }, false);
            } else if !next {
                self.go(false);
            }
            return;
        }
        // Enter no nome da pasta guarda o nome.
        let typing_city = self.mode == Mode::City && self.foc() == Cell::Search && self.town.text.trim() != self.searched;
        if a == NavAction::Confirm && (self.typing && self.mode == Mode::Folder || typing_city) {
            return self.typed();
        }
        match self.mode {
            Mode::Deck => self.nav_deck(a),
            Mode::Home if self.held.is_some() => self.nav_held(a),
            Mode::Home if self.editing => self.nav_edit(a),
            Mode::Home => self.nav_home(a),
            _ => self.nav_sheet(a),
        }
    }

    fn nav_home(&mut self, a: NavAction) {
        if self.grab.is_some() && self.nav_grab(a) {
            return;
        }
        match a {
            NavAction::Move(d) => self.walk(d),
            NavAction::Confirm => self.press(self.foc()),
            NavAction::Options => self.open_search(false),
            NavAction::Dismiss => self.open_search(true),
            NavAction::Favorite => self.start_edit(),
            NavAction::TabPrev => self.flip(-1, false),
            NavAction::TabNext => self.flip(1, false),
            NavAction::Start => self.mode = Mode::Look,
            NavAction::Back if self.header_end().is_some() => self.walk(Direction::Down),
            _ => {}
        }
    }

    /// As setas estão com um widget. `false` = ele as soltou e a ação segue.
    fn nav_grab(&mut self, a: NavAction) -> bool {
        let Some(Kind::Widget(w)) = self.grab.and_then(|u| self.lay.get(u)).map(|i| i.kind.clone()) else {
            self.grab = None;
            return false;
        };
        match (w, a) {
            (Widget::Volume | Widget::Bright, NavAction::Move(d @ (Direction::Up | Direction::Down))) => {
                let at = if w == Widget::Bright { BRIGHT } else { VOLUME };
                self.nudge(at, if d == Direction::Up { NOTCH } else { -NOTCH });
            }
            (Widget::Music, NavAction::Move(Direction::Left)) => self.tap_media(media::Tap::Previous),
            (Widget::Music, NavAction::Move(Direction::Right)) => self.tap_media(media::Tap::Next),
            (Widget::Music, NavAction::Confirm) => self.tap_media(media::Tap::Toggle),
            (_, NavAction::Confirm | NavAction::Back) => self.grab = None,
            _ => {
                self.grab = None;
                return false;
            }
        }
        true
    }

    fn tap_media(&mut self, t: media::Tap) {
        if let Some(m) = &self.media {
            m.tap(t);
        }
    }

    /// Leva o foco para o vizinho daquele lado.
    fn walk(&mut self, d: Direction) {
        let cells = self.cells(self.mode);
        let mut cur = self.foc();
        if self.mode == Mode::Quick {
            // Nos blocos Wi-Fi e Bluetooth o bloco e a seta são duas paradas, lado a lado.
            match (cur, d) {
                (Cell::Quick(q @ (Q::Wifi | Q::Bluetooth)), Direction::Right) => return self.set_focus(Cell::More(q)),
                (Cell::Quick(Q::Bluetooth), Direction::Left) => return self.set_focus(Cell::More(Q::Wifi)),
                (Cell::More(q), Direction::Left) => return self.set_focus(Cell::Quick(q)),
                // Para os outros lados, a seta anda como o bloco dela.
                (Cell::More(q), _) => cur = Cell::Quick(q),
                _ => {}
            }
        }
        let side = matches!(d, Direction::Left | Direction::Right);
        let top = |c: Cell| matches!(c, Cell::Cat | Cell::Console | Cell::Tasks);
        let Some(&(_, from)) = cells.iter().find(|c| c.0 == cur) else {
            if side && self.mode == Mode::Home {
                return self.flip(if d == Direction::Right { 1 } else { -1 }, true);
            }
            if let Some(c) = cells.last() {
                self.set_focus(c.0);
            }
            return;
        };
        // Para os lados, o topo e a grade não se misturam: na ponta da grade a página vira.
        let near: Vec<(Cell, R)> = std::iter::once((cur, from))
            .chain(cells.iter().copied().filter(|c| c.0 != cur && (!side || top(c.0) == top(cur))))
            .collect();
        let rects: Vec<R> = near.iter().map(|c| c.1).collect();
        match crate::overlay::nav::spatial(&rects, 0, d) {
            Some(i) => self.set_focus(near[i].0),
            None if side && self.mode == Mode::Home && !top(cur) => self.flip(if d == Direction::Right { 1 } else { -1 }, true),
            None => {}
        }
        self.follow();
    }

    /// Rola a lista para o foco continuar à vista.
    fn follow(&mut self) {
        match self.foc() {
            Cell::App(i) => {
                let (row, rows) = ((i / 8) as f32, self.found.len().div_ceil(8) as f32);
                let t = self.scroll.target.clamp(row - 2.0, row).clamp(0.0, (rows - 3.0).max(0.0));
                self.scroll.set_target(t);
            }
            Cell::Pic(i) => {
                let (row, rows) = ((i / 5) as f32, self.pics.len().div_ceil(5) as f32);
                let t = self.pics_scroll.target.clamp(row - 2.0, row).clamp(0.0, (rows - 3.0).max(0.0));
                self.pics_scroll.set_target(t);
            }
            Cell::Search => self.scroll.set_target(0.0),
            Cell::File => self.pics_scroll.set_target(0.0),
            _ => {}
        }
    }

    /// Página ao lado. `edge` = o foco entrou andando, e continua na mesma altura.
    fn flip(&mut self, by: i32, edge: bool) {
        let pages = (self.lay.pages() + usize::from(self.editing)).min(MAX_PAGES);
        let to = self.page as i32 + by;
        if to < 0 || to >= pages as i32 {
            self.slide.impulse(by as f32 * 1.6);
            return;
        }
        let from = self.focused_item().map_or(0, |i| i.r);
        self.page = to as usize;
        self.slide.set_target(to as f32);
        self.grab = None;
        if let Some(h) = &mut self.held {
            h.page = self.page;
            return self.carry(0, 0);
        }
        let cols = self.lay.cols();
        let next = self.lay.items.iter().filter(|i| i.page == self.page).min_by_key(|i| {
            let x = if by > 0 { i.c } else { cols - i.c - i.w };
            if edge { (i.r - from).abs() * 4 + x } else { i.r * cols + i.c }
        });
        self.focus[0] = next.map_or(Cell::Cat, |i| Cell::Item(i.uid));
    }

    // ───────────────────────── Edição ─────────────────────────

    fn start_edit(&mut self) {
        self.editing = true;
        self.grab = None;
        if self.focused_item().is_none() {
            self.focus[0] = self.first_item();
        }
    }

    fn finish_edit(&mut self) {
        self.cancel_held();
        self.editing = false;
        self.grab = None;
        let last = self.lay.pages() - 1;
        if self.page > last {
            self.page = last;
            self.slide.set_target(last as f32);
        }
        self.save();
    }

    fn cancel_held(&mut self) {
        if let Some(h) = self.held.take() {
            if let Some(i) = h.undo.get(h.uid) {
                self.page = i.page;
                self.slide.set_target(self.page as f32);
            }
            self.lay = h.undo;
        }
    }

    fn nav_edit(&mut self, a: NavAction) {
        match a {
            NavAction::Move(d) => self.walk(d),
            NavAction::Confirm => match self.focus[0] {
                Cell::Item(uid) if self.focused_item().is_some() => self.pick_up(uid),
                _ => self.mode = Mode::Add,
            },
            NavAction::Options => self.mode = Mode::Add,
            NavAction::TabPrev => self.resize(-1),
            NavAction::TabNext => self.resize(1),
            NavAction::Start => {
                self.focus[Mode::Menu as usize] = Cell::Do(self.todo()[0]);
                self.mode = Mode::Menu;
            }
            NavAction::Favorite | NavAction::Back => self.finish_edit(),
            _ => {}
        }
    }

    fn pick_up(&mut self, uid: u32) {
        let Some(i) = self.lay.get(uid) else { return };
        self.held = Some(Held { uid, page: i.page, c: i.c, r: i.r, into: None, undo: self.lay.clone() });
    }

    fn nav_held(&mut self, a: NavAction) {
        match a {
            NavAction::Move(d) => {
                let (x, y) = match d {
                    Direction::Left => (-1, 0),
                    Direction::Right => (1, 0),
                    Direction::Up => (0, -1),
                    Direction::Down => (0, 1),
                };
                self.carry(x, y);
            }
            NavAction::TabPrev => self.flip(-1, false),
            NavAction::TabNext => self.flip(1, false),
            NavAction::Confirm | NavAction::Favorite => self.drop_held(true),
            NavAction::Options => self.drop_held(false),
            NavAction::Back => self.cancel_held(),
            _ => {}
        }
    }

    /// Anda com o item na mão: ícone sobre ícone prepara a pasta, o resto abre espaço.
    fn carry(&mut self, dx: i32, dy: i32) {
        let (cols, rows) = (self.lay.cols(), self.lay.rows());
        let Some(h) = &mut self.held else { return };
        let Some(it) = h.undo.get(h.uid).cloned() else { return };
        let (c, r) = (h.c + dx, h.r + dy);
        // Passou da ponta: a página vira e ele vai junto.
        if dx != 0 && (c < 0 || c + it.w > cols) {
            let pages = (h.undo.pages() + 1).min(MAX_PAGES) as i32;
            let to = h.page as i32 + dx;
            if (0..pages).contains(&to) {
                h.c = if dx > 0 { 0 } else { cols - it.w };
                return self.flip(dx, true);
            }
        }
        (h.c, h.r) = (c.clamp(0, cols - it.w), r.clamp(0, rows - it.h));
        let under = matches!(it.kind, Kind::App(_)).then(|| h.undo.icon_at(h.page, h.c, h.r, h.uid).map(|i| i.uid)).flatten();
        h.into = under;
        self.lay = h.undo.clone();
        let (uid, page, c, r) = (h.uid, h.page, h.c, h.r);
        if under.is_some() {
            // Só passa por cima: o lugar dele continua sendo o de antes até soltar.
            if let Some(i) = self.lay.get_mut(uid) {
                i.page = page;
            }
        } else if !self.lay.place(uid, page, c, r, (it.w, it.h)) {
            self.shake(uid);
        }
    }

    fn shake(&mut self, uid: u32) {
        if let Some(p) = self.pos.get_mut(&uid) {
            p[0].impulse(900.0);
        }
    }

    fn drop_held(&mut self, merge: bool) {
        let Some(h) = self.held.take() else { return };
        let mut next = h.undo.clone();
        let ok = match h.into {
            Some(into) if merge => next.merge(h.uid, into),
            _ => next.get(h.uid).map(|i| (i.w, i.h)).is_some_and(|s| next.place(h.uid, h.page, h.c, h.r, s)),
        };
        if !ok {
            self.toast(if h.into.is_some() && merge { "A pasta está cheia" } else { "Não cabe aí" });
            self.held = Some(h);
            return;
        }
        if let (Some(into), true) = (h.into, merge) {
            self.focus[0] = Cell::Item(into);
        }
        self.lay = next;
        self.dirty = true;
        self.save();
    }

    fn resize(&mut self, by: i32) {
        let Some(it) = self.focused_item().cloned() else { return };
        let Kind::Widget(w) = it.kind else { return self.shake(it.uid) };
        let sizes = w.sizes();
        let at = sizes.iter().position(|s| *s == (it.w, it.h)).unwrap_or(0) as i32 + by;
        let next = usize::try_from(at).ok().and_then(|i| sizes.get(i));
        if next.is_some_and(|s| self.lay.place(it.uid, it.page, it.c, it.r, *s)) {
            self.dirty = true;
        } else {
            self.shake(it.uid);
        }
    }

    // ───────────────────────── Folhas ─────────────────────────

    fn nav_sheet(&mut self, a: NavAction) {
        match a {
            NavAction::Move(d) => {
                if let (Some(at), Direction::Left | Direction::Right) = (self.bar_of(self.foc()), d) {
                    return self.nudge(at, if d == Direction::Right { NOTCH } else { -NOTCH });
                }
                self.walk(d);
            }
            NavAction::Confirm => self.press(self.foc()),
            NavAction::Back => self.back(),
            NavAction::Start if self.mode == Mode::Look => self.back(),
            NavAction::Options => match (self.mode, self.foc()) {
                (Mode::Apps, Cell::App(i)) => self.put_on_home(i),
                (Mode::Folder, Cell::Inside(i)) => self.take_out(i),
                (Mode::Quick, Cell::Quick(q) | Cell::More(q)) => self.open_radio(q),
                _ => {}
            },
            NavAction::Favorite | NavAction::Dismiss if matches!(self.mode, Mode::Apps | Mode::Folder) => self.type_here(),
            NavAction::TabPrev | NavAction::TabNext => {
                let next = a == NavAction::TabNext;
                match self.foc() {
                    Cell::App(i) if !self.found.is_empty() => {
                        self.set_focus(Cell::App(if next { (i + 24).min(self.found.len() - 1) } else { i.saturating_sub(24) }));
                        self.follow();
                    }
                    Cell::Pic(i) if !self.pics.is_empty() => {
                        self.set_focus(Cell::Pic(if next { (i + 15).min(self.pics.len() - 1) } else { i.saturating_sub(15) }));
                        self.follow();
                    }
                    Cell::Quick(_) => self.tap_media(if next { media::Tap::Next } else { media::Tap::Previous }),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn type_here(&mut self) {
        if self.mode == Mode::Folder {
            if let Some(Item { kind: Kind::Folder { name, .. }, .. }) = self.lay.get(self.folder) {
                self.name.text = name.clone();
                // Digitar já troca o nome inteiro.
                self.name.sel = true;
            }
            self.set_focus(Cell::Name);
        }
        self.typing = true;
    }

    fn back(&mut self) {
        if self.typing {
            return self.typed();
        }
        self.mode = match self.mode {
            Mode::Apps if !self.query.is_empty() => {
                self.query.clear();
                self.search();
                return;
            }
            Mode::Pics if self.pics_wall => Mode::Look,
            _ => Mode::Home,
        };
        self.save();
    }

    fn put_on_home(&mut self, i: usize) {
        let Some(app) = self.found.get(i).and_then(|&a| self.apps.get(a)).map(as_ref) else { return };
        if self.lay.has_app(&app.id) {
            return self.toast(format!("{} já está na home", app.name));
        }
        let name = app.name.clone();
        match self.lay.add(Kind::App(app), self.page) {
            Some(uid) => {
                self.born(uid);
                let page = self.lay.get(uid).map_or(0, |i| i.page) + 1;
                self.toast(format!("{name} está na página {page}"));
                self.dirty = true;
                self.save();
            }
            None => self.toast("As páginas estão cheias"),
        }
    }

    /// Item novo: cresce no lugar dele.
    fn born(&mut self, uid: u32) {
        let Some(i) = self.lay.get(uid) else { return };
        let r = rect_of(i.c, i.r, i.w, i.h);
        let at = [r.x, r.y, r.w, r.h, 0.0];
        self.pos.insert(uid, std::array::from_fn(|i| Spring::expand(at[i]).with_rest(if i < 4 { 0.3 } else { 0.003 }, if i < 4 { 2.0 } else { 0.02 })));
    }

    fn take_out(&mut self, i: usize) {
        match self.lay.take_out(self.folder, i) {
            Some(uid) => {
                self.born(uid);
                self.dirty = true;
                self.save();
                let left = self.inside().len();
                if left == 0 {
                    self.mode = Mode::Home;
                } else {
                    self.set_focus(Cell::Inside(i.min(left - 1)));
                }
            }
            None => self.toast("As páginas estão cheias"),
        }
    }

    fn nudge(&mut self, at: usize, by: f32) {
        if let Some(v) = self.bars[at].as_ref().map(|b| b.target + by) {
            self.slide(at, v, false);
        }
    }

    /// Põe a barra `at` em `v` e manda o valor. `now` = ela está debaixo do ponteiro e não atrasa.
    fn slide(&mut self, at: usize, v: f32, now: bool) {
        let v = v.clamp(0.0, 1.0);
        let Some(b) = &mut self.bars[at] else { return };
        let same = (b.target - v).abs() < 0.001;
        if now {
            b.snap(v);
        } else {
            b.set_target(v);
        }
        if same {
            return;
        }
        if at == VOLUME {
            controls::volume_to(v);
            self.volume_rx = None;
            if let Some(l) = &mut self.live {
                l.volume_is(v);
            }
        } else if let Some(b) = &self.bright {
            b.set((v * 100.0).round() as u8);
        }
    }

    /// Mostra já o último volume e pede o de agora, que chega em `poll`.
    fn read_volume(&mut self) {
        let (last, rx) = controls::volume_later();
        self.volume_rx = Some(rx);
        self.show_volume(last);
    }

    fn show_volume(&mut self, v: Option<f32>) {
        if let (Some(v), Some(l)) = (v, &mut self.live) {
            l.volume_is(v);
        }
        match (v, &mut self.bars[VOLUME]) {
            (Some(v), Some(b)) => b.set_target(v),
            (v, b) => *b = v.map(bar),
        }
    }

    /// O volume mudou por fora (teclado, outro programa): a barra vai atrás.
    fn follow_volume(&mut self) -> bool {
        let Some(v) = self.live.as_ref().and_then(|l| l.now.volume).map(|v| f32::from(v) / 100.0) else { return false };
        match &mut self.bars[VOLUME] {
            Some(b) if (b.target - v).abs() < 0.01 => return false,
            Some(b) => b.set_target(v),
            b => *b = Some(bar(v)),
        }
        true
    }

    /// A (ou o clique) em cima de `c`.
    fn press(&mut self, c: Cell) {
        self.pressed = Some((c, Instant::now()));
        match c {
            Cell::Cat => self.open_quick(),
            Cell::Tasks => self.open_deck(),
            Cell::Console => self.go(false),
            Cell::Search | Cell::Name if self.mode != Mode::Home => self.type_here(),
            Cell::Item(uid) => self.open_item(uid),
            Cell::Inside(i) => {
                if let Some(a) = self.inside().get(i).cloned() {
                    self.launch(&a);
                }
            }
            Cell::App(i) => {
                if let Some(a) = self.found.get(i).and_then(|&a| self.apps.get(a)).map(as_ref) {
                    self.launch(&a);
                }
            }
            Cell::Wall(i) => self.swap_wall(i, None),
            Cell::Town(i) => {
                let city = self.weather.found.as_ref().and_then(|f| f.as_ref()).and_then(|l| l.get(i)).cloned();
                if let Some(city) = city {
                    self.lay.city = Some(city);
                    self.dirty = true;
                    self.typing = false;
                    self.mode = Mode::Home;
                    self.save();
                }
            }
            Cell::Photo => self.open_pics(true),
            Cell::Desktop => {
                self.desktop = controls::wallpaper();
                if self.desktop.is_some() {
                    self.swap_wall(walls::DESKTOP, None);
                } else {
                    self.toast("O Windows não está usando uma imagem de fundo");
                }
            }
            Cell::Animated(true) if !walls::moves(self.lay.look.wall) => self.toast("Este fundo só existe parado"),
            Cell::Animated(on) => {
                self.lay.look.animated = on;
                self.wall_at = Instant::now();
                self.dirty = true;
            }
            Cell::Font(i) => {
                self.lay.look.font = i;
                self.dirty = true;
            }
            Cell::Turn(i) => {
                self.lay.look.turn = Turn::ALL[i].0;
                self.dirty = true;
                // Mostra a passagem na hora.
                let to = if self.page + 1 < self.lay.pages() { self.page as f32 + 1.0 } else { self.page as f32 - 1.0 };
                if to >= 0.0 {
                    self.slide.snap(to);
                    self.slide.set_target(self.page as f32);
                }
            }
            Cell::Glass(i) => {
                self.lay.look.glass = i;
                self.dirty = true;
            }
            Cell::Plate(i) => {
                self.lay.look.plate = Plate::ALL[i].0;
                self.dirty = true;
            }
            Cell::Scale(i) => self.set_scale(i),
            Cell::Do(d) => self.do_it(d),
            Cell::New(w) => match self.lay.add(Kind::Widget(w), self.page) {
                Some(uid) => {
                    self.born(uid);
                    self.dirty = true;
                    self.save();
                    self.page = self.lay.get(uid).map_or(self.page, |i| i.page);
                    self.slide.set_target(self.page as f32);
                    self.focus[0] = Cell::Item(uid);
                    self.mode = Mode::Home;
                    self.editing = true;
                }
                None => self.toast("As páginas estão cheias"),
            },
            Cell::File => self.requests.push(Request::PickImage),
            Cell::Pic(i) => {
                if let Some(p) = self.pics.get(i).cloned() {
                    self.set_picture(p);
                }
            }
            Cell::Quick(q) => self.quick(q),
            Cell::More(q) => self.open_radio(q),
            Cell::Note(i) => {
                if let Some((_, at)) = crate::ui::notices().get(i) {
                    crate::ui::dismiss_notice(*at);
                }
                let left = crate::ui::notices().len().min(NOTES);
                self.set_focus(if left == 0 { Cell::Quick(Q::Wifi) } else { Cell::Note(i.min(left - 1)) });
            }
            // As cartas são do baralho: `click` e `nav_deck`.
            Cell::Search | Cell::Name | Cell::Card(_) | Cell::CardClose(_) => {}
        }
    }

    fn set_scale(&mut self, i: usize) {
        if !self.lay.set_scale(i) {
            return self.toast("Não cabe tudo nesse tamanho");
        }
        self.dirty = true;
        // A página à vista segue o item em foco, se ele mudou de página.
        let page = self.focused_item().map_or(self.page.min(self.lay.pages() - 1), |it| it.page);
        if page != self.page {
            self.page = page;
            self.slide.set_target(page as f32);
        }
    }

    fn open_item(&mut self, uid: u32) {
        let Some(it) = self.lay.get(uid).cloned() else { return };
        match it.kind {
            Kind::App(a) => self.launch(&a),
            Kind::Folder { name, .. } => {
                self.folder = uid;
                self.name.text = name;
                self.mode = Mode::Folder;
                self.focus[Mode::Folder as usize] = Cell::Inside(0);
            }
            Kind::Widget(w) => match w {
                Widget::Clock => self.uri("ms-clock:", "O relógio do Windows"),
                Widget::Calendar => self.uri("outlookcal:", "O calendário do Windows"),
                Widget::System => self.uri("taskmgr.exe", "O Gerenciador de Tarefas"),
                Widget::Cat => self.open_quick(),
                Widget::Music => {
                    self.tap_media(media::Tap::Toggle);
                    self.grab = Some(uid);
                }
                Widget::Volume | Widget::Bright => self.grab = Some(uid),
                Widget::Weather => self.open_city(),
                Widget::Disk => self.uri("ms-settings:storagesense", "O armazenamento do Windows"),
                Widget::Net => self.requests.push(Request::Net(RadioWhich::Wifi)),
                // Um aperto passa para a saída seguinte.
                Widget::Output => {
                    let next = self.live.as_ref().and_then(|l| (l.outputs.list.len() > 1).then(|| (l.outputs.current + 1) % l.outputs.list.len()));
                    match next {
                        Some(at) => self.use_output(at),
                        None => self.toast("Só há uma saída de som ligada"),
                    }
                }
                Widget::Played => self.go(false),
                Widget::LastGame => {
                    if let Some(g) = &self.last {
                        self.requests.push(Request::Game(g.id.clone()));
                    }
                }
                Widget::Pad => self.requests.push(Request::Settings),
                Widget::Photo => self.open_pics(false),
            },
        }
    }

    fn do_it(&mut self, d: Do) {
        self.mode = Mode::Home;
        let Some(it) = self.focused_item().cloned() else {
            if d == Do::Look {
                self.mode = Mode::Look;
            }
            return;
        };
        match d {
            Do::Move => self.pick_up(it.uid),
            Do::Bigger => self.resize(1),
            Do::Smaller => self.resize(-1),
            Do::Look => self.mode = Mode::Look,
            Do::Photo => self.open_pics(false),
            Do::City => self.open_city(),
            Do::Rename => {
                self.folder = it.uid;
                self.mode = Mode::Folder;
                self.type_here();
            }
            Do::Remove => {
                // O foco vai para o mais perto, não para o começo.
                let next = self
                    .lay
                    .items
                    .iter()
                    .filter(|i| i.page == it.page && i.uid != it.uid)
                    .min_by_key(|i| (i.c - it.c).abs() + (i.r - it.r).abs())
                    .map_or(Cell::Cat, |i| Cell::Item(i.uid));
                self.lay.remove(it.uid);
                self.focus[0] = next;
                self.dirty = true;
                self.save();
            }
        }
    }

    fn quick(&mut self, q: Q) {
        match q {
            Q::Wifi | Q::Bluetooth => {
                let (which, on) = if q == Q::Wifi { (RadioWhich::Wifi, self.radios.wifi) } else { (RadioWhich::Bluetooth, self.radios.bluetooth) };
                match on {
                    Some(on) if self.radio_rx.is_none() => {
                        self.radio_rx = Some(radios::set(which, !on));
                        if q == Q::Wifi {
                            self.radios.wifi = Some(!on);
                        } else {
                            self.radios.bluetooth = Some(!on);
                        }
                    }
                    Some(_) => {}
                    // Sem rádio que se ligue: a lista de redes diz o que há.
                    None => self.open_radio(q),
                }
            }
            Q::Cast => self.leave_quick(Request::Stream),
            Q::Settings => self.leave_quick(Request::Settings),
            Q::Search => self.open_search(true),
            Q::Look => self.mode = Mode::Look,
            Q::Music => self.tap_media(media::Tap::Toggle),
            Q::Volume => {
                let now = self.bars[VOLUME].as_ref().map_or(0.0, |b| b.target);
                if now > 0.0 {
                    self.loud = now;
                }
                self.slide(VOLUME, if now > 0.0 { 0.0 } else { self.loud }, false);
            }
            Q::Bright => {}
            Q::Pad => self.leave_quick(Request::Settings),
            Q::Output if self.outputs.list.len() < 2 => self.toast("Só há uma saída de som ligada"),
            Q::Output if self.panel_rx.is_none() => {
                self.outputs.current = (self.outputs.current + 1) % self.outputs.list.len();
                self.panel_rx = Some(panel::run(Some(Change::Output(self.outputs.list[self.outputs.current].0.clone()))));
            }
            Q::Energy if self.panel_rx.is_none() => {
                if let Some((next, change)) = self.energy.as_ref().map(Energy::next) {
                    self.energy = Some(next);
                    self.panel_rx = Some(panel::run(Some(change)));
                }
            }
            // A troca anterior ainda não terminou.
            Q::Output | Q::Energy => {}
            Q::Mic => {
                if let Some(m) = &mut self.muted {
                    *m = !*m;
                    self.requests.push(Request::Mute(*m));
                }
            }
            Q::Files => self.uri("explorer.exe", "O Explorador de Arquivos"),
            Q::Tasks => self.uri("taskmgr.exe", "O Gerenciador de Tarefas"),
            Q::Windows => self.uri("ms-settings:", "As configurações do Windows"),
            Q::Game => {
                if let Some(id) = self.last.as_ref().map(|g| g.id.clone()) {
                    self.leave_quick(Request::Game(id));
                }
            }
            Q::Lock => controls::lock(),
            Q::Sleep | Q::Restart | Q::Off => {
                if self.armed.is_some_and(|a| a.0 == q) {
                    self.armed = None;
                    match q {
                        Q::Sleep => controls::suspend(),
                        Q::Restart => controls::restart(),
                        _ => controls::shutdown(),
                    }
                } else {
                    self.armed = Some((q, Instant::now()));
                }
            }
        }
    }

    /// A lista de redes ou de aparelhos, por cima do painel.
    fn open_radio(&mut self, q: Q) {
        match q {
            Q::Wifi => self.requests.push(Request::Net(RadioWhich::Wifi)),
            Q::Bluetooth => self.requests.push(Request::Net(RadioWhich::Bluetooth)),
            _ => {}
        }
    }

    pub fn refresh_radios(&mut self) {
        if self.mode == Mode::Quick {
            self.radios_rx = Some(radios::read());
        }
    }

    /// Dose de branco do vidro escolhido na aparência.
    pub fn milk(&self) -> f32 {
        layout::GLASS[self.lay.look.glass.min(2)].1
    }

    fn leave_quick(&mut self, r: Request) {
        self.mode = Mode::Home;
        self.requests.push(r);
    }

    // ───────────────────────── Mouse e toque ─────────────────────────

    fn at(&self, x: f32, y: f32) -> Option<Cell> {
        let (x, y) = (x / self.k, y / self.k);
        self.hits.iter().rev().find(|(r, _)| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h).map(|(_, c)| *c)
    }

    /// Casa da grade sob o ponteiro.
    fn slot(&self, x: f32, y: f32, w: i32, h: i32) -> (i32, i32) {
        let g = self.grid;
        let at = |v: f32, step: f32, n: i32| (v / step - n as f32 * 0.5).round() as i32;
        (at(x / self.k - g.x, g.w, w), at(y / self.k - g.y, g.h, h))
    }

    fn use_output(&mut self, at: usize) {
        if let Some(l) = &mut self.live {
            l.use_output(at);
        }
        // A outra saída tem o volume dela.
        self.read_volume();
    }

    /// A saída do widget que está debaixo do ponteiro.
    fn output_row(&self, c: Cell, x: f32, y: f32) -> Option<usize> {
        let Cell::Item(uid) = c else { return None };
        let it = self.lay.get(uid).filter(|i| i.kind == Kind::Widget(Widget::Output) && !self.editing && self.mode == Mode::Home)?;
        let (hit, _) = self.hits.iter().rev().find(|h| h.1 == c)?;
        let full = rect_of(it.c, it.r, it.w, it.h);
        let at = [(x / self.k - hit.x) * full.w / hit.w, (y / self.k - hit.y) * full.h / hit.h];
        let outputs = &self.live.as_ref()?.outputs;
        view::output_rows(R::new(0.0, 0.0, full.w, full.h), outputs.list.len(), outputs.current)
            .into_iter()
            .find(|(_, r)| r.contains(at[0], at[1]))
            .map(|(i, _)| i)
    }

    /// O botão do widget de música que está debaixo do ponteiro.
    fn music_button(&self, c: Cell, x: f32, y: f32) -> Option<media::Tap> {
        let Cell::Item(uid) = c else { return None };
        let it = self.lay.get(uid).filter(|i| i.kind == Kind::Widget(Widget::Music) && !self.editing && self.mode == Mode::Home)?;
        let (hit, _) = self.hits.iter().rev().find(|h| h.1 == c)?;
        let full = rect_of(it.c, it.r, it.w, it.h);
        // O foco aumenta o widget: o ponto volta para o tamanho em que ele foi composto.
        let at = [(x / self.k - hit.x) * full.w / hit.w, (y / self.k - hit.y) * full.h / hit.h];
        let (bx, by, gap) = view::music_buttons(R::new(0.0, 0.0, full.w, full.h));
        if (at[1] - by).abs() > 40.0 {
            return None;
        }
        [media::Tap::Previous, media::Tap::Toggle, media::Tap::Next]
            .into_iter()
            .enumerate()
            .find(|(i, _)| (at[0] - bx - (*i as f32 - 1.0) * gap).abs() <= gap * 0.5)
            .map(|b| b.1)
    }

    /// Barra que `c` mexe: a do brilho, a do volume, ou nenhuma.
    fn bar_of(&self, c: Cell) -> Option<usize> {
        let at = match c {
            Cell::Quick(Q::Bright) => BRIGHT,
            Cell::Quick(Q::Volume) => VOLUME,
            Cell::Item(uid) if self.mode == Mode::Home && !self.editing => match self.lay.get(uid).map(|i| &i.kind) {
                Some(Kind::Widget(Widget::Volume)) => VOLUME,
                Some(Kind::Widget(Widget::Bright)) => BRIGHT,
                _ => return None,
            },
            _ => return None,
        };
        self.bars[at].is_some().then_some(at)
    }

    /// Quanto a barra de `c` marca no lugar do ponteiro; passa de 0 e de 1 fora dela.
    fn value_at(&self, c: Cell, x: f32, y: f32) -> Option<f32> {
        let (r, _) = self.hits.iter().rev().find(|h| h.1 == c)?;
        let (x, y) = (x / self.k, y / self.k);
        Some(if matches!(c, Cell::Quick(_)) {
            let s = r.w / SLIDER.0;
            (x - r.x - SLIDER.1 * s) / (SLIDER.2 * s)
        } else {
            (r.y + r.h - y) / r.h
        })
    }

    /// Botão ou dedo encostou. Numa barra ela já vai para o ponto; com o dedo no widget, só ao andar
    /// ou soltar, porque segurar abre as opções dele.
    pub fn pointer_down(&mut self, x: f32, y: f32, touch: bool) {
        self.drag = None;
        self.mouse = (x, y);
        if self.mode == Mode::Deck {
            let on = match self.at(x, y) {
                Some(Cell::Card(h)) => Some(h),
                _ => None,
            };
            return self.deck.press([x / self.k, y / self.k], on);
        }
        if self.launch.is_some() || self.held.is_some() {
            return;
        }
        let Some((c, at)) = self.at(x, y).and_then(|c| Some((c, self.bar_of(c)?))) else { return };
        let Some(v) = self.value_at(c, x, y) else { return };
        // Depois da ponta da barra fica o ícone, que é um botão.
        if v > 1.05 {
            return;
        }
        let now = !touch || matches!(c, Cell::Quick(_));
        self.set_focus(c);
        self.drag = Some((c, now));
        if now {
            self.slide(at, v, false);
        }
    }

    /// Soltou. `true` = era uma barra ou um arrasto de carta, e não há clique.
    pub fn pointer_up(&mut self, x: f32, y: f32) -> bool {
        if self.mode == Mode::Deck {
            return self.deck.release();
        }
        let Some((c, on)) = self.drag.take() else { return false };
        if !on {
            if let (Some(at), Some(v)) = (self.bar_of(c), self.value_at(c, x, y)) {
                self.slide(at, v, false);
            }
        }
        true
    }

    /// `held` = o botão continua apertado.
    pub fn pointer_move(&mut self, x: f32, y: f32, held: bool) {
        let from = std::mem::replace(&mut self.mouse, (x, y));
        if self.launch.is_some() {
            return;
        }
        if let Some((c, _)) = self.drag.filter(|_| held) {
            if let (Some(at), Some(v), true) = (self.bar_of(c), self.value_at(c, x, y), from != (x, y)) {
                self.drag = Some((c, true));
                self.slide(at, v, true);
            }
            return;
        }
        self.drag = None;
        if self.mode == Mode::Deck {
            let over = matches!(self.at(x, y), Some(Cell::Card(_) | Cell::CardClose(_)));
            return self.deck.hover([x / self.k, y / self.k], over);
        }
        if let Some((w, h)) = self.held.as_ref().and_then(|h| h.undo.get(h.uid)).map(|i| (i.w, i.h)) {
            let (c, r) = self.slot(x, y, w, h);
            let (c, r) = (c.clamp(0, self.lay.cols() - w), r.clamp(0, self.lay.rows() - h));
            if let Some(h) = &mut self.held {
                if (h.c, h.r) != (c, r) {
                    (h.c, h.r) = (c, r);
                    self.carry(0, 0);
                }
            }
            return;
        }
        if let Some(c) = self.at(x, y) {
            if c != self.foc() {
                self.grab = None;
                self.set_focus(c);
            }
        }
    }

    pub fn click(&mut self, x: f32, y: f32) {
        if self.launch.is_some() {
            return;
        }
        if self.held.is_some() {
            return self.drop_held(true);
        }
        let Some(c) = self.at(x, y) else {
            // Fora do que está aberto: fecha.
            if self.mode != Mode::Home {
                self.typing = false;
                self.back();
            } else if self.editing {
                self.finish_edit();
            }
            return;
        };
        match c {
            Cell::Card(h) if self.deck.front() == Some(h) => return self.switch_to(h),
            Cell::Card(h) => return self.deck.bring(h),
            Cell::CardClose(h) => return self.deck.close_app(h),
            _ => {}
        }
        self.set_focus(c);
        if let Some(at) = self.output_row(c, x, y) {
            self.pressed = Some((c, Instant::now()));
            return self.use_output(at);
        }
        if let Some(t) = self.music_button(c, x, y) {
            self.pressed = Some((c, Instant::now()));
            return self.tap_media(t);
        }
        match c {
            Cell::Item(uid) if self.editing => self.pick_up(uid),
            _ => self.press(c),
        }
    }

    /// Botão direito ou toque longo.
    pub fn secondary(&mut self, x: f32, y: f32) {
        self.deck.cancel_drag();
        self.drag = None;
        self.deck.cancel_drag();
        if self.mode == Mode::Quick {
            if let Some(c @ (Cell::Quick(q) | Cell::More(q))) = self.at(x, y) {
                self.set_focus(c);
                self.open_radio(q);
            }
            return;
        }
        if self.mode != Mode::Home || self.held.is_some() || self.launch.is_some() {
            return;
        }
        self.start_edit();
        if let Some(c @ Cell::Item(_)) = self.at(x, y) {
            self.set_focus(c);
            self.focus[Mode::Menu as usize] = Cell::Do(self.todo()[0]);
            self.mode = Mode::Menu;
        }
    }

    /// Roda do mouse, ou o analógico direito (`pad`). Numa barra ela ajusta; fora, passa a página ou
    /// rola a lista.
    pub fn wheel(&mut self, notches: f32, pad: bool) {
        let on = if pad { Some(self.foc()) } else { self.at(self.mouse.0, self.mouse.1) };
        if self.launch.is_none() && self.held.is_none() {
            if let Some(at) = on.and_then(|c| self.bar_of(c)) {
                return self.nudge(at, notches * NOTCH);
            }
        }
        let by = if notches > 0.0 { -1.0 } else { 1.0 };
        match self.mode {
            Mode::Deck if by > 0.0 => self.deck.next(),
            Mode::Deck => self.deck.prev(),
            Mode::Home => self.flip(by as i32, false),
            Mode::Apps => {
                let max = (self.found.len().div_ceil(8) as f32 - 3.0).max(0.0);
                self.scroll.set_target((self.scroll.target + by).clamp(0.0, max));
            }
            Mode::Pics => {
                let max = (self.pics.len().div_ceil(5) as f32 - 3.0).max(0.0);
                self.pics_scroll.set_target((self.pics_scroll.target + by).clamp(0.0, max));
            }
            _ => {}
        }
    }
}

fn as_ref(a: &App) -> AppRef {
    AppRef { id: a.id.clone(), name: a.name.clone() }
}

/// As imagens mais novas de Imagens e das capturas do hub, até dois níveis de pasta.
fn pictures() -> Vec<PathBuf> {
    let mut dirs: Vec<(PathBuf, u8)> = vec![(crate::overlay::sys::screenshots_dir(), 0)];
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        dirs.push((home.join("Pictures"), 2));
        // Com o OneDrive cuidando das fotos, a pasta de verdade é a dele.
        if let Some(one) = std::env::var_os("OneDrive").map(PathBuf::from) {
            dirs.extend(["Pictures", "Imagens"].map(|n| (one.join(n), 2)));
        }
    }
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    while let Some((dir, deep)) = dirs.pop() {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let (path, Ok(meta)) = (e.path(), e.metadata()) else { continue };
            if meta.is_dir() {
                if deep > 0 {
                    dirs.push((path, deep - 1));
                }
            } else if path.extension().and_then(|x| x.to_str()).is_some_and(|x| ["png", "jpg", "jpeg", "webp"].contains(&x.to_ascii_lowercase().as_str())) {
                found.push((meta.modified().unwrap_or(std::time::UNIX_EPOCH), path));
            }
        }
    }
    found.sort_by(|a, b| b.cmp(a));
    found.dedup_by(|a, b| a.1 == b.1);
    found.truncate(MAX_PICTURES);
    found.into_iter().map(|f| f.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ida(s: &mut PcScreen, from: Cell, d: Direction) -> Cell {
        s.focus[0] = from;
        s.walk(d);
        s.focus[0]
    }

    #[test]
    fn do_botao_dos_apps_abertos_a_esquerda_vai_aos_botoes_do_topo() {
        let mut s = PcScreen::new();
        s.lay.seed(&[AppRef { id: "a".into(), name: "a".into() }]);
        assert_eq!(ida(&mut s, Cell::Tasks, Direction::Left), Cell::Console);
        assert_eq!(ida(&mut s, Cell::Console, Direction::Left), Cell::Cat);
        assert_eq!(ida(&mut s, Cell::Cat, Direction::Left), Cell::Cat);
        assert_eq!(ida(&mut s, Cell::Cat, Direction::Right), Cell::Console);
        assert_eq!(ida(&mut s, Cell::Console, Direction::Right), Cell::Tasks);
        assert_eq!(ida(&mut s, Cell::Tasks, Direction::Right), Cell::Tasks);
        assert_eq!(s.page, 0, "o topo não vira a página");
    }

    /// Em todos os tamanhos: as setas alcançam tudo o que está na página, a partir de qualquer lugar.
    #[test]
    fn as_setas_alcancam_tudo_em_todos_os_tamanhos() {
        let apps: Vec<AppRef> = (0..14).map(|n| AppRef { id: n.to_string(), name: n.to_string() }).collect();
        for scale in 0..layout::SCALES.len() {
            let mut s = PcScreen::new();
            s.lay.seed(&apps);
            assert!(s.lay.set_scale(scale));
            for page in 0..s.lay.pages() {
                s.page = page;
                let all: Vec<Cell> = s.cells(Mode::Home).iter().map(|c| c.0).collect();
                for &start in &all {
                    let mut seen = vec![start];
                    let mut at = 0;
                    while at < seen.len() {
                        for d in [Direction::Up, Direction::Down, Direction::Left, Direction::Right] {
                            s.page = page;
                            let to = ida(&mut s, seen[at], d);
                            if s.page == page && !seen.contains(&to) {
                                seen.push(to);
                            }
                        }
                        at += 1;
                    }
                    assert_eq!(seen.len(), all.len(), "tamanho {scale}, página {page}, de {start:?}");
                }
            }
        }
    }

    #[test]
    fn a_barra_vale_o_ponto_tocado() {
        let mut s = PcScreen::new();
        s.k = 2.0;
        // O foco aumenta a casa: a conta acompanha o tamanho desenhado.
        let grown = 1.03;
        let r = R::new(100.0, 580.0, SLIDER.0 * grown, 116.0 * grown);
        s.hits.push((r, Cell::Quick(Q::Volume)));
        let x = |v: f32| (r.x + (SLIDER.1 + SLIDER.2 * v) * grown) * s.k;
        for v in [0.0, 0.25, 0.8, 1.0] {
            assert!((s.value_at(Cell::Quick(Q::Volume), x(v), 1200.0).unwrap() - v).abs() < 0.001);
        }
        // O widget enche de baixo para cima.
        s.hits.push((R::new(1000.0, 400.0, 160.0, 300.0), Cell::Item(7)));
        assert!((s.value_at(Cell::Item(7), 2100.0, (400.0 + 75.0) * s.k).unwrap() - 0.75).abs() < 0.001);
        assert!(s.value_at(Cell::Item(8), 0.0, 0.0).is_none());
    }

    #[test]
    fn clicar_nas_setas_da_musica_troca_a_faixa() {
        let mut s = PcScreen::new();
        s.k = 2.0;
        let uid = s.lay.add(Kind::Widget(Widget::Music), 0).unwrap();
        let it = s.lay.get(uid).unwrap();
        let full = rect_of(it.c, it.r, it.w, it.h);
        s.hits.push((full, Cell::Item(uid)));
        let (x, y, gap) = view::music_buttons(R::new(full.x, full.y, full.w, full.h));
        let at = |x: f32, y: f32| s.music_button(Cell::Item(uid), x * s.k, y * s.k);
        assert_eq!(at(x - gap, y), Some(media::Tap::Previous));
        assert_eq!(at(x, y), Some(media::Tap::Toggle));
        assert_eq!(at(x + gap, y), Some(media::Tap::Next));
        // Na capa ou no nome, o clique continua sendo do widget inteiro.
        assert_eq!(at(full.x + 40.0, full.y + 40.0), None);
    }

    #[test]
    fn bloco_e_seta_dos_radios_sao_duas_paradas() {
        use Direction::{Down, Left, Right, Up};
        let mut s = PcScreen::new();
        s.mode = Mode::Quick;
        s.set_focus(Cell::Quick(Q::Wifi));
        let path = [
            (Right, Cell::More(Q::Wifi)),
            (Right, Cell::Quick(Q::Bluetooth)),
            (Right, Cell::More(Q::Bluetooth)),
            (Left, Cell::Quick(Q::Bluetooth)),
            (Left, Cell::More(Q::Wifi)),
            (Left, Cell::Quick(Q::Wifi)),
        ];
        for (d, want) in path {
            s.walk(d);
            assert_eq!(s.foc(), want, "{d:?}");
        }
        // Para baixo, a seta anda como o bloco dela, e a volta cai no bloco.
        s.set_focus(Cell::More(Q::Wifi));
        s.walk(Down);
        assert_eq!(s.foc(), Cell::Quick(Q::Music));
        s.walk(Up);
        assert_eq!(s.foc(), Cell::Quick(Q::Wifi));
    }

    #[test]
    fn so_barras_com_aparelho_ajustam() {
        let mut s = PcScreen::new();
        assert_eq!(s.bar_of(Cell::Quick(Q::Bright)), None);
        s.bars = [Some(bar(0.4)), Some(bar(0.6))];
        assert_eq!(s.bar_of(Cell::Quick(Q::Bright)), Some(BRIGHT));
        assert_eq!(s.bar_of(Cell::Quick(Q::Volume)), Some(VOLUME));
        assert_eq!(s.bar_of(Cell::Quick(Q::Lock)), None);
        let uid = s.lay.add(Kind::Widget(Widget::Volume), 0).unwrap();
        assert_eq!(s.bar_of(Cell::Item(uid)), Some(VOLUME));
        // Editando, o clique pega o widget em vez de mudar o volume.
        s.editing = true;
        assert_eq!(s.bar_of(Cell::Item(uid)), None);
    }
}
