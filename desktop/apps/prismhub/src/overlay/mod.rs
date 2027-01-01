//! Sobreposição durante o jogo (canvas, seção "Sobreposição durante o jogo").
//!
//! É uma janela própria, sempre por cima, no monitor do jogo, aberta pelo botão Guide do controle
//! ou por Ctrl+Shift+H. Não há hook no DirectX: o fundo é o quadro do jogo capturado na hora da
//! abertura, desfocado e escurecido, e cada ação usa o que o Windows oferece (foco da janela,
//! Game Bar para clipes, atalhos do emulador, mixer de volume por app, plano de energia, rampa de
//! gama). FPS e frametime vêm do ETW (eventos de Present do DXGI), sem hook; FSR e filtros,
//! que exigiriam hook, ficam de fora.
//!
//! Layout (1920×1080): barra do alto com o jogo, as abas (LB/RB) e o relógio; embaixo, o conteúdo
//! da aba. "Início" junta o que se usa mais sem rolar. A navegação é espacial: cada direção vai
//! ao controle mais perto naquele lado da tela.

pub mod apps;
pub mod monitors;
pub mod fps;
pub mod nav;
mod pause;
mod sensor;
pub mod settings;
pub mod sys;
pub mod tasks;
pub mod win;

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use nivra::compositor::TextureId;
use prism_library::running::Matcher;
use prism_library::{Game, Launch};
use prism_ui::input::{NavAction, PadButton};
use prism_ui::motion::Spring;
use prism_ui::Direction;

use crate::cast::{Air, Target};
use crate::ui::code::{self, CodeBox};
use crate::ui::paint::*;
use crate::screens::handheld::settings::system_page::{Shared, SysCmd};
use crate::system::controls;
use crate::system::radios::{self, RadioWhich, Radios};
use crate::ui::knob;
use crate::ui::{TextField, Toast};
use sensor::{Ask, Reading, Sensor};
use settings::{emu_keys, is_emulator, EmuKeys, Hud, OverlaySettings, Power, Shortcut, MAX_SHORTCUTS, SHORTCUT_KEYS};
use sys::{Foreground, Frame, Stats};

/// Linhas de resultado na pesquisa de apps.
const APP_ROWS: usize = 6;
/// Ids de clique: `HOT` + índice em `ctls`.
const HOT: usize = 100;
/// Apps do "Abrir rápido" na aba Início.
const QUICK_APPS: usize = 3;
/// O jogo leva um instante (ms) para saber que perdeu o foco; só então pode parar.
const PAUSE_AFTER: u64 = 150;
/// Botão preso não segura o jogo parado além disto.
const HELD_MAX: Duration = Duration::from_millis(1500);

const TABS: [(&str, char); 5] = [("Início", ic::HOME), ("Apps", ic::APP), ("Jogo", ic::GAME), ("Desempenho", ic::SPEED), ("Ajustes", ic::SETTINGS)];
const HOME: usize = 0;
const APPS: usize = 1;

/// Modos do Win+P: rótulo e argumento do DisplaySwitch.
const PROJECTIONS: [(&str, &str); 4] = [("Só PC", "/internal"), ("Duplicar", "/clone"), ("Estender", "/extend"), ("Só TV", "/external")];

/// Controles focáveis da aba à mostra.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Ctl {
    Tab(usize),
    Resume,
    Exit,
    Shot,
    Clip,
    Record,
    Keyboard,
    Mouse,
    /// Transmitir para o celular, ou parar.
    Cast,
    Suspend,
    Restart,
    Shutdown,
    /// Anterior, tocar/pausar e próxima (teclas de mídia).
    Media(i8),
    Mic,
    Project(usize),
    /// Levar a janela da frente para esta tela.
    MoveTo(usize),
    /// App do "Abrir rápido".
    Quick(usize),
    AllApps,
    AppsKeyboard,
    /// Tecla do código do celular.
    CodeKey(char),
    App(usize),
    /// Card de um app aberto, e o botão de fechar dele.
    Task(usize),
    TaskClose(usize),
    GameVol,
    Brightness,
    // Jogo
    Slot(u8),
    SaveState,
    LoadState,
    Fast,
    Disc,
    Notes,
    Guide,
    // Desempenho
    HudMode(Hud),
    PowerMode(Power),
    PerGame,
    // Ajustes
    SwapAb,
    PauseGame,
    Vibration,
    ShortcutKey(usize),
    ShortcutDel(usize),
    ShortcutAdd,
    SysVol,
    Output,
    Wifi,
    Bluetooth,
    /// Seta que abre a lista de redes ou de aparelhos.
    NetList(RadioWhich),
    Night,
    Warmth,
    BreakReminder,
    OpenHub,
}

impl Ctl {
    fn is_slider(self) -> bool {
        matches!(self, Ctl::GameVol | Ctl::SysVol | Ctl::Brightness | Ctl::Warmth)
    }
}

/// Pedidos ao app.
pub enum Out {
    None,
    /// "Sair do jogo" confirmado: fechar a janela e mostrar o hub.
    ExitGame(isize),
    /// Mostrar o hub deixando o jogo aberto.
    Suspend,
    /// Abrir o teclado virtual sobre este programa (a sobreposição já fechou).
    Keyboard(isize),
    /// Abre ou fecha o teclado virtual sobre a sobreposição.
    Keys,
    /// Abrir a lista de redes ou de aparelhos por cima.
    NetMenu(RadioWhich),
    /// O controle passa a mover o cursor (a sobreposição já fechou).
    Mouse,
}

/// Texturas do fundo: a tela nítida (só importa no fade), o desfoque fraco de trás e o forte dos painéis.
#[derive(Clone, Copy, Default)]
pub struct Backdrop {
    pub sharp: Option<TextureId>,
    pub weak: Option<TextureId>,
    pub strong: Option<TextureId>,
}

/// Volumes e saídas de som, lidos fora da thread da tela.
struct Sound {
    game: Option<f32>,
    system: Option<f32>,
    outputs: crate::system::audio::Endpoints,
}

/// O áudio do Windows pode levar segundos para responder (fone Bluetooth, driver acordando).
fn read_sound(pid: Option<u32>) -> std::sync::mpsc::Receiver<Sound> {
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new().name("prismhub-read-sound".into()).spawn(move || {
        // SAFETY: inicia o COM só nesta thread, que acaba em seguida.
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let _ = tx.send(Sound {
            game: pid.and_then(sys::app_volume),
            system: sys::system_volume(),
            outputs: crate::system::audio::outputs(),
        });
    });
    rx
}

/// Resultado do mudo feito fora da thread da tela.
pub struct MicDone {
    pub muted: Option<bool>,
    pub levels: std::collections::HashMap<String, f32>,
    pub ok: bool,
}

pub struct Overlay {
    pub open: bool,
    /// Fechou e a janela ainda some aos poucos (o app só a esconde depois).
    closing: bool,
    fg: Option<Foreground>,
    game: Option<Game>,
    emu: Option<EmuKeys>,
    shot: Option<Frame>,
    pub back: Backdrop,
    /// O jogo parado enquanto a sobreposição está na frente.
    paused: Option<pause::Paused>,
    /// Quando tentar pausar (`None` = já tentou nesta abertura).
    pause_at: Option<Instant>,
    /// O jogo da frente é online com proteção.
    online: bool,
    /// Jogo que o Windows não deixou pausar: avisa uma vez.
    unpausable: u32,
    /// Algum botão do controle está apertado (o app avisa).
    pub held: bool,
    /// Ação que volta ao jogo, esperando o botão que a pediu ser solto.
    pending: Option<Ctl>,
    /// O painel já sumiu e só espera o botão ser solto.
    gone: Option<Instant>,
    /// Janela que recebe o foco de volta quando o painel terminar de sumir.
    refocus: Option<isize>,
    /// O hub, quando ele estava na frente ao abrir: fechando, o foco volta para ele.
    hub: Option<isize>,
    /// Troca de página ao lado do painel (seção, pesquisa ou código), de 0 a 1.
    turn: Spring,
    turn_key: (usize, bool),
    tab: usize,
    /// Controle em foco, pelo que é (a lista muda de um quadro para outro).
    focus: Option<Ctl>,
    ctls: Vec<Ctl>,
    /// Ação que pede um segundo A (sair, desligar, reiniciar, desligar o Wi-Fi).
    confirm: Option<Ctl>,
    mic: Option<bool>,
    /// Mudo em andamento: há microfone que leva 2 s para responder.
    mic_set: Option<std::sync::mpsc::Receiver<MicDone>>,
    mic_read: Option<std::sync::mpsc::Receiver<Option<bool>>>,
    /// Captura de tela sendo gravada.
    saving: Option<std::sync::mpsc::Receiver<bool>>,
    /// Apps do "Abrir rápido" (índices em `apps`), do último desenho.
    quick: Vec<usize>,
    settings: OverlaySettings,
    sensor: Sensor,
    stats: Stats,
    fps: fps::Fps,
    frames: Option<fps::FrameStats>,
    sampled: Instant,
    game_vol: Option<f32>,
    sys_vol: f32,
    sound_read: Option<std::sync::mpsc::Receiver<Sound>>,
    /// Onde cada controle de `ctls` foi desenhado, para as setas seguirem a tela.
    rects: std::cell::RefCell<Vec<Rect>>,
    slot: u8,
    /// "Novo atalho": esperando os botões (desde quando, e os já apertados).
    capture: Option<(Instant, Vec<PadButton>)>,
    outputs: Vec<(String, String)>,
    output: usize,
    /// Código do celular aberto ao lado do painel.
    cast_open: bool,
    pub code: CodeBox,
    /// Estado da transmissão (o app atualiza).
    pub air: Air,
    stop_cast: bool,
    apps: Vec<apps::App>,
    apps_read: Option<std::sync::mpsc::Receiver<Vec<apps::App>>>,
    query: TextField,
    hits: Vec<usize>,
    app_sel: usize,
    /// Primeiro resultado à mostra.
    app_top: usize,
    /// O teclado virtual está aberto (o app avisa): acende o botão dele.
    pub keys_open: bool,
    /// Ponteiro sobre a sobreposição (o app avisa).
    pub pointer: Option<(f32, f32)>,
    /// A tela está duplicada, estendida ou só na TV.
    projecting: bool,
    /// Telas ligadas (lidas junto com `projecting`).
    screens: Vec<monitors::Screen>,
    projecting_read: Instant,
    /// Cartão da pesquisa de apps no último quadro: o teclado virtual vai logo abaixo.
    pub search_card: Rect,
    /// A última entrada foi de um controle (o app avisa).
    pub pad: bool,
    tasks: Vec<tasks::Task>,
    task_sel: usize,
    /// Primeira fileira de apps abertos à mostra, deslizando.
    task_scroll: Spring,
    tasks_read: Instant,
    shots: Option<std::sync::mpsc::Receiver<tasks::Shot>>,
    shots_read: Instant,
    /// Miniaturas para o app subir à GPU, as que já subiram (com o tamanho) e as a soltar.
    new_thumbs: Vec<(isize, Frame)>,
    thumbs: HashMap<isize, (TextureId, u32, u32)>,
    dead_thumbs: Vec<TextureId>,
    task_icons: HashMap<isize, PathBuf>,
    /// Pedidos de fechar ainda sem resposta.
    closing_tasks: Vec<(isize, std::sync::mpsc::Receiver<Result<(), String>>)>,
    /// Algum ícone visível ainda está carregando (pede outro quadro).
    icons_pending: bool,
    /// Quando a aba à mostra mudou.
    turned: Instant,
    dirty: bool,
    radios: Radios,
    radios_read: Option<std::sync::mpsc::Receiver<Radios>>,
    /// Brilho do monitor (0..1), o mesmo que o painel rápido mexe; `None` = nada respondeu.
    brightness: Option<f32>,
    brightness_read: Option<std::sync::mpsc::Receiver<Option<u8>>>,
    brightness_ctl: Option<controls::Brightness>,
    radios_set: Option<std::sync::mpsc::Receiver<(Radios, bool)>>,
    /// Rádio que está ligando ou desligando.
    radios_want: Option<RadioWhich>,
    notes: TextField,
    editing_notes: bool,
    toast: Toast,
    history: Vec<String>,
    appear: Spring,
    /// Escala da interface (Configurações), aplicada sobre o ajuste à altura da tela.
    pub zoom: f32,
    opened_at: Instant,
    break_warned: bool,
    games: Vec<Game>,
    matcher: Matcher,
}

impl Default for Overlay {
    fn default() -> Self {
        Self::new()
    }
}

impl Overlay {
    pub fn new() -> Self {
        let settings = OverlaySettings::load();
        Self {
            open: false,
            closing: false,
            fg: None,
            game: None,
            emu: None,
            shot: None,
            back: Backdrop::default(),
            paused: None,
            pause_at: None,
            online: false,
            unpausable: 0,
            held: false,
            pending: None,
            gone: None,
            refocus: None,
            hub: None,
            turn: Spring::expand(1.0),
            turn_key: (0, false),
            tab: 0,
            focus: None,
            ctls: Vec::new(),
            confirm: None,
            mic: None,
            mic_set: None,
            mic_read: None,
            saving: None,
            quick: Vec::new(),
            settings,
            sensor: {
                // As telas ligadas já ficam sabidas antes da primeira abertura.
                let mut s = Sensor::default();
                s.ask(Ask::Screens);
                s
            },
            stats: Stats::default(),
            fps: fps::Fps::default(),
            frames: None,
            sampled: Instant::now() - Duration::from_secs(5),
            game_vol: None,
            sys_vol: 0.5,
            sound_read: None,
            rects: Default::default(),
            slot: 1,
            capture: None,
            outputs: Vec::new(),
            output: 0,
            cast_open: false,
            code: CodeBox::default(),
            air: Air::default(),
            stop_cast: false,
            apps: Vec::new(),
            apps_read: Some(apps::read()),
            query: TextField::new(60),
            hits: Vec::new(),
            app_sel: 0,
            app_top: 0,
            keys_open: false,
            pointer: None,
            projecting: false,
            screens: Vec::new(),
            projecting_read: Instant::now(),
            search_card: Rect::new(0.0, 0.0, 0.0, 0.0),
            pad: false,
            tasks: Vec::new(),
            task_sel: 0,
            task_scroll: Spring::expand(0.0),
            tasks_read: Instant::now(),
            shots: None,
            shots_read: Instant::now(),
            new_thumbs: Vec::new(),
            thumbs: HashMap::new(),
            dead_thumbs: Vec::new(),
            task_icons: HashMap::new(),
            closing_tasks: Vec::new(),
            icons_pending: false,
            turned: Instant::now(),
            dirty: false,
            radios: Radios::default(),
            radios_read: None,
            brightness: None,
            brightness_read: None,
            brightness_ctl: None,
            radios_set: None,
            radios_want: None,
            notes: TextField::new(2000),
            editing_notes: false,
            toast: Toast::default(),
            history: Vec::new(),
            appear: Spring::expand(0.0),
            zoom: 1.0,
            opened_at: Instant::now(),
            break_warned: false,
            games: Vec::new(),
            matcher: Matcher::default(),
        }
    }

    pub fn set_games(&mut self, games: &[Game]) {
        self.games = games.to_vec();
        self.matcher = Matcher::new(games);
    }

    /// O último jogo aberto pelo hub.
    pub fn last_game(&self) -> Option<&Game> {
        self.settings.recent.iter().find_map(|id| self.games.iter().find(|g| &g.id == id))
    }

    /// O hub abriu um jogo: entra nos recentes (para reconhecer o jogo de um emulador).
    pub fn launched(&mut self, g: &Game) {
        self.settings.push_recent(&g.id);
    }

    /// Devolve o foco ao programa de antes (uma vez).
    pub fn give_back(&mut self) {
        // Antes do foco: uma janela parada prenderia quem fala com ela.
        self.release_game();
        if let Some(h) = self.refocus.take() {
            sys::focus_window(h);
        }
    }

    /// Quem assume a tela é outra janela: não devolve o foco.
    pub fn keep_focus(&mut self) {
        self.release_game();
        self.refocus = None;
    }

    fn release_game(&mut self) {
        self.pause_at = None;
        self.paused = None;
    }

    /// Solta o jogo para algo que precisa dele andando e volta a pausar depois de `ms`.
    fn let_run(&mut self, ms: u64) {
        self.paused = None;
        self.pause_at = Some(Instant::now() + Duration::from_millis(ms));
    }

