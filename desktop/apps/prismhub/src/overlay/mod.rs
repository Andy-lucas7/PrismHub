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

pub mod fps;
pub mod settings;
pub mod sys;
pub mod win;

use std::time::{Duration, Instant, SystemTime};

use prism_engine::compositor::TextureId;
use prism_library::{Game, Launch};
use prism_ui::input::NavAction;
use prism_ui::motion::Spring;
use prism_ui::Direction;

use crate::ui::paint::*;
use crate::ui::{TextField, Toast};
use settings::{emu_keys, EmuKeys, Hud, OverlaySettings, Power};
use sys::{Foreground, Frame, Probe, Stats};

const SECTIONS: [(&str, char); 4] = [("Jogo", ic::GAME), ("Desempenho", ic::SPEED), ("Controle", ic::PAD), ("Sistema", ic::SETTINGS)];

/// Controles focáveis. A coluna (zona 0) e o conteúdo (zona 1) têm listas próprias.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Ctl {
    Resume,
    Exit,
    Shot,
    Clip,
    Record,
    GameVol,
    Brightness,
    Section(usize),
    // Jogo
    Recent(usize),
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
    // Sistema
    SysVol,
    Night,
    Warmth,
    BreakReminder,
}

/// Pedidos ao app.
pub enum Out {
    None,
    /// Trocar de jogo: o atual foi fechado e este deve abrir.
    Launch(Game),
    /// Mostrar o hub.
    ShowHub,
}

pub struct Overlay {
    pub open: bool,
    /// Fechou e a janela ainda some aos poucos (o app só a esconde depois).
    closing: bool,
    fg: Option<Foreground>,
    game: Option<Game>,
    emu: Option<EmuKeys>,
    shot: Option<Frame>,
    backdrop: Option<(TextureId, Frame)>,
    pub backdrop_dirty: bool,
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
    confirm_switch: Option<usize>,
    slot: u8,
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
            backdrop: None,
            backdrop_dirty: false,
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
            confirm_switch: None,
            slot: 1,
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

    /// O hub abriu um jogo: entra nos recentes (para "Trocar de jogo").
    pub fn launched(&mut self, g: &Game) {
        self.settings.push_recent(&g.id);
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
        crate::ui::focus_hash(&[self.section, self.zone, self.focus[0], self.focus[1], usize::from(self.confirm_exit), usize::from(self.confirm_switch.is_some())])
    }

