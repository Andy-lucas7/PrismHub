//! Sobreposição durante o jogo (canvas, seção "Sobreposição durante o jogo").
//!
//! É uma janela própria, sempre por cima, no monitor do jogo, aberta pelo botão Guide do controle
//! ou por Ctrl+Shift+H. Não há hook no DirectX: o fundo é o quadro do jogo capturado na hora da
//! abertura, desfocado e escurecido, e cada ação usa o que o Windows oferece (foco da janela,
//! Game Bar para clipes, atalhos do emulador, mixer de volume por app, plano de energia, rampa de
//! gama). FPS e frametime vêm do ETW (eventos de Present do DXGI), sem hook; FSR e filtros,
//! que exigiriam hook, ficam de fora.
//!
//! Layout do canvas (1920×1080): coluna fixa à esquerda (540 px) com jogo, Retomar/Sair,
//! captura, volume/brilho, as 4 seções com resumo e a legenda; à direita, o conteúdo da seção.

pub mod apps;
pub mod fps;
pub mod settings;
pub mod sys;
pub mod tasks;
pub mod win;

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use nivra::compositor::TextureId;
use prism_library::{Game, Launch};
use prism_ui::input::{NavAction, PadButton};
use prism_ui::motion::Spring;
use prism_ui::Direction;

use crate::cast::{Air, Target};
use crate::ui::code::{self, CodeBox};
use crate::ui::paint::*;
use crate::system::radios::{self, RadioWhich, Radios};
use crate::ui::{TextField, Toast};
use settings::{emu_keys, EmuKeys, Hud, OverlaySettings, Power, Shortcut, MAX_SHORTCUTS, SHORTCUT_KEYS};
use sys::{Foreground, Frame, Probe, Stats};

/// Linhas de resultado na pesquisa de apps.
const APP_ROWS: usize = 6;
/// Teclado da pesquisa, para quem está só com o controle.
const KEY_ROWS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjklç", "zxcvbnm \u{8}"];

const SECTIONS: [(&str, char); 4] = [("Jogo", ic::GAME), ("Desempenho", ic::SPEED), ("Controle", ic::PAD), ("Sistema", ic::SETTINGS)];

/// Controles focáveis. A coluna (zona 0) e o conteúdo (zona 1) têm listas próprias.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Ctl {
    Resume,
    Exit,
    Shot,
    Clip,
    Record,
    Keyboard,
    /// Botão que abre o menu de pesquisa de apps.
    Apps,
    AppsKeyboard,
    /// Transmitir para o celular, ou parar.
    Cast,
    /// Tecla do código do celular.
    CodeKey(char),
    App(usize),
    /// Tecla do teclado da pesquisa (`\u{8}` apaga).
    Key(char),
    /// Botão da lista de apps abertos, ao lado do painel.
    Tasks,
    /// Card de um app aberto, e o botão de fechar dele.
    Task(usize),
    TaskClose(usize),
    GameVol,
    Brightness,
    Section(usize),
    // Jogo
    Slot(u8),
    SaveState,
    LoadState,
    Fast,
    Disc,
    Notes,
    Guide,
    OpenHub,
    // Desempenho
    HudMode(Hud),
    PowerMode(Power),
    PerGame,
    // Controle
    SwapAb,
    Vibration,
    ShortcutKey(usize),
    ShortcutDel(usize),
    ShortcutAdd,
    // Sistema
    SysVol,
    Output,
    Wifi,
    Bluetooth,
    Night,
    Warmth,
    BreakReminder,
}

/// Pedidos ao app.
pub enum Out {
    None,
    /// Mostrar o hub.
    ShowHub,
    /// Mostrar o hub deixando o jogo aberto.
    Suspend,
    /// Abrir o teclado virtual sobre este programa (a sobreposição já fechou).
    Keyboard(isize),
}