    fn pause_on(&self) -> bool {
        self.settings.pause_for(self.game.as_ref().map(|g| g.id.as_str()), self.online)
    }

    /// Para o jogo quando a sobreposição já está na frente dele. `launched` = processo do jogo que o
    /// hub abriu, para o que a biblioteca não reconhece pelo exe.
    pub fn hold_game(&mut self, launched: Option<u32>) {
        if !self.open || self.pause_at.is_none_or(|t| Instant::now() < t) {
            return;
        }
        // Só com o foco já nosso: o jogo ainda responde ao Windows enquanto o perde.
        if sys::front_window() != win::HWND_OVERLAY.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        self.pause_at = None;
        // Os apps da Store dividem o processo da janela.
        let Some(f) = self.fg.as_ref().filter(|f| !tasks::Task::is_uwp(f.exe.as_deref())) else { return };
        let pid = f.pid;
        if !(self.playing() || launched == Some(pid)) || !self.pause_on() || !pause::available() {
            return;
        }
        self.paused = pause::Paused::new(pid);
        if self.paused.is_none() && self.unpausable != pid {
            self.unpausable = pid;
            self.say("O Windows não deixou pausar este jogo: o controle ainda chega nele");
        }
    }

    /// A ação que esperava o botão ser solto, já feita.
    pub fn run_pending(&mut self) -> Option<Out> {
        if self.held {
            return None;
        }
        let c = self.pending.take()?;
        self.open.then(|| self.activate(c))
    }

    /// Encerra o sumiço na hora (a janela vai servir a outra coisa).
    pub fn finish(&mut self) {
        self.closing = false;
    }

    /// Ainda sumindo depois de fechar (a janela fica até o fade acabar).
    pub fn fading(&self) -> bool {
        self.closing
    }

    /// Opacidade da janela (0 a 1), pelo mesmo movimento de abrir.
    pub fn alpha(&self) -> f32 {
        self.appear.value.clamp(0.0, 1.0)
    }

    /// Foco atual, para o som de mover.
    pub fn focus_key(&self) -> u64 {
        let at = self.focus.and_then(|f| self.ctls.iter().position(|c| *c == f)).map_or(0, |i| i + 1);
        crate::ui::focus_hash(&[self.tab, at, self.app_sel, usize::from(self.confirm.is_some()), usize::from(self.cast_open), self.code.focus_key()])
    }

    pub fn wants_text(&self) -> bool {
        self.open && (self.editing_notes || self.tab == APPS || self.cast_open)
    }

    /// Na aba Apps, onde o teclado virtual serve à pesquisa (abre pelo botão).
    pub fn searching(&self) -> bool {
        self.open && self.tab == APPS
    }

    /// Escrevendo nas notas, onde o teclado abre sozinho (o código tem teclado próprio).
    pub fn wants_keyboard(&self) -> bool {
        self.open && self.editing_notes
    }

    /// HUD ligado com a sobreposição fechada.
    pub fn hud(&self) -> Hud {
        if self.open {
            Hud::Off
        } else {
            self.settings.hud_for(self.game.as_ref().map(|g| g.id.as_str()))
        }
    }

    /// A captura desta abertura, para o motor desfocar.
    pub fn backdrop_frame(&self) -> Option<&Frame> {
        self.shot.as_ref()
    }
    /// Abre sobre o que está em primeiro plano. `own` = janelas do próprio hub (sem jogo).
    pub fn open(&mut self, own: &[isize]) -> Option<sys::Foreground> {
        let front = sys::foreground();
        self.hub = front.as_ref().map(|f| f.hwnd).filter(|h| own.first() == Some(h));
        let fg = front.filter(|f| !own.contains(&f.hwnd));
        let rect = sys::monitor_rect(fg.as_ref().map_or(own.first().copied().unwrap_or(0), |f| f.hwnd));
        self.shot = sys::capture(rect);
        if fg.as_ref().map(|f| f.pid) != self.fg.as_ref().map(|f| f.pid) {
            // Outro jogo na frente: o lembrete de pausa vale de novo.
            self.break_warned = false;
            self.game_vol = None;
        }
        self.game = fg.as_ref().and_then(|f| self.match_game(f));
        self.emu = self.game.as_ref().and_then(|g| match &g.launch {
            Launch::Emulator { emulator, .. } => emu_keys(emulator),
            _ => None,
        });
        if self.emu.is_none() {
            // Emulador aberto à mão: reconhece pelo exe.
            self.emu = fg.as_ref().and_then(|f| f.exe.as_ref()).and_then(|e| e.file_stem()).and_then(|s| emu_keys(&s.to_string_lossy()));
        }
        self.notes = TextField::new(2000);
        if let Some(g) = &self.game {
            let n = self.settings.game(&g.id).notes;
            self.notes.paste(&n);
        }
        self.fg = fg;
        self.online = self.playing() && self.fg.as_ref().and_then(|f| f.exe.as_deref()).is_some_and(pause::online);
        self.let_run(PAUSE_AFTER);
        self.pending = None;
        self.gone = None;
        // Os volumes da última vez valem até a leitura nova chegar.
        self.sound_read = Some(read_sound(self.fg.as_ref().map(|f| f.pid)));
        // As da última vez já servem; a leitura nova chega nos primeiros quadros.
        self.sensor.ask(Ask::Screens);
        self.projecting_read = Instant::now();
        self.open = true;
        self.closing = false;
        self.refocus = None;
        self.tab = HOME;
        self.focus = Some(Ctl::Resume);
        self.confirm = None;
        self.editing_notes = false;
        self.capture = None;
        self.cast_open = false;
        self.query = TextField::new(60);
        self.read_mic();
        self.drop_thumbs();
        // Guarda o nome de cada programa antes de a aba Apps precisar deles.
        self.sensor.ask(Ask::Tasks);
        self.radios_read = Some(radios::read());
        self.read_brightness();
        self.appear.snap(0.0);
        self.appear.set_target(1.0);
        (self.turn_key, self.turn) = ((0, false), Spring::expand(1.0));
        self.opened_at = Instant::now();
        self.turned = Instant::now();
        self.sampled = Instant::now() - Duration::from_secs(5);
        self.fg.clone()
    }

    /// Fecha e devolve o foco ao jogo.
    pub fn close(&mut self) {
        if !self.open {
            return;
        }
        self.open = false;
        self.closing = true;
        self.appear.set_target(0.0);
        self.editing_notes = false;
        self.capture = None;
        // A página aberta fica como está até o painel sumir.
        self.save_notes();
        // Só depois do sumiço: sem o primeiro plano o driver de vídeo limita os quadros.
        self.refocus = self.fg.as_ref().map(|f| f.hwnd).or(self.hub);
        self.shot = None;
    }

    fn save_notes(&mut self) {
        if let Some(g) = &self.game {
            let t = self.notes.text.clone();
            if self.settings.game(&g.id).notes != t {
                self.settings.game_mut(&g.id).notes = t;
                self.settings.save();
            }
        }
    }

    /// Acha o jogo da biblioteca pelo exe em primeiro plano.
    pub fn match_game(&self, f: &Foreground) -> Option<Game> {
        self.recognize(f.exe.as_deref()?, f.pid).map(|(g, _)| g)
    }

    /// De qual jogo é este programa. O segundo valor: é só o lançador de um atalho.
    pub fn recognize(&self, exe: &std::path::Path, pid: u32) -> Option<(Game, bool)> {
        let family = sys::package_family(pid);
        let found = self.matcher.find(&self.games, &self.settings.recent, exe, family.as_deref())?;
        Some((found.game.clone(), found.launcher))
    }

    /// O que está na frente, para o card "Voltar ao jogo". `game_only` = só jogo reconhecido;
    /// senão vale qualquer programa que "Sair do jogo" fecharia.
    pub fn running(&self, game_only: bool) -> Option<crate::screens::resume::Running> {
        let f = self.fg.as_ref()?;
        if if game_only { !self.playing() } else { !self.can_exit() } {
            return None;
        }
        let title = self.game.as_ref().map_or_else(|| f.title.clone(), |g| g.title.clone());
        Some(crate::screens::resume::Running { hwnd: f.hwnd, title, game: self.game.clone() })
    }

    /// Este programa é um jogo da biblioteca (não o lançador dele) ou um emulador.
    pub fn is_game(&self, f: &Foreground) -> bool {
        let Some(exe) = f.exe.as_deref() else { return false };
        self.recognize(exe, f.pid).is_some_and(|(_, launcher)| !launcher)
            || exe.file_stem().and_then(|s| emu_keys(&s.to_string_lossy())).is_some()
    }

    /// Há um jogo da biblioteca (ou um emulador) na frente.
    fn playing(&self) -> bool {
        self.game.is_some() || self.emu.is_some()
    }

    /// Há um programa para fechar: jogo, ou outro app que não seja a área de trabalho.
    fn can_exit(&self) -> bool {
        self.playing()
            || self.fg.as_ref().and_then(|f| f.exe.as_ref()).and_then(|e| e.file_name()).is_some_and(|n| !n.eq_ignore_ascii_case("explorer.exe"))
    }

    fn session(&self) -> Option<Duration> {
        self.fg.as_ref().and_then(|f| f.started).and_then(|s| SystemTime::now().duration_since(s).ok())
    }