    pub fn wants_text(&self) -> bool {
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

    pub fn backdrop_frame(&self) -> Option<&Frame> {
        self.backdrop.as_ref().map(|(_, f)| f)
    }
    pub fn set_backdrop_texture(&mut self, id: TextureId) {
        if let Some(b) = &mut self.backdrop {
            b.0 = id;
        }
        self.backdrop_dirty = false;
    }
    pub fn backdrop_texture(&self) -> Option<TextureId> {
        self.backdrop.as_ref().map(|b| b.0).filter(|id| *id != TextureId::WHITE)
    }
    /// Textura antiga a liberar (antes de trocar o fundo).
    pub fn take_backdrop_texture(&mut self) -> Option<TextureId> {
        self.backdrop.as_mut().map(|b| std::mem::replace(&mut b.0, TextureId::WHITE)).filter(|id| *id != TextureId::WHITE)
    }

    /// Abre sobre o que está em primeiro plano. `own` = janelas do próprio hub (sem jogo).
    pub fn open(&mut self, own: &[isize]) -> Option<sys::Foreground> {
        let fg = sys::foreground().filter(|f| !own.contains(&f.hwnd));
        let rect = sys::monitor_rect(fg.as_ref().map_or(own.first().copied().unwrap_or(0), |f| f.hwnd));
        self.shot = sys::capture(rect);
        self.backdrop = self.shot.as_ref().map(|s| (TextureId::WHITE, s.backdrop()));
        self.backdrop_dirty = self.backdrop.is_some();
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
        self.section = 0;
        self.zone = 0;
        self.focus = [0, 0];
        self.confirm_exit = false;
        self.confirm_switch = None;
        self.editing_notes = false;
        self.appear.snap(0.0);
        self.appear.set_target(1.0);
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
        self.save_notes();
        if let Some(f) = &self.fg {
            sys::focus_window(f.hwnd);
        }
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
    fn match_game(&self, f: &Foreground) -> Option<Game> {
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
        if self.open {
            again |= self.appear.step(dt) | self.toast.active();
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

    fn say(&mut self, m: impl Into<String>) {
        let m = m.into();
        self.history.insert(0, m.clone());
        self.history.truncate(6);
        self.toast.show(m);
    }

    pub fn char_in(&mut self, c: char, hwnd: isize) {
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
        if self.editing_notes {
            if word {
                self.notes.delete_word();
            } else {
                self.notes.backspace();
            }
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
            _ => return false,
        }
        true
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
                if self.confirm_exit || self.confirm_switch.is_some() {
                    self.confirm_exit = false;
                    self.confirm_switch = None;
                } else {
                    self.close();
                }
            }
            NavAction::TabPrev => self.set_section((self.section + 3) % 4),
            NavAction::TabNext => self.set_section((self.section + 1) % 4),
            NavAction::Move(Direction::Up) => self.focus[self.zone] = self.focus[self.zone].saturating_sub(1),
            NavAction::Move(Direction::Down) => self.focus[self.zone] = (self.focus[self.zone] + 1).min(n - 1),
            NavAction::Move(d @ (Direction::Left | Direction::Right)) => {
                let delta = if d == Direction::Right { 0.05 } else { -0.05 };
                let c = self.cur();
                if !c.is_some_and(|c| self.adjust(c, delta)) {
                    // Fileiras de botões andam de lado; fora delas, troca de zona.
                    let row = c.is_some_and(|c| matches!(c, Ctl::Resume | Ctl::Exit | Ctl::Shot | Ctl::Clip | Ctl::Record | Ctl::Slot(_) | Ctl::HudMode(_) | Ctl::PowerMode(_)));
                    let i = self.focus[self.zone];
                    let same_row = |a: Ctl, b: Ctl| {
                        std::mem::discriminant(&a) == std::mem::discriminant(&b)
                            || matches!((a, b), (Ctl::Resume, Ctl::Exit) | (Ctl::Exit, Ctl::Resume))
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

    fn set_section(&mut self, i: usize) {
        self.section = i;
        self.focus[1] = 0;
        self.confirm_switch = None;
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
            Ctl::Recent(i) => {
                if self.confirm_switch == Some(i) {
                    let g = self.recent_games().into_iter().nth(i);
                    if let Some(g) = g {
                        // Só fecha o que é jogo: um navegador na frente fica como está.
                        if let (Some((_, h)), true) = (pid_hwnd, self.playing()) {
                            sys::close_window(h);
                        }
                        self.open = false;
                        self.save_notes();
                        return Out::Launch(g);
                    }
                } else {
                    self.confirm_switch = Some(i);
                }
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
                return Out::ShowHub;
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

    fn recent_games(&self) -> Vec<Game> {
        let cur = self.game.as_ref().map(|g| g.id.as_str());
        self.settings
            .recent
            .iter()
            .filter(|id| Some(id.as_str()) != cur)
            .filter_map(|id| self.games.iter().find(|g| &g.id == id))
            .take(4)
            .cloned()
            .collect()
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
        // Fundo: o jogo desfocado e escurecido, com o degradê da esquerda.
        match self.backdrop_texture() {
            Some(id) => p.texture(0, id, Rect::new(0.0, 0.0, w, h), [0.0, 0.0, 1.0, 1.0], [1.0, 1.0, 1.0, 1.0], 0.0),
            None => p.gradient(0, Rect::new(0.0, 0.0, w, h), 0.0, rgba(0.06, 0.07, 0.1, 1.0), rgba(0.01, 0.01, 0.02, 1.0), [0.6, 0.8]),
        }
        p.gradient(1, Rect::new(0.0, 0.0, w * 0.6, h), 0.0, gray(0.0, 0.55), [0.0; 4], [1.0, 0.0]);
        let mut ctl0 = Vec::new();
        let mut ctl1 = Vec::new();
        let off = (1.0 - k) * -40.0 * s;
        let aside = Rect::new(48.0 * s + off, 48.0 * s, (540.0 * s).min(w * 0.36), h - 96.0 * s);
        self.draw_zone.set(0);
        self.draw_aside(p, s, aside, &mut ctl0);
        self.draw_zone.set(1);
        let main = Rect::new(aside.right() + 32.0 * s, 48.0 * s, (860.0 * s).min(w - aside.right() - 96.0 * s), h - 96.0 * s);
        match self.section {
            0 => self.draw_game(p, s, main, &mut ctl1),
            1 => self.draw_perf(p, s, main, &mut ctl1),
            2 => self.draw_pad(p, s, main, &mut ctl1),
            _ => self.draw_system(p, s, main, &mut ctl1),
        }
        self.draw_hud_box(p, s, w - 60.0 * s, 60.0 * s, true);
        self.ctls = [ctl0, ctl1];
        for z in 0..2 {
            self.focus[z] = self.focus[z].min(self.ctls[z].len().saturating_sub(1));
        }
        self.toast.draw(p, 90, w * 0.5, h - 40.0 * s);
    }

    /// Registra o controle recém-desenhado: foco por teclado e área de clique.
    fn reg(&self, p: &mut Painter, ctls: &mut Vec<Ctl>, c: Ctl) {
        if let Some(r) = p.last.take() {
            p.hot(50, r, (self.draw_zone.get() * 1000 + 100 + ctls.len()) as u32);
        }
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
        p.pill(12, "ov.resume", "Retomar", Some(ic::PLAY), r, true, self.focused(0, ctls), 17.0 * s);
        self.reg(p, ctls, Ctl::Resume);
        // Sem programa na frente não há do que sair.
        if can_exit {
            let r = Rect::new(x + bw + 12.0 * s, y, bw, 56.0 * s);
            let exit = if self.confirm_exit { "Confirmar saída" } else { "Sair do jogo" };
            p.pill(12, "ov.exit", exit, Some(ic::POWER), r, false, self.focused(0, ctls), 17.0 * s);
            self.reg(p, ctls, Ctl::Exit);
        }
        y += 68.0 * s;

        // Captura.
        let bw3 = (iw - 24.0 * s) / 3.0;
        for (i, (c, l, g)) in [(Ctl::Shot, "Print", ic::CAMERA), (Ctl::Clip, "Últimos 30 s", ic::CLIP), (Ctl::Record, "Gravar", ic::RECORD)].into_iter().enumerate() {
            let r = Rect::new(x + i as f32 * (bw3 + 12.0 * s), y, bw3, 48.0 * s);
            p.pill(12, &format!("ov.cap.{i}"), l, Some(g), r, false, self.focused(0, ctls), 15.0 * s);
            self.reg(p, ctls, c);
        }
        y += 64.0 * s;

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
        let legend_h = 74.0 * s;
        let sec_h = ((a.bottom() - legend_h - y) / 4.0 - 8.0 * s).clamp(56.0 * s, 80.0 * s);
        for (i, (label, glyph)) in SECTIONS.iter().enumerate() {
            let r = Rect::new(x, y, iw, sec_h);
            let on = i == self.section;
            let f = self.focused(0, ctls);
            let t = crate::ui::fx::on(("ov.s", i), on);
            p.rect(12, r, 20.0 * s, white(t));
            if f {
                p.focus_ring(13, r, 20.0 * s);
            }
            let fg = crate::ui::fx::mix(TEXT, BLACK, t);
            p.icon(14, &format!("ov.s.{i}.i"), *glyph, 22.0 * s, fg, r.x + 30.0 * s, r.y + r.h * 0.5);
            p.text(14, &format!("ov.s.{i}.t"), label, Txt::new(19.0 * s, 700, fg), r.x + 60.0 * s, r.y + r.h * 0.5 - 22.0 * s);
            p.text(14, &format!("ov.s.{i}.d"), &summaries[i], Txt::new(13.0 * s, 500, crate::ui::fx::mix(white(0.72), gray(0.0, 0.72), t)), r.x + 60.0 * s, r.y + r.h * 0.5 + 2.0 * s);
            p.last = Some(r);
            self.reg(p, ctls, Ctl::Section(i));
            y += sec_h + 8.0 * s;
        }

        // Estado e legenda.
        let ly = a.bottom() - 60.0 * s;
        let warns = self.history.len();
        let status = format!("{}    {} {}", self.pad_label(), warns, if warns == 1 { "aviso" } else { "avisos" });
        p.text(12, "ov.status", &status, Txt::new(13.0 * s, 600, TEXT2), x, ly);
        p.text(12, "ov.legend", "LB RB seções    B retomar    A escolher", Txt::new(13.0 * s, 600, TEXT3), x, ly + 26.0 * s);
    }

    fn pad_label(&self) -> String {
        "Controle e teclado".into()
    }

    fn summaries(&self) -> [String; 4] {
        let game = match (&self.emu, self.session()) {
            (Some(e), _) => format!("{} · slot {}", e.name, self.slot),
            (None, Some(d)) => format!("Sessão de {}", fmt_dur(d)),
            _ => "Trocar de jogo, notas".into(),
        };
        let id = self.game.as_ref().map(|g| g.id.as_str());
        let hud = match self.settings.hud_for(id) {
            Hud::Off => "HUD desligado",
            Hud::Basic => "HUD básico",
            Hud::Full => "HUD completo",
        };
        let pw = match self.settings.power_for(id) {
            Power::Quiet => "Silencioso",
            Power::Balanced => "Equilibrado",
            Power::Turbo => "Turbo",
        };
        let pad = if self.settings.swap_ab { "A e B trocados".into() } else { "Atalhos e vibração".to_string() };
        let sysd = format!("Som {}% · {}", (self.sys_vol * 100.0).round(), if self.settings.night_light { "luz noturna" } else { "luz normal" });
        [game, format!("{hud} · {pw}"), pad, sysd]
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
        // Trocar de jogo.
        let recents = self.recent_games();
        let rh = 130.0 * s;
        let card = Rect::new(m.x, y, m.w, rh + 64.0 * s);
        let iy = Self::card(p, s, "ov.sw.cap", "Trocar de jogo", card);
        if recents.is_empty() {
            p.text(21, "ov.sw.none", "Os jogos que você abrir pelo PrismHub aparecem aqui.", Txt::new(15.0 * s, 500, TEXT2), card.x + 20.0 * s, iy + 8.0 * s);
            p.pill(21, "ov.hub", "Abrir o hub", Some(ic::HOME), Rect::new(card.x + 20.0 * s, iy + 44.0 * s, 200.0 * s, 48.0 * s), false, self.focused(1, ctls), 15.0 * s);
            self.reg(p, ctls, Ctl::OpenHub);
        } else {
            let tw = (card.w - 40.0 * s - 3.0 * 12.0 * s) / 4.0;
            for (i, g) in recents.iter().enumerate() {
                let r = Rect::new(card.x + 20.0 * s + i as f32 * (tw + 12.0 * s), iy, tw, tw * 9.0 / 16.0);
                p.rect(21, r, 14.0 * s, white(0.06));
                crate::ui::edit::draw_picture(p, 22, g, r, 14.0 * s);
                let f = self.focused(1, ctls);
                if f {
                    p.focus_ring(23, r, 14.0 * s);
                }
                let label = if self.confirm_switch == Some(i) { "A de novo: salvar e trocar".to_string() } else { ellipsize(&g.title, 22) };
                p.text(22, &format!("ov.sw.{i}"), &label, Txt::new(13.0 * s, 600, if self.confirm_switch == Some(i) { TEXT } else { TEXT2 }), r.x, r.bottom() + 8.0 * s);
                p.last = Some(r);
                self.reg(p, ctls, Ctl::Recent(i));
            }
        }
        y = card.bottom() + 16.0 * s;

        // Painel do emulador ou notas e guia.
        if let Some(e) = self.emu {
            let card = Rect::new(m.x, y, m.w, 210.0 * s);
            let mut iy = Self::card(p, s, "ov.emu.cap", &format!("Emulador · {}", e.name), card);
            let sw = 96.0 * s;
            for n in 1..=4u8 {
                let r = Rect::new(card.x + 20.0 * s + (n - 1) as f32 * (sw + 10.0 * s), iy, sw, 44.0 * s);
                p.pill(22, &format!("ov.slot.{n}"), &format!("Slot {n}"), None, r, self.slot == n, self.focused(1, ctls), 15.0 * s);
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
            p.rect_border(21, f, 14.0 * s, white(0.05), 1.0 * s, white(if self.editing_notes { 0.5 } else { 0.12 }));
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
                p.pill(22, &format!("{slot}.{i}"), l, None, r, *c == cur, this.focused(1, ctls), 16.0 * s);
                this.reg(p, ctls, *c);
            }
            if !note.is_empty() {
                p.text(21, &format!("{slot}.n"), note, Txt::new(13.0 * s, 500, TEXT3), card.x + 20.0 * s, iy + 66.0 * s);
            }
            card.bottom() + 16.0 * s
        };
        let hud = self.settings.hud_for(id.as_deref());
        y = row(p, self, ctls, "HUD durante o jogo", "ov.hud", y, &[(Ctl::HudMode(Hud::Off), "Desligado"), (Ctl::HudMode(Hud::Basic), "Básico"), (Ctl::HudMode(Hud::Full), "Completo")], Ctl::HudMode(hud), "Básico: FPS, frametime, CPU e GPU. Completo: com o pior quadro, RAM e relógio.");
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
        let card = Rect::new(m.x, y, m.w, 250.0 * s);
        let iy = Self::card(p, s, "ov.keys.cap", "Atalhos da sobreposição", card);
        let rows = [
            ("Guide ou Ctrl+Shift+H", "abre e fecha"),
            ("LB / RB  ou  Q / E", "troca de seção"),
            ("B ou Esc", "volta ao jogo"),
            ("← →", "ajusta volume e brilho"),
            ("Print, Últimos 30 s, Gravar", "usam a Game Bar do Windows"),
        ];
        for (i, (k, d)) in rows.iter().enumerate() {
            let ry = iy + i as f32 * 36.0 * s;
            p.text(21, &format!("ov.k.{i}.k"), k, Txt::new(15.0 * s, 600, TEXT), card.x + 20.0 * s, ry);
            p.text(21, &format!("ov.k.{i}.d"), d, Txt::new(15.0 * s, 500, TEXT2), card.x + card.w * 0.46, ry);
        }
    }

    fn draw_system(&mut self, p: &mut Painter, s: f32, m: Rect, ctls: &mut Vec<Ctl>) {
        let mut y = Self::heading(p, s, "ov.h", "Sistema", m);
        // Som.
        let card = Rect::new(m.x, y, m.w, 116.0 * s);
        let iy = Self::card(p, s, "ov.snd.cap", "Som", card);
        p.text(21, "ov.snd.t", "Sistema", Txt::new(15.0 * s, 600, TEXT2), card.x + 20.0 * s, iy);
        p.text(21, "ov.snd.v", &format!("{}%", (self.sys_vol * 100.0).round()), Txt::new(15.0 * s, 600, TEXT).align(Align::End), card.right() - 20.0 * s, iy);
        p.slider(21, Rect::new(card.x + 20.0 * s, iy + 24.0 * s, card.w - 40.0 * s, 22.0 * s), self.sys_vol, self.focused(1, ctls));
        self.reg(p, ctls, Ctl::SysVol);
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
        if let Some(f) = self.frames {
            parts.push(format!("{:.0} FPS", f.fps));
            parts.push(format!("{:.1} ms", f.frame_ms));
            if mode == Hud::Full {
                parts.push(format!("pior {:.1} ms", f.worst_ms));
            }
        }
        parts.push(format!("CPU {:.0}%", st.cpu));
        if let Some(g) = st.gpu {
            parts.push(format!("GPU {g:.0}%"));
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
        let full = self.hud() == Hud::Full;
        ((if full { 440.0 } else { 220.0 } * s) as i32, (40.0 * s) as i32)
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