/// Texturas do fundo: a tela nítida (só importa no fade), o desfoque fraco de trás e o forte dos painéis.
#[derive(Clone, Copy, Default)]
pub struct Backdrop {
    pub sharp: Option<TextureId>,
    pub weak: Option<TextureId>,
    pub strong: Option<TextureId>,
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
    /// Janela que recebe o foco de volta quando o painel terminar de sumir.
    refocus: Option<isize>,
    /// Troca de página ao lado do painel (seção, pesquisa ou código), de 0 a 1.
    turn: Spring,
    turn_key: (usize, bool, bool, bool),
    section: usize,
    zone: usize,
    focus: [usize; 2],
    ctls: [Vec<Ctl>; 2],
    settings: OverlaySettings,
    probe: Probe,
    stats: Stats,
    fps: fps::Fps,
    frames: Option<fps::FrameStats>,
    sampled: Instant,
    game_vol: Option<f32>,
    sys_vol: f32,
    confirm_exit: bool,
    /// Onde cada controle de `ctls` foi desenhado, para o cima/baixo seguir a tela.
    rects: std::cell::RefCell<[Vec<Rect>; 2]>,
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
    /// Menu de pesquisa de apps aberto ao lado do painel.
    apps_open: bool,
    apps: Vec<apps::App>,
    apps_read: Option<std::sync::mpsc::Receiver<Vec<apps::App>>>,
    query: TextField,
    hits: Vec<usize>,
    app_sel: usize,
    /// Teclado da pesquisa à mostra (aberto pelo controle ou pelo botão).
    keys_shown: bool,
    /// Tecla em foco (linha, coluna); `None` = o foco está nos resultados.
    key_at: Option<(usize, usize)>,
    /// A última entrada foi de um controle (o app avisa).
    pub pad: bool,
    /// Lista de apps abertos ao lado do painel.
    tasks_open: bool,
    tasks: Vec<tasks::Task>,
    task_sel: usize,
    /// Cards por coluna (do último desenho).
    task_rows: usize,
    /// Primeira coluna à mostra, deslizando.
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
    closing_tasks: Vec<(isize, Instant)>,
    /// Algum ícone visível ainda está carregando (pede outro quadro).
    icons_pending: bool,
    radios: Radios,
    radios_read: Option<std::sync::mpsc::Receiver<Radios>>,
    radios_set: Option<std::sync::mpsc::Receiver<(Radios, bool)>>,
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
    /// Zona sendo desenhada (0 = coluna da esquerda, 1 = seção): vira o id do clique.
    draw_zone: std::cell::Cell<usize>,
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
            refocus: None,
            turn: Spring::expand(1.0),
            turn_key: (0, false, false, false),
            section: 0,
            zone: 0,
            focus: [0, 0],
            ctls: [Vec::new(), Vec::new()],
            settings,
            probe: Probe::new(),
            stats: Stats::default(),
            fps: fps::Fps::default(),
            frames: None,
            sampled: Instant::now() - Duration::from_secs(5),
            game_vol: None,
            sys_vol: 0.5,
            confirm_exit: false,
            rects: Default::default(),
            slot: 1,
            capture: None,
            outputs: Vec::new(),
            output: 0,
            cast_open: false,
            code: CodeBox::default(),
            air: Air::default(),
            stop_cast: false,
            apps_open: false,
            apps: Vec::new(),
            apps_read: Some(apps::read()),
            query: TextField::new(60),
            hits: Vec::new(),
            app_sel: 0,
            keys_shown: false,
            key_at: None,
            pad: false,
            tasks_open: false,
            tasks: Vec::new(),
            task_sel: 0,
            task_rows: 1,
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
            radios: Radios::default(),
            radios_read: None,
            radios_set: None,
            notes: TextField::new(2000),
            editing_notes: false,
            toast: Toast::default(),
            history: Vec::new(),
            appear: Spring::expand(0.0),
            zoom: 1.0,
            opened_at: Instant::now(),
            break_warned: false,
            games: Vec::new(),
            draw_zone: std::cell::Cell::new(0),
        }
    }

    pub fn set_games(&mut self, games: &[Game]) {
        self.games = games.to_vec();
    }

    /// O hub abriu um jogo: entra nos recentes (para reconhecer o jogo de um emulador).
    pub fn launched(&mut self, g: &Game) {
        self.settings.push_recent(&g.id);
    }

    /// Devolve o foco ao programa de antes (uma vez).
    pub fn give_back(&mut self) {
        if let Some(h) = self.refocus.take() {
            sys::focus_window(h);
        }
    }

    /// Quem assume a tela é outra janela: não devolve o foco.
    pub fn keep_focus(&mut self) {
        self.refocus = None;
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
        crate::ui::focus_hash(&[self.section, self.zone, self.focus[0], self.focus[1], usize::from(self.confirm_exit), usize::from(self.apps_open), self.app_sel, self.key_at.map_or(0, |k| 1 + k.0 * 16 + k.1), usize::from(self.cast_open), self.code.focus_key(), usize::from(self.tasks_open), self.task_sel])
    }

    pub fn wants_text(&self) -> bool {
        self.open && (self.editing_notes || self.apps_open || self.cast_open)
    }

    /// Escrevendo nas notas (a pesquisa e o código têm teclado próprio).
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
        let fg = sys::foreground().filter(|f| !own.contains(&f.hwnd));
        let rect = sys::monitor_rect(fg.as_ref().map_or(own.first().copied().unwrap_or(0), |f| f.hwnd));
        self.shot = sys::capture(rect);
        if fg.as_ref().map(|f| f.pid) != self.fg.as_ref().map(|f| f.pid) {
            // Outro jogo na frente: o lembrete de pausa vale de novo.
            self.break_warned = false;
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
        self.game_vol = self.fg.as_ref().and_then(|f| sys::app_volume(f.pid));
        self.sys_vol = sys::system_volume().unwrap_or(0.5);
        self.open = true;
        self.closing = false;
        self.refocus = None;
        self.section = 0;
        self.zone = 0;
        self.focus = [0, 0];
        self.confirm_exit = false;
        self.editing_notes = false;
        self.capture = None;
        self.apps_open = false;
        self.cast_open = false;
        self.tasks_open = false;
        self.drop_thumbs();
        self.closing_tasks.clear();
        self.tasks = self.other_tasks();
        (self.outputs, self.output) = sys::audio_outputs();
        self.radios_read = Some(radios::read());
        self.appear.snap(0.0);
        self.appear.set_target(1.0);
        (self.turn_key, self.turn) = ((0, false, false, false), Spring::expand(1.0));
        self.opened_at = Instant::now();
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
        self.refocus = self.fg.as_ref().map(|f| f.hwnd);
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
        let exe = f.exe.as_ref()?;
        let norm = |p: &std::path::Path| p.to_string_lossy().to_lowercase().replace('/', "\\");
        let e = norm(exe);
        let by_exe = self.games.iter().find(|g| match &g.launch {
            Launch::Exe { path, .. } => norm(path) == e,
            _ => false,
        });
        if let Some(g) = by_exe {
            return Some(g.clone());
        }
        // Emulador: o último jogo aberto por esse emulador.
        let recent_emu = self.settings.recent.iter().filter_map(|id| self.games.iter().find(|g| &g.id == id)).find(|g| match &g.launch {
            Launch::Emulator { exe: x, .. } => norm(x) == e,
            _ => false,
        });
        if let Some(g) = recent_emu {
            return Some(g.clone());
        }
        // Loja (Steam, Epic...): exe dentro da pasta de instalação.
        self.games
            .iter()
            .filter(|g| g.install_dir.as_ref().is_some_and(|d| inside_dir(&e, &norm(d))))
            .max_by_key(|g| g.install_dir.as_ref().map_or(0, |d| d.as_os_str().len()))
            .cloned()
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
            self.stats = self.probe.sample();
            // FPS por ETW só enquanto alguém mostra (sessão parada não custa nada).
            if let Some(pid) = self.fg.as_ref().map(|f| f.pid) {
                if self.fps.error.is_none() && self.fps.start().is_ok() {
                    self.fps.target(pid);
                }
            }
            self.frames = self.fps.sample();
            self.sampled = Instant::now();
            again = true;
        } else if !wanted && self.fps.running() {
            self.fps.stop();
            self.frames = None;
        }
        if self.closing {
            again |= self.appear.step(dt);
            if self.appear.value < 0.02 {
                self.closing = false;
            }
        }
        if let Some(r) = self.radios_read.as_ref().and_then(|c| c.try_recv().ok()) {
            self.radios = r;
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
                    let first = self.apps.is_empty();
                    self.apps = a;
                    if self.apps_open && (first || self.query.is_empty()) {
                        let sel = self.app_sel;
                        self.filter_apps();
                        self.app_sel = sel.min(self.hits.len().saturating_sub(1));
                    }
                    again = true;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.apps_read = None,
            }
        }
        again |= self.tick_tasks(dt);
        // Ícones carregam fora da thread da tela: mais quadros só até os visíveis aparecerem.
        again |= self.apps_open && (self.icons_pending || self.apps_read.is_some());
        if self.capture.as_ref().is_some_and(|c| c.0.elapsed() > Duration::from_secs(6)) {
            self.capture = None;
            again = true;
        }
        if self.open {
            again |= self.appear.step(dt) | self.turn.step(dt) | self.toast.active() | (self.cast_open && self.code.busy());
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
    fn other_tasks(&self) -> Vec<tasks::Task> {
        let mut all = tasks::list();
        if let Some(f) = self.fg.as_ref().filter(|_| self.playing()) {
            // Apps da Store dividem um processo: aí só a janela do jogo sai.
            let shared = tasks::Task::is_uwp(f.exe.as_deref());
            all.retain(|t| t.hwnd != f.hwnd && (shared || t.pid != f.pid));
        }
        all
    }

    fn toggle_tasks(&mut self) {
        self.apps_open = false;
        self.cast_open = false;
        self.capture = None;
        self.tasks_open = !self.tasks_open;
        if self.tasks_open {
            self.editing_notes = false;
            self.save_notes();
            self.task_sel = 0;
            self.task_scroll.snap(0.0);
            self.tasks = self.other_tasks();
            self.tasks_read = Instant::now();
            self.read_shots();
            self.zone = 1;
        } else {
            self.zone = 0;
            self.focus[1] = 0;
        }
    }

    fn read_shots(&mut self) {
        self.shots = Some(tasks::shots(&self.tasks));
        self.shots_read = Instant::now();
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
        if !self.open || !self.tasks_open {
            return again;
        }
        let wait = if self.closing_tasks.is_empty() { 1000 } else { 200 };
        if self.tasks_read.elapsed() >= Duration::from_millis(wait) {
            self.tasks_read = Instant::now();
            let now = self.other_tasks();
            let alive = |h: isize| now.iter().any(|t| t.hwnd == h);
            self.closing_tasks.retain(|c| alive(c.0));
            if let Some(i) = self.closing_tasks.iter().position(|c| c.1.elapsed() > Duration::from_secs(3)) {
                let (h, _) = self.closing_tasks.remove(i);
                if let Some(t) = now.iter().find(|t| t.hwnd == h) {
                    let name = t.name.clone();
                    self.say(format!("{name} não fechou. Abra para ver o que ele pede."));
                    again = true;
                }
            }
            // Os que continuam ficam onde estão; os novos entram no fim.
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
                again = true;
            }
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
        let Some(hwnd) = self.tasks.get(i).map(|t| t.hwnd) else { return };
        if !self.closing_tasks.iter().any(|c| c.0 == hwnd) {
            sys::close_window(hwnd);
            self.closing_tasks.push((hwnd, Instant::now()));
        }
    }

    fn tasks_nav(&mut self, a: NavAction) {
        let (i, rows, n) = (self.task_sel, self.task_rows.max(1), self.tasks.len());
        let last = n.saturating_sub(1);
        match a {
            NavAction::Back | NavAction::Home => self.toggle_tasks(),
            NavAction::Move(Direction::Up) => self.task_sel = i.saturating_sub(1),
            NavAction::Move(Direction::Down) => self.task_sel = (i + 1).min(last),
            NavAction::Move(Direction::Left) if i >= rows => self.task_sel = i - rows,
            NavAction::Move(Direction::Left) => self.zone = 0,
            // Há outra coluna: vai para ela, mesmo mais curta.
            NavAction::Move(Direction::Right) if i / rows < last / rows => self.task_sel = (i + rows).min(last),
            NavAction::Confirm => self.switch_task(i),
            NavAction::Options => self.close_task(i),
            _ => {}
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
        self.apps_open = false;
        self.tasks_open = false;
        self.capture = None;
        self.cast_open = !self.cast_open;
        self.zone = usize::from(self.cast_open);
        self.focus[1] = 0;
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
        if self.apps_open {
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
        if self.apps_open {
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

    fn toggle_apps(&mut self) {
        self.cast_open = false;
        self.tasks_open = false;
        self.apps_open = !self.apps_open;
        self.capture = None;
        if self.apps_open {
            self.editing_notes = false;
            self.save_notes();
            self.query = TextField::new(60);
            // Relê em segundo plano (app recém-instalado aparece); a lista antiga já serve.
            if self.apps_read.is_none() {
                self.apps_read = Some(apps::read());
            }
            self.keys_shown = self.pad;
            self.key_at = self.pad.then_some((1, 0));
            self.filter_apps();
            self.zone = 1;
        } else {
            self.zone = 0;
            self.focus[1] = 0;
        }
    }

    fn filter_apps(&mut self) {
        self.hits = if self.query.is_empty() {
            apps::suggestions(&self.apps, &self.settings.recent_apps, APP_ROWS)
        } else {
            let mut h = apps::search(&self.apps, &self.query.text);
            h.truncate(APP_ROWS);
            h
        };
        self.app_sel = 0;
    }

    /// Roda do mouse no menu de apps (`rows` positivo = descer).
    pub fn wheel(&mut self, rows: isize) -> bool {
        if self.tasks_open && !self.tasks.is_empty() {
            // Uma coluna por passo da roda.
            let step = rows * self.task_rows.max(1) as isize;
            self.task_sel = (self.task_sel as isize + step).clamp(0, self.tasks.len() as isize - 1) as usize;
            return true;
        }
        if !self.apps_open || self.hits.is_empty() {
            return false;
        }
        self.key_at = None;
        self.app_sel = (self.app_sel as isize + rows).clamp(0, self.hits.len() as isize - 1) as usize;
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

    fn apps_nav(&mut self, a: NavAction) {
        let last = self.hits.len().saturating_sub(1);
        match (a, self.key_at) {
            (NavAction::Back | NavAction::Home, _) => self.toggle_apps(),
            // Atalhos do controle no teclado: X apaga, Y dá espaço, Menu abre o primeiro.
            (NavAction::Options, _) => self.type_key('\u{8}'),
            (NavAction::Favorite, _) => self.type_key(' '),
            (NavAction::Start, _) => self.open_app(self.app_sel),
            (NavAction::Move(Direction::Up), Some((0, _))) if !self.hits.is_empty() => {
                self.key_at = None;
                self.app_sel = last;
            }
            (NavAction::Move(d), Some((r, c))) => {
                let n = |r: usize| KEY_ROWS[r].chars().count();
                let (r, c) = match d {
                    Direction::Up => (r.saturating_sub(1), c),
                    Direction::Down => ((r + 1).min(KEY_ROWS.len() - 1), c),
                    Direction::Left => (r, (c + n(r) - 1) % n(r)),
                    Direction::Right => (r, (c + 1) % n(r)),
                };
                self.key_at = Some((r, c.min(n(r) - 1)));
            }
            (NavAction::Confirm, Some((r, c))) => {
                if let Some(k) = KEY_ROWS[r].chars().nth(c) {
                    self.type_key(k);
                }
            }
            (NavAction::Move(Direction::Up), None) => self.app_sel = self.app_sel.saturating_sub(1),
            (NavAction::Move(Direction::Down), None) if self.app_sel >= last && self.keys_shown => self.key_at = Some((0, 0)),
            (NavAction::Move(Direction::Down), None) => self.app_sel = (self.app_sel + 1).min(last),
            (NavAction::Move(Direction::Left), None) => self.zone = 0,
            (NavAction::Confirm, None) => self.open_app(self.app_sel),
            _ => {}
        }
    }

    /// Controle em foco no menu de apps.
    fn apps_focus(&self) -> Option<Ctl> {
        match self.key_at {
            Some((r, c)) => KEY_ROWS.get(r).and_then(|row| row.chars().nth(c)).map(Ctl::Key),
            None => Some(Ctl::App(self.app_sel)),
        }
    }

    /// Abre o app escolhido e sai da frente, sem devolver o foco ao jogo (o app novo fica com ele).
    fn open_app(&mut self, i: usize) {
        let Some(app) = self.hits.get(i).and_then(|&n| self.apps.get(n)).cloned() else { return };
        match app.launch() {
            Ok(()) => {
                self.settings.recent_apps.retain(|x| x != &app.id);
                self.settings.recent_apps.insert(0, app.id);
                self.settings.recent_apps.truncate(APP_ROWS);
                self.settings.save();
                self.open = false;
                self.closing = true;
                self.apps_open = false;
                self.appear.set_target(0.0);
                self.save_notes();
                self.shot = None;
            }
            Err(e) => self.say(format!("Não abriu {}: {e}", app.name)),
        }
    }

    fn cur(&self) -> Option<Ctl> {
        self.ctls[self.zone].get(self.focus[self.zone]).copied()
    }

    fn adjust(&mut self, c: Ctl, d: f32) -> bool {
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
                self.settings.brightness = (self.settings.brightness + d).clamp(0.3, 1.0);
                self.apply_gamma();
                self.settings.save();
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
        let emulator = f.exe.as_ref().and_then(|e| e.file_stem()).is_some_and(|s| emu_keys(&s.to_string_lossy()).is_some());
        if emulator || self.match_game(&f).is_some() {
            sys::tap_key(sc.key);
        }
    }

    fn apply_gamma(&mut self) {
        let w = if self.settings.night_light { self.settings.night_warmth } else { 0.0 };
        if !sys::set_gamma(self.settings.brightness, w) {
            self.say("Este monitor não aceita ajuste de brilho pelo Windows");
        }
    }

    /// Reaplica brilho e luz noturna salvos (ao abrir o hub).
    pub fn restore_gamma(&mut self) {
        if self.settings.brightness < 0.999 || self.settings.night_light {
            self.apply_gamma();
        }
    }

    pub fn nav(&mut self, a: NavAction) -> Out {
        if !self.open {
            return Out::None;
        }
        if self.cast_open && self.zone == 1 {
            if self.code.nav(a) == code::Out::Close {
                self.toggle_cast();
            }
            return Out::None;
        }
        if self.apps_open && self.zone == 1 {
            self.apps_nav(a);
            return Out::None;
        }
        if self.tasks_open && self.zone == 1 {
            self.tasks_nav(a);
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
        let n = self.ctls[self.zone].len().max(1);
        match a {
            NavAction::Back | NavAction::Home => {
                if self.confirm_exit {
                    self.confirm_exit = false;
                } else {
                    self.close();
                }
            }
            NavAction::TabPrev => self.set_section((self.section + 3) % 4),
            NavAction::TabNext => self.set_section((self.section + 1) % 4),
            NavAction::Move(d @ (Direction::Up | Direction::Down)) => self.focus[self.zone] = self.vertical(d == Direction::Down, n),
            NavAction::Move(d @ (Direction::Left | Direction::Right)) => {
                let delta = if d == Direction::Right { 0.05 } else { -0.05 };
                let c = self.cur();
                if !c.is_some_and(|c| self.adjust(c, delta)) {
                    // Fileiras de botões andam de lado; fora delas, troca de zona.
                    let row = c.is_some_and(|c| matches!(c, Ctl::Resume | Ctl::Exit | Ctl::Tasks | Ctl::Keyboard | Ctl::Apps | Ctl::Shot | Ctl::Clip | Ctl::Record | Ctl::Slot(_) | Ctl::HudMode(_) | Ctl::PowerMode(_) | Ctl::ShortcutDel(_) | Ctl::Wifi | Ctl::Bluetooth));
                    let i = self.focus[self.zone];
                    let same_row = |a: Ctl, b: Ctl| {
                        std::mem::discriminant(&a) == std::mem::discriminant(&b)
                            || matches!((a, b), (Ctl::Resume, Ctl::Exit) | (Ctl::Exit, Ctl::Resume) | (Ctl::Resume | Ctl::Exit, Ctl::Tasks) | (Ctl::Tasks, Ctl::Resume | Ctl::Exit) | (Ctl::Keyboard, Ctl::Apps) | (Ctl::Apps, Ctl::Keyboard) | (Ctl::Wifi, Ctl::Bluetooth) | (Ctl::Bluetooth, Ctl::Wifi))
                            || matches!(a, Ctl::Shot | Ctl::Clip | Ctl::Record) && matches!(b, Ctl::Shot | Ctl::Clip | Ctl::Record)
                    };
                    let next = if d == Direction::Right { i + 1 } else { i.wrapping_sub(1) };
                    let moved = row && c.zip(self.ctls[self.zone].get(next).copied()).is_some_and(|(a, b)| same_row(a, b));
                    if moved {
                        self.focus[self.zone] = next;
                    } else if d == Direction::Right && self.zone == 0 {
                        self.zone = 1;
                    } else if d == Direction::Left && self.zone == 1 {
                        self.zone = 0;
                    }
                }
            }
            NavAction::Confirm => {
                if let Some(c) = self.cur() {
                    return self.activate(c);
                }
            }
            _ => {}
        }
        Out::None
    }

    /// Cima e baixo: a fileira vizinha, no controle mais perto na horizontal.
    fn vertical(&self, down: bool, n: usize) -> usize {
        let i = self.focus[self.zone];
        let all = self.rects.borrow();
        let rects = &all[self.zone];
        // Sem desenho ainda: anda na ordem.
        if rects.len() != n || i >= n {
            return if down { (i + 1).min(n - 1) } else { i.saturating_sub(1) };
        }
        let mid = |r: &Rect| (r.x + r.w * 0.5, r.y + r.h * 0.5);
        let (cur, (cx, cy)) = (rects[i], mid(&rects[i]));
        let sign = if down { 1.0 } else { -1.0 };
        let ahead: Vec<(usize, f32, f32)> = rects
            .iter()
            .enumerate()
            .filter_map(|(j, r)| {
                let (x, y) = mid(r);
                let dy = (y - cy) * sign;
                (r.h > 0.0 && dy > cur.h.min(r.h) * 0.5).then_some((j, dy, (x - cx).abs()))
            })
            .collect();
        let row = ahead.iter().map(|a| a.1).fold(f32::INFINITY, f32::min);
        ahead.iter().filter(|a| a.1 <= row + cur.h * 0.5).min_by(|a, b| a.2.total_cmp(&b.2)).map_or(i, |a| a.0)
    }

    fn set_section(&mut self, i: usize) {
        self.cast_open = false;
        self.apps_open = false;
        self.tasks_open = false;
        self.section = i;
        self.focus[1] = 0;
        self.capture = None;
    }

    fn activate(&mut self, c: Ctl) -> Out {
        let pid_hwnd = self.fg.as_ref().map(|f| (f.pid, f.hwnd));
        match c {
            Ctl::Resume => self.close(),
            Ctl::Exit => {
                if !self.confirm_exit {
                    self.confirm_exit = true;
                } else if let Some((_, h)) = pid_hwnd {
                    sys::close_window(h);
                    self.confirm_exit = false;
                    self.open = false;
                    self.save_notes();
                    return Out::ShowHub;
                }
            }
            Ctl::Shot => {
                let name = format!("{}_{}.png", self.game.as_ref().map_or("tela".to_string(), |g| safe_name(&g.title)), stamp());
                let path = sys::screenshots_dir().join(name);
                match &self.shot {
                    Some(f) if f.save_png(&path) => self.say(format!("Captura salva em Imagens\\PrismHub")),
                    _ => self.say("Não deu para capturar esta tela"),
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
            Ctl::Section(i) => {
                self.set_section(i);
                self.zone = 1;
            }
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
                if sys::set_power_scheme(&g) {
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
            Ctl::Apps => self.toggle_apps(),
            Ctl::Tasks => self.toggle_tasks(),
            Ctl::Task(i) => self.switch_task(i),
            Ctl::TaskClose(i) => self.close_task(i),
            Ctl::Cast if self.air.phone.is_some() => self.stop_cast = true,
            Ctl::Cast => self.toggle_cast(),
            Ctl::CodeKey(c) => self.code.push(c),
            Ctl::AppsKeyboard => {
                self.keys_shown = !self.keys_shown;
                self.key_at = None;
            }
            Ctl::Key(k) => self.type_key(k),
            Ctl::App(i) => self.open_app(i),
            Ctl::Keyboard => {
                let target = self.fg.as_ref().map_or(0, |f| f.hwnd);
                self.close();
                self.give_back();
                return Out::Keyboard(target);
            }
            Ctl::Output => {
                if self.outputs.len() > 1 {
                    let next = (self.output + 1) % self.outputs.len();
                    if sys::set_audio_output(&self.outputs[next].0) {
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
                    self.radios_set = Some(radios::set(which, !on));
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
        let s = p.s * (p.h() / (1080.0 * p.s)).clamp(0.6, 1.6) * self.zoom.clamp(0.5, 2.0);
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
        let page = (self.section, self.apps_open, self.cast_open, self.tasks_open);
        if page != self.turn_key && self.open {
            self.turn_key = page;
            self.turn.snap(0.0);
            self.turn.set_target(1.0);
        }
        let turn = self.turn.value.clamp(0.0, 1.0);
        let mut ctl0 = Vec::new();
        let mut ctl1 = Vec::new();
        *self.rects.borrow_mut() = Default::default();
        let off = (1.0 - k) * -40.0 * s;
        let aside = Rect::new(48.0 * s + off, 48.0 * s, (540.0 * s).min(w * 0.36), h - 96.0 * s);
        self.draw_zone.set(0);
        self.draw_aside(p, s, aside, &mut ctl0);
        self.draw_zone.set(1);
        // A página nova entra deslizando e acendendo.
        p.set_opacity(alpha * turn);
        // Entre o painel e a página fica o botão dos apps abertos.
        let left = aside.right() + 112.0 * s;
        let main = Rect::new(left + (1.0 - turn) * 36.0 * s + off, 48.0 * s, (860.0 * s).min(w - left - 48.0 * s), h - 96.0 * s);
        match self.section {
            _ if self.tasks_open => self.draw_tasks(p, s, Rect::new(main.x, main.y, w - left - 48.0 * s, main.h), &mut ctl1),
            _ if self.apps_open => self.draw_apps(p, s, main, &mut ctl1),
            _ if self.cast_open => self.draw_cast(p, s, main, &mut ctl1),
            0 => self.draw_game(p, s, main, &mut ctl1),
            1 => self.draw_perf(p, s, main, &mut ctl1),
            2 => self.draw_pad(p, s, main, &mut ctl1),
            _ => self.draw_system(p, s, main, &mut ctl1),
        }
        p.set_opacity(alpha);
        self.draw_hud_box(p, s, w - 60.0 * s, 60.0 * s, true);
        self.ctls = [ctl0, ctl1];
        if self.apps_open {
            // O foco do menu segue a seleção (teclado, controle e mouse).
            if let Some(i) = self.apps_focus().and_then(|f| self.ctls[1].iter().position(|c| *c == f)) {
                self.focus[1] = i;
            }
        }
        if self.tasks_open {
            if let Some(i) = self.ctls[1].iter().position(|c| *c == Ctl::Task(self.task_sel)) {
                self.focus[1] = i;
            }
        }
        for z in 0..2 {
            self.focus[z] = self.focus[z].min(self.ctls[z].len().saturating_sub(1));
        }
        self.toast.draw(p, 90, w * 0.5, h - 40.0 * s);
    }

    /// Registra o controle recém-desenhado: foco por teclado e área de clique.
    fn reg(&self, p: &mut Painter, ctls: &mut Vec<Ctl>, c: Ctl) {
        let r = p.last.take();
        if let Some(r) = r {
            p.hot(50, r, (self.draw_zone.get() * 1000 + 100 + ctls.len()) as u32);
        }
        self.rects.borrow_mut()[self.draw_zone.get().min(1)].push(r.unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0)));
        ctls.push(c);
    }

    /// Mouse/toque num controle (`id` da área, `r` o retângulo, `x` o ponteiro). `act` = clique;
    /// `drag` = botão já apertado (só sliders respondem).
    /// O controle sob este id é um slider (age no toque e no arrasto, sem esperar soltar).
    pub fn is_slider(&self, id: u32) -> bool {
        let (zone, idx) = ((id / 1000) as usize, (id % 1000).saturating_sub(100) as usize);
        zone <= 1 && self.ctls[zone].get(idx).is_some_and(|c| matches!(c, Ctl::GameVol | Ctl::SysVol | Ctl::Brightness | Ctl::Warmth))
    }

    pub fn click(&mut self, id: u32, r: Rect, x: f32, act: bool, drag: bool) -> Out {
        if !self.open || self.editing_notes {
            return Out::None;
        }
        let (zone, idx) = ((id / 1000) as usize, (id % 1000).saturating_sub(100) as usize);
        if zone > 1 || idx >= self.ctls[zone].len() {
            return Out::None;
        }
        let c = self.ctls[zone][idx];
        let slider = matches!(c, Ctl::GameVol | Ctl::SysVol | Ctl::Brightness | Ctl::Warmth);
        if drag && !slider {
            return Out::None;
        }
        self.zone = zone;
        self.focus[zone] = idx;
        match c {
            Ctl::App(i) => {
                self.app_sel = i;
                self.key_at = None;
            }
            Ctl::Task(i) | Ctl::TaskClose(i) => self.task_sel = i,
            Ctl::Key(k) => {
                self.key_at = KEY_ROWS.iter().enumerate().find_map(|(r, row)| row.chars().position(|x| x == k).map(|c| (r, c)));
            }
            Ctl::CodeKey(_) if act => self.code.key = None,
            _ => {}
        }
        if !act {
            return Out::None;
        }
        if slider {
            let v = ((x - r.x) / r.w.max(1.0)).clamp(0.0, 1.0);
            let cur = match c {
                Ctl::GameVol => self.game_vol.unwrap_or(1.0),
                Ctl::SysVol => self.sys_vol,
                Ctl::Brightness => self.settings.brightness,
                _ => self.settings.night_warmth,
            };
            self.adjust(c, v - cur);
            return Out::None;
        }
        if c == Ctl::Notes {
            return self.activate(c);
        }
        self.activate(c)
    }

    fn focused(&self, zone: usize, list: &[Ctl]) -> bool {
        self.zone == zone && self.focus[zone] == list.len()
    }

    fn draw_aside(&mut self, p: &mut Painter, s: f32, a: Rect, ctls: &mut Vec<Ctl>) {
        p.glass(10, a, 32.0 * s);
        let x = a.x + 28.0 * s;
        let iw = a.w - 56.0 * s;
        let mut y = a.y + 28.0 * s;
        // Cabeçalho: ícone, nome, loja · sessão, relógio.
        let ic_r = Rect::new(x, y, 56.0 * s, 56.0 * s);
        p.rect(11, ic_r, 14.0 * s, white(0.08));
        let has_pic = self.game.as_ref().is_some_and(|g| crate::ui::edit::draw_picture(p, 12, g, ic_r, 14.0 * s));
        if !has_pic {
            p.icon(12, "ov.logo", ic::GAME, 24.0 * s, TEXT, ic_r.x + ic_r.w * 0.5, ic_r.y + ic_r.h * 0.5);
        }
        let name = self
            .game
            .as_ref()
            .map(|g| g.title.clone())
            .or_else(|| self.fg.as_ref().map(|f| f.title.clone()).filter(|t| !t.is_empty()))
            .unwrap_or_else(|| "PrismHub".into());
        p.text(12, "ov.name", &ellipsize(&name, 28), Txt::new(22.0 * s, 700, TEXT), x + 72.0 * s, y + 4.0 * s);
        let store = self.game.as_ref().map(|g| g.source.label().to_string()).unwrap_or_else(|| "Fora da biblioteca".into());
        let sub = match self.session() {
            Some(d) => format!("{store} · sessão de {}", fmt_dur(d)),
            None => store,
        };
        p.text(12, "ov.sub", &sub, Txt::new(14.0 * s, 500, TEXT2), x + 72.0 * s, y + 34.0 * s);
        p.text(12, "ov.clock", &clock(), Txt::new(18.0 * s, 600, TEXT).align(Align::End), a.right() - 28.0 * s, y + 4.0 * s);
        y += 76.0 * s;

        // Retomar / Sair.
        let can_exit = self.can_exit();
        let bw = if can_exit { (iw - 12.0 * s) / 2.0 } else { iw };
        let r = Rect::new(x, y, bw, 56.0 * s);
        p.pill(12, "ov.resume", "Retomar", Some(ic::PLAY), r, false, self.focused(0, ctls), 17.0 * s);
        self.reg(p, ctls, Ctl::Resume);
        // Sem programa na frente não há do que sair.
        if can_exit {
            let r = Rect::new(x + bw + 12.0 * s, y, bw, 56.0 * s);
            let exit = if self.confirm_exit { "Confirmar saída" } else { "Sair do jogo" };
            p.pill(12, "ov.exit", exit, Some(ic::POWER), r, false, self.focused(0, ctls), 17.0 * s);
            self.reg(p, ctls, Ctl::Exit);
        }
        // Apps abertos: fora do painel, ao lado dele, na altura de Retomar.
        let r = Rect::new(a.right() + 20.0 * s, y - 10.0 * s, 76.0 * s, 76.0 * s);
        let f = self.focused(0, ctls);
        let lit = crate::ui::fx::on("ov.tk.btn", f);
        let open = crate::ui::fx::on("ov.tk.on", self.tasks_open);
        p.glass(10, r, 24.0 * s);
        p.rect(11, r, 24.0 * s, white(lit + (1.0 - lit) * 0.16 * open));
        if f {
            crate::ui::fx::mark_focus(r);
        }
        let fg = crate::ui::fx::mix(TEXT, BLACK, lit);
        p.icon(12, "ov.tk.i", ic::TASKS, 24.0 * s, fg, r.x + r.w * 0.5, r.y + 28.0 * s);
        let n = self.tasks.len();
        let count = format!("{n} {}", if n == 1 { "app" } else { "apps" });
        let st = Txt::new(13.0 * s, 600, fg);
        let (tw, _) = p.measure("ov.tk.n", &count, st);
        p.text(12, "ov.tk.n", &count, st, r.x + (r.w - tw) * 0.5, r.y + 48.0 * s);
        p.last = Some(r);
        self.reg(p, ctls, Ctl::Tasks);
        y += 68.0 * s;

        // Captura.
        let bw3 = (iw - 24.0 * s) / 3.0;
        for (i, (c, l, g)) in [(Ctl::Shot, "Print", ic::CAMERA), (Ctl::Clip, "Últimos 30 s", ic::CLIP), (Ctl::Record, "Gravar", ic::RECORD)].into_iter().enumerate() {
            let r = Rect::new(x + i as f32 * (bw3 + 12.0 * s), y, bw3, 48.0 * s);
            p.pill(12, &format!("ov.cap.{i}"), l, Some(g), r, false, self.focused(0, ctls), 15.0 * s);
            self.reg(p, ctls, c);
        }
        y += 60.0 * s;
        let bw2 = (iw - 12.0 * s) / 2.0;
        let r = Rect::new(x, y, bw2, 48.0 * s);
        p.pill(12, "ov.kbd", "Teclado virtual", Some(ic::KEYBOARD), r, false, self.focused(0, ctls), 15.0 * s);
        self.reg(p, ctls, Ctl::Keyboard);
        let r = Rect::new(x + bw2 + 12.0 * s, y, bw2, 48.0 * s);
        p.pill(12, "ov.apps", "Pesquisar apps", Some(ic::SEARCH), r, self.apps_open, self.focused(0, ctls), 15.0 * s);
        self.reg(p, ctls, Ctl::Apps);
        y += 60.0 * s;
        // Transmitir pede um programa na frente; parar, só uma transmissão no ar.
        if can_exit || self.air.phone.is_some() {
            let r = Rect::new(x, y, iw, 48.0 * s);
            let label = match &self.air.phone {
                Some(n) => format!("Parar transmissão · {}", ellipsize(n, 24)),
                None => "Transmitir para o celular".into(),
            };
            p.pill(12, "ov.cast", &label, Some(ic::CAST), r, self.cast_open || self.air.phone.is_some(), self.focused(0, ctls), 15.0 * s);
            self.reg(p, ctls, Ctl::Cast);
            y += 60.0 * s;
        }
        y += 4.0 * s;

        // Volume do jogo e brilho.
        for (c, label, v, slot) in [
            (Ctl::GameVol, "Volume do jogo", self.game_vol, "ov.vol"),
            (Ctl::Brightness, "Brilho", Some(self.settings.brightness), "ov.bri"),
        ] {
            // Volume do jogo só com um jogo na frente (ou outro app tocando som).
            if c == Ctl::GameVol && !self.playing() && v.is_none() {
                continue;
            }
            let g = if c == Ctl::GameVol { ic::VOLUME } else { ic::BRIGHT };
            p.icon(12, &format!("{slot}.i"), g, 18.0 * s, TEXT2, x + 10.0 * s, y + 14.0 * s);
            p.text(12, &format!("{slot}.t"), label, Txt::new(14.0 * s, 600, TEXT2), x + 30.0 * s, y + 4.0 * s);
            let val = v.map_or("sem som".to_string(), |v| format!("{}%", (v * 100.0).round()));
            p.text(12, &format!("{slot}.v"), &val, Txt::new(14.0 * s, 600, TEXT).align(Align::End), a.right() - 28.0 * s, y + 4.0 * s);
            p.slider(12, Rect::new(x, y + 26.0 * s, iw, 22.0 * s), v.unwrap_or(0.0), self.focused(0, ctls));
            self.reg(p, ctls, c);
            y += 60.0 * s;
        }
        y += 4.0 * s;

        // Seções com resumo.
        let summaries = self.summaries();
        let legend_h = 136.0 * s;
        let sec_h = ((a.bottom() - legend_h - y) / 4.0 - 8.0 * s).clamp(56.0 * s, 80.0 * s);
        for (i, (label, glyph)) in SECTIONS.iter().enumerate() {
            let r = Rect::new(x, y, iw, sec_h);
            let on = i == self.section;
            let f = self.focused(0, ctls);
            let t = crate::ui::fx::on(("ov.s", i), on);
            // Branco é o foco; a seção aberta sem foco fica só acesa de leve.
            let lit = crate::ui::fx::on(("ov.s.f", i), f);
            p.rect(12, r, 20.0 * s, white(lit + (1.0 - lit) * 0.16 * t));
            if f {
                crate::ui::fx::mark_focus(r);
            }
            let t = lit;
            let fg = crate::ui::fx::mix(TEXT, BLACK, t);
            p.icon(14, &format!("ov.s.{i}.i"), *glyph, 22.0 * s, fg, r.x + 30.0 * s, r.y + r.h * 0.5);
            p.text(14, &format!("ov.s.{i}.t"), label, Txt::new(19.0 * s, 700, fg), r.x + 60.0 * s, r.y + r.h * 0.5 - 22.0 * s);
            p.text(14, &format!("ov.s.{i}.d"), &summaries[i], Txt::new(13.0 * s, 500, crate::ui::fx::mix(white(0.72), gray(0.0, 0.72), t)), r.x + 60.0 * s, r.y + r.h * 0.5 + 2.0 * s);
            p.last = Some(r);
            self.reg(p, ctls, Ctl::Section(i));
            y += sec_h + 8.0 * s;
        }

        // Volta ao hub sem fechar o jogo.
        let r = Rect::new(x, a.bottom() - 128.0 * s, iw, 52.0 * s);
        p.pill(12, "ov.hub", "Voltar ao hub", Some(ic::HOME), r, false, self.focused(0, ctls), 16.0 * s);
        self.reg(p, ctls, Ctl::OpenHub);

        // Estado e legenda.
        let ly = a.bottom() - 60.0 * s;
        let warns = self.history.len();
        let status = format!("{}    {} {}", self.pad_label(), warns, if warns == 1 { "aviso" } else { "avisos" });
        p.text(12, "ov.status", &status, Txt::new(13.0 * s, 600, TEXT2), x, ly);
        p.text(12, "ov.legend", &format!("{} {} seções    {} retomar    {} escolher", prism_ui::input::hint(NavAction::TabPrev), prism_ui::input::hint(NavAction::TabNext), prism_ui::input::hint(NavAction::Back), prism_ui::input::hint(NavAction::Confirm)), Txt::new(13.0 * s, 600, TEXT3), x, ly + 26.0 * s);
    }

    fn pad_label(&self) -> String {
        "Controle e teclado".into()
    }

    fn summaries(&self) -> [String; 4] {
        let game = match (&self.emu, self.session()) {
            (Some(e), _) => format!("{} · slot {}", e.name, self.slot),
            (None, Some(d)) => format!("Sessão de {}", fmt_dur(d)),
            _ => "Notas e guia".into(),
        };
        let id = self.game.as_ref().map(|g| g.id.as_str());
        let hud = match self.settings.hud_for(id) {
            Hud::Off => "HUD desligado",
            Hud::Fps => "HUD de FPS",
            Hud::Basic => "HUD básico",
            Hud::Full => "HUD completo",
        };
        let pw = match self.settings.power_for(id) {
            Power::Quiet => "Silencioso",
            Power::Balanced => "Equilibrado",
            Power::Turbo => "Turbo",
        };
        let n = self.settings.shortcuts.len();
        let pad = match (n, self.settings.swap_ab) {
            (0, false) => "Atalhos e vibração".to_string(),
            (0, true) => "A e B trocados".to_string(),
            (1, _) => "1 atalho no jogo".to_string(),
            _ => format!("{n} atalhos no jogo"),
        };
        let sysd = format!("Som {}% · {}", (self.sys_vol * 100.0).round(), if self.settings.night_light { "luz noturna" } else { "luz normal" });
        [game, format!("{hud} · {pw}"), pad, sysd]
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
        let w = (600.0 * s).min(m.w);
        let results = self.hits.len().max(1) as f32 * rh;
        let keys = if self.keys_shown { KEY_ROWS.len() as f32 * 52.0 * s + 34.0 * s } else { 0.0 };
        let card = Rect::new(m.x, m.y, w, 118.0 * s + results + keys);
        p.glass(20, card, 28.0 * s);

        let kb = 56.0 * s;
        let f = Rect::new(card.x + 16.0 * s, card.y + 16.0 * s, card.w - 44.0 * s - kb, 56.0 * s);
        p.panel(21, f, 28.0 * s, white(0.08), 1.0 * s, white(0.35));
        p.icon(22, "ov.ap.lens", ic::SEARCH, 19.0 * s, TEXT2, f.x + 28.0 * s, f.y + f.h * 0.5);
        let (t, c) = if self.query.is_empty() { ("Pesquisar apps", TEXT3) } else { (self.query.text.as_str(), TEXT) };
        let t = ellipsize(t, 36);
        let st = Txt::new(19.0 * s, 500, c);
        p.text(23, "ov.ap.q", &t, st, f.x + 54.0 * s, f.y + 16.0 * s);
        if !self.query.is_empty() {
            let (tw, _) = p.measure("ov.ap.q", &t, st);
            p.rect(23, Rect::new(f.x + 56.0 * s + tw, f.y + 17.0 * s, 2.0 * s, 22.0 * s), 1.0 * s, white(0.9));
        }
        let r = Rect::new(f.right() + 12.0 * s, f.y, kb, 56.0 * s);
        p.pill(22, "ov.ap.kb", "", Some(ic::KEYBOARD), r, self.keys_shown, false, 17.0 * s);
        self.reg(p, ctls, Ctl::AppsKeyboard);

        let cap = if self.query.is_empty() { "Sugeridos" } else { "Resultados" };
        p.cap(21, "ov.ap.cap", cap, card.x + 24.0 * s, f.bottom() + 14.0 * s);
        let mut y = f.bottom() + 36.0 * s;
        if self.hits.is_empty() {
            let msg = if self.apps.is_empty() { "Procurando os apps…" } else { "Nenhum app com esse nome." };
            p.text(21, "ov.ap.none", msg, Txt::new(15.0 * s, 500, TEXT2), card.x + 24.0 * s, y + 14.0 * s);
            y += rh;
        }
        self.icons_pending = false;
        for (i, &n) in self.hits.iter().enumerate() {
            let r = Rect::new(card.x + 12.0 * s, y, card.w - 24.0 * s, rh - 4.0 * s);
            let on = self.app_sel == i && self.key_at.is_none();
            let lit = crate::ui::fx::on(("ov.ap.f", i), on && self.zone == 1);
            let rest = if on { 0.13 } else { 0.0 };
            p.rect(21, r, 16.0 * s, white(rest + (1.0 - rest) * lit));
            if on && self.zone == 1 {
                crate::ui::fx::mark_focus(r);
            }
            let ir = Rect::new(r.x + 12.0 * s, r.y + (r.h - 32.0 * s) * 0.5, 32.0 * s, 32.0 * s);
            let app = &self.apps[n];
            if !app.icon.as_ref().is_some_and(|path| p.image_cover(23, path, ir, 0.0, 1.0)) {
                self.icons_pending |= app.icon.is_some();
                p.icon(23, &format!("ov.ap.{i}.i"), ic::APP, 20.0 * s, TEXT2, ir.x + ir.w * 0.5, ir.y + ir.h * 0.5);
            }
            p.text(23, &format!("ov.ap.{i}.t"), &ellipsize(&app.name, 44), Txt::new(17.0 * s, 600, crate::ui::fx::mix(TEXT, BLACK, lit)), r.x + 58.0 * s, r.y + r.h * 0.5 - 12.0 * s);
            if on {
                p.text(23, "ov.ap.open", "Abrir", Txt::new(13.0 * s, 600, crate::ui::fx::mix(TEXT2, gray(0.0, 0.7), lit)).align(Align::End), r.right() - 16.0 * s, r.y + r.h * 0.5 - 9.0 * s);
            }
            p.last = Some(r);
            self.reg(p, ctls, Ctl::App(i));
            y += rh;
        }

        if !self.keys_shown {
            return;
        }
        y += 8.0 * s;
        let gap = 6.0 * s;
        let kw = (card.w - 32.0 * s - 9.0 * gap) / 10.0;
        for (ri, row) in KEY_ROWS.iter().enumerate() {
            let mut x = card.x + 16.0 * s;
            for (ci, k) in row.chars().enumerate() {
                // Na última fileira, espaço e apagar ocupam o resto.
                let width = match k {
                    ' ' => kw * 2.0 + gap,
                    '\u{8}' => kw,
                    _ => kw,
                };
                let label = match k {
                    ' ' => "espaço".to_string(),
                    '\u{8}' => "⌫".to_string(),
                    k => k.to_string(),
                };
                let r = Rect::new(x, y + ri as f32 * 52.0 * s, width, 46.0 * s);
                let on = self.key_at == Some((ri, ci)) && self.zone == 1;
                p.pill(22, &format!("ov.key.{ri}.{ci}"), &label, None, r, false, on, 16.0 * s);
                self.reg(p, ctls, Ctl::Key(k));
                x += width + gap;
            }
        }
        if self.pad {
            let hint = "X apaga    Y espaço    Menu abre    B fecha";
            p.text(21, "ov.ap.hint", hint, Txt::new(13.0 * s, 600, TEXT3), card.x + 20.0 * s, y + KEY_ROWS.len() as f32 * 52.0 * s + 2.0 * s);
        }
    }

    /// Apps abertos: cards de cima para baixo; o que não cabe continua em colunas à direita.
    fn draw_tasks(&mut self, p: &mut Painter, s: f32, m: Rect, ctls: &mut Vec<Ctl>) {
        let top = Self::heading(p, s, "ov.h", "Apps abertos", m);
        let (cw, ch, gap) = ((300.0 * s).min(m.w), 238.0 * s, 16.0 * s);
        let rows = (((m.bottom() - 30.0 * s - top + gap) / (ch + gap)) as usize).max(1);
        let vis = (((m.w + gap) / (cw + gap)) as usize).max(1);
        self.task_rows = rows;
        let n = self.tasks.len();
        if n == 0 {
            let card = Rect::new(m.x, top, (600.0 * s).min(m.w), 96.0 * s);
            p.glass(20, card, 24.0 * s);
            p.text(21, "ov.tk.none", "Nenhum outro app aberto.", Txt::new(16.0 * s, 500, TEXT2), card.x + 24.0 * s, card.y + 36.0 * s);
            return;
        }
        let cols = n.div_ceil(rows);
        // A coluna escolhida fica sempre à mostra.
        let col = self.task_sel / rows;
        let first = self.task_scroll.target.round().max(0.0) as usize;
        let first = first.clamp((col + 1).saturating_sub(vis), col).min(cols.saturating_sub(vis));
        self.task_scroll.set_target(first as f32);
        let scroll = self.task_scroll.value;
        let alpha = self.alpha() * self.turn.value.clamp(0.0, 1.0);
        for i in 0..n {
            let x = m.x + ((i / rows) as f32 - scroll) * (cw + gap);
            let out = (m.x - x).max(x + cw - (m.x + m.w)).max(0.0) / cw;
            let fade = (1.0 - out * 3.0).clamp(0.0, 1.0);
            if fade <= 0.0 {
                continue;
            }
            p.set_opacity(alpha * fade);
            let r = Rect::new(x, top + (i % rows) as f32 * (ch + gap), cw, ch);
            let t = &self.tasks[i];
            let on = self.task_sel == i && self.zone == 1;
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
                p.last = Some(r);
                self.reg(p, ctls, Ctl::Task(i));
            }
            let x = Rect::new(r.right() - 50.0 * s, y + 2.0 * s, 38.0 * s, 38.0 * s);
            p.rect(24, x, 19.0 * s, crate::ui::fx::mix(white(0.12), gray(0.0, 0.14), lit));
            p.icon(25, &format!("ov.tk.{i}.x"), ic::CLOSE, 13.0 * s, fg, x.x + x.w * 0.5, x.y + x.h * 0.5);
            if fade > 0.9 {
                p.last = Some(x);
                self.reg(p, ctls, Ctl::TaskClose(i));
            }
        }
        p.set_opacity(alpha);
        let more = cols.saturating_sub(first + vis);
        let pos = match (first > 0, more > 0) {
            (false, false) => String::new(),
            (l, r) => format!("{}coluna {} de {cols}{}    ", if l { "‹  " } else { "" }, col + 1, if r { "  ›" } else { "" }),
        };
        let hint = format!("{pos}{} abrir    {} fechar    {} voltar", prism_ui::input::hint(NavAction::Confirm), prism_ui::input::hint(NavAction::Options), prism_ui::input::hint(NavAction::Back));
        p.text(21, "ov.tk.hint", &hint, Txt::new(13.0 * s, 600, TEXT3), m.x + 4.0 * s, m.bottom() - 20.0 * s);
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
                p.choice(22, &format!("ov.slot.{n}"), &format!("Slot {n}"), None, r, self.slot == n, self.focused(1, ctls), 15.0 * s);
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
                p.pill(22, &format!("ov.ea.{i}"), l, Some(g), r, false, self.focused(1, ctls), 15.0 * s);
                self.reg(p, ctls, c);
            }
            p.text(21, "ov.emu.note", "Usa os atalhos padrão do emulador. Se você mudou os atalhos lá, mude de volta para estes funcionarem.", Txt::new(12.0 * s, 500, TEXT3).wrap(card.w - 40.0 * s), card.x + 20.0 * s, iy + 64.0 * s);
            y = card.bottom() + 16.0 * s;
        }
        if self.game.is_some() {
            let card = Rect::new(m.x, y, m.w, (m.bottom() - y).clamp(120.0 * s, 300.0 * s));
            let iy = Self::card(p, s, "ov.notes.cap", "Notas e guia", card);
            let f = Rect::new(card.x + 20.0 * s, iy, card.w - 40.0 * s, card.bottom() - iy - 80.0 * s);
            let focus = self.focused(1, ctls);
            p.panel(21, f, 14.0 * s, white(0.05), 1.0 * s, white(if self.editing_notes { 0.5 } else { 0.12 }));
            if focus {
                p.focus_ring(22, f, 14.0 * s);
            }
            let (t, c) = if self.notes.is_empty() { ("Onde parei, senhas, a próxima missão… (A para escrever)", TEXT3) } else { (self.notes.text.as_str(), TEXT) };
            let t = t.to_string();
            p.text(23, "ov.notes", &t, Txt::new(15.0 * s, 500, c).wrap(f.w - 28.0 * s), f.x + 14.0 * s, f.y + 12.0 * s);
            p.last = Some(f);
            self.reg(p, ctls, Ctl::Notes);
            p.pill(21, "ov.guide", "Abrir guia na web", Some(ic::GLOBE), Rect::new(card.x + 20.0 * s, card.bottom() - 66.0 * s, 240.0 * s, 48.0 * s), false, self.focused(1, ctls), 15.0 * s);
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
                p.choice(22, &format!("{slot}.{i}"), l, None, r, *c == cur, this.focused(1, ctls), 16.0 * s);
                this.reg(p, ctls, *c);
            }
            if !note.is_empty() {
                p.text(21, &format!("{slot}.n"), note, Txt::new(13.0 * s, 500, TEXT3), card.x + 20.0 * s, iy + 66.0 * s);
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
            p.switch(21, card.right() - 84.0 * s, card.y + 28.0 * s, self.per_game_on(), self.focused(1, ctls));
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
        for (c, t, d, on) in [
            (Ctl::SwapAb, "Trocar A e B no PrismHub", "Para quem joga com o layout da Nintendo", self.settings.swap_ab),
            (Ctl::Vibration, "Vibração no PrismHub", "Toque leve ao mover o foco e abrir a sobreposição", self.settings.vibration),
        ] {
            let card = Rect::new(m.x, y, m.w, 88.0 * s);
            p.glass(20, card, 24.0 * s);
            p.text(21, &format!("ov.pad.{t}.t"), t, Txt::new(18.0 * s, 600, TEXT), card.x + 20.0 * s, card.y + 18.0 * s);
            p.text(21, &format!("ov.pad.{t}.d"), d, Txt::new(13.0 * s, 500, TEXT2), card.x + 20.0 * s, card.y + 48.0 * s);
            p.switch(21, card.right() - 84.0 * s, card.y + 28.0 * s, on, self.focused(1, ctls));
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
            p.pill(22, &format!("ov.sc.{i}.k"), &format!("‹  {key}  ›"), None, r, false, self.focused(1, ctls), 15.0 * s);
            self.reg(p, ctls, Ctl::ShortcutKey(i));
            let r = Rect::new(card.right() - 160.0 * s, iy, 140.0 * s, 44.0 * s);
            p.pill(22, &format!("ov.sc.{i}.d"), "Remover", None, r, false, self.focused(1, ctls), 14.0 * s);
            self.reg(p, ctls, Ctl::ShortcutDel(i));
            iy += 54.0 * s;
        }
        if add {
            let label = if self.capture.is_some() { "Aperte o botão no controle… (B cancela)" } else { "Novo atalho" };
            let r = Rect::new(card.x + 20.0 * s, iy, card.w - 40.0 * s, 48.0 * s);
            p.pill(22, "ov.sc.add", label, Some(ic::PAD), r, self.capture.is_some(), self.focused(1, ctls), 15.0 * s);
            self.reg(p, ctls, Ctl::ShortcutAdd);
            iy += 62.0 * s;
        }
        p.text(21, "ov.sc.note", "Valem com um jogo da biblioteca na frente. O jogo também continua vendo o botão.", Txt::new(12.0 * s, 500, TEXT3), card.x + 20.0 * s, iy);
        y = card.bottom() + 16.0 * s;

        let card = Rect::new(m.x, y, m.w, 190.0 * s);
        let iy = Self::card(p, s, "ov.keys.cap", "Na sobreposição", card);
        let rows = [
            ("Guide ou Ctrl+Shift+H", "abre e fecha"),
            ("LB / RB  ou  Q / E", "troca de seção"),
            ("B ou Esc", "volta ao jogo"),
            ("← →", "ajusta volume, brilho e tecla do atalho"),
        ];
        for (i, (k, d)) in rows.iter().enumerate() {
            let ry = iy + i as f32 * 34.0 * s;
            p.text(21, &format!("ov.k.{i}.k"), k, Txt::new(15.0 * s, 600, TEXT), card.x + 20.0 * s, ry);
            p.text(21, &format!("ov.k.{i}.d"), d, Txt::new(15.0 * s, 500, TEXT2), card.x + card.w * 0.46, ry);
        }
    }

    fn draw_system(&mut self, p: &mut Painter, s: f32, m: Rect, ctls: &mut Vec<Ctl>) {
        let mut y = Self::heading(p, s, "ov.h", "Sistema", m);
        // Som.
        let card = Rect::new(m.x, y, m.w, 176.0 * s);
        let iy = Self::card(p, s, "ov.snd.cap", "Som", card);
        p.text(21, "ov.snd.t", "Sistema", Txt::new(15.0 * s, 600, TEXT2), card.x + 20.0 * s, iy);
        p.text(21, "ov.snd.v", &format!("{}%", (self.sys_vol * 100.0).round()), Txt::new(15.0 * s, 600, TEXT).align(Align::End), card.right() - 20.0 * s, iy);
        p.slider(21, Rect::new(card.x + 20.0 * s, iy + 24.0 * s, card.w - 40.0 * s, 22.0 * s), self.sys_vol, self.focused(1, ctls));
        self.reg(p, ctls, Ctl::SysVol);
        let name = self.outputs.get(self.output).map_or("sem saída", |o| o.1.as_str());
        let r = Rect::new(card.x + 20.0 * s, iy + 62.0 * s, card.w - 40.0 * s, 48.0 * s);
        p.pill(21, "ov.snd.out", &format!("Saída · {}", ellipsize(name, 48)), Some(ic::VOLUME), r, false, self.focused(1, ctls), 15.0 * s);
        self.reg(p, ctls, Ctl::Output);
        y = card.bottom() + 16.0 * s;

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
        p.pill(21, "ov.cf.b", &br, Some(ic::CLOCK), r, false, self.focused(1, ctls), 14.0 * s);
        self.reg(p, ctls, Ctl::BreakReminder);
        iy += 56.0 * s;
        p.text(21, "ov.nl.t", "Luz noturna", Txt::new(18.0 * s, 600, TEXT), card.x + 20.0 * s, iy);
        p.text(21, "ov.nl.d", "Deixa a tela mais quente à noite", Txt::new(13.0 * s, 500, TEXT2), card.x + 20.0 * s, iy + 28.0 * s);
        p.switch(21, card.right() - 84.0 * s, iy + 6.0 * s, self.settings.night_light, self.focused(1, ctls));
        self.reg(p, ctls, Ctl::Night);
        iy += 64.0 * s;
        if self.settings.night_light {
            p.text(21, "ov.nl.w", "Calor", Txt::new(15.0 * s, 600, TEXT2), card.x + 20.0 * s, iy);
            p.slider(21, Rect::new(card.x + 120.0 * s, iy - 2.0 * s, card.w - 140.0 * s, 22.0 * s), self.settings.night_warmth, self.focused(1, ctls));
            self.reg(p, ctls, Ctl::Warmth);
        }
        y = card.bottom() + 16.0 * s;

        // Conexões (só o que o aparelho tem).
        let radios = [(Ctl::Wifi, "Wi-Fi", self.radios.wifi), (Ctl::Bluetooth, "Bluetooth", self.radios.bluetooth)];
        if radios.iter().any(|r| r.2.is_some()) {
            let card = Rect::new(m.x, y, m.w, 116.0 * s);
            let iy = Self::card(p, s, "ov.net.cap", "Conexões", card);
            let cw = (card.w - 40.0 * s) / 2.0;
            for (i, (c, l, on)) in radios.into_iter().enumerate() {
                let Some(on) = on else { continue };
                let x = card.x + 20.0 * s + i as f32 * cw;
                p.text(21, &format!("ov.net.{i}"), l, Txt::new(18.0 * s, 600, TEXT), x, iy + 8.0 * s);
                p.switch(21, x + cw - 90.0 * s, iy + 6.0 * s, on, self.focused(1, ctls));
                self.reg(p, ctls, c);
            }
            y = card.bottom() + 16.0 * s;
        }

        // Avisos guardados.
        let card = Rect::new(m.x, y, m.w, (m.bottom() - y).clamp(100.0 * s, 240.0 * s));
        let iy = Self::card(p, s, "ov.av.cap", "Avisos guardados", card);
        if self.history.is_empty() {
            p.text(21, "ov.av.none", "Nenhum aviso nesta sessão.", Txt::new(15.0 * s, 500, TEXT2), card.x + 20.0 * s, iy);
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

/// `exe` está dentro da pasta `dir` (os dois já em minúsculas e com `\`): "Portal" não vale para "Portal 2".
fn inside_dir(exe: &str, dir: &str) -> bool {
    let dir = dir.trim_end_matches('\\');
    !dir.is_empty() && exe.strip_prefix(dir).is_some_and(|rest| rest.starts_with('\\'))
}

#[cfg(test)]
mod tests {
    use super::inside_dir;

    #[test]
    fn install_dir_matches_whole_folder_only() {
        assert!(inside_dir(r"d:\jogos\portal\hl2.exe", r"d:\jogos\portal"));
        assert!(inside_dir(r"d:\jogos\portal\bin\hl2.exe", r"d:\jogos\portal\"));
        assert!(!inside_dir(r"d:\jogos\portal 2\portal2.exe", r"d:\jogos\portal"));
        assert!(!inside_dir(r"d:\jogos\x.exe", ""));
    }
}