    /// Atualiza números e o lembrete de pausa. `true` = redesenhar.
    pub fn tick(&mut self, dt: f32) -> bool {
        let mut again = false;
        let wanted = self.open || self.hud() != Hud::Off;
        if self.sampled.elapsed() >= Duration::from_millis(500) && wanted {
            self.sensor.ask(Ask::Stats);
            // FPS por ETW só enquanto alguém mostra (sessão parada não custa nada).
            if let Some(pid) = self.fg.as_ref().map(|f| f.pid) {
                if self.fps.error.is_none() && self.fps.start().is_ok() {
                    self.fps.target(pid);
                }
            }
            // O desenho vem logo depois, neste mesmo quadro: leitura nova não pede outro.
            self.frames = self.fps.sample();
            self.sampled = Instant::now();
        } else if !wanted && self.fps.running() {
            self.fps.stop();
            self.frames = None;
        }
        if self.open && self.projecting_read.elapsed() >= Duration::from_secs(1) {
            self.projecting_read = Instant::now();
            self.sensor.ask(Ask::Screens);
        }
        while let Some(r) = self.sensor.take() {
            match r {
                Reading::Stats(s) => self.stats = s,
                Reading::Screens { projecting, screens } => (self.projecting, self.screens) = (projecting, screens),
                Reading::Tasks(all) => self.sync_tasks(all),
            }
        }
        if self.closing {
            again |= self.appear.step(dt);
            if self.appear.value < 0.02 {
                // O jogo só volta com o botão que fechou já solto, ou ele o leria como um aperto.
                let wait = self.paused.is_some() && self.held && self.gone.get_or_insert_with(Instant::now).elapsed() < HELD_MAX;
                self.closing = wait;
                again |= wait;
            }
        }
        if let Some(s) = self.sound_read.as_ref().and_then(|c| c.try_recv().ok()) {
            self.sound_read = None;
            self.game_vol = s.game;
            self.sys_vol = s.system.unwrap_or(self.sys_vol);
            (self.outputs, self.output) = (s.outputs.list, s.outputs.current);
            again = true;
        }
        if let Some(ok) = self.saving.as_ref().and_then(|c| c.try_recv().ok()) {
            self.saving = None;
            self.say(if ok { "Captura salva em Imagens\\PrismHub" } else { "Não deu para gravar a captura" });
            again = true;
        }
        again |= self.poll_mic();
        if let Some(b) = self.brightness_read.as_ref().and_then(|c| c.try_recv().ok()) {
            self.brightness = b.map(|b| b as f32 / 100.0);
            self.brightness_read = None;
            again = true;
        }
        if let Some(r) = self.radios_read.as_ref().and_then(|c| c.try_recv().ok()) {
            // Durante a troca a leitura ainda traz o estado antigo.
            if self.radios_set.is_none() {
                self.radios = r;
            }
            self.radios_read = None;
            again = true;
        }
        if let Some((r, ok)) = self.radios_set.as_ref().and_then(|c| c.try_recv().ok()) {
            self.radios = r;
            self.radios_set = None;
            if !ok {
                self.say("O Windows não deixou mudar este rádio");
            }
            again = true;
        }
        while let Some(c) = &self.apps_read {
            match c.try_recv() {
                Ok(a) => {
                    // Os índices valem só para a lista em que foram achados: refaz sem perder o lugar.
                    let (sel, top) = (self.app_sel, self.app_top);
                    self.apps = a;
                    self.filter_apps();
                    self.app_sel = sel.min(self.hits.len().saturating_sub(1));
                    self.app_top = top.min(self.hits.len().saturating_sub(APP_ROWS));
                    again = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.apps_read = None,
            }
        }
        again |= self.tick_tasks(dt);
        // Ícones carregam fora da thread da tela: mais quadros só até os visíveis aparecerem.
        // Um ícone que não abre não pode redesenhar para sempre: a espera vale alguns segundos.
        let waiting = self.turned.elapsed() < Duration::from_secs(3);
        again |= self.open && (self.sound_read.is_some() || self.mic_set.is_some() || self.radios_set.is_some() || self.saving.is_some());
        again |= self.open && ((self.icons_pending && waiting) || (self.tab == APPS && self.apps_read.is_some()));
        if self.capture.as_ref().is_some_and(|c| c.0.elapsed() > Duration::from_secs(6)) {
            self.capture = None;
            again = true;
        }
        if self.open {
            again |= self.appear.step(dt) | self.turn.step(dt) | self.toast.active() | (self.cast_open && self.code.step(dt));
            if let (Some(s), false) = (self.session(), self.break_warned) {
                let m = self.settings.break_minutes;
                if m > 0 && s.as_secs() >= m as u64 * 60 {
                    self.break_warned = true;
                    self.say(format!("Você está jogando há {}. Que tal uma pausa?", fmt_dur(s)));
                }
            }
        }
        again
    }

    /// Os apps abertos, sem o jogo quando ele está na frente.
    fn other_tasks(&self, mut all: Vec<tasks::Task>) -> Vec<tasks::Task> {
        if let Some(f) = self.fg.as_ref().filter(|_| self.playing() || self.paused.is_some()) {
            // Apps da Store dividem um processo: aí só a janela do jogo sai.
            let shared = tasks::Task::is_uwp(f.exe.as_deref());
            all.retain(|t| t.hwnd != f.hwnd && (shared || t.pid != f.pid));
        }
        all
    }

    fn read_shots(&mut self) {
        self.shots = Some(tasks::shots(&self.tasks));
        self.shots_read = Instant::now();
    }

    /// Os apps abertos mudaram? Os que continuam ficam onde estão; os novos entram no fim.
    fn sync_tasks(&mut self, all: Vec<tasks::Task>) {
        if !self.open || self.tab != APPS {
            return;
        }
        let now = self.other_tasks(all);
        let mut next: Vec<tasks::Task> = self.tasks.iter().filter_map(|t| now.iter().find(|n| n.hwnd == t.hwnd).cloned()).collect();
        next.extend(now.iter().filter(|n| !self.tasks.iter().any(|t| t.hwnd == n.hwnd)).cloned());
        if next != self.tasks {
            let added = next.iter().any(|n| !self.tasks.iter().any(|t| t.hwnd == n.hwnd));
            let gone: Vec<isize> = self.thumbs.keys().copied().filter(|h| !next.iter().any(|t| t.hwnd == *h)).collect();
            for h in gone {
                self.dead_thumbs.extend(self.thumbs.remove(&h).map(|t| t.0));
            }
            self.tasks = next;
            self.task_sel = self.task_sel.min(self.tasks.len().saturating_sub(1));
            if added {
                self.shots = None;
            }
        }
    }

    /// Mantém a lista e as miniaturas em dia enquanto ela está à mostra. `true` = redesenhar.
    fn tick_tasks(&mut self, dt: f32) -> bool {
        let mut again = false;
        while let Some(c) = &self.shots {
            match c.try_recv() {
                Ok(shot) => {
                    if let Some(f) = shot.thumb {
                        self.new_thumbs.push((shot.hwnd, f));
                    }
                    if let Some(i) = shot.icon {
                        self.task_icons.insert(shot.hwnd, i);
                    }
                    again = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.shots = None,
            }
        }
        let mut failed = Vec::new();
        self.closing_tasks.retain(|c| match c.1.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Ok(Err(e)) => {
                failed.push(e);
                false
            }
            _ => false,
        });
        for e in failed {
            self.say(e);
            again = true;
        }
        if !self.open || self.tab != APPS {
            return again;
        }
        let wait = if self.closing_tasks.is_empty() { 1000 } else { 200 };
        if self.tasks_read.elapsed() >= Duration::from_millis(wait) {
            self.tasks_read = Instant::now();
            self.sensor.ask(Ask::Tasks);
        }
        if self.shots.is_none() && self.shots_read.elapsed() >= Duration::from_secs(2) {
            self.read_shots();
        }
        again | self.task_scroll.step(dt) | !self.new_thumbs.is_empty()
    }

    /// Miniaturas novas para subir à GPU.
    pub fn take_thumbs(&mut self) -> Vec<(isize, Frame)> {
        std::mem::take(&mut self.new_thumbs)
    }

    pub fn put_thumb(&mut self, hwnd: isize, id: TextureId, w: u32, h: u32) {
        if let Some(old) = self.thumbs.insert(hwnd, (id, w, h)) {
            self.dead_thumbs.push(old.0);
        }
    }

    /// Texturas que o app já pode soltar.
    pub fn take_dead_thumbs(&mut self) -> Vec<TextureId> {
        std::mem::take(&mut self.dead_thumbs)
    }

    pub fn drop_thumbs(&mut self) {
        self.dead_thumbs.extend(self.thumbs.drain().map(|t| t.1 .0));
        self.new_thumbs.clear();
        self.shots = None;
    }

    /// Vai para o app escolhido: fecha a sobreposição e o foco vai para ele.
    fn switch_task(&mut self, i: usize) {
        let Some(hwnd) = self.tasks.get(i).map(|t| t.hwnd) else { return };
        self.close();
        self.refocus = Some(hwnd);
    }

    fn close_task(&mut self, i: usize) {
        let Some(t) = self.tasks.get(i) else { return };
        if !self.closing_tasks.iter().any(|c| c.0 == t.hwnd) {
            self.closing_tasks.push((t.hwnd, tasks::close(t)));
        }
    }


    fn say(&mut self, m: impl Into<String>) {
        let m = m.into();
        self.history.insert(0, m.clone());
        self.history.truncate(6);
        self.toast.show(m);
    }

    /// O programa na frente, enquanto o campo do código está aberto.
    pub fn asking(&self) -> Option<Target> {
        let r = self.running(false).filter(|_| self.open && self.cast_open)?;
        Some(Target { title: r.title, game: r.game, hwnd: r.hwnd })
    }

    /// Pediram para parar a transmissão (uma vez).
    pub fn take_stop(&mut self) -> bool {
        std::mem::take(&mut self.stop_cast)
    }

    fn toggle_cast(&mut self) {
        self.capture = None;
        self.cast_open = !self.cast_open;
        self.focus = (!self.cast_open).then_some(Ctl::Cast);
        if self.cast_open {
            self.editing_notes = false;
            self.save_notes();
            self.code = CodeBox::new(self.pad);
        }
    }

    pub fn char_in(&mut self, c: char, hwnd: isize) {
        if self.cast_open {
            if c == '\u{16}' {
                if let Some(t) = crate::ui::dialogs::clipboard_text(hwnd) {
                    self.code.paste(&t);
                }
            } else if !c.is_control() {
                self.code.key = None;
                self.code.push(c);
            }
            return;
        }
        if self.tab == APPS {
            if !c.is_control() {
                self.query.push(c);
                self.filter_apps();
            }
            return;
        }
        if !self.editing_notes {
            return;
        }
        if c == '\u{16}' {
            if let Some(t) = crate::ui::dialogs::clipboard_text(hwnd) {
                self.notes.paste(&t);
            }
        } else if c == '\r' {
            self.notes.push('\n');
        } else {
            self.notes.push(c);
        }
    }

    pub fn backspace(&mut self, word: bool) {
        if self.cast_open {
            return if word { self.code.clear() } else { self.code.push(code::DEL) };
        }
        if self.tab == APPS {
            if word {
                self.query.delete_word();
            } else {
                self.query.backspace();
            }
            self.filter_apps();
        } else if self.editing_notes {
            if word {
                self.notes.delete_word();
            } else {
                self.notes.backspace();
            }
        }
    }

    fn filter_apps(&mut self) {
        self.hits = if self.query.is_empty() {
            apps::suggestions(&self.apps, &self.settings.recent_apps, APP_ROWS)
        } else {
            apps::search(&self.apps, &self.query.text)
        };
        (self.app_sel, self.app_top) = (0, 0);
    }

    /// O ponteiro está em cima de `r`?
    fn under(&self, r: Rect) -> bool {
        self.pointer.is_some_and(|(x, y)| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
    }

    /// Roda do mouse exatamente sobre um deslizador: muda o valor dele.
    pub fn wheel_slider(&mut self, id: u32, rows: isize) -> bool {
        let Some(&c) = (id as usize).checked_sub(HOT).and_then(|i| self.ctls.get(i)) else { return false };
        if !c.is_slider() {
            return false;
        }
        self.focus_on(c);
        self.adjust(c, if rows < 0 { 0.05 } else { -0.05 });
        true
    }

    /// Roda do mouse (`rows` positivo = descer).
    pub fn wheel(&mut self, rows: isize) -> bool {
        if !self.open || self.cast_open {
            return false;
        }
        let d = if rows > 0 { Direction::Down } else { Direction::Up };
        self.step_focus(d);
        true
    }

    fn type_key(&mut self, c: char) {
        if c == '\u{8}' {
            self.query.backspace();
        } else {
            self.query.push(c);
        }
        self.filter_apps();
    }

    /// Abre o app (índice em `apps`) e sai da frente, sem devolver o foco ao jogo (o app novo fica
    /// com ele).
    fn open_app(&mut self, n: usize) {
        let Some(app) = self.apps.get(n).cloned() else { return };
        match app.launch() {
            Ok(()) => {
                self.settings.recent_apps.retain(|x| x != &app.id);
                self.settings.recent_apps.insert(0, app.id);
                self.settings.recent_apps.truncate(APP_ROWS);
                self.settings.save();
                self.open = false;
                self.closing = true;
                self.appear.set_target(0.0);
                self.save_notes();
                self.shot = None;
            }
            Err(e) => self.say(format!("Não abriu {}: {e}", app.name)),
        }
    }

    fn set_tab(&mut self, i: usize) {
        if i == self.tab && !self.cast_open {
            return;
        }
        self.save_notes();
        self.tab = i;
        self.cast_open = false;
        self.editing_notes = false;
        self.capture = None;
        self.confirm = None;
        self.focus = (i == HOME).then_some(Ctl::Resume);
        if i == APPS {
            self.query = TextField::new(60);
            // Relê em segundo plano (app recém-instalado aparece); a lista antiga já serve.
            if self.apps_read.is_none() {
                self.apps_read = Some(apps::read());
            }
            self.filter_apps();
            self.task_sel = 0;
            self.task_scroll.snap(0.0);
            self.tasks = self.other_tasks(tasks::list());
            self.tasks_read = Instant::now();
            self.read_shots();
        }
    }

    /// Anda o foco para o lado pedido, pelo que está desenhado.
    fn step_focus(&mut self, d: Direction) {
        // Wi-Fi e Bluetooth: o botão e a seta dele são duas paradas, lado a lado.
        let body = |w| if w == RadioWhich::Wifi { Ctl::Wifi } else { Ctl::Bluetooth };
        match (self.focus, d) {
            (Some(Ctl::Wifi), Direction::Right) => return self.focus_on(Ctl::NetList(RadioWhich::Wifi)),
            (Some(Ctl::Bluetooth), Direction::Right) => return self.focus_on(Ctl::NetList(RadioWhich::Bluetooth)),
            (Some(Ctl::NetList(w)), Direction::Left) => return self.focus_on(body(w)),
            // De uma seta para a outra, sem sair da coluna delas.
            (Some(Ctl::NetList(RadioWhich::Wifi)), Direction::Down) if self.ctls.contains(&Ctl::NetList(RadioWhich::Bluetooth)) => {
                return self.focus_on(Ctl::NetList(RadioWhich::Bluetooth))
            }
            (Some(Ctl::NetList(RadioWhich::Bluetooth)), Direction::Up) if self.ctls.contains(&Ctl::NetList(RadioWhich::Wifi)) => {
                return self.focus_on(Ctl::NetList(RadioWhich::Wifi))
            }
            _ => {}
        }
        let from = self.focus.map(|f| match f {
            Ctl::NetList(w) => body(w),
            f => f,
        });
        // Na ponta da lista de resultados, ela rola em vez de o foco sair.
        if let Some(Ctl::App(i)) = from {
            let next = match d {
                Direction::Down if i + 1 == self.app_top + APP_ROWS && i + 1 < self.hits.len() => Some(i + 1),
                Direction::Up if i == self.app_top && i > 0 => Some(i - 1),
                _ => None,
            };
            if let Some(n) = next {
                self.app_top = if n < self.app_top { n } else { n + 1 - APP_ROWS };
                self.focus_on(Ctl::App(n));
                return;
            }
        }
        let at = from.and_then(|f| self.ctls.iter().position(|c| *c == f));
        let next = match at {
            Some(i) => {
                let rects = self.rects.borrow();
                let keep: Vec<usize> = (0..self.ctls.len()).filter(|&j| !matches!(self.ctls[j], Ctl::NetList(_))).collect();
                let seen: Vec<_> = keep.iter().map(|&j| rects[j]).collect();
                keep.iter().position(|&j| j == i).and_then(|k| nav::spatial(&seen, k, d)).map(|k| keep[k])
            }
            None => Some(0),
        };
        if let Some(&c) = next.and_then(|j| self.ctls.get(j)) {
            self.focus_on(c);
        }
    }

    fn focus_on(&mut self, c: Ctl) {
        if self.confirm != Some(c) {
            self.confirm = None;
        }
        match c {
            Ctl::App(i) => self.app_sel = i,
            Ctl::Task(i) | Ctl::TaskClose(i) => self.task_sel = i,
            _ => {}
        }
        self.focus = Some(c);
    }

    fn adjust(&mut self, c: Ctl, d: f32) -> bool {
        // Uma leitura ainda no ar traria o volume antigo.
        if matches!(c, Ctl::GameVol | Ctl::SysVol) {
            self.sound_read = None;
        }
        match c {
            Ctl::GameVol => {
                if let Some(f) = &self.fg {
                    let v = (self.game_vol.unwrap_or(1.0) + d).clamp(0.0, 1.0);
                    if sys::set_app_volume(f.pid, v) {
                        self.game_vol = Some(v);
                    } else {
                        self.say("O jogo ainda não abriu o som");
                    }
                }
            }
            Ctl::SysVol => {
                self.sys_vol = (self.sys_vol + d).clamp(0.0, 1.0);
                sys::set_system_volume(self.sys_vol);
            }
            Ctl::Brightness => {
                if let Some(v) = self.brightness {
                    let v = (v + d).clamp(0.0, 1.0);
                    self.brightness = Some(v);
                    // Uma leitura ainda no ar traria o valor antigo.
                    self.brightness_read = None;
                    self.brightness_ctl.get_or_insert_with(controls::Brightness::start).set((v * 100.0).round() as u8);
                }
            }
            Ctl::Warmth => {
                self.settings.night_warmth = (self.settings.night_warmth + d).clamp(0.1, 1.0);
                self.apply_gamma();
                self.settings.save();
            }
            Ctl::ShortcutKey(i) => self.cycle_key(i, if d < 0.0 { -1 } else { 1 }),
            _ => return false,
        }
        true
    }

    fn cycle_key(&mut self, i: usize, step: isize) {
        let n = SHORTCUT_KEYS.len() as isize;
        if let Some(sc) = self.settings.shortcuts.get_mut(i) {
            let at = SHORTCUT_KEYS.iter().position(|k| k.0 == sc.key).unwrap_or(0) as isize;
            sc.key = SHORTCUT_KEYS[(at + step).rem_euclid(n) as usize].0;
            self.settings.save();
        }
    }

    /// "Novo atalho" esperando o controle.
    pub fn capturing(&self) -> bool {
        self.open && self.capture.is_some()
    }

    /// Botões apertados durante a captura; `released` = nada mais segurado. O atalho fecha quando
    /// tudo é solto: o último é o botão, o anterior (se houver) é o que se segura.
    pub fn capture_pad(&mut self, presses: &[PadButton], released: bool) -> bool {
        let Some((_, got)) = &mut self.capture else { return false };
        got.extend(presses.iter().filter(|b| !matches!(b, PadButton::Guide | PadButton::East)));
        if !released || got.is_empty() {
            return false;
        }
        let button = got[got.len() - 1];
        let hold = got.len().checked_sub(2).map(|i| got[i]).filter(|h| *h != button);
        self.capture = None;
        let (hold, button) = (hold.map(|h| h.key().to_string()), button.key().to_string());
        self.settings.shortcuts.retain(|s| s.hold != hold || s.button != button);
        self.settings.shortcuts.push(Shortcut { hold, button, key: SHORTCUT_KEYS[0].0 });
        self.settings.shortcuts.truncate(MAX_SHORTCUTS);
        self.settings.save();
        true
    }

    /// Botão apertado com um jogo na frente: manda a tecla do atalho (a combinação vence o botão
    /// sozinho). Fora de um jogo reconhecido, nada acontece.
    pub fn game_shortcut(&self, b: PadButton, held: impl Fn(PadButton) -> bool, own: &[isize]) {
        let hit = |combo: bool| {
            self.settings.shortcuts.iter().find(|s| {
                s.button == b.key() && s.hold.is_some() == combo && s.hold.as_deref().and_then(PadButton::from_key).map_or(!combo, &held)
            })
        };
        let Some(sc) = hit(true).or_else(|| hit(false)) else { return };
        let Some(f) = sys::foreground().filter(|f| !own.contains(&f.hwnd)) else { return };
        if is_emulator(&f) || self.match_game(&f).is_some() {
            sys::tap_key(sc.key);
        }
    }

    /// Um jogo (e não o lançador dele) ocupa a tela.
    pub fn game_on_screen(&self, f: &Foreground) -> bool {
        sys::fills_screen(f.hwnd)
            && (is_emulator(f)
                || f.exe.as_deref().and_then(|e| self.recognize(e, f.pid)).is_some_and(|(_, launcher)| !launcher)
                || sys::exclusive_fullscreen())
    }

    fn apply_gamma(&mut self) {
        let w = if self.settings.night_light { self.settings.night_warmth } else { 0.0 };
        // Só a luz noturna usa a rampa de gama; o brilho é o do monitor.
        if !sys::set_gamma(1.0, w) {
            self.say("Este monitor não aceita a luz noturna pelo Windows");
        }
    }

    fn read_brightness(&mut self) {
        if self.brightness_read.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new().name("prismhub-read-brightness".into()).spawn(move || {
            let _ = tx.send(controls::read_brightness());
        });
        self.brightness_read = Some(rx);
    }

    /// Silencia ou religa os microfones, pedido pela Home PC.
    pub fn mute(&mut self, on: bool) {
        if self.mic_set.is_none() {
            self.mic = Some(on);
            self.mic_set = Some(sys::mute_mics(on, self.settings.mic_levels.clone()));
        }
    }

    pub fn mic_muted(&self) -> Option<bool> {
        self.mic
    }

    /// Termina o mudo em andamento. `true` = mudou.
    pub fn poll_mic(&mut self) -> bool {
        if let Some(now) = self.mic_read.as_ref().and_then(|c| c.try_recv().ok()) {
            self.mic_read = None;
            // Um mudo pedido no meio da leitura vale mais que ela.
            if self.mic_set.is_none() && self.mic != now {
                self.mic = now;
                return true;
            }
        }
        let Some(done) = self.mic_set.as_ref().and_then(|c| c.try_recv().ok()) else { return false };
        self.mic_set = None;
        self.mic = done.muted;
        self.settings.mic_levels = done.levels;
        self.settings.save();
        if !done.ok {
            self.say("Um microfone não aceitou o comando");
        }
        true
    }

    /// Pede a leitura do microfone (ao abrir as configurações ou a sobreposição).
    pub fn read_mic(&mut self) {
        if self.mic_set.is_none() {
            self.mic_read = Some(controls::mic_muted_later());
        }
    }

    /// O que as configurações mostram do que é guardado aqui.
    pub fn system_state(&mut self) -> Shared {
        self.poll_mic();
        Shared { mic_muted: self.mic, night: self.settings.night_light, warmth: self.settings.night_warmth, pads: Vec::new() }
    }

    /// Microfone ou luz noturna pedidos pelas configurações. Devolve o aviso de erro.
    pub fn system_command(&mut self, cmd: SysCmd) -> Option<&'static str> {
        match cmd {
            SysCmd::MicToggle => {
                let on = self.mic?;
                if self.mic_set.is_none() {
                    self.mic = Some(!on);
                    self.mic_set = Some(sys::mute_mics(!on, self.settings.mic_levels.clone()));
                }
                None
            }
            SysCmd::Night(on) => {
                self.settings.night_light = on;
                self.night_changed()
            }
            SysCmd::Warmth(v) => {
                self.settings.night_warmth = (f32::from(v) / 100.0).clamp(0.1, 1.0);
                self.night_changed()
            }
        }
    }

    fn night_changed(&mut self) -> Option<&'static str> {
        self.settings.save();
        let w = if self.settings.night_light { self.settings.night_warmth } else { 0.0 };
        (!crate::system::test_copy() && !sys::set_gamma(1.0, w)).then_some("Este monitor não aceita a luz noturna pelo Windows")
    }

    /// Reaplica a luz noturna salva (ao abrir o hub).
    pub fn restore_gamma(&mut self) {
        if self.settings.night_light {
            self.apply_gamma();
        }
    }

    pub fn nav(&mut self, a: NavAction) -> Out {
        if !self.open {
            return Out::None;
        }
        if self.cast_open {
            if self.code.nav(a) == code::Out::Close {
                self.toggle_cast();
            }
            return Out::None;
        }
        // Capturando um atalho: o controle vira botão do atalho; só B/Esc cancela.
        if self.capture.is_some() {
            if a == NavAction::Back {
                self.capture = None;
            }
            return Out::None;
        }
        if self.editing_notes {
            if a == NavAction::Back {
                self.editing_notes = false;
                self.save_notes();
            }
            return Out::None;
        }
        let apps = self.tab == APPS;
        match a {
            NavAction::Back | NavAction::Home | NavAction::Help => {
                if self.confirm.is_some() {
                    self.confirm = None;
                } else {
                    self.close();
                }
            }
            // Gatilhos: só com o foco num deslizador.
            NavAction::PagePrev | NavAction::PageNext => {
                if let Some(c) = self.focus.filter(|c| c.is_slider()) {
                    self.adjust(c, if a == NavAction::PageNext { 0.05 } else { -0.05 });
                }
            }
            NavAction::TabPrev => self.set_tab((self.tab + TABS.len() - 1) % TABS.len()),
            NavAction::TabNext => self.set_tab((self.tab + 1) % TABS.len()),
            NavAction::Move(d) => {
                let delta = match d {
                    Direction::Right => 0.05,
                    Direction::Left => -0.05,
                    _ => 0.0,
                };
                if delta == 0.0 || !self.focus.is_some_and(|c| self.adjust(c, delta)) {
                    self.step_focus(d);
                }
            }
            NavAction::Confirm => {
                if let Some(c) = self.focus.filter(|f| self.ctls.contains(f)) {
                    return self.activate(c);
                }
            }
            NavAction::Options => match self.focus {
                Some(Ctl::Task(i) | Ctl::TaskClose(i)) => self.close_task(i),
                Some(Ctl::Wifi | Ctl::NetList(RadioWhich::Wifi)) => return Out::NetMenu(RadioWhich::Wifi),
                Some(Ctl::Bluetooth | Ctl::NetList(RadioWhich::Bluetooth)) => return Out::NetMenu(RadioWhich::Bluetooth),
                // Na pesquisa, X apaga.
                _ if apps => self.type_key('\u{8}'),
                _ => {}
            },
            NavAction::Favorite if apps => self.type_key(' '),
            NavAction::Start if apps => {
                if let Some(&n) = self.hits.get(self.app_sel) {
                    self.open_app(n);
                }
            }
            _ => {}
        }
        Out::None
    }

    /// Wi-Fi ou Bluetooth sob este id (botão direito e toque longo).
    pub fn net_of(&self, id: u32) -> Option<RadioWhich> {
        match self.ctls.get((id as usize).checked_sub(HOT)?)? {
            Ctl::Wifi => Some(RadioWhich::Wifi),
            Ctl::Bluetooth => Some(RadioWhich::Bluetooth),
            Ctl::NetList(w) => Some(*w),
            _ => None,
        }
    }

    pub fn refresh_radios(&mut self) {
        if self.open {
            self.radios_read = Some(radios::read());
        }
    }

    /// Primeiro A pede confirmação; o segundo faz.
    fn confirmed(&mut self, c: Ctl) -> bool {
        if self.confirm == Some(c) {
            self.confirm = None;
            return true;
        }
        self.confirm = Some(c);
        false
    }

    fn activate(&mut self, c: Ctl) -> Out {
        if self.confirm != Some(c) {
            self.confirm = None;
        }
        // Estas voltam ao jogo na hora: com o A ainda apertado, ele o leria.
        let back = matches!(c, Ctl::Clip | Ctl::Record | Ctl::Mouse | Ctl::Keyboard | Ctl::OpenHub | Ctl::SaveState | Ctl::LoadState | Ctl::Fast | Ctl::Disc);
        if back && self.held && self.paused.is_some() {
            self.pending = Some(c);
            return Out::None;
        }
        let pid_hwnd = self.fg.as_ref().map(|f| (f.pid, f.hwnd));
        match c {
            Ctl::Resume => self.close(),
            Ctl::Exit => {
                if let (true, Some((_, h))) = (self.confirmed(c), pid_hwnd) {
                    self.open = false;
                    self.save_notes();
                    return Out::ExitGame(h);
                }
            }
            Ctl::Shot => {
                let name = format!("{}_{}.png", self.game.as_ref().map_or("tela".to_string(), |g| safe_name(&g.title)), stamp());
                let path = sys::screenshots_dir().join(name);
                match &self.shot {
                    Some(f) => self.saving = Some(f.save_png(path)),
                    None => self.say("Não deu para capturar esta tela"),
                }
            }
            Ctl::Clip | Ctl::Record => {
                // A Game Bar grava o jogo, não a sobreposição: volta ao jogo e manda o atalho.
                self.close();
                self.give_back();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(250));
                    if c == Ctl::Clip {
                        sys::gamebar_clip();
                    } else {
                        sys::gamebar_record();
                    }
                });
            }
            Ctl::Tab(i) => self.set_tab(i),
            Ctl::AllApps => self.set_tab(APPS),
            Ctl::Mouse => {
                self.close();
                return Out::Mouse;
            }
            Ctl::Suspend => {
                self.close();
                self.give_back();
                crate::system::controls::suspend();
            }
            Ctl::Restart => {
                if self.confirmed(c) {
                    self.release_game();
                    crate::system::controls::restart();
                }
            }
            Ctl::Shutdown => {
                if self.confirmed(c) {
                    self.release_game();
                    crate::system::controls::shutdown();
                }
            }
            Ctl::Media(k) => sys::tap_key(match k {
                -1 => 0xB1,
                0 => 0xB3,
                _ => 0xB0,
            }),
            Ctl::Mic => match self.mic {
                Some(on) if self.mic_set.is_none() => {
                    self.mic = Some(!on);
                    self.mic_set = Some(sys::mute_mics(!on, self.settings.mic_levels.clone()));
                }
                Some(_) => {}
                None => self.say("Nenhum microfone para silenciar"),
            },
            Ctl::MoveTo(i) => {
                // Mover a janela espera resposta dela.
                self.let_run(600);
                if let (Some(to), Some(f)) = (self.screens.get(i), self.fg.as_ref()) {
                    if !monitors::move_window(f.hwnd, to) {
                        self.say("O Windows não deixou mover esta janela");
                    }
                }
            }
            Ctl::Project(i) => {
                // O jogo se ajusta à tela nova antes de parar de novo.
                self.let_run(2000);
                if sys::project(PROJECTIONS[i].1) {
                    if i == 0 {
                        self.focus = Some(Ctl::Project(1));
                    }
                } else {
                    self.say("O Windows não deixou trocar a tela");
                }
            }
            Ctl::Quick(i) => {
                if let Some(&n) = self.quick.get(i) {
                    self.open_app(n);
                }
            }
            Ctl::NetList(w) => return Out::NetMenu(w),
            Ctl::Slot(n) => self.slot = n,
            Ctl::SaveState | Ctl::LoadState | Ctl::Fast | Ctl::Disc => {
                let Some(k) = self.emu else { return Out::None };
                let keys: Vec<u16> = match c {
                    Ctl::SaveState => k.slot_save.map(|f| f(self.slot)).unwrap_or_else(|| k.save.to_vec()),
                    Ctl::LoadState => k.slot_load.map(|f| f(self.slot)).unwrap_or_else(|| k.load.to_vec()),
                    Ctl::Fast => k.fast.map(<[u16]>::to_vec).unwrap_or_default(),
                    _ => k.disc.map(<[u16]>::to_vec).unwrap_or_default(),
                };
                let msg = match c {
                    Ctl::SaveState => format!("Estado salvo no slot {}", self.slot),
                    Ctl::LoadState => format!("Slot {} carregado", self.slot),
                    Ctl::Fast => "Avanço rápido alternado".into(),
                    _ => "Troca de disco pedida".into(),
                };
                // Emuladores com "próximo slot" partem do slot 1 na abertura; avança até o escolhido.
                let next = if matches!(c, Ctl::SaveState | Ctl::LoadState) && k.slot_save.is_none() { k.next_slot } else { None };
                let slot = self.slot;
                self.close();
                self.give_back();
                self.toast.show(msg.clone());
                self.history.insert(0, msg);
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(250));
                    if let Some(nk) = next {
                        for _ in 1..slot {
                            sys::send_keys(nk);
                            std::thread::sleep(Duration::from_millis(60));
                        }
                    }
                    sys::send_keys(&keys);
                });
            }
            Ctl::Notes => self.editing_notes = true,
            Ctl::Guide => {
                if let Some(g) = &self.game {
                    let q: String = format!("{} detonado guia", g.title).chars().map(|c| if c == ' ' { '+' } else { c }).collect();
                    let _ = crate::launch::shell_open(&format!("https://www.google.com/search?q={q}"));
                }
            }
            Ctl::OpenHub => {
                self.open = false;
                self.save_notes();
                return Out::Suspend;
            }
            Ctl::HudMode(h) => {
                if self.per_game_on() {
                    let id = self.game.as_ref().map(|g| g.id.clone()).unwrap_or_default();
                    self.settings.game_mut(&id).hud = Some(h);
                } else {
                    self.settings.hud = h;
                }
                self.settings.save();
            }
            Ctl::PowerMode(p) => {
                let g = match p {
                    Power::Quiet => sys::POWER_SAVER,
                    Power::Balanced => sys::POWER_BALANCED,
                    Power::Turbo => sys::POWER_HIGH,
                };
                if crate::system::power::set_plan(&g) {
                    if self.per_game_on() {
                        let id = self.game.as_ref().map(|g| g.id.clone()).unwrap_or_default();
                        self.settings.game_mut(&id).power = Some(p);
                    } else {
                        self.settings.power = p;
                    }
                    self.settings.save();
                } else {
                    self.say("Este PC não tem esse plano de energia");
                }
            }
            Ctl::PerGame => {
                if let Some(g) = self.game.clone() {
                    let on = self.per_game_on();
                    let (hud, power) = (self.settings.hud, self.settings.power);
                    let pg = self.settings.game_mut(&g.id);
                    if on {
                        pg.hud = None;
                        pg.power = None;
                    } else {
                        pg.hud = Some(hud);
                        pg.power = Some(power);
                    }
                    self.settings.save();
                }
            }
            Ctl::SwapAb => {
                self.settings.swap_ab = !self.settings.swap_ab;
                self.settings.save();
            }
            Ctl::PauseGame => {
                let on = !self.pause_on();
                match self.game.as_ref().map(|g| g.id.clone()) {
                    Some(id) => self.settings.game_mut(&id).pause = Some(on),
                    None => self.settings.pause = on,
                }
                self.settings.save();
                if on {
                    self.let_run(0);
                } else {
                    self.release_game();
                }
            }
            Ctl::Vibration => {
                self.settings.vibration = !self.settings.vibration;
                self.settings.save();
            }
            Ctl::Night => {
                self.settings.night_light = !self.settings.night_light;
                self.apply_gamma();
                self.settings.save();
            }
            Ctl::BreakReminder => {
                let opts = [0u32, 60, 90, 120, 180];
                let i = opts.iter().position(|m| *m == self.settings.break_minutes).unwrap_or(0);
                self.settings.break_minutes = opts[(i + 1) % opts.len()];
                self.break_warned = false;
                self.settings.save();
            }
            Ctl::Task(i) => self.switch_task(i),
            Ctl::TaskClose(i) => self.close_task(i),
            Ctl::Cast if self.air.phone.is_some() => self.stop_cast = true,
            Ctl::Cast => self.toggle_cast(),
            Ctl::CodeKey(c) => self.code.push(c),
            Ctl::AppsKeyboard => return Out::Keys,
            Ctl::App(i) => {
                if let Some(&n) = self.hits.get(i) {
                    self.open_app(n);
                }
            }
            Ctl::Keyboard => {
                let target = self.fg.as_ref().map_or(0, |f| f.hwnd);
                self.close();
                self.give_back();
                return Out::Keyboard(target);
            }
            Ctl::Output => {
                if self.outputs.len() > 1 {
                    let next = (self.output + 1) % self.outputs.len();
                    if crate::system::audio::set_default(&self.outputs[next].0) {
                        self.sound_read = None;
                        self.output = next;
                        self.sys_vol = sys::system_volume().unwrap_or(self.sys_vol);
                    } else {
                        self.say("O Windows não deixou trocar a saída");
                    }
                } else {
                    self.say("Só há uma saída de áudio ligada");
                }
            }
            Ctl::Wifi | Ctl::Bluetooth => {
                let (which, on) = if c == Ctl::Wifi { (RadioWhich::Wifi, self.radios.wifi) } else { (RadioWhich::Bluetooth, self.radios.bluetooth) };
                if let (Some(on), None) = (on, &self.radios_set) {
                    // Desligar o Wi-Fi derruba o que está em rede: pede outro A.
                    if which == RadioWhich::Wifi && on && !self.confirmed(c) {
                        return Out::None;
                    }
                    self.radios_set = Some(radios::set(which, !on));
                    // Responde na hora: o Windows leva segundos para trocar o rádio.
                    self.radios_want = Some(which);
                    match which {
                        RadioWhich::Wifi => self.radios.wifi = Some(!on),
                        RadioWhich::Bluetooth => self.radios.bluetooth = Some(!on),
                    }
                }
            }
            Ctl::ShortcutKey(i) => self.cycle_key(i, 1),
            Ctl::ShortcutDel(i) => {
                if i < self.settings.shortcuts.len() {
                    self.settings.shortcuts.remove(i);
                    self.settings.save();
                }
            }
            Ctl::ShortcutAdd => {
                self.capture = match self.capture {
                    Some(_) => None,
                    None => Some((Instant::now(), Vec::new())),
                };
            }
            Ctl::GameVol | Ctl::SysVol | Ctl::Brightness | Ctl::Warmth => {}
        }
        Out::None
    }

    fn per_game_on(&self) -> bool {
        self.game.as_ref().is_some_and(|g| {
            let p = self.settings.game(&g.id);
            p.hud.is_some() || p.power.is_some()
        })
    }

    /// Pede quadro do vibrador ao abrir (o app aplica nos controles).
    pub fn vibration(&self) -> bool {
        self.settings.vibration
    }

    // ───────────────────────── Desenho ─────────────────────────

    pub fn draw(&mut self, p: &mut Painter) {
        let s = p.s * (p.h() / (1080.0 * p.s)).clamp(0.6, 1.6) * self.zoom.clamp(0.5, 1.2);
        let (w, h) = (p.w(), p.h());
        let k = self.appear.value.clamp(0.0, 1.0);
        // Fundo: o que está atrás, ao vivo e só levemente desfocado. A nítida por baixo faz o fundo
        // voltar ao foco no fechamento, sem escurecer a tela.
        let full = Rect::new(0.0, 0.0, w, h);
        let alpha = self.alpha();
        p.set_opacity(1.0);
        match self.back.sharp {
            Some(id) => p.texture(0, id, full, [0.0, 0.0, 1.0, 1.0], 0.0, [1.0; 4]),
            None => p.gradient(0, full, 0.0, rgba(0.06, 0.07, 0.1, 1.0), rgba(0.01, 0.01, 0.02, 1.0), [0.6, 0.8]),
        }
        p.set_opacity(alpha);
        if let Some(id) = self.back.weak {
            p.texture(0, id, full, [0.0, 0.0, 1.0, 1.0], 0.0, [1.0; 4]);
        }
        p.frost = self.back.strong;
        let page = (self.tab, self.cast_open);
        if page != self.turn_key && self.open {
            self.turn_key = page;
            self.turned = Instant::now();
            self.turn.snap(0.0);
            self.turn.set_target(1.0);
        }
        let turn = self.turn.value.clamp(0.0, 1.0);
        let mut ctls = Vec::new();
        self.rects.borrow_mut().clear();
        self.icons_pending = false;
        let off = (1.0 - k) * -24.0 * s;
        self.draw_top(p, s, off, &mut ctls);
        // A aba nova entra deslizando e acendendo.
        p.set_opacity(alpha * turn);
        let m = Rect::new(48.0 * s + (1.0 - turn) * 36.0 * s, 128.0 * s - off, w - 96.0 * s, h - 200.0 * s);
        let centered = |cw: f32| {
            let cw = (cw * s).min(m.w);
            Rect::new(m.x + (m.w - cw) * 0.5, m.y, cw, m.h)
        };
        match self.tab {
            _ if self.cast_open => self.draw_cast(p, s, centered(600.0), &mut ctls),
            HOME => self.draw_home(p, s * (m.h / (640.0 * s)).clamp(1.0, 1.25), m, &mut ctls),
            APPS => {
                let side = (560.0 * s).min(m.w * 0.42);
                self.draw_tasks(p, s, Rect::new(m.x, m.y, m.w - side - 32.0 * s, m.h), &mut ctls);
                p.set_opacity(alpha * turn);
                self.draw_apps(p, s, Rect::new(m.right() - side, m.y, side, m.h), &mut ctls);
            }
            2 => self.draw_game(p, s, centered(920.0), &mut ctls),
            3 => self.draw_perf(p, s, centered(920.0), &mut ctls),
            _ => {
                let pair = centered(1500.0);
                let cw = (pair.w - 24.0 * s) * 0.5;
                self.draw_pad(p, s, Rect::new(pair.x, pair.y, cw, pair.h), &mut ctls);
                self.draw_system(p, s, Rect::new(pair.x + cw + 24.0 * s, pair.y, cw, pair.h), &mut ctls);
            }
        }
        p.set_opacity(alpha);
        self.draw_hints(p, s, w, h);
        self.ctls = ctls;
        // O foco sumiu (aba nova, item que saiu): escolhe outro no conteúdo.
        if !self.cast_open && !self.focus.is_some_and(|f| self.ctls.contains(&f)) {
            let want = |f: &dyn Fn(&Ctl) -> bool| self.ctls.iter().copied().find(|c| f(c));
            let next = want(&|c| matches!(c, Ctl::Task(_)))
                .or_else(|| want(&|c| matches!(c, Ctl::App(_))))
                .or_else(|| want(&|c| !matches!(c, Ctl::Tab(_) | Ctl::AppsKeyboard)))
                .or_else(|| want(&|_| true));
            if next.is_some() {
                self.focus = next;
                self.dirty = true;
            }
        }
        self.toast.draw(p, 40, w * 0.5, h - 56.0 * s);
    }

    /// O último desenho mudou algo que pede outro quadro.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// Registra o controle recém-desenhado: foco pelas setas e área de clique.
    fn reg(&self, p: &mut Painter, ctls: &mut Vec<Ctl>, c: Ctl) {
        match p.last.take() {
            Some(r) => self.reg_at(p, ctls, c, r, true),
            None => self.reg_at(p, ctls, c, Rect::new(0.0, 0.0, 0.0, 0.0), false),
        }
    }

    /// Como `reg`, com o retângulo dado. Sem `click`, o controle está fora da tela e só as setas
    /// chegam nele.
    fn reg_at(&self, p: &mut Painter, ctls: &mut Vec<Ctl>, c: Ctl, r: Rect, click: bool) {
        // O mesmo controle registrado fora da tela e depois visível conta uma vez só.
        let at = match ctls.iter().position(|x| *x == c) {
            Some(i) => i,
            None => {
                self.rects.borrow_mut().push(r);
                ctls.push(c);
                ctls.len() - 1
            }
        };
        if click {
            p.hot(50, r, (HOT + at) as u32);
        }
    }

    /// Barra do alto: o que está rodando, as abas e o relógio.
    fn draw_top(&mut self, p: &mut Painter, s: f32, off: f32, ctls: &mut Vec<Ctl>) {
        let w = p.w();
        let y = 32.0 * s + off;
        let info_w = (w * 0.22).min(420.0 * s);
        let ic_r = Rect::new(48.0 * s, y, 56.0 * s, 56.0 * s);
        p.glass(10, ic_r, 16.0 * s);
        let has_pic = self.game.as_ref().is_some_and(|g| crate::ui::edit::draw_picture(p, 12, g, ic_r, 16.0 * s));
        if !has_pic {
            p.icon(12, "ov.logo", ic::GAME, 24.0 * s, TEXT, ic_r.x + ic_r.w * 0.5, ic_r.y + ic_r.h * 0.5);
        }
        let name = self
            .game
            .as_ref()
            .map(|g| g.title.clone())
            .or_else(|| self.fg.as_ref().map(|f| f.title.clone()).filter(|t| !t.is_empty()))
            .unwrap_or_else(|| "PrismHub".into());
        let chars = ((info_w - 72.0 * s) / (11.0 * s)).max(8.0) as usize;
        p.text(12, "ov.name", &ellipsize(&name, chars), Txt::new(20.0 * s, 700, TEXT), ic_r.right() + 14.0 * s, y + 5.0 * s);
        let store = self.game.as_ref().map(|g| g.source.label().to_string()).unwrap_or_else(|| "Fora da biblioteca".into());
        let sub = match self.session() {
            Some(d) => format!("{store} · {}", fmt_dur(d)),
            None => store,
        };
        p.text(12, "ov.sub", &sub, Txt::new(13.0 * s, 500, TEXT2), ic_r.right() + 14.0 * s, y + 32.0 * s);
        p.text(12, "ov.clock", &clock(), Txt::new(24.0 * s, 700, TEXT).align(Align::End), w - 48.0 * s, y + 13.0 * s);

        let gap = 8.0 * s;
        let avail = w - info_w - 320.0 * s;
        let tw = ((avail - 4.0 * gap) / TABS.len() as f32).min(196.0 * s);
        let total = tw * TABS.len() as f32 + gap * 4.0;
        let x0 = ((w - total) * 0.5).max(48.0 * s + info_w + 48.0 * s);
        let hint = |a| prism_ui::input::hint(a);
        p.mid(12, "ov.lb", hint(NavAction::TabPrev), Txt::new(13.0 * s, 700, TEXT3).align(Align::End), x0 - 12.0 * s, y + 28.0 * s);
        p.mid(12, "ov.rb", hint(NavAction::TabNext), Txt::new(13.0 * s, 700, TEXT3), x0 + total + 12.0 * s, y + 28.0 * s);
        for (i, (label, glyph)) in TABS.iter().enumerate() {
            let r = Rect::new(x0 + i as f32 * (tw + gap), y + 2.0 * s, tw, 52.0 * s);
            p.pill(12, &format!("ov.tab.{i}"), label, Some(*glyph), r, self.tab == i, self.on(Ctl::Tab(i)), 16.0 * s);
            self.reg(p, ctls, Ctl::Tab(i));
        }
    }

    fn draw_hints(&self, p: &mut Painter, s: f32, w: f32, h: f32) {
        // O teclado aberto cobre o rodapé e tem a legenda dele.
        if self.keys_open {
            return;
        }
        use prism_ui::input::hint;
        let extra = match self.focus {
            Some(Ctl::Wifi | Ctl::Bluetooth | Ctl::NetList(_)) => format!("    → até a seta ou {} ver a lista", hint(NavAction::Options)),
            Some(Ctl::Task(_) | Ctl::TaskClose(_)) => format!("    {} fechar o app", hint(NavAction::Options)),
            Some(Ctl::GameVol | Ctl::SysVol | Ctl::Brightness | Ctl::Warmth) => format!("    ← → ou {} {} ajustar", hint(NavAction::PagePrev), hint(NavAction::PageNext)),
            Some(Ctl::App(_) | Ctl::AppsKeyboard) => format!("    {} apagar    {} espaço", hint(NavAction::Options), hint(NavAction::Favorite)),
            _ => String::new(),
        };
        let t = format!("{} escolher    {} voltar ao jogo    {} {} abas{extra}", hint(NavAction::Confirm), hint(NavAction::Back), hint(NavAction::TabPrev), hint(NavAction::TabNext));
        p.text(12, "ov.legend", &t, Txt::new(14.0 * s, 600, TEXT2).align(Align::Center), w * 0.5, h - 44.0 * s);
    }

    /// Aba Início: o que se usa no meio do jogo, sem rolar, em três colunas.
    fn draw_home(&mut self, p: &mut Painter, s: f32, m: Rect, ctls: &mut Vec<Ctl>) {
        let gap = 24.0 * s;
        let m = {
            let cw = m.w.min(1640.0 * s);
            Rect::new(m.x + (m.w - cw) * 0.5, m.y, cw, m.h)
        };
        let cw = (m.w - gap * 2.0) / 3.0;
        let col = |i: usize| m.x + i as f32 * (cw + gap);
        self.draw_home_game(p, s, col(0), m.y, cw, ctls);
        self.draw_home_media(p, s, col(1), m.y, cw, ctls);
        self.draw_home_system(p, s, col(2), m.y, cw, ctls);
    }

    /// Fileira de botões iguais lado a lado.
    fn button_row(&self, p: &mut Painter, s: f32, slot: &str, r: Rect, items: &[(Ctl, &str, Option<char>)], selected: Option<Ctl>, ctls: &mut Vec<Ctl>) {
        let gap = 8.0 * s;
        let bw = (r.w - gap * (items.len() as f32 - 1.0)) / items.len() as f32;
        for (i, (c, label, glyph)) in items.iter().enumerate() {
            let b = Rect::new(r.x + i as f32 * (bw + gap), r.y, bw, r.h);
            p.pill(22, &format!("{slot}.{i}"), label, *glyph, b, selected == Some(*c), self.on(*c), 14.0 * s);
            self.reg(p, ctls, *c);
            // Os de mídia são só o ícone.
            if let Ctl::Media(dir) = *c {
                let name = match dir {
                    -1 => "Faixa anterior",
                    0 => "Tocar ou pausar",
                    _ => "Próxima faixa",
                };
                crate::ui::tip::offer(("ov", name), self.on(*c), [b.x, b.y, b.w, b.h], name);
            }
        }
    }

    /// Coluna do jogo: voltar, sair, capturas, transmissão e os apps de abrir na hora.
    fn draw_home_game(&mut self, p: &mut Painter, s: f32, x: f32, top: f32, w: f32, ctls: &mut Vec<Ctl>) {
        let can_exit = self.can_exit();
        let casting = self.air.phone.clone();
        let cast = can_exit || casting.is_some();
        let card = Rect::new(x, top, w, (if cast { 340.0 } else { 260.0 }) * s);
        p.glass(20, card, 24.0 * s);
        let (col, cw, below) = (x, w, card.bottom() + 16.0 * s);
        let (x, iw) = (card.x + 16.0 * s, card.w - 32.0 * s);
        let row = |y: f32, h: f32| Rect::new(x, y, iw, h * s);
        let mut y = card.y + 16.0 * s;

        p.pill(22, "ov.resume", if can_exit { "Voltar ao jogo" } else { "Fechar" }, Some(ic::PLAY), row(y, 76.0), false, self.on(Ctl::Resume), 20.0 * s);
        self.reg(p, ctls, Ctl::Resume);
        y += 84.0 * s;
        let exit = if self.confirm == Some(Ctl::Exit) { "Confirmar" } else { "Sair do jogo" };
        let mut items = vec![(Ctl::OpenHub, "PrismHub", Some(ic::HOME))];
        if can_exit {
            items.push((Ctl::Exit, exit, Some(ic::CLOSE)));
        }
        self.button_row(p, s, "ov.go", row(y, 56.0), &items, None, ctls);
        y += 80.0 * s;

        p.cap(21, "ov.cap.c", "Captura", x + 4.0 * s, y - 14.0 * s);
        y += 8.0 * s;
        self.button_row(p, s, "ov.shot", row(y, 56.0), &[(Ctl::Shot, "Print", Some(ic::CAMERA)), (Ctl::Clip, "30 s", Some(ic::CLIP)), (Ctl::Record, "Gravar", Some(ic::RECORD))], None, ctls);
        y += 80.0 * s;

        if cast {
            let label = match &casting {
                Some(n) => format!("Parar · {}", ellipsize(n, 20)),
                None => "Transmitir para o celular".into(),
            };
            p.pill(22, "ov.cast", &label, Some(ic::CAST), row(y, 56.0), casting.is_some(), self.on(Ctl::Cast), 15.0 * s);
            self.reg(p, ctls, Ctl::Cast);
        }
        self.draw_home_quick(p, s, col, below, cw, ctls);
    }

    /// Apps para abrir na hora: os usados por aqui e os de sempre.
    fn draw_home_quick(&mut self, p: &mut Painter, s: f32, x: f32, top: f32, w: f32, ctls: &mut Vec<Ctl>) {
        self.quick = apps::suggestions(&self.apps, &self.settings.recent_apps, QUICK_APPS);
        let rows = self.quick.len().max(1) as f32;
        let card = Rect::new(x, top, w, (46.0 + rows * 58.0 + 68.0) * s);
        let mut y = Self::card(p, s, "ov.q.cap", "Abrir rápido", card);
        let (bx, iw) = (card.x + 16.0 * s, card.w - 32.0 * s);
        let none = if self.apps.is_empty() { "Procurando os apps…" } else { "Os apps que você abrir aparecem aqui." };
        if let Some((t, a)) = crate::ui::fx::linger("ov.q.none", self.quick.is_empty().then_some(none)) {
            p.text(21, "ov.q.none", &t, Txt::new(15.0 * s, 500, crate::ui::fx::fade(TEXT2, a)), bx + 4.0 * s, y + 14.0 * s);
        }
        if self.quick.is_empty() {
            y += 58.0 * s;
        }
        for (i, n) in self.quick.clone().into_iter().enumerate() {
            let r = Rect::new(bx, y, iw, 52.0 * s);
            let on = self.on(Ctl::Quick(i));
            let lit = crate::ui::fx::on(("ov.q.f", i), on);
            p.rect(21, r, 16.0 * s, white(0.07 + 0.93 * lit));
            if on {
                crate::ui::fx::mark_focus(r);
            }
            let ir = Rect::new(r.x + 12.0 * s, r.y + 10.0 * s, 32.0 * s, 32.0 * s);
            let app = &self.apps[n];
            if !app.icon.as_ref().is_some_and(|path| p.image_cover(23, path, ir, 0.0, 1.0)) {
                self.icons_pending |= app.icon.is_some();
                p.icon(23, &format!("ov.q.{i}.i"), ic::APP, 20.0 * s, TEXT2, ir.x + ir.w * 0.5, ir.y + ir.h * 0.5);
            }
            let chars = ((r.w - 72.0 * s) / (9.0 * s)).max(8.0) as usize;
            p.mid(23, &format!("ov.q.{i}.t"), &ellipsize(&app.name, chars), Txt::new(16.0 * s, 600, crate::ui::fx::mix(TEXT, BLACK, lit)), r.x + 56.0 * s, r.y + r.h * 0.5);
            p.last = Some(r);
            self.reg(p, ctls, Ctl::Quick(i));
            y += 58.0 * s;
        }
        p.pill(22, "ov.q.all", "Todos os apps e janelas abertas", Some(ic::SEARCH), Rect::new(bx, y, iw, 52.0 * s), false, self.on(Ctl::AllApps), 15.0 * s);
        self.reg(p, ctls, Ctl::AllApps);
    }

    /// Coluna do meio: tudo de som num cartão, tudo de tela no outro.
    fn draw_home_media(&mut self, p: &mut Painter, s: f32, x: f32, top: f32, w: f32, ctls: &mut Vec<Ctl>) {
        // Volume do jogo só com um jogo na frente (ou outro app tocando som).
        let mut sliders = vec![(Ctl::GameVol, "Volume do jogo", self.game_vol, "ov.vol"), (Ctl::SysVol, "Volume do PC", Some(self.sys_vol), "ov.sys")];
        if !self.playing() && self.game_vol.is_none() {
            sliders.remove(0);
        }
        let card = Rect::new(x, top, w, (46.0 + sliders.len() as f32 * 80.0 + 56.0 + 64.0 + 52.0 + 16.0) * s);
        let mut y = Self::card(p, s, "ov.snd.cap", "Som e música", card);
        let (bx, iw) = (card.x + 20.0 * s, card.w - 40.0 * s);
        for (c, label, v, slot) in sliders {
            self.home_slider(p, s, slot, label, c, v, [bx, y, iw], ctls);
            y += 80.0 * s;
        }
        let name = self.outputs.get(self.output).map_or("sem saída", |o| o.1.as_str());
        let chars = ((iw - 90.0 * s) / (8.5 * s)).max(8.0) as usize;
        p.pill(22, "ov.snd.out", &ellipsize(name, chars), Some(ic::VOLUME), Rect::new(bx, y, iw, 48.0 * s), false, self.on(Ctl::Output), 14.0 * s);
        self.reg(p, ctls, Ctl::Output);
        y += 56.0 * s;
        let row = |y: f32, h: f32| Rect::new(bx, y, iw, h * s);
        self.button_row(p, s, "ov.md", row(y, 56.0), &[(Ctl::Media(-1), "", Some('\u{E892}')), (Ctl::Media(0), "", Some('\u{E768}')), (Ctl::Media(1), "", Some('\u{E893}'))], None, ctls);
        y += 64.0 * s;
        let muted = self.mic == Some(true);
        let mic = match self.mic {
            Some(true) => "Microfone do PC mudo",
            Some(false) => "Microfone do PC ligado",
            None => "Sem microfone",
        };
        let glyph = if muted { '\u{EC54}' } else { '\u{E720}' };
        p.pill(22, "ov.mic", mic, Some(glyph), row(y, 52.0), muted, self.on(Ctl::Mic), 15.0 * s);
        self.reg(p, ctls, Ctl::Mic);

        // A linha de levar o jogo só existe com a tela estendida e uma janela na frente.
        let movable = self.screens.len() > 1 && self.fg.is_some();
        let k = crate::ui::fx::on("ov.mv.on", movable);
        let card = Rect::new(x, card.bottom() + 16.0 * s, w, (214.0 + 76.0 * k) * s);
        let mut y = Self::card(p, s, "ov.scr.cap", "Tela", card);
        self.home_slider(p, s, "ov.bri", "Brilho", Ctl::Brightness, self.brightness, [bx, y, iw], ctls);
        y += 94.0 * s;
        let row = |y: f32, h: f32| Rect::new(bx, y, iw, h * s);
        p.cap(21, "ov.pj.c", "Projetar (Win+P)", bx, y - 14.0 * s);
        y += 8.0 * s;
        self.projection_row(p, s, row(y, 48.0), ctls);
        if k > 0.01 {
            y += 76.0 * s * k;
            self.move_row(p, s, Rect::new(bx, y, iw, 48.0 * s), k, movable, ctls);
        }
    }

    /// Um botão por tela, com a atual marcada, para levar a janela da frente.
    fn move_row(&self, p: &mut Painter, s: f32, r: Rect, k: f32, live: bool, ctls: &mut Vec<Ctl>) {
        let Some(hwnd) = self.fg.as_ref().map(|f| f.hwnd) else { return };
        let here = monitors::of_window(hwnd);
        let what = if self.playing() { "Levar o jogo para" } else { "Levar a janela para" };
        let base = p.opacity;
        p.set_opacity(base * k);
        p.cap(21, "ov.mv.c", what, r.x, r.y - 22.0 * s);
        let gap = 8.0 * s;
        let n = self.screens.len().min(4);
        let bw = (r.w - gap * (n as f32 - 1.0)) / n as f32;
        for (i, screen) in self.screens.iter().take(n).enumerate() {
            let b = Rect::new(r.x + i as f32 * (bw + gap), r.y, bw, r.h);
            p.pill(22, &format!("ov.mv.{i}"), &screen.label, None, b, screen.handle == here, self.on(Ctl::MoveTo(i)), 14.0 * s);
            if live {
                self.reg(p, ctls, Ctl::MoveTo(i));
            }
        }
        p.set_opacity(base);
    }

    /// Duplicar, Estender e Só TV. Projetando, abrem espaço para o botão de parar, que mostra o
    /// nome quando está sob o mouse ou o foco.
    fn projection_row(&mut self, p: &mut Painter, s: f32, r: Rect, ctls: &mut Vec<Ctl>) {
        let gap = 8.0 * s;
        let on = self.projecting;
        let k = crate::ui::fx::on("ov.pj.on", on);
        let open = crate::ui::fx::on("ov.pj.name", on && (self.on(Ctl::Project(0)) || self.under(Rect::new(r.x, r.y, r.h, r.h))));
        let label = "Parar projeção";
        let st = Txt::new(14.0 * s, 700, TEXT);
        let (tw, th) = p.measure("ov.pj.t", label, st);
        let stop = (r.h + open * (tw + 14.0 * s)) * k;
        if k > 0.01 {
            let b = Rect::new(r.x, r.y, stop.max(1.0), r.h);
            let lit = crate::ui::fx::on("ov.pj.f", on && self.on(Ctl::Project(0)));
            let fade = |c: [f32; 4]| [c[0], c[1], c[2], c[3] * k];
            p.panel(22, b, r.h * 0.5, fade(crate::ui::fx::mix(white(0.09), white(1.0), lit)), 1.0 * s, white(0.14 * k));
            let ink = crate::ui::fx::mix(TEXT, BLACK, lit);
            p.icon(23, "ov.pj.x", ic::CLOSE, 16.0 * s, fade(ink), b.x + (r.h * k).min(b.w) * 0.5, b.y + b.h * 0.5);
            // O nome entra quando o botão já tem largura para ele.
            let room = ((b.w - r.h) / (tw + 14.0 * s)).clamp(0.0, 1.0);
            if open > 0.01 && room > 0.4 {
                let a = (room - 0.4) / 0.6;
                p.text(23, "ov.pj.t", label, Txt::new(14.0 * s, 700, [ink[0], ink[1], ink[2], ink[3] * a * k]), b.x + r.h - 4.0 * s, b.y + (b.h - th) * 0.5);
            }
            if on {
                if self.on(Ctl::Project(0)) {
                    crate::ui::fx::mark_focus(b);
                }
                p.last = Some(b);
                self.reg(p, ctls, Ctl::Project(0));
            }
        }
        let left = stop + gap * k;
        let bw = (r.w - left - gap * 2.0) / 3.0;
        for (i, (name, _)) in PROJECTIONS.iter().enumerate().skip(1) {
            let b = Rect::new(r.x + left + (i - 1) as f32 * (bw + gap), r.y, bw, r.h);
            p.pill(22, &format!("ov.pj.{i}"), name, None, b, false, self.on(Ctl::Project(i)), 14.0 * s);
            self.reg(p, ctls, Ctl::Project(i));
        }
    }

    /// Rótulo, valor e deslizador de uma linha.
    fn home_slider(&self, p: &mut Painter, s: f32, slot: &str, label: &str, c: Ctl, v: Option<f32>, [x, y, w]: [f32; 3], ctls: &mut Vec<Ctl>) {
        p.text(21, &format!("{slot}.t"), label, Txt::new(14.0 * s, 600, TEXT2), x, y);
        let none = if c == Ctl::Brightness { "indisponível" } else { "sem som" };
        let val = v.map_or(none.to_string(), |v| format!("{}%", (v * 100.0).round()));
        p.text(21, &format!("{slot}.v"), &val, Txt::new(14.0 * s, 600, TEXT).align(Align::End), x + w, y);
        let bar = Rect::new(x, y + 24.0 * s, w, 44.0 * s);
        let icon = if c == Ctl::Brightness { knob::Icon::Sun } else { knob::Icon::Sound };
        knob::slider(p, 21, slot, bar, v.unwrap_or(0.0), self.under(bar), icon, 1.0);
        if self.on(c) {
            p.focus_ring(24, bar, bar.h * 0.5);
        }
        p.last = Some(bar);
        self.reg(p, ctls, c);
    }

    /// Coluna da direita: conexões, controle, energia e os números do PC.
    fn draw_home_system(&mut self, p: &mut Painter, s: f32, x: f32, mut top: f32, w: f32, ctls: &mut Vec<Ctl>) {
        let (bx, iw) = (x + 20.0 * s, w - 40.0 * s);
        // Conexões (só o que o aparelho tem): o botão liga e desliga, a seta abre a lista.
        let radios = [(Ctl::Wifi, RadioWhich::Wifi, "Wi-Fi", self.radios.wifi, '\u{E701}'), (Ctl::Bluetooth, RadioWhich::Bluetooth, "Bluetooth", self.radios.bluetooth, '\u{E702}')];
        let n = radios.iter().filter(|r| r.3.is_some()).count();
        if n > 0 {
            let card = Rect::new(x, top, w, (46.0 + n as f32 * 66.0 + 6.0) * s);
            let mut y = Self::card(p, s, "ov.net.cap", "Conexões", card);
            for (i, (c, which, label, on, glyph)) in radios.into_iter().enumerate() {
                let Some(on) = on else { continue };
                let state = if c == Ctl::Wifi && self.confirm == Some(c) {
                    "Desligar mesmo?".to_string()
                } else if self.radios_set.is_some() && self.radios_want == Some(which) {
                    format!("{label} · {}", if on { "ligando…" } else { "desligando…" })
                } else {
                    format!("{label} · {}", if on { "ligado" } else { "desligado" })
                };
                let b = Rect::new(bx, y, iw, 58.0 * s);
                let arrow = self.on(Ctl::NetList(which));
                let lit = on || self.on(c) || arrow;
                let drawn = p.pill(22, &format!("ov.net.{i}"), &state, Some(glyph), b, on, self.on(c) || arrow, 15.0 * s);
                self.reg(p, ctls, c);
                // A seta é um botão dentro do botão: só o pedaço dela escurece, vindo da borda.
                let more = Rect::new(b.right() - 60.0 * s, y, 60.0 * s, 58.0 * s);
                let h = crate::ui::fx::on(("ov.net.more", i), arrow);
                p.arrow_shade(23, drawn, drawn.h.min(56.0 * s) * 0.5, Rect::new(more.x, drawn.y, drawn.right() - more.x, drawn.h), h);
                let ink = crate::ui::fx::mix(TEXT, BLACK, crate::ui::fx::on(("ov.net.ink", i), lit));
                p.icon(25, &format!("ov.net.{i}.m"), '\u{E76C}', 16.0 * s, ink, more.x + more.w * 0.5, more.y + more.h * 0.5);
                p.last = Some(more);
                self.reg(p, ctls, Ctl::NetList(which));
                y += 66.0 * s;
            }
            top = card.bottom() + 16.0 * s;
        }

        let row = |y: f32, h: f32| Rect::new(bx, y, iw, h * s);
        let card = Rect::new(x, top, w, 118.0 * s);
        let cap = if crate::mouse_driver::installed() { "Sem largar o controle" } else { "Mouse USB em Configurações › Controles" };
        let y = Self::card(p, s, "ov.in.c", cap, card);
        self.button_row(p, s, "ov.in", row(y, 56.0), &[(Ctl::Keyboard, "Teclado", Some(ic::KEYBOARD)), (Ctl::Mouse, "Modo mouse", Some('\u{E962}'))], None, ctls);
        top = card.bottom() + 16.0 * s;

        let card = Rect::new(x, top, w, 114.0 * s);
        let y = Self::card(p, s, "ov.pwr.c", "Energia do PC", card);
        let restart = if self.confirm == Some(Ctl::Restart) { "Confirmar" } else { "Reiniciar" };
        let off = if self.confirm == Some(Ctl::Shutdown) { "Confirmar" } else { "Desligar" };
        self.button_row(p, s, "ov.pwr", row(y, 52.0), &[(Ctl::Suspend, "Suspender", None), (Ctl::Restart, restart, None), (Ctl::Shutdown, off, None)], None, ctls);
        top = card.bottom() + 16.0 * s;

        let card = Rect::new(x, top, w, 100.0 * s);
        p.glass(20, card, 24.0 * s);
        let st = self.stats;
        let cells = [
            ("FPS", self.frames.map_or("—".into(), |f| format!("{:.0}", f.fps))),
            ("CPU", format!("{:.0}%", st.cpu)),
            ("GPU", st.gpu.map_or("—".into(), |g| format!("{g:.0}%"))),
            ("RAM", format!("{:.1} GB", st.ram_used)),
        ];
        let cw = (card.w - 40.0 * s) / 4.0;
        for (i, (l, v)) in cells.iter().enumerate() {
            let x = card.x + 20.0 * s + i as f32 * cw;
            p.text(21, &format!("ov.st.{i}.l"), l, Txt::new(13.0 * s, 600, TEXT2), x, card.y + 22.0 * s);
            p.text(21, &format!("ov.st.{i}.v"), v, Txt::new(22.0 * s, 700, TEXT), x, card.y + 44.0 * s);
        }
    }


    /// O controle sob este id é um slider (age no toque e no arrasto, sem esperar soltar).
    pub fn is_slider(&self, id: u32) -> bool {
        (id as usize).checked_sub(HOT).and_then(|i| self.ctls.get(i)).is_some_and(|c| c.is_slider())
    }

    /// Mouse/toque num controle (`id` da área, `r` o retângulo, `x` o ponteiro). `act` = clique;
    /// `drag` = botão já apertado (só sliders respondem).
    pub fn click(&mut self, id: u32, r: Rect, x: f32, act: bool, drag: bool) -> Out {
        if !self.open || self.editing_notes {
            return Out::None;
        }
        let Some(&c) = (id as usize).checked_sub(HOT).and_then(|i| self.ctls.get(i)) else { return Out::None };
        if drag && !c.is_slider() {
            return Out::None;
        }
        // Aba não toma o foco: o conteúdo é quem fica com ele.
        if !matches!(c, Ctl::Tab(_)) {
            self.focus_on(c);
        }
        if matches!(c, Ctl::CodeKey(_)) && act {
            self.code.key = None;
        }
        if !act {
            return Out::None;
        }
        if c.is_slider() {
            // O valor nasce no centro da ponta redonda, como no painel rápido.
            let v = ((x - r.x - r.h * 0.5) / (r.w - r.h).max(1.0)).clamp(0.0, 1.0);
            let cur = match c {
                Ctl::GameVol => self.game_vol.unwrap_or(1.0),
                Ctl::SysVol => self.sys_vol,
                Ctl::Brightness => self.brightness.unwrap_or(0.0),
                _ => self.settings.night_warmth,
            };
            self.adjust(c, v - cur);
            return Out::None;
        }
        self.activate(c)
    }

    fn on(&self, c: Ctl) -> bool {
        self.focus == Some(c)
    }

    /// Campo do código que o celular mostra.
    fn draw_cast(&mut self, p: &mut Painter, s: f32, m: Rect, ctls: &mut Vec<Ctl>) {
        let w = (600.0 * s).min(m.w);
        let iw = w - 56.0 * s;
        let card = Rect::new(m.x, m.y, w, CodeBox::height(s, iw) + 132.0 * s);
        p.glass(20, card, 28.0 * s);
        let x = card.x + 28.0 * s;
        p.text(21, "ov.cc.t", "Código do celular", Txt::new(26.0 * s, 700, TEXT), x, card.y + 24.0 * s);
        p.text(21, "ov.cc.d", "No celular, abra o PrismHub e toque no card do jogo.", Txt::new(15.0 * s, 500, TEXT2), x, card.y + 62.0 * s);
        let air = self.air.clone();
        for (r, c) in self.code.draw(p, 22, s, (x, card.y + 106.0 * s), iw, &air) {
            p.last = Some(r);
            self.reg(p, ctls, Ctl::CodeKey(c));
        }
    }

    /// Barra de pesquisa ao lado do painel: campo, resultados (ou sugestões) e, no controle, o
    /// teclado. Fica no alto da tela.
    fn draw_apps(&mut self, p: &mut Painter, s: f32, m: Rect, ctls: &mut Vec<Ctl>) {
        let rh = 54.0 * s;
        let w = m.w;
        let results = self.hits.len().clamp(1, APP_ROWS) as f32 * rh;
        let card = Rect::new(m.x, m.y, w, 118.0 * s + results);
        self.search_card = card;
        p.glass(20, card, 28.0 * s);

        let kb = 56.0 * s;
        let f = Rect::new(card.x + 16.0 * s, card.y + 16.0 * s, card.w - 44.0 * s - kb, 56.0 * s);
        p.panel(21, f, 28.0 * s, white(0.08), 1.0 * s, white(0.35));
        p.icon(22, "ov.ap.lens", ic::SEARCH, 19.0 * s, TEXT2, f.x + 28.0 * s, f.y + f.h * 0.5);
        let (t, c) = if self.query.is_empty() { ("Pesquisar apps", TEXT3) } else { (self.query.text.as_str(), TEXT) };
        let t = ellipsize(t, 36);
        let st = Txt::new(19.0 * s, 500, c);
        p.mid(23, "ov.ap.q", &t, st, f.x + 54.0 * s, f.y + f.h * 0.5);
        if !self.query.is_empty() {
            let (tw, _) = p.measure("ov.ap.q", &t, st);
            p.rect(23, Rect::new(f.x + 56.0 * s + tw, f.y + 17.0 * s, 2.0 * s, 22.0 * s), 1.0 * s, white(0.9));
        }
        let r = Rect::new(f.right() + 12.0 * s, f.y, kb, 56.0 * s);
        p.pill(22, "ov.ap.kb", "", Some(ic::KEYBOARD), r, self.keys_open, self.on(Ctl::AppsKeyboard), 17.0 * s);
        self.reg(p, ctls, Ctl::AppsKeyboard);
        crate::ui::tip::offer("ov.ap.kb", self.on(Ctl::AppsKeyboard), [r.x, r.y, r.w, r.h], "Teclado de tela");

        let cap = match self.hits.len() {
            _ if self.query.is_empty() => "Sugeridos".to_string(),
            n if n > APP_ROWS => format!("Resultados ({n})"),
            _ => "Resultados".to_string(),
        };
        p.cap(21, "ov.ap.cap", &cap, card.x + 24.0 * s, f.bottom() + 14.0 * s);
        let mut y = f.bottom() + 36.0 * s;
        let msg = if self.apps.is_empty() { "Procurando os apps…" } else { "Nenhum app com esse nome." };
        if let Some((t, a)) = crate::ui::fx::linger("ov.ap.none", self.hits.is_empty().then_some(msg)) {
            p.text(21, "ov.ap.none", &t, Txt::new(15.0 * s, 500, crate::ui::fx::fade(TEXT2, a)), card.x + 24.0 * s, y + 14.0 * s);
        }
        if self.hits.is_empty() {
            y += rh;
        }
        self.icons_pending = false;
        for (i, &n) in self.hits.iter().enumerate().skip(self.app_top).take(APP_ROWS) {
            let r = Rect::new(card.x + 12.0 * s, y, card.w - 24.0 * s, rh - 4.0 * s);
            let on = self.app_sel == i;
            let focus = self.on(Ctl::App(i));
            let lit = crate::ui::fx::on(("ov.ap.f", i), focus);
            let rest = if on { 0.13 } else { 0.0 };
            p.rect(21, r, 16.0 * s, white(rest + (1.0 - rest) * lit));
            if focus {
                crate::ui::fx::mark_focus(r);
            }
            let ir = Rect::new(r.x + 12.0 * s, r.y + (r.h - 32.0 * s) * 0.5, 32.0 * s, 32.0 * s);
            let app = &self.apps[n];
            if !app.icon.as_ref().is_some_and(|path| p.image_cover(23, path, ir, 0.0, 1.0)) {
                self.icons_pending |= app.icon.is_some();
                p.icon(23, &format!("ov.ap.{i}.i"), ic::APP, 20.0 * s, TEXT2, ir.x + ir.w * 0.5, ir.y + ir.h * 0.5);
            }
            p.mid(23, &format!("ov.ap.{i}.t"), &ellipsize(&app.name, 44), Txt::new(17.0 * s, 600, crate::ui::fx::mix(TEXT, BLACK, lit)), r.x + 58.0 * s, r.y + r.h * 0.5);
            let open = crate::ui::fx::on(("ov.ap.open", i), on);
            if open > 0.01 {
                let ink = crate::ui::fx::fade(crate::ui::fx::mix(TEXT2, gray(0.0, 0.7), lit), open);
                p.mid(23, &format!("ov.ap.{i}.o"), "Abrir", Txt::new(13.0 * s, 600, ink).align(Align::End), r.right() - 16.0 * s, r.y + r.h * 0.5);
            }
            p.last = Some(r);
            self.reg(p, ctls, Ctl::App(i));
            y += rh;
        }
    }

    /// Apps abertos: grade que rola na vertical, sempre com o card em foco à mostra.
    fn draw_tasks(&mut self, p: &mut Painter, s: f32, m: Rect, ctls: &mut Vec<Ctl>) {
        let top = Self::heading(p, s, "ov.tk.h", "Abertos agora", m);
        let gap = 16.0 * s;
        let cols = (((m.w + gap) / (300.0 * s + gap)) as usize).max(1);
        let cw = ((m.w - gap * (cols as f32 - 1.0)) / cols as f32).min(420.0 * s);
        let ch = (cw - 20.0 * s) * 9.0 / 16.0 + 82.0 * s;
        let n = self.tasks.len();
        let card = Rect::new(m.x, top, (600.0 * s).min(m.w), 96.0 * s);
        if let Some((t, a)) = crate::ui::fx::linger("ov.tk.none", (n == 0).then_some("Nenhum outro app aberto.")) {
            p.text(21, "ov.tk.none", &t, Txt::new(16.0 * s, 500, crate::ui::fx::fade(TEXT2, a)), card.x + 24.0 * s, card.y + 36.0 * s);
        }
        if n == 0 {
            p.glass(20, card, 24.0 * s);
            return;
        }
        let vis = (((m.bottom() - top + gap) / (ch + gap)) as usize).max(1);
        let rows = n.div_ceil(cols);
        let row = self.task_sel.min(n - 1) / cols;
        let first = self.task_scroll.target.round().max(0.0) as usize;
        let first = first.clamp((row + 1).saturating_sub(vis), row).min(rows.saturating_sub(vis));
        self.task_scroll.set_target(first as f32);
        let scroll = self.task_scroll.value;
        let alpha = self.alpha() * self.turn.value.clamp(0.0, 1.0);
        for i in 0..n {
            let r = Rect::new(m.x + (i % cols) as f32 * (cw + gap), top + ((i / cols) as f32 - scroll) * (ch + gap), cw, ch);
            let out = (top - r.y).max(r.bottom() - m.bottom()).max(0.0) / ch;
            let fade = (1.0 - out * 3.0).clamp(0.0, 1.0);
            let x = Rect::new(r.right() - 50.0 * s, r.bottom() - 62.0 * s, 38.0 * s, 38.0 * s);
            if fade <= 0.9 {
                // Fora da tela continua alcançável pelas setas (a grade rola até ele).
                self.reg_at(p, ctls, Ctl::Task(i), r, false);
                self.reg_at(p, ctls, Ctl::TaskClose(i), x, false);
            }
            if fade <= 0.0 {
                continue;
            }
            p.set_opacity(alpha * fade);
            let t = &self.tasks[i];
            let on = self.on(Ctl::Task(i));
            let lit = crate::ui::fx::on(("ov.tk.f", t.hwnd), on);
            let closing = self.closing_tasks.iter().any(|c| c.0 == t.hwnd);
            p.glass(20, r, 22.0 * s);
            p.rect(21, r, 22.0 * s, white(lit));
            if on {
                crate::ui::fx::mark_focus(r);
            }
            // Miniatura inteira, sem cortar, num fundo escuro.
            let v = Rect::new(r.x + 10.0 * s, r.y + 10.0 * s, r.w - 20.0 * s, (r.w - 20.0 * s) * 9.0 / 16.0);
            p.rect(22, v, 14.0 * s, gray(0.0, 0.35));
            let icon = self.task_icons.get(&t.hwnd);
            if let Some(&(id, tw, th)) = self.thumbs.get(&t.hwnd) {
                let k = (v.w / tw as f32).min(v.h / th as f32);
                let (w, h) = (tw as f32 * k, th as f32 * k);
                p.texture(23, id, Rect::new(v.x + (v.w - w) * 0.5, v.y + (v.h - h) * 0.5, w, h), [0.0, 0.0, 1.0, 1.0], 10.0 * s, [1.0; 4]);
            } else {
                let c = Rect::new(v.x + v.w * 0.5 - 28.0 * s, v.y + v.h * 0.5 - 28.0 * s, 56.0 * s, 56.0 * s);
                if !icon.is_some_and(|path| p.image_cover(23, path, c, 0.0, 1.0)) {
                    p.icon(23, &format!("ov.tk.{i}.big"), ic::APP, 36.0 * s, TEXT2, v.x + v.w * 0.5, v.y + v.h * 0.5);
                }
            }
            let y = v.bottom() + 12.0 * s;
            let ir = Rect::new(r.x + 14.0 * s, y + 6.0 * s, 28.0 * s, 28.0 * s);
            if !icon.is_some_and(|path| p.image_cover(23, path, ir, 0.0, 1.0)) {
                p.icon(23, &format!("ov.tk.{i}.i"), ic::APP, 18.0 * s, TEXT2, ir.x + ir.w * 0.5, ir.y + ir.h * 0.5);
            }
            let chars = ((r.w - 116.0 * s) / (8.5 * s)).max(8.0) as usize;
            let fg = crate::ui::fx::mix(TEXT, BLACK, lit);
            let fg2 = crate::ui::fx::mix(TEXT2, gray(0.0, 0.7), lit);
            p.text(23, &format!("ov.tk.{i}.t"), &ellipsize(&t.name, chars), Txt::new(16.0 * s, 700, fg), r.x + 52.0 * s, y);
            let sub = if closing { "Fechando…" } else { t.title.as_str() };
            p.text(23, &format!("ov.tk.{i}.s"), &ellipsize(sub, chars + 4), Txt::new(12.0 * s, 500, fg2), r.x + 52.0 * s, y + 24.0 * s);
            if fade > 0.9 {
                self.reg_at(p, ctls, Ctl::Task(i), r, true);
            }
            let cf = self.on(Ctl::TaskClose(i));
            p.rect(24, x, 19.0 * s, if cf { white(1.0) } else { crate::ui::fx::mix(white(0.12), gray(0.0, 0.14), lit) });
            if cf {
                crate::ui::fx::mark_focus(x);
            }
            p.icon(25, &format!("ov.tk.{i}.x"), ic::CLOSE, 13.0 * s, if cf { BLACK } else { fg }, x.x + x.w * 0.5, x.y + x.h * 0.5);
            crate::ui::tip::offer(("ov.tk.x", i), cf, [x.x, x.y, x.w, x.h], "Fechar app");
            if fade > 0.9 {
                self.reg_at(p, ctls, Ctl::TaskClose(i), x, true);
            }
        }
        p.set_opacity(alpha);
    }

    fn heading(p: &mut Painter, s: f32, slot: &str, t: &str, r: Rect) -> f32 {
        p.text(20, slot, t, Txt::new(36.0 * s, 700, TEXT), r.x + 4.0 * s, r.y);
        r.y + 64.0 * s
    }

    fn card(p: &mut Painter, s: f32, slot: &str, cap: &str, r: Rect) -> f32 {
        p.glass(20, r, 24.0 * s);
        p.cap(21, slot, cap, r.x + 20.0 * s, r.y + 18.0 * s);
        r.y + 46.0 * s
    }

    fn draw_game(&mut self, p: &mut Painter, s: f32, m: Rect, ctls: &mut Vec<Ctl>) {
        let mut y = Self::heading(p, s, "ov.h", "Jogo", m);
        if self.game.is_none() {
            let card = Rect::new(m.x, y, m.w, 96.0 * s);
            let iy = Self::card(p, s, "ov.no.cap", "Nenhum jogo reconhecido", card);
            p.text(21, "ov.no.t", "Notas e guia aparecem com um jogo da sua biblioteca na frente.", Txt::new(15.0 * s, 500, TEXT2), card.x + 20.0 * s, iy + 8.0 * s);
            y = card.bottom() + 16.0 * s;
        }

        // Painel do emulador ou notas e guia.
        if let Some(e) = self.emu {
            let card = Rect::new(m.x, y, m.w, 210.0 * s);
            let mut iy = Self::card(p, s, "ov.emu.cap", &format!("Emulador · {}", e.name), card);
            let sw = 96.0 * s;
            for n in 1..=4u8 {
                let r = Rect::new(card.x + 20.0 * s + (n - 1) as f32 * (sw + 10.0 * s), iy, sw, 44.0 * s);
                p.choice(22, &format!("ov.slot.{n}"), &format!("Slot {n}"), None, r, self.slot == n, self.on(Ctl::Slot(n)), 15.0 * s);
                self.reg(p, ctls, Ctl::Slot(n));
            }
            iy += 60.0 * s;
            let acts: Vec<(Ctl, &str, char)> = [
                Some((Ctl::SaveState, "Salvar estado", ic::SAVE)),
                Some((Ctl::LoadState, "Carregar", ic::BACK)),
                e.fast.map(|_| (Ctl::Fast, "Avançar 2×", ic::FAST)),
                e.disc.map(|_| (Ctl::Disc, "Trocar disco", ic::DISC)),
            ]
            .into_iter()
            .flatten()
            .collect();
            let bw = (card.w - 40.0 * s - 10.0 * s * (acts.len() as f32 - 1.0)) / acts.len() as f32;
            for (i, (c, l, g)) in acts.into_iter().enumerate() {
                let r = Rect::new(card.x + 20.0 * s + i as f32 * (bw + 10.0 * s), iy, bw, 52.0 * s);
                p.pill(22, &format!("ov.ea.{i}"), l, Some(g), r, false, self.on(c), 15.0 * s);
                self.reg(p, ctls, c);
            }
            p.text(21, "ov.emu.note", "Usa os atalhos padrão do emulador. Se você mudou os atalhos lá, mude de volta para estes funcionarem.", Txt::new(12.0 * s, 500, TEXT3).wrap(card.w - 40.0 * s), card.x + 20.0 * s, iy + 64.0 * s);
            y = card.bottom() + 16.0 * s;
        }
        if self.game.is_some() {
            let card = Rect::new(m.x, y, m.w, (m.bottom() - y).clamp(120.0 * s, 300.0 * s));
            let iy = Self::card(p, s, "ov.notes.cap", "Notas e guia", card);
            let f = Rect::new(card.x + 20.0 * s, iy, card.w - 40.0 * s, card.bottom() - iy - 80.0 * s);
            let focus = self.on(Ctl::Notes);
            p.panel(21, f, 14.0 * s, white(0.05), 1.0 * s, white(if self.editing_notes { 0.5 } else { 0.12 }));
            if focus {
                p.focus_ring(22, f, 14.0 * s);
            }
            let empty = format!("Onde parei, senhas, a próxima missão… ({} para escrever)", prism_ui::input::hint(NavAction::Confirm));
        let (t, c) = if self.notes.is_empty() { (empty.as_str(), TEXT3) } else { (self.notes.text.as_str(), TEXT) };
            let t = t.to_string();
            p.text(23, "ov.notes", &t, Txt::new(15.0 * s, 500, c).wrap(f.w - 28.0 * s), f.x + 14.0 * s, f.y + 12.0 * s);
            p.last = Some(f);
            self.reg(p, ctls, Ctl::Notes);
            p.pill(21, "ov.guide", "Abrir guia na web", Some(ic::GLOBE), Rect::new(card.x + 20.0 * s, card.bottom() - 66.0 * s, 240.0 * s, 48.0 * s), false, self.on(Ctl::Guide), 15.0 * s);
            self.reg(p, ctls, Ctl::Guide);
        }
    }

    fn draw_perf(&mut self, p: &mut Painter, s: f32, m: Rect, ctls: &mut Vec<Ctl>) {
        let mut y = Self::heading(p, s, "ov.h", "Desempenho", m);
        let id = self.game.as_ref().map(|g| g.id.clone());
        let row = |p: &mut Painter, this: &Self, ctls: &mut Vec<Ctl>, cap: &str, slot: &str, y: f32, items: &[(Ctl, &str)], cur: Ctl, note: &str| -> f32 {
            let card = Rect::new(m.x, y, m.w, if note.is_empty() { 132.0 } else { 160.0 } * s);
            let iy = Self::card(p, s, &format!("{slot}.cap"), cap, card);
            let bw = (card.w - 40.0 * s - 10.0 * s * (items.len() as f32 - 1.0)) / items.len() as f32;
            for (i, (c, l)) in items.iter().enumerate() {
                let r = Rect::new(card.x + 20.0 * s + i as f32 * (bw + 10.0 * s), iy, bw, 52.0 * s);
                p.choice(22, &format!("{slot}.{i}"), l, None, r, *c == cur, this.on(*c), 16.0 * s);
                this.reg(p, ctls, *c);
            }
            if let Some((t, a)) = crate::ui::fx::linger(("ov.note", slot), (!note.is_empty()).then_some(note)) {
                p.text(21, &format!("{slot}.n"), &t, Txt::new(13.0 * s, 500, crate::ui::fx::fade(TEXT3, a)), card.x + 20.0 * s, iy + 66.0 * s);
            }
            card.bottom() + 16.0 * s
        };
        let hud = self.settings.hud_for(id.as_deref());
        y = row(p, self, ctls, "HUD durante o jogo", "ov.hud", y, &[(Ctl::HudMode(Hud::Off), "Desligado"), (Ctl::HudMode(Hud::Fps), "FPS"), (Ctl::HudMode(Hud::Basic), "Básico"), (Ctl::HudMode(Hud::Full), "Completo")], Ctl::HudMode(hud), "Básico: FPS, frametime, CPU e GPU. Completo: com o pior quadro, RAM e relógio.");
        let pw = self.settings.power_for(id.as_deref());
        y = row(p, self, ctls, "Energia", "ov.pw", y, &[(Ctl::PowerMode(Power::Quiet), "Silencioso"), (Ctl::PowerMode(Power::Balanced), "Equilibrado"), (Ctl::PowerMode(Power::Turbo), "Turbo")], Ctl::PowerMode(pw), "No PC de mesa o perfil troca o plano de energia do Windows.");
        if self.game.is_some() {
            let card = Rect::new(m.x, y, m.w, 88.0 * s);
            p.glass(20, card, 24.0 * s);
            p.text(21, "ov.pg.t", "Salvar só para este jogo", Txt::new(18.0 * s, 600, TEXT), card.x + 20.0 * s, card.y + 18.0 * s);
            p.text(21, "ov.pg.d", "HUD e energia voltam a estes valores quando ele abrir", Txt::new(13.0 * s, 500, TEXT2), card.x + 20.0 * s, card.y + 48.0 * s);
            p.switch(21, card.right() - 84.0 * s, card.y + 28.0 * s, self.per_game_on(), self.on(Ctl::PerGame));
            self.reg(p, ctls, Ctl::PerGame);
            y = card.bottom() + 16.0 * s;
        }
        // Números ao vivo.
        let card = Rect::new(m.x, y, m.w, 120.0 * s);
        let iy = Self::card(p, s, "ov.live.cap", "Agora", card);
        let st = self.stats;
        let fr = self.frames;
        let fps_txt = match (fr, &self.fps.error) {
            (Some(f), _) => format!("{:.0} · {:.1} ms", f.fps, f.frame_ms),
            (None, Some(_)) => "precisa de admin".into(),
            (None, None) => "—".into(),
        };
        let cells = [
            ("FPS", fps_txt),
            ("CPU", format!("{:.0}%", st.cpu)),
            ("GPU", st.gpu.map_or("—".into(), |g| format!("{g:.0}%"))),
            ("RAM", format!("{:.1}/{:.0} GB", st.ram_used, st.ram_total)),
        ];
        let cw = (card.w - 40.0 * s) / 4.0;
        for (i, (l, v)) in cells.iter().enumerate() {
            let x = card.x + 20.0 * s + i as f32 * cw;
            p.text(21, &format!("ov.live.{i}.l"), l, Txt::new(13.0 * s, 600, TEXT2), x, iy);
            p.text(21, &format!("ov.live.{i}.v"), v, Txt::new(24.0 * s, 700, TEXT), x, iy + 20.0 * s);
        }
    }

    fn draw_pad(&mut self, p: &mut Painter, s: f32, m: Rect, ctls: &mut Vec<Ctl>) {
        let mut y = Self::heading(p, s, "ov.h", "Controle", m);
        let about = match (&self.game, self.online) {
            (Some(_), true) => "Só para este jogo · parado por muito tempo, um jogo online perde a conexão",
            (Some(_), false) => "Só para este jogo · desligado, o controle mexe nele e na sobreposição",
            (None, _) => "Para todos os jogos · desligado, o controle mexe no jogo e na sobreposição",
        };
        let pause = pause::available().then(|| (Ctl::PauseGame, "Pausar o jogo com a sobreposição aberta", about, self.pause_on()));
        for (c, t, d, on) in pause.into_iter().chain([
            (Ctl::SwapAb, "Trocar A e B no PrismHub", "Para quem joga com o layout da Nintendo", self.settings.swap_ab),
            (Ctl::Vibration, "Vibração no PrismHub", "Toque leve ao mover o foco e abrir a sobreposição", self.settings.vibration),
        ]) {
            let card = Rect::new(m.x, y, m.w, 88.0 * s);
            p.glass(20, card, 24.0 * s);
            p.text(21, &format!("ov.pad.{t}.t"), t, Txt::new(18.0 * s, 600, TEXT), card.x + 20.0 * s, card.y + 18.0 * s);
            p.text(21, &format!("ov.pad.{t}.d"), d, Txt::new(13.0 * s, 500, TEXT2), card.x + 20.0 * s, card.y + 48.0 * s);
            p.switch(21, card.right() - 84.0 * s, card.y + 28.0 * s, on, self.on(c));
            self.reg(p, ctls, c);
            y = card.bottom() + 16.0 * s;
        }
        // Atalhos do controle durante o jogo.
        let n = self.settings.shortcuts.len();
        let add = n < MAX_SHORTCUTS;
        let card = Rect::new(m.x, y, m.w, (46.0 + n as f32 * 54.0 + if add { 62.0 } else { 0.0 } + 34.0) * s);
        let mut iy = Self::card(p, s, "ov.sc.cap", "Atalhos do controle · viram teclas no jogo", card);
        for i in 0..n {
            let (combo, key) = (self.settings.shortcuts[i].combo(), self.settings.shortcuts[i].key_name());
            p.text(21, &format!("ov.sc.{i}.b"), &combo, Txt::new(17.0 * s, 700, TEXT), card.x + 20.0 * s, iy + 10.0 * s);
            let r = Rect::new(card.x + 240.0 * s, iy, 220.0 * s, 44.0 * s);
            p.pill(22, &format!("ov.sc.{i}.k"), &format!("‹  {key}  ›"), None, r, false, self.on(Ctl::ShortcutKey(i)), 15.0 * s);
            self.reg(p, ctls, Ctl::ShortcutKey(i));
            let r = Rect::new(card.right() - 160.0 * s, iy, 140.0 * s, 44.0 * s);
            p.pill(22, &format!("ov.sc.{i}.d"), "Remover", None, r, false, self.on(Ctl::ShortcutDel(i)), 14.0 * s);
            self.reg(p, ctls, Ctl::ShortcutDel(i));
            iy += 54.0 * s;
        }
        if add {
            let cancel = format!("Aperte o botão no controle… ({} cancela)", prism_ui::input::hint(NavAction::Back));
            let label = if self.capture.is_some() { cancel.as_str() } else { "Novo atalho" };
            let r = Rect::new(card.x + 20.0 * s, iy, card.w - 40.0 * s, 48.0 * s);
            p.pill(22, "ov.sc.add", label, Some(ic::PAD), r, self.capture.is_some(), self.on(Ctl::ShortcutAdd), 15.0 * s);
            self.reg(p, ctls, Ctl::ShortcutAdd);
            iy += 62.0 * s;
        }
        p.text(21, "ov.sc.note", "Valem com um jogo da biblioteca na frente. O jogo também continua vendo o botão.", Txt::new(12.0 * s, 500, TEXT3), card.x + 20.0 * s, iy);

    }

    fn draw_system(&mut self, p: &mut Painter, s: f32, m: Rect, ctls: &mut Vec<Ctl>) {
        let mut y = Self::heading(p, s, "ov.h2", "Sistema", m);
        // Conforto.
        // Cresce para o ajuste de calor só quando a luz noturna está ligada.
        let card = Rect::new(m.x, y, m.w, if self.settings.night_light { 224.0 } else { 172.0 } * s);
        let mut iy = Self::card(p, s, "ov.cf.cap", "Conforto", card);
        let sess = self.session().map_or("—".into(), fmt_dur);
        let br = match self.settings.break_minutes {
            0 => "sem lembrete".to_string(),
            m => format!("lembrar de pausar a cada {}", fmt_dur(Duration::from_secs(m as u64 * 60))),
        };
        p.text(21, "ov.cf.s", &format!("Sessão: {sess}"), Txt::new(18.0 * s, 600, TEXT), card.x + 20.0 * s, iy);
        let r = Rect::new(card.right() - 320.0 * s, iy - 8.0 * s, 300.0 * s, 44.0 * s);
        p.pill(21, "ov.cf.b", &br, Some(ic::CLOCK), r, false, self.on(Ctl::BreakReminder), 14.0 * s);
        self.reg(p, ctls, Ctl::BreakReminder);
        iy += 56.0 * s;
        p.text(21, "ov.nl.t", "Luz noturna", Txt::new(18.0 * s, 600, TEXT), card.x + 20.0 * s, iy);
        p.text(21, "ov.nl.d", "Deixa a tela mais quente à noite", Txt::new(13.0 * s, 500, TEXT2), card.x + 20.0 * s, iy + 28.0 * s);
        p.switch(21, card.right() - 84.0 * s, iy + 6.0 * s, self.settings.night_light, self.on(Ctl::Night));
        self.reg(p, ctls, Ctl::Night);
        iy += 64.0 * s;
        if self.settings.night_light {
            p.text(21, "ov.nl.w", "Calor", Txt::new(15.0 * s, 600, TEXT2), card.x + 20.0 * s, iy);
            p.slider(21, Rect::new(card.x + 120.0 * s, iy - 6.0 * s, card.w - 140.0 * s, 30.0 * s), self.settings.night_warmth, self.on(Ctl::Warmth));
            self.reg(p, ctls, Ctl::Warmth);
        }
        y = card.bottom() + 16.0 * s;

        // Avisos guardados.
        let card = Rect::new(m.x, y, m.w, (m.bottom() - y).clamp(100.0 * s, 240.0 * s));
        let iy = Self::card(p, s, "ov.av.cap", "Avisos guardados", card);
        if let Some((t, a)) = crate::ui::fx::linger("ov.av.none", self.history.is_empty().then_some("Nenhum aviso nesta sessão.")) {
            p.text(21, "ov.av.none", &t, Txt::new(15.0 * s, 500, crate::ui::fx::fade(TEXT2, a)), card.x + 20.0 * s, iy);
        }
        let max = ((card.bottom() - iy - 10.0 * s) / (30.0 * s)) as usize;
        for (i, h) in self.history.iter().take(max).enumerate() {
            p.text(21, &format!("ov.av.{i}"), h, Txt::new(15.0 * s, 500, TEXT), card.x + 20.0 * s, iy + i as f32 * 30.0 * s);
        }
    }

    /// Caixa do HUD (canto superior direito). `right`/`top` = canto da caixa.
    pub fn draw_hud_box(&mut self, p: &mut Painter, s: f32, right: f32, top: f32, in_overlay: bool) {
        let id = self.game.as_ref().map(|g| g.id.as_str());
        let mode = if in_overlay { Hud::Full } else { self.settings.hud_for(id) };
        if mode == Hud::Off {
            return;
        }
        let st = self.stats;
        let mut parts = Vec::new();
        if mode == Hud::Fps {
            parts.push(self.frames.map_or("— FPS".into(), |f| format!("{:.0} FPS", f.fps)));
        } else if let Some(f) = self.frames {
            parts.push(format!("{:.0} FPS", f.fps));
            parts.push(format!("{:.1} ms", f.frame_ms));
            if mode == Hud::Full {
                parts.push(format!("pior {:.1} ms", f.worst_ms));
            }
        }
        if mode != Hud::Fps {
            parts.push(format!("CPU {:.0}%", st.cpu));
            if let Some(g) = st.gpu {
                parts.push(format!("GPU {g:.0}%"));
            }
        }
        if mode == Hud::Full {
            parts.push(format!("RAM {:.1} GB", st.ram_used));
            parts.push(clock());
        }
        let t = parts.join("   ");
        let st = Txt::new(15.0 * s, 600, TEXT);
        let (tw, th) = p.measure("ov.hud", &t, st);
        let r = Rect::new(right - tw - 32.0 * s, top, tw + 32.0 * s, th + 18.0 * s);
        p.rect(80, r, 12.0 * s, gray(0.0, 0.55));
        p.text(81, "ov.hud", &t, st, r.x + 16.0 * s, r.y + 9.0 * s);
    }

    /// Tamanho da janelinha do HUD (sobreposição fechada).
    pub fn hud_size(&self, s: f32) -> (i32, i32) {
        let w = match self.hud() {
            Hud::Full => 440.0,
            Hud::Fps => 110.0,
            _ => 220.0,
        };
        ((w * s) as i32, (40.0 * s) as i32)
    }

    pub fn monitor_of_game(&self) -> Option<windows::Win32::Foundation::RECT> {
        self.fg.as_ref().filter(|f| sys::window_alive(f.hwnd)).map(|f| sys::monitor_rect(f.hwnd))
    }
}

fn fmt_dur(d: Duration) -> String {
    let m = d.as_secs() / 60;
    if m < 60 {
        format!("{m} min")
    } else {
        format!("{} h {:02} min", m / 60, m % 60)
    }
}

fn clock() -> String {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let t = unsafe { GetLocalTime() };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

fn stamp() -> String {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let t = unsafe { GetLocalTime() };
    format!("{:04}-{:02}-{:02}_{:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

fn safe_name(s: &str) -> String {
    s.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect::<String>().trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seta_dos_radios_e_uma_parada() {
        use Direction::{Down, Left, Right, Up};
        let (wifi, bt) = (Ctl::NetList(RadioWhich::Wifi), Ctl::NetList(RadioWhich::Bluetooth));
        let mut o = Overlay::new();
        o.ctls = vec![Ctl::Wifi, wifi, Ctl::Bluetooth, bt];
        *o.rects.borrow_mut() = vec![
            Rect::new(0.0, 0.0, 400.0, 60.0),
            Rect::new(340.0, 0.0, 60.0, 60.0),
            Rect::new(0.0, 70.0, 400.0, 60.0),
            Rect::new(340.0, 70.0, 60.0, 60.0),
        ];
        o.focus = Some(Ctl::Wifi);
        for (d, want) in [(Right, wifi), (Down, bt), (Up, wifi), (Left, Ctl::Wifi), (Down, Ctl::Bluetooth), (Right, bt), (Left, Ctl::Bluetooth), (Up, Ctl::Wifi)] {
            o.step_focus(d);
            assert_eq!(o.focus, Some(want), "{d:?}");
        }
    }
}
