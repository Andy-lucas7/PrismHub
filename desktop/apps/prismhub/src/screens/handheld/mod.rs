//! Modo portátil (telas de 7 a 8"), fiel ao canvas: Carrossel, Estante e Órbita, barra de ações
//! em vidro, página do jogo como folha, painel rápido e Configurações.
//!
//! O estado vive aqui; `library.rs` desenha os três estilos, `chrome.rs` o topo, a barra, a folha,
//! o painel e o splash, e `settings.rs` as configurações (que o modo tela também abre).

mod case;
mod chrome;
mod flip;
mod library;
pub mod paint;
pub mod prefs;
pub mod settings;
mod tour;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use prism_library::{Game, Platform};
use prism_ui::input::NavAction;
use prism_ui::motion::Spring;
use prism_ui::Direction;

use crate::system::controls;
use crate::system::radios::{self, RadioWhich, Radios};
use crate::system::{DeviceStatus, StatusMonitor};
use crate::ui::fx;
use paint::Painter;
pub use prefs::{LibraryStyle, Prefs};
pub(crate) use library::logo_overlay;
use settings::Settings;

/// Rótulo da aba de favoritos.
pub(crate) const FAV_TAB: &str = "Favoritos";

/// Pílula de seleção que troca com fade: apaga na anterior e acende na nova, sem deslizar.
pub(crate) struct PillFade {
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

/// Pedidos que o app resolve (o modo portátil não abre processos de jogo sozinho).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Launch(usize),
    Rescan,
    /// Abre a tela da chave do SteamGridDB e das pastas de jogos.
    Setup,
    /// Abre o menu de adicionar jogos.
    Add,
    /// Abrir o popup "Editar jogo" do jogo em foco.
    Edit,
    /// Salvar o backup da biblioteca num arquivo.
    ExportBackup,
    /// Escolher o backup a restaurar.
    PickBackup,
    /// Restaurar o backup já confirmado.
    RestoreBackup(std::path::PathBuf),
    /// Transmitir para o celular, ou parar a transmissão.
    Stream,
    /// Abre a busca (View no controle, como no modo Destaque).
    Search,
    /// Vai para a Home PC.
    Pc,
    /// Fecha o hub (o botão X do painel PrismHub).
    Quit,
    /// Abrir a lista de redes ou de aparelhos.
    NetMenu(RadioWhich),
    /// Microfone ou luz noturna, pedidos nas configurações.
    System(settings::system_page::SysCmd),
}

/// Teclas cruas além do vocabulário do prism-ui.
const VK_H: u32 = 0x48;
const VK_C: u32 = 0x43;

/// Estado do modo portátil: biblioteca, folha do jogo, painel rápido e configurações.
pub struct Handheld {
    pub prefs: Prefs,
    pub status: StatusMonitor,
    pub(crate) dev: DeviceStatus,
    /// Celular que recebe a transmissão agora (o app atualiza).
    pub(crate) casting: Option<String>,
    /// A abertura ainda cobre a tela (o app atualiza).
    pub(crate) intro: bool,
    pub gpu_name: String,

    // Biblioteca.
    tab: usize,
    tabs: Vec<(String, Option<Platform>)>,
    list: Vec<usize>,
    index: usize,
    pos: Spring,
    tab_x: PillFade,
    /// A última aba é a de Favoritos (só existe com algum favorito).
    fav_tab: bool,
    /// Entrada da aba Favoritos: 0 a 1 em 1 s (a pílula cresce e a aba aparece com fade).
    fav_show: f32,
    press: Spring,
    fav_pop: Spring,
    /// Estante: caixa virada para a contracapa (0 = capa, 1 = atrás), e de qual jogo ela é.
    flip: Spring,
    flip_on: bool,
    flip_k: usize,
    /// Cartas (Carrossel, Órbita, Fileira, Galeria): giro e balanço com o analógico.
    card: flip::CardMotion,

    /// Nome do jogo em foco na barra de ações, com troca suave.
    title: fx::Swap,
    /// Entrada do conteúdo: a aba já desenhada e quando a de agora começou a entrar.
    entered: (usize, Option<Instant>),
    /// Entrada em cascata das capas da Galeria.
    cascade: Option<Instant>,

    // Fundo: arte do jogo em foco, com troca suave.
    bg_cur: Option<PathBuf>,
    bg_prev: Option<PathBuf>,
    bg_t: Spring,

    // Folha do jogo.
    sheet: bool,
    sheet_t: Spring,
    sheet_focus: usize,
    /// Painel dos detalhes em foco (teclado/controle).
    sheet_panel: Option<usize>,

    // Painel rápido.
    quick: bool,
    /// Foco (seta/joystick) no botão do gato do cabeçalho.
    pub(crate) cat_focus: bool,
    /// Linha da grade (animada) que o estilo Grade mostra no topo.
    pub(crate) grid_row: f32,
    /// Galeria: linha do topo, jogo que a grade já viu em foco, e se a roda/hover a seguram no lugar.
    pub(crate) grid_top: f32,
    pub(crate) grid_seen: usize,
    pub(crate) grid_pin: bool,
    pub(crate) grid_rehover: bool,
    /// Foco da Grade: a capa anterior apaga e a nova acende, sem deslizar.
    pub(crate) grid_f: PillFade,
    /// Foco no topo: 0 = gato, 1..=n = abas, n+1 = botão de estilo.
    hf: Option<usize>,
    /// Foco na barra de baixo: 0 = editar, 1 = favorito, 2 = mais.
    bar: Option<usize>,
    quick_t: Spring,
    quick_focus: usize,
    /// O foco está na seta do bloco Wi-Fi/Bluetooth, e não no bloco.
    pub(crate) quick_more: bool,
    volume: Option<f32>,
    volume_rx: Option<std::sync::mpsc::Receiver<Option<f32>>>,
    brightness: Option<u8>,
    brightness_ctl: Option<controls::Brightness>,
    pending_brightness: Option<std::sync::mpsc::Receiver<Option<u8>>>,
    /// Preenchimento animado de Volume e Brilho (mola tátil, como o `ValueSlider` do Android).
    /// `None` até o valor chegar: a barra nasce no lugar, sem correr do zero.
    slider_fill: [Option<Spring>; 2],
    /// Menu de energia aberto para cima (Suspender, Hibernar, Bloquear, Reiniciar).
    power_open: bool,
    power_t: Spring,
    /// Pergunta de confirmação no centro da tela, com tudo atrás borrado.
    confirm: bool,
    confirm_act: PowerAct,
    /// 0 = cancelar, 1 = fazer a ação (já vem marcado).
    confirm_sel: usize,
    confirm_t: Spring,
    /// Botões redondos do rodapé: esticam ao passar o mouse ou receber o foco.
    close_t: Spring,
    pwr_t: Spring,
    /// Retângulos do rodapé no último quadro (fechar, desligar): base do hover.
    foot: std::cell::Cell<[paint::Rect; 2]>,
    /// Área do menu de energia somada ao botão de desligar, e se o mouse já entrou nela.
    power_zone: std::cell::Cell<paint::Rect>,
    /// Barras de volume e de brilho do painel rápido no último quadro.
    quick_bars: std::cell::Cell<[paint::Rect; 2]>,
    power_seen: bool,
    /// Altura do mouse ao entrar no botão de desligar: subir dali abre o menu.
    power_enter_y: Option<f32>,

    // Configurações.
    pub(crate) settings: Option<Settings>,
    /// As configurações que acabaram de fechar, ainda na tela até o fade terminar.
    settings_out: Option<Settings>,
    settings_t: Spring,

    // Splash de abertura do jogo.
    launching: Option<(String, Instant)>,
    splash_t: Spring,
    /// Relógio das animações contínuas (a seta que pisca, a abertura).
    clock: Instant,
    /// Duração do último quadro (s), para o que anda durante o desenho.
    pub(crate) dt: f32,

    toast: Option<(String, Instant)>,

    // Rádios (Wi-Fi e Bluetooth) lidos ao abrir o painel rápido e trocados direto.
    pub(crate) radios: Radios,
    radios_rx: Option<std::sync::mpsc::Receiver<Radios>>,
    radio_set_rx: Option<std::sync::mpsc::Receiver<(Radios, bool)>>,

    // Mouse e toque.
    drag: Option<Drag>,
    /// Posição do mouse (px da janela), para o destaque de hover.
    hover: Option<[f32; 2]>,
    /// Teclado ou controle no comando: o mouse parado não acende nada até se mexer de novo.
    hover_idle: bool,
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
    /// A Home PC está no lugar da biblioteca.
    pub away: bool,
    /// Começo da rede e da hora no cabeçalho (x, centro y, unidade), em px.
    pub status_at: (f32, f32, f32),
    /// As capas do estilo novo já estão na GPU (a troca espera, até 1 s, para não engasgar).
    pub style_warm: bool,
    style_wait: f32,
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
    Panel(usize),
    SheetBack,
    SheetPlay,
    QuickScrim,
    Quick(QuickItem),
    /// Seta dos blocos Wi-Fi/Bluetooth: abre a lista.
    QuickNet(RadioWhich),
    /// Seta '^' acima do botão de desligar: abre o menu de energia.
    PowerExpand,
    /// Botões da pergunta de confirmação.
    ConfirmYes,
    ConfirmNo,
    /// Fundo da pergunta: clicar fora cancela (sem destaque de hover).
    ConfirmScrim,
    /// Slider do painel rápido: item, x e largura da trilha.
    QuickSlider(QuickItem, f32, f32),
    SetCat(usize),
    /// Botão de fechar das configurações.
    SetClose,
    SetRow(usize),
    SetOption(usize, usize),
    /// Botão de uma coluna: linha e coluna (remapeamento, conectar e esquecer).
    SetBind(usize, usize),
    /// Aviso da senha ou do pareamento (`ui::net::dialog`).
    SetDialog(u8),
    /// Manter (ou voltar) a mudança de tela em teste.
    SetTrial(bool),
    /// Botão do topo que passa para o próximo estilo da biblioteca.
    StyleCycle,
    /// Botão do topo que vai para a Home PC.
    Pc,
    /// Gato do canto superior esquerdo: abre o painel rápido.
    Menu,
    /// Slider das configurações: linha, x e largura da trilha.
    SetSlider(usize, f32, f32),
}

impl Hit {
    /// Identidade do botão de um quadro para o outro (a posição da trilha de um slider não conta).
    pub fn key(self) -> u64 {
        let which = match self {
            Self::Card(i) | Self::Tab(i) | Self::Panel(i) | Self::SetCat(i) | Self::SetRow(i) | Self::SetSlider(i, ..) => (i, 0),
            Self::SetOption(i, j) | Self::SetBind(i, j) => (i, j),
            Self::Quick(q) | Self::QuickSlider(q, ..) => (q as usize, 0),
            Self::SetDialog(w) => (w as usize, 0),
            Self::SetTrial(keep) => (keep as usize, 0),
            Self::QuickNet(r) => (r as usize, 0),
            _ => (0, 0),
        };
        fx::key(("hh", std::mem::discriminant(&self), which))
    }
}

/// Arrasto em andamento (mouse com botão apertado ou dedo na tela).
struct Drag {
    start: [f32; 2],
    last_x: f32,
    last_y: f32,
    last_t: Instant,
    /// Velocidade horizontal (px/s), suavizada: decide o swipe.
    vel: f32,
    hit: Option<Hit>,
    moved: bool,
    pos0: f32,
    /// Arrasto vertical na caixa em foco da Estante: o giro de onde partiu (0 ou 1).
    turn: Option<f32>,
}

impl Handheld {
    pub fn new(status: StatusMonitor, gpu_name: &str) -> Self {
        let prefs = Prefs::load();
        Self {
            prefs,
            dev: status.get(),
            status,
            casting: None,
            intro: false,
            gpu_name: gpu_name.to_string(),
            tab: 0,
            tabs: vec![("Tudo".into(), None)],
            list: Vec::new(),
            index: 0,
            pos: Spring::carousel(0.0).with_rest(0.002, 0.01),
            tab_x: PillFade::new(0),
            fav_tab: false,
            fav_show: 1.0,
            press: Spring::tactile(1.0),
            fav_pop: Spring::tactile(1.0),
            flip: Spring::expand(0.0),
            flip_on: false,
            flip_k: 0,
            card: flip::CardMotion::default(),
            title: fx::Swap::default(),
            entered: (0, None),
            cascade: None,
            bg_cur: None,
            bg_prev: None,
            bg_t: Spring::expand(1.0),
            sheet: false,
            sheet_t: Spring::expand(0.0),
            sheet_focus: 0,
            sheet_panel: None,
            quick: false,
            cat_focus: false,
            grid_row: 0.0,
            grid_top: 0.0,
            grid_seen: 0,
            grid_pin: false,
            grid_rehover: false,
            grid_f: PillFade::new(0),
            hf: None,
            bar: None,
            quick_t: Spring::expand(0.0),
            quick_focus: 0,
            quick_more: false,
            volume: None,
            volume_rx: None,
            brightness: None,
            brightness_ctl: None,
            pending_brightness: None,
            slider_fill: [None, None],
            power_open: false,
            power_t: Spring::expand(0.0),
            confirm: false,
            confirm_act: PowerAct::Shutdown,
            confirm_sel: 1,
            confirm_t: Spring::expand(0.0),
            close_t: Spring::expand(0.0),
            pwr_t: Spring::expand(0.0),
            foot: std::cell::Cell::new([paint::Rect::default(); 2]),
            power_zone: std::cell::Cell::new(paint::Rect::default()),
            quick_bars: std::cell::Cell::new([paint::Rect::default(); 2]),
            power_seen: false,
            power_enter_y: None,
            settings: None,
            settings_out: None,
            settings_t: Spring::expand(0.0),
            launching: None,
            splash_t: Spring::expand(0.0),
            clock: Instant::now(),
            dt: 0.016,
            toast: None,
            radios: Radios::default(),
            radios_rx: None,
            radio_set_rx: None,
            drag: None,
            hover: None,
            hover_idle: false,
            hl: std::cell::Cell::new([0.0; 4]),
            hl_a: std::cell::Cell::new(0.0),
            hl_z: std::cell::Cell::new(0),
            hl_hit: std::cell::Cell::new(None),
            hl_t: std::cell::Cell::new(None),
            drag_step: 230.0,
            shown: None,
            style_fade: 0.0,
            away: false,
            status_at: (0.0, 0.0, 0.0),
            style_warm: false,
            style_wait: 0.0,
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
            self.style_fade = (self.style_fade + dt / 0.12).min(1.0);
            if self.style_fade >= 1.0 {
                self.style_wait += dt;
                if self.style_warm || self.style_wait > 1.0 || !want.is_handheld() || !cur.is_handheld() {
                    self.shown = Some(want);
                    self.cascade = Some(Instant::now());
                    self.style_warm = false;
                    self.style_wait = 0.0;
                }
            }
            return true;
        }
        if self.style_fade > 0.0 {
            self.style_fade = (self.style_fade - dt / 0.16).max(0.0);
            return true;
        }
        false
    }

    /// O modo portátil é o que aparece agora? (Carrossel, Estante e Órbita; os outros são o modo tela.)
    pub fn is_active(&self) -> bool {
        !self.away && self.style().is_handheld()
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
            (self.quick_focus, self.quick_more, self.power_open, self.confirm, self.confirm_sel).hash(&mut h);
            2
        } else if self.sheet {
            (self.sheet_focus, self.sheet_panel).hash(&mut h);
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

    /// Abre as configurações numa categoria.
    pub fn open_settings_at(&mut self, cat: usize) {
        if self.settings.is_none() {
            self.settings = Some(Settings::new(&self.gpu_name).with_cat(cat));
            self.settings_out = None;
            self.settings_t.set_target(1.0);
        }
    }

    /// Recalcula abas e a lista filtrada quando a biblioteca muda.
    pub fn sync_games(&mut self, games: &[Game]) {
        let keep = self.list.get(self.index).and_then(|&i| games.get(i)).map(|g| g.id.clone());
        let on = self.tabs.get(self.tab).and_then(|t| t.1.clone());
        let mut tabs: Vec<(String, Option<Platform>)> = vec![("Tudo".into(), None)];
        if !self.prefs.all_together {
            for g in games {
                if !tabs.iter().any(|(_, p)| p.as_ref() == Some(&g.platform)) {
                    tabs.push((short_platform(g.platform.label()), Some(g.platform.clone())));
                }
            }
        }
        let was_fav = self.fav_tab;
        let on_fav = was_fav && self.tab + 1 == self.tabs.len();
        self.fav_tab = !self.prefs.all_together && !self.prefs.favorites.is_empty();
        if self.fav_tab {
            tabs.push((FAV_TAB.into(), None));
            if !was_fav {
                self.fav_show = 0.0;
            }
        } else if on_fav {
            self.tab = 0;
            self.tab_x.snap(0);
        }
        self.tabs = tabs;
        // A aba escolhida é a plataforma, não a posição: uma nova que entre antes não troca o filtro.
        let keep_tab = if on_fav && self.fav_tab {
            self.tabs.len() - 1
        } else {
            on.and_then(|p| self.tabs.iter().position(|t| t.1.as_ref() == Some(&p))).unwrap_or(0)
        };
        if keep_tab != self.tab {
            self.tab = keep_tab;
            self.tab_x.snap(keep_tab);
        }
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
        let fav = self.fav_tab && self.tab + 1 == self.tabs.len();
        self.list = (0..games.len())
            .filter(|&i| if fav { self.prefs.favorites.contains(&games[i].id) } else { want.as_ref().is_none_or(|p| games[i].platform == *p) })
            .collect();
        self.index = self.index.min(self.list.len().saturating_sub(1));
        self.pos.snap(self.index as f32);
        self.flip_on = false;
        self.flip.snap(0.0);
        self.card.reset();
    }

    pub fn focused<'g>(&self, games: &'g [Game]) -> Option<&'g Game> {
        self.list.get(self.index).and_then(|&i| games.get(i))
    }

    /// O painel PrismHub está aberto (ele manda na entrada, em qualquer estilo).
    pub fn quick_open(&self) -> bool {
        self.quick
    }

    /// Abre o painel PrismHub (Esc, Home do controle, o gato do topo).
    pub fn open_quick(&mut self) {
        if self.settings.is_none() && !self.quick {
            self.set_quick(true);
        }
    }

    /// Biblioteca portátil sem nada por cima: é onde o Esc abre o painel.
    pub fn at_root(&self) -> bool {
        self.settings.is_none() && !self.quick && !self.sheet && self.launching.is_none() && self.hf.is_none() && self.bar.is_none() && !self.flip_on && !self.card.turned()
    }

    /// Teclas cruas: H abre o painel PrismHub, C as configurações.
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
        self.power_open = false;
        self.power_t.set_target(0.0);
        self.confirm = false;
        self.confirm_t.set_target(0.0);
        if open {
            self.slider_fill = [None, None];
            crate::ui::mark::wink();
            self.quick_focus = 0;
            self.quick_more = false;
            // Volume e brilho são lidos ao abrir, fora daqui: aparece o último volume, e o de agora logo chega.
            let (last, rx) = controls::volume_later();
            (self.volume, self.volume_rx) = (last, Some(rx));
            if self.radio_set_rx.is_none() {
                self.radios_rx = Some(radios::read());
            }
            if self.brightness_ctl.is_none() {
                self.brightness_ctl = Some(controls::Brightness::start());
            }
            // Relido a cada abertura: o brilho pode ter mudado pelo monitor ou pelo Windows.
            if self.pending_brightness.is_none() {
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

    /// O arquivo escolhido é um backup: a linha das configurações passa a pedir confirmação.
    pub fn offer_restore(&mut self, path: std::path::PathBuf, games: usize) {
        if let Some(s) = &mut self.settings {
            s.offer_restore(path, games);
        }
    }

    fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    /// Ação de navegação (teclado, controle). Pode pedir algo ao app.
    pub fn action(&mut self, a: NavAction, games: &[Game]) -> Option<Command> {
        self.hover_idle = true;
        if let Some(s) = &mut self.settings {
            let out = s.action(a, &mut self.prefs, &self.status, &mut self.dev, games);
            return self.settings_outcome(out, games);
        }
        if self.launching.is_some() {
            if a == NavAction::Back {
                self.dismiss_launch();
            }
            return None;
        }
        if self.quick {
            if self.confirm {
                return self.confirm_action(a);
            }
            return self.quick_action(a);
        }
        if self.sheet {
            return self.sheet_action(a, games);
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
        // Estante: R (RS no controle) vira a caixa em foco; Voltar desvira.
        if self.style() == prefs::LibraryStyle::Shelf && !self.list.is_empty() && (a == NavAction::Resume || (a == NavAction::Back && self.flip_on)) {
            self.set_flip(!self.flip_on);
            return None;
        }
        // Carta virada: Voltar desvira, como na Estante.
        if a == NavAction::Back && self.card.turned() {
            self.card.unturn();
            return None;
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
            // Como no Android (e no Destaque): X edita o visual do jogo.
            NavAction::Options if !self.list.is_empty() => return Some(Command::Edit),
            NavAction::Favorite => self.toggle_favorite(games),
            NavAction::Home => self.set_quick(true),
            NavAction::Start => self.open_settings(),
            NavAction::Help => return Some(Command::Search),
            _ => {}
        }
        None
    }

    /// O analógico esquerdo é das capas em foco (e não da navegação para cima e para baixo)?
    pub fn cards_live(&self) -> bool {
        use prefs::LibraryStyle as S;
        self.is_active()
            && matches!(self.style(), S::Carousel | S::Orbit | S::Row | S::Gallery | S::Shelf)
            && !self.list.is_empty()
            && self.settings.is_none()
            && !self.quick
            && !self.sheet
            && self.launching.is_none()
            && self.hf.is_none()
            && self.bar.is_none()
    }

    /// Analógico (-1..1): balança a carta ou a caixa em foco.
    pub fn lean(&mut self, x: f32, y: f32) {
        self.card.lean(x, y);
    }

    /// Toque seco no analógico: vira a carta em foco. Na Estante a caixa só balança (R a vira).
    pub fn flick(&mut self, dir: f32) -> bool {
        if !self.cards_live() || self.style() == prefs::LibraryStyle::Shelf {
            return false;
        }
        self.card.flick(dir, self.index);
        true
    }

    fn set_flip(&mut self, on: bool) {
        self.flip_on = on;
        if on {
            self.flip_k = self.index;
        }
        self.flip.set_target(if on { 1.0 } else { 0.0 });
    }

    /// Quanto a caixa do jogo `k` da fileira está virada.
    fn flip_of(&self, k: usize) -> f32 {
        if k == self.flip_k { self.flip.value.clamp(0.0, 1.0) } else { 0.0 }
    }

    fn set_header_focus(&mut self, f: Option<usize>) {
        if self.cat_focus && f != Some(0) {
            crate::ui::mark::focus_left();
        }
        self.hf = f;
        self.cat_focus = f == Some(0);
    }

    /// Foco no cabeçalho? O valor diz se está no último botão dele.
    pub fn header_end(&self) -> Option<bool> {
        self.hf.map(|i| i == self.tabs.len() + 2)
    }

    /// Setas no topo: gato, abas, botão de estilo e Home PC.
    fn header_action(&mut self, a: NavAction, games: &[Game]) -> Option<Command> {
        let i = self.hf?;
        let last = self.tabs.len() + 2;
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
                    self.set_header_focus(None);
                    return Some(Command::Pc);
                } else if i == last - 1 {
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

    /// Setas na barra de baixo: favorito, editar e mais.
    fn bar_action(&mut self, a: NavAction, games: &[Game]) -> Option<Command> {
        let i = self.bar?;
        match a {
            NavAction::Move(Direction::Left) => self.bar = Some(i.saturating_sub(1)),
            NavAction::Move(Direction::Right) => self.bar = Some((i + 1).min(1)),
            NavAction::Move(Direction::Up) | NavAction::Back => self.bar = None,
            NavAction::Move(Direction::Down) => {}
            NavAction::Confirm | NavAction::Options => match i {
                0 => self.toggle_favorite(games),
                _ => self.open_sheet(),
            },
            _ => {
                self.bar = None;
                return self.action(a, games);
            }
        }
        None
    }

    /// A fileira dá a volta (Órbita)?
    fn ring(&self) -> bool {
        self.style() == prefs::LibraryStyle::Orbit && self.list.len() > 1
    }

    /// Foca o jogo mais perto de `at`, uma posição contínua da fileira.
    fn land(&mut self, at: f32) {
        let n = self.list.len();
        if n == 0 {
            return;
        }
        let raw = at.round();
        let target = if self.ring() { (raw as i64).rem_euclid(n as i64) as f32 } else { raw.clamp(0.0, (n - 1) as f32) };
        if self.ring() {
            self.pos.value += target - raw;
        }
        self.index = target as usize;
        self.pos.set_target(target);
    }

    fn step_focus(&mut self, d: i32) {
        if self.list.is_empty() {
            return;
        }
        let n = self.list.len() as i32;
        if self.ring() {
            let raw = self.index as i32 + d;
            let next = raw.rem_euclid(n);
            // A posição pula junto a volta inteira, e a mola segue pelo caminho curto.
            self.pos.value += (next - raw) as f32;
            self.index = next as usize;
            self.pos.set_target(next as f32);
            return;
        }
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
        self.sheet_panel = None;
        self.sheet_t.set_target(1.0);
    }

    fn close_sheet(&mut self) {
        self.sheet = false;
        self.sheet_t.set_target(0.0);
    }

    /// Painéis dos detalhes do jogo em foco, abertos com o `shell`.
    fn open_panel(&mut self, games: &[Game], k: usize) {
        let target = self.focused(games).and_then(|g| crate::screens::tv::sections::details(g).get(k).and_then(|p| p.open.clone()));
        if let Some(t) = target {
            if let Err(e) = crate::launch::shell_open(&t) {
                self.toast(format!("Não abriu: {e}"));
            }
        }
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
        // Aba Favoritos entra (ou sai) junto com o primeiro (ou último) favorito.
        if self.prefs.favorites.is_empty() != !self.fav_tab {
            self.sync_games(games);
        } else if self.fav_tab && self.tab + 1 == self.tabs.len() {
            self.refilter(games);
        }
    }

    fn play(&mut self, games: &[Game]) -> Option<Command> {
        let &i = self.list.get(self.index)?;
        let g = games.get(i)?;
        self.launching = Some((g.title.clone(), Instant::now()));
        self.splash_t.set_target(1.0);
        self.close_sheet();
        Some(Command::Launch(i))
    }

    /// Detalhes: Jogar (0), favorito (1), editar (2); embaixo, os painéis que abrem algo.
    fn sheet_action(&mut self, a: NavAction, games: &[Game]) -> Option<Command> {
        let panels = self.focused(games).map(crate::screens::tv::sections::details).unwrap_or_default();
        let step = |from: usize, fwd: bool| crate::screens::tv::sections::next_open(&panels, from, fwd);
        match a {
            NavAction::Back => self.close_sheet(),
            NavAction::Move(Direction::Left) => match &mut self.sheet_panel {
                Some(k) => *k = step(*k, false).unwrap_or(*k),
                None => self.sheet_focus = self.sheet_focus.saturating_sub(1),
            },
            NavAction::Move(Direction::Right) => match &mut self.sheet_panel {
                Some(k) => *k = step(*k, true).unwrap_or(*k),
                None => self.sheet_focus = (self.sheet_focus + 1).min(2),
            },
            NavAction::Move(Direction::Down) => self.sheet_panel = self.sheet_panel.or_else(|| crate::screens::tv::sections::first_open(&panels)),
            NavAction::Move(Direction::Up) => self.sheet_panel = None,
            NavAction::Confirm => {
                if let Some(k) = self.sheet_panel {
                    self.open_panel(games, k);
                    return None;
                }
                self.press.snap(0.96);
                self.press.set_target(1.0);
                match self.sheet_focus {
                    0 => return Some(Command::Launch(usize::MAX)), // resolvido em `resolve`
                    1 => self.toggle_favorite(games),
                    _ => return Some(Command::Edit),
                }
            }
            NavAction::Options => return Some(Command::Edit),
            NavAction::Favorite => self.toggle_favorite(games),
            _ => {}
        }
        None
    }

    /// Itens do painel PrismHub, na ordem do foco: blocos, sliders, fechar, desligar e (aberto)
    /// o menu de energia de cima para baixo.
    fn quick_items(&self) -> Vec<QuickItem> {
        let mut v = vec![QuickItem::Wifi, QuickItem::Bluetooth];
        v.push(QuickItem::Settings);
        v.push(QuickItem::Stream);
        v.push(QuickItem::Add);
        if self.volume.is_some() {
            v.push(QuickItem::Volume);
        }
        if self.brightness.is_some() {
            v.push(QuickItem::Brightness);
        }
        v.extend([QuickItem::Close, QuickItem::Shutdown]);
        // Só ícone, no cabeçalho do painel, quando o Windows oferece modos de energia.
        if self.dev.power_mode.is_some() {
            v.push(QuickItem::Power);
        }
        if self.power_open {
            v.extend([QuickItem::Suspend, QuickItem::Hibernate, QuickItem::Lock, QuickItem::Restart]);
        }
        v
    }

    fn focus_item(&mut self, item: QuickItem) {
        if let Some(i) = self.quick_items().iter().position(|x| *x == item) {
            self.quick_focus = i;
        }
    }

    /// Abre ou fecha o menu de energia que cresce para cima do botão de desligar.
    fn set_power(&mut self, open: bool) {
        if self.power_open == open {
            return;
        }
        self.power_open = open;
        self.power_seen = false;
        self.power_t.set_target(if open { 1.0 } else { 0.0 });
        if !open {
            self.focus_item(QuickItem::Shutdown);
        }
    }

    fn open_confirm(&mut self, act: PowerAct) {
        self.confirm_act = act;
        self.confirm = true;
        // O Wi-Fi já nasce no Cancelar: a pergunta existe contra o Enter repetido.
        self.confirm_sel = usize::from(act != PowerAct::WifiOff);
        self.confirm_t.set_target(1.0);
    }

    fn close_confirm(&mut self) {
        self.confirm = false;
        self.confirm_t.set_target(0.0);
    }

    /// Faz a ação de energia (já confirmada) e fecha o painel.
    fn run_power(&mut self, act: PowerAct) {
        if act == PowerAct::WifiOff {
            self.close_confirm();
            self.toggle_radio(RadioWhich::Wifi, false);
            return;
        }
        self.set_quick(false);
        match act {
            PowerAct::Shutdown => controls::shutdown(),
            PowerAct::Suspend => controls::suspend(),
            PowerAct::Hibernate => controls::hibernate(),
            PowerAct::Restart => controls::restart(),
            PowerAct::WifiOff => {}
        }
    }

    fn confirm_action(&mut self, a: NavAction) -> Option<Command> {
        match a {
            NavAction::Back | NavAction::Home => self.close_confirm(),
            NavAction::Move(Direction::Left) => self.confirm_sel = 0,
            NavAction::Move(Direction::Right) => self.confirm_sel = 1,
            NavAction::Confirm => {
                if self.confirm_sel == 1 {
                    self.run_power(self.confirm_act);
                } else {
                    self.close_confirm();
                }
            }
            _ => {}
        }
        None
    }

    fn quick_action(&mut self, a: NavAction) -> Option<Command> {
        let items = self.quick_items();
        let cur = items.get(self.quick_focus).copied().unwrap_or(QuickItem::Wifi);
        match a {
            NavAction::Options => return net_of(cur).map(Command::NetMenu),
            // Gatilhos: só com o foco numa barra.
            NavAction::PagePrev | NavAction::PageNext if cur.is_slider() => {
                self.nudge_slider(cur, if a == NavAction::PageNext { 0.05 } else { -0.05 });
            }
            NavAction::Back if self.power_open => self.set_power(false),
            NavAction::Back | NavAction::Home => self.set_quick(false),
            NavAction::Move(dir) => {
                let tiles = 4usize;
                let sliders: Vec<usize> = items.iter().enumerate().filter(|(_, x)| x.is_slider()).map(|(i, _)| i).collect();
                let close = items.iter().position(|x| *x == QuickItem::Close).unwrap_or(tiles);
                let f = self.quick_focus;
                // Wi-Fi e Bluetooth: o bloco e a seta são duas paradas, lado a lado.
                let more = std::mem::take(&mut self.quick_more);
                match (cur, dir) {
                    (QuickItem::Wifi | QuickItem::Bluetooth, Direction::Right) if !more => {
                        self.quick_more = true;
                        return None;
                    }
                    (QuickItem::Wifi | QuickItem::Bluetooth, Direction::Left) if more => return None,
                    (QuickItem::Bluetooth, Direction::Left) => {
                        self.quick_focus = f - 1;
                        self.quick_more = true;
                        return None;
                    }
                    _ => {}
                }
                let last_above = sliders.last().copied().unwrap_or(tiles);
                match (cur, dir) {
                    (QuickItem::Power, Direction::Down) => self.quick_focus = 1,
                    (QuickItem::Power, _) => {}
                    (QuickItem::Wifi | QuickItem::Bluetooth, Direction::Up) => self.focus_item(QuickItem::Power),
                    (c, Direction::Left | Direction::Right) if c.is_slider() => {
                        self.nudge_slider(cur, if dir == Direction::Right { 0.05 } else { -0.05 });
                    }
                    (_, Direction::Left) if f < tiles && f % 2 == 1 => self.quick_focus -= 1,
                    (_, Direction::Right) if f < tiles && f.is_multiple_of(2) => self.quick_focus += 1,
                    (QuickItem::Add, Direction::Down) => self.quick_focus = sliders.first().copied().unwrap_or(close),
                    (QuickItem::Add, Direction::Up) => self.quick_focus = 2,
                    (QuickItem::Add, _) => {}
                    (QuickItem::Close, Direction::Right) => self.focus_item(QuickItem::Shutdown),
                    (QuickItem::Shutdown, Direction::Left) => self.focus_item(QuickItem::Close),
                    // Seta para cima no botão de desligar: o menu de energia cresce para cima.
                    (QuickItem::Shutdown, Direction::Up) => {
                        self.set_power(true);
                        self.focus_item(QuickItem::Restart);
                    }
                    (QuickItem::Suspend | QuickItem::Hibernate | QuickItem::Lock | QuickItem::Restart, Direction::Up) => {
                        if cur != QuickItem::Suspend {
                            self.quick_focus -= 1;
                        }
                    }
                    (QuickItem::Suspend | QuickItem::Hibernate | QuickItem::Lock, Direction::Down) => self.quick_focus += 1,
                    (QuickItem::Restart, Direction::Down) => self.focus_item(QuickItem::Shutdown),
                    (QuickItem::Close, Direction::Up) => self.quick_focus = last_above,
                    (_, Direction::Down) => {
                        self.quick_focus = if f < 2 {
                            f + 2
                        } else if f < tiles {
                            tiles
                        } else if cur.is_slider() {
                            sliders.iter().copied().find(|&s| s > f).unwrap_or(close)
                        } else {
                            f
                        };
                    }
                    (_, Direction::Up) => {
                        self.quick_focus = if cur.is_slider() {
                            sliders.iter().rev().copied().find(|&s| s < f).unwrap_or(tiles)
                        } else if f >= 2 && f < tiles {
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
                if self.quick_more {
                    if let Some(which) = net_of(cur) {
                        return Some(Command::NetMenu(which));
                    }
                }
                match cur {
                    QuickItem::Wifi => match self.radios.wifi {
                        Some(true) => self.open_confirm(PowerAct::WifiOff),
                        Some(false) => self.toggle_radio(RadioWhich::Wifi, true),
                        // Sem Wi-Fi, a página de rede mostra o cabo.
                        None => {
                            self.set_quick(false);
                            self.open_settings_at(settings::NETWORK);
                        }
                    },
                    QuickItem::Bluetooth => match self.radios.bluetooth {
                        Some(on) => self.toggle_radio(RadioWhich::Bluetooth, !on),
                        None => {
                            self.set_quick(false);
                            self.open_settings_at(settings::BLUETOOTH);
                        }
                    },
                    QuickItem::Stream => {
                        self.set_quick(false);
                        return Some(Command::Stream);
                    }
                    QuickItem::Settings => {
                        self.set_quick(false);
                        self.open_settings();
                    }
                    QuickItem::Power => {
                        if let Some(m) = self.dev.power_mode {
                            if self.status.set_power_mode(m.next()) {
                                self.dev = self.status.get();
                                // O botão é só ícone: o aviso diz qual modo ficou.
                                self.toast(format!("Modo de energia: {}", m.next().label()));
                            } else {
                                self.toast("O Windows não deixou trocar o modo de energia");
                            }
                        }
                    }
                    QuickItem::Add => {
                        self.set_quick(false);
                        return Some(Command::Add);
                    }
                    QuickItem::Volume | QuickItem::Brightness => {}
                    QuickItem::Close => return Some(Command::Quit),
                    QuickItem::Shutdown => self.open_confirm(PowerAct::Shutdown),
                    QuickItem::Suspend => self.open_confirm(PowerAct::Suspend),
                    QuickItem::Hibernate => self.open_confirm(PowerAct::Hibernate),
                    QuickItem::Restart => self.open_confirm(PowerAct::Restart),
                    // Bloquear só volta para a tela de bloqueio: sem pergunta.
                    QuickItem::Lock => {
                        self.set_quick(false);
                        controls::lock();
                    }
                }
            }
            _ => {}
        }
        None
    }

    /// O deslizador que o mouse ou o dedo está segurando.
    pub(super) fn dragged_slider(&self) -> Option<QuickItem> {
        match self.drag.as_ref()?.hit {
            Some(Hit::QuickSlider(item, ..)) => Some(item),
            _ => None,
        }
    }

    /// Onde o preenchimento está agora (0..1).
    pub(super) fn slider_fill(&self, item: QuickItem, value: f32) -> f32 {
        let i = usize::from(item == QuickItem::Brightness);
        self.slider_fill[i].map_or(value, |s| s.value).clamp(0.0, 1.0)
    }

    /// Arrastando, a barra segue o dedo; solta, ou com o valor mudado pelo controle, assenta na mola.
    fn step_sliders(&mut self, dt: f32, reduced: bool) -> bool {
        let dragged = self.dragged_slider();
        let values = [(QuickItem::Volume, self.volume), (QuickItem::Brightness, self.brightness.map(|b| b as f32 / 100.0))];
        let mut moving = false;
        for (slot, (item, value)) in self.slider_fill.iter_mut().zip(values) {
            let Some(v) = value else {
                *slot = None;
                continue;
            };
            let s = slot.get_or_insert_with(|| Spring::tactile(v));
            if reduced || dragged == Some(item) {
                s.snap(v);
            } else {
                s.set_target(v);
                moving |= s.step(dt);
            }
        }
        moving
    }

    fn nudge_slider(&mut self, item: QuickItem, step: f32) {
        match item {
            QuickItem::Volume => {
                let v = (self.volume.unwrap_or(0.5) + step).clamp(0.0, 1.0);
                controls::volume_to(v);
                self.volume = Some(v);
                self.volume_rx = None;
            }
            QuickItem::Brightness => {
                let b = (self.brightness.unwrap_or(50) as f32 + step * 100.0).clamp(0.0, 100.0).round() as u8;
                self.brightness = Some(b);
                self.pending_brightness = None;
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

    /// Bloco Wi-Fi/Bluetooth sob o ponteiro (botão direito e toque longo).
    pub fn net_at(&self, x: f32, y: f32, hits: &[(u32, paint::Rect, Hit)]) -> Option<RadioWhich> {
        match Self::topmost(hits, x, y)? {
            Hit::Quick(i) => net_of(i),
            Hit::QuickNet(w) => Some(w),
            _ => None,
        }
    }

    /// Relê Wi-Fi e Bluetooth (o menu de rede pode ter mudado).
    /// Entrega às configurações o que o app mantém. Sem elas abertas, nada.
    pub fn sync_system(&mut self, hwnd: isize, shared: settings::system_page::Shared) {
        if let Some(s) = &mut self.settings {
            s.sync_system(hwnd, shared);
        }
    }

    pub fn take_system_error(&mut self) -> Option<&'static str> {
        self.settings.as_mut()?.system.take_error()
    }

    pub fn refresh_radios(&mut self) {
        self.radios_rx = Some(radios::read());
    }

    /// Botão do mouse (ou dedo) desceu em (x, y), px da janela.
    pub fn pointer_down(&mut self, x: f32, y: f32, hits: &[(u32, paint::Rect, Hit)], games: &[Game]) -> Option<Command> {
        let hit = Self::topmost(hits, x, y);
        self.drag = Some(Drag { start: [x, y], last_x: x, last_y: y, last_t: Instant::now(), vel: 0.0, hit, moved: false, pos0: self.pos.value, turn: None });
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
            if d.turn.is_some() {
                self.set_flip(self.flip_on);
                return;
            }
            if d.moved && !self.list.is_empty() {
                self.land(self.pos.value);
            }
        }
    }

    pub fn pointer_move(&mut self, x: f32, y: f32, games: &[Game]) -> Option<Command> {
        let moved = self.hover.is_none_or(|[hx, hy]| (hx - x).abs() + (hy - y).abs() > 3.0);
        if moved && (self.hf.is_some() || self.bar.is_some()) {
            self.set_header_focus(None);
            self.bar = None;
        }
        self.hover_idle &= !moved;
        // Parado, guarda de onde saiu: um movimento lento também soma os 3 px.
        if !self.hover_idle {
            self.hover = Some([x, y]);
        }
        // Passar o mouse no botão de desligar e subir abre o menu de energia (sem clicar).
        if self.quick && !self.confirm && !self.power_open && self.drag.is_none() {
            let [_, pr] = self.foot.get();
            let zone = paint::Rect::new(pr.x, pr.y - pr.h * 0.7, pr.w, pr.h * 1.7);
            if x >= zone.x && x <= zone.right() && y >= zone.y && y <= zone.bottom() {
                let y0 = *self.power_enter_y.get_or_insert(y);
                if y < y0 - 14.0 {
                    self.set_power(true);
                }
            } else {
                self.power_enter_y = None;
            }
        }
        // O menu de energia fecha quando o mouse, que já esteve nele, sai da área.
        if self.power_open && !self.confirm {
            let z = self.power_zone.get();
            if x >= z.x && x <= z.right() && y >= z.y && y <= z.bottom() {
                self.power_seen = true;
            } else if self.power_seen {
                self.set_power(false);
            }
        }
        let modal = self.settings.is_some() || self.quick || self.sheet;
        let step = self.drag_step.max(1.0);
        let shelf = self.style() == prefs::LibraryStyle::Shelf;
        let ring = self.ring();
        let Some(d) = &mut self.drag else { return None };
        let now = Instant::now();
        let dt = now.duration_since(d.last_t).as_secs_f32().max(1e-3);
        d.vel = d.vel * 0.6 + (x - d.last_x) / dt * 0.4;
        d.last_x = x;
        let step_y = y - std::mem::replace(&mut d.last_y, y);
        d.last_t = now;
        let (dx, dy) = (x - d.start[0], y - d.start[1]);
        if !d.moved && dx.hypot(dy) > 10.0 {
            d.moved = true;
            // Para cima ou para baixo na caixa em foco da Estante: ela gira junto com o dedo.
            if !modal && shelf && dy.abs() > dx.abs() && d.hit == Some(Hit::Card(self.index)) {
                let from = if self.flip_on && self.flip_k == self.index { 1.0 } else { 0.0 };
                d.turn = Some(from);
                self.flip_k = self.index;
            }
        }
        if let Some(from) = d.turn {
            let t = dy.abs() / (step * 3.0);
            self.flip.snap(if from < 0.5 { t } else { 1.0 - t }.clamp(0.0, 1.0));
            return None;
        }
        match d.hit {
            Some(Hit::QuickSlider(item, tx, tw)) => {
                self.set_slider(item, (x - tx) / tw.max(1.0));
                None
            }
            // Arrastar para cima a partir do botão de desligar abre o menu de energia.
            Some(Hit::Quick(QuickItem::Shutdown) | Hit::PowerExpand) if dy < -14.0 && !self.power_open && !self.confirm => {
                self.set_power(true);
                None
            }
            Some(h @ Hit::SetSlider(..)) => self.settings_click(h, x, games),
            _ if self.settings.is_some() => {
                if d.moved {
                    if let Some(s) = &mut self.settings {
                        s.drag(step_y);
                    }
                }
                None
            }
            Some(Hit::Card(_)) | None if !modal && d.moved && !self.list.is_empty() => {
                // A fileira segue o dedo (com resistência nas pontas).
                let max = (self.list.len() - 1) as f32;
                let raw = d.pos0 - dx / step;
                // A órbita não tem pontas.
                let p = if ring { raw } else if raw < 0.0 { raw * 0.35 } else if raw > max { max + (raw - max) * 0.35 } else { raw };
                self.pos.snap(p);
                None
            }
            _ => None,
        }
    }

    pub fn pointer_up(&mut self, x: f32, _y: f32, games: &[Game]) -> Option<Command> {
        let d = self.drag.take()?;
        if let Some(from) = d.turn {
            // Um quarto do caminho já basta para completar o giro; menos que isso, volta.
            self.set_flip(if from < 0.5 { self.flip.value > 0.25 } else { self.flip.value > 0.75 });
            return None;
        }
        if d.moved {
            let modal = self.settings.is_some() || self.quick || self.sheet;
            if matches!(d.hit, Some(Hit::Card(_)) | None) && !modal && !self.list.is_empty() {
                // Swipe: a velocidade empurra alguns jogos além de onde o dedo soltou.
                let fling = (d.vel / self.drag_step.max(1.0) * 0.18).clamp(-6.0, 6.0);
                self.land(self.pos.value - fling);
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
        if self.quick && self.confirm {
            self.confirm_sel = if down { 1 } else { 0 };
            return None;
        }
        if self.quick {
            let item = self.quick_items().get(self.quick_focus).copied();
            // Sobre o botão de desligar: a roda para cima abre o menu; com ele aberto, troca o item.
            let over_power = self.hover.is_some_and(|[x, y]| {
                let z = self.power_zone.get();
                let [_, pr] = self.foot.get();
                (x >= z.x && x <= z.right() && y >= z.y && y <= z.bottom()) || (x >= pr.x && x <= pr.right() && y >= pr.y - pr.h * 0.7 && y <= pr.bottom())
            });
            if self.power_open {
                let sub = [QuickItem::Suspend, QuickItem::Hibernate, QuickItem::Lock, QuickItem::Restart];
                let at = item.and_then(|i| sub.iter().position(|s| *s == i));
                let next = match (at, down) {
                    (None, true) => 0,
                    (None, false) => 3,
                    (Some(k), true) => (k + 1).min(3),
                    (Some(k), false) => k.saturating_sub(1),
                };
                self.focus_item(sub[next]);
                return None;
            }
            if over_power && !down {
                self.set_power(true);
                self.focus_item(QuickItem::Restart);
                return None;
            }
            // A roda só mexe no valor com o mouse exatamente em cima da barra.
            let bar = self.hover.and_then(|[x, y]| self.quick_bars.get().iter().position(|b| x >= b.x && x <= b.right() && y >= b.y && y <= b.y + b.h));
            if let Some(i) = bar {
                self.nudge_slider([QuickItem::Volume, QuickItem::Brightness][i], if down { -0.05 } else { 0.05 });
            }
            return None;
        }
        if self.sheet {
            let panels = self.focused(games).map(crate::screens::tv::sections::details).unwrap_or_default();
            self.sheet_panel = if down { crate::screens::tv::sections::first_open(&panels) } else { None };
            return None;
        }
        if self.style() == prefs::LibraryStyle::Gallery && !self.list.is_empty() {
            self.scroll_rows(if down { 1 } else { -1 }, false);
            return None;
        }
        self.step_focus(if down { 1 } else { -1 });
        None
    }

    /// Leva o foco para a capa sob (x, y), se houver (botão direito e toque longo).
    pub fn focus_card_at(&mut self, x: f32, y: f32, hits: &[(u32, paint::Rect, Hit)]) {
        if self.sheet {
            return;
        }
        if let Some(Hit::Card(k)) = Self::topmost(hits, x, y) {
            if k < self.list.len() && k != self.index {
                self.index = k;
                self.pos.set_target(k as f32);
            }
        }
    }

    /// Galeria: passar o mouse sobre uma capa a seleciona, sem rolar a grade.
    pub fn hover_card(&mut self, k: usize) {
        if self.style() != prefs::LibraryStyle::Gallery || self.settings.is_some() || self.quick || self.sheet || self.drag.is_some() {
            return;
        }
        if k < self.list.len() && k != self.index {
            self.index = k;
            self.pos.set_target(k as f32);
            self.grid_seen = k;
            self.grid_pin = true;
        }
    }

    /// Galeria: rola `dir` linhas (+ = para baixo). A roda deixa a seleção ao hover; o analógico
    /// direito (`pick`) leva o foco para a mesma coluna da linha visível mais próxima.
    pub fn scroll_rows(&mut self, dir: i32, pick: bool) {
        if self.style() != prefs::LibraryStyle::Gallery || self.list.is_empty() || self.settings.is_some() || self.quick || self.sheet {
            return;
        }
        let cols = library::GRID_COLS;
        let rows_vis = library::GRID_ROWS_VISIBLE;
        let max_top = ((self.list.len() - 1) / cols).saturating_sub(rows_vis - 1) as f32;
        if !self.grid_pin {
            self.grid_top = (self.index / cols) as f32;
        }
        let from = self.grid_top;
        self.grid_top = (self.grid_top + dir as f32).clamp(0.0, max_top);
        self.grid_pin = true;
        if self.grid_top == from {
            return;
        }
        if pick {
            let top = self.grid_top as usize;
            let row = (self.index / cols).clamp(top, top + rows_vis - 1);
            let t = (row * cols + self.index % cols).min(self.list.len() - 1);
            if t != self.index {
                self.index = t;
                self.pos.set_target(t as f32);
                self.grid_seen = t;
            }
        } else if self.hover.is_some() {
            self.grid_rehover = true;
        }
    }

    fn click(&mut self, hit: Hit, x: f32, games: &[Game]) -> Option<Command> {
        use prism_cat::sound::Sfx;
        match hit {
            // Sem som próprio: cobre o fundo, ou é arrasto/foco (o foco já soa quando muda).
            Hit::Block | Hit::Card(_) | Hit::QuickSlider(..) | Hit::SetSlider(..) => {}
            Hit::Tab(_) | Hit::SetCat(_) => crate::sfx::intent(Sfx::Section),
            Hit::Fav | Hit::StyleCycle => crate::sfx::intent(Sfx::Layout),
            Hit::SheetBack | Hit::SetClose | Hit::QuickScrim | Hit::ConfirmNo | Hit::ConfirmScrim => crate::sfx::intent(Sfx::Back),
            _ => crate::sfx::intent(Sfx::Select),
        }
        if let Some((_, at)) = &self.launching {
            // Sem botão de cancelar: depois de um tempo esperando, um toque desiste.
            if at.elapsed() > Duration::from_secs(5) {
                self.dismiss_launch();
            }
            return None;
        }
        self.press.snap(0.96);
        self.press.set_target(1.0);
        match hit {
            Hit::Block => {
                if self.power_open && !self.confirm {
                    self.set_power(false);
                }
                None
            }
            Hit::PowerExpand => {
                self.set_power(true);
                None
            }
            Hit::ConfirmYes => {
                self.confirm_sel = 1;
                self.confirm_action(NavAction::Confirm)
            }
            Hit::ConfirmNo | Hit::ConfirmScrim => {
                self.close_confirm();
                None
            }
            Hit::Card(k) => {
                if k == self.index && (self.flip_on || self.card.turned()) {
                    // Lendo o verso, o toque só desvira: não abre o jogo sem querer.
                    self.set_flip(false);
                    self.card.unturn();
                } else if k == self.index {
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
            Hit::Pc => Some(Command::Pc),
            Hit::Panel(k) => {
                self.sheet_panel = Some(k);
                self.open_panel(games, k);
                None
            }
            Hit::Edit => Some(Command::Edit),
            Hit::SheetPlay => Some(Command::Launch(usize::MAX)),
            Hit::SheetBack => {
                self.close_sheet();
                None
            }
            Hit::QuickScrim => {
                if self.power_open {
                    self.set_power(false);
                } else {
                    self.set_quick(false);
                }
                None
            }
            Hit::QuickNet(w) => Some(Command::NetMenu(w)),
            Hit::Quick(item) => {
                if let Some(i) = self.quick_items().iter().position(|x| *x == item) {
                    self.quick_focus = i;
                    self.quick_more = false;
                    return self.quick_action(NavAction::Confirm);
                }
                None
            }
            Hit::QuickSlider(item, tx, tw) => {
                self.set_slider(item, (x - tx) / tw.max(1.0));
                None
            }
            h @ (Hit::SetClose | Hit::SetCat(_) | Hit::SetRow(_) | Hit::SetOption(..) | Hit::SetBind(..) | Hit::SetSlider(..) | Hit::SetTrial(_) | Hit::SetDialog(_)) => self.settings_click(h, x, games),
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
                crate::prof::span("gravar preferências", || self.prefs.save());
                self.settings_out = self.settings.take();
                self.settings_t.set_target(0.0);
                crate::prof::span("refazer a lista", || self.sync_games(games));
                None
            }
            settings::Outcome::Rescan => Some(Command::Rescan),
            settings::Outcome::Setup => Some(Command::Setup),
            settings::Outcome::Add => Some(Command::Add),
            settings::Outcome::ExportBackup => {
                self.prefs.save();
                Some(Command::ExportBackup)
            }
            settings::Outcome::PickBackup => Some(Command::PickBackup),
            settings::Outcome::System(c) => Some(Command::System(c)),
            settings::Outcome::RestoreBackup(p) => Some(Command::RestoreBackup(p)),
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

    /// A abertura de um jogo está na tela, esperando por ele.
    pub fn waiting_launch(&self) -> bool {
        self.launching.is_some()
    }

    /// O jogo chegou à tela (ou não abriu, ou a espera foi cancelada).
    pub fn dismiss_launch(&mut self) {
        self.launching = None;
        self.splash_t.snap(0.0);
    }

    /// Liga a abertura (se já não estiver na tela).
    pub fn show_launch(&mut self, title: &str) {
        if self.launching.is_none() {
            self.launching = Some((title.to_string(), Instant::now()));
            self.splash_t.set_target(1.0);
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
        self.dt = dt;
        let new_dev = self.status.get();
        let mut moving = new_dev != self.dev;
        self.dev = new_dev;
        if self.fav_show < 1.0 {
            self.fav_show = (self.fav_show + dt).min(1.0);
            moving = true;
        }
        if let Some(rx) = &self.radios_rx {
            fx::slow_frame();
            if let Ok(r) = rx.try_recv() {
                self.radios = r;
                self.radios_rx = None;
            }
        }
        if let Some(rx) = &self.radio_set_rx {
            fx::slow_frame();
            if let Ok((r, ok)) = rx.try_recv() {
                self.radios = r;
                self.radio_set_rx = None;
                if !ok {
                    self.toast("O Windows não deixou mudar esse rádio");
                }
            }
        }
        if let Some(rx) = &self.volume_rx {
            fx::slow_frame();
            if let Ok(v) = rx.try_recv() {
                self.volume = v;
                self.volume_rx = None;
                moving = true;
            }
        }
        if let Some(rx) = &self.pending_brightness {
            fx::slow_frame();
            if let Ok(b) = rx.try_recv() {
                self.brightness = b;
                self.pending_brightness = None;
                moving = true;
            }
        }
        if self.quick {
            // Os botões redondos do rodapé esticam com o mouse em cima ou com o foco; a seta '^'
            // pisca em fade enquanto o menu de energia está fechado.
            let [cr, pr] = self.foot.get();
            let over = |r: paint::Rect| self.hover.is_some_and(|[x, y]| x >= r.x && x <= r.right() && y >= r.y && y <= r.bottom());
            let focus = self.quick_items().get(self.quick_focus).copied();
            let free = !self.confirm;
            let (c, w) = (free && (over(cr) || focus == Some(QuickItem::Close)), free && (over(pr) || focus == Some(QuickItem::Shutdown)));
            self.close_t.set_target(if c { 1.0 } else { 0.0 });
            self.pwr_t.set_target(if w { 1.0 } else { 0.0 });
            fx::slow_frame();
        } else {
            self.close_t.set_target(0.0);
            self.pwr_t.set_target(0.0);
        }
        let rm = self.prefs.reduced_motion;
        moving |= self.step_sliders(dt, rm);
        // Mudou o jogo em foco ou o estilo: a caixa volta a mostrar a capa.
        if self.flip_on && (self.index != self.flip_k || self.style() != prefs::LibraryStyle::Shelf) {
            self.set_flip(false);
        }
        if !matches!(self.style(), prefs::LibraryStyle::Carousel | prefs::LibraryStyle::Orbit | prefs::LibraryStyle::Row | prefs::LibraryStyle::Gallery) {
            self.card.unturn();
        }
        moving |= self.card.step(dt, rm, self.index);
        for s in [
            &mut self.pos,
            &mut self.tab_x.t,
            &mut self.grid_f.t,
            &mut self.press,
            &mut self.fav_pop,
            &mut self.flip,
            &mut self.bg_t,
            &mut self.sheet_t,
            &mut self.quick_t,
            &mut self.power_t,
            &mut self.confirm_t,
            &mut self.close_t,
            &mut self.pwr_t,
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
            moving |= st.step(dt, rm, &mut self.prefs, &self.dev);
        } else if self.settings_t.value <= 0.01 {
            self.settings_out = None;
        }
        // Splash: fica até o jogo aparecer (`dismiss_launch`).
        moving |= self.launching.is_some();
        if let Some((_, t)) = &self.toast {
            // Só a entrada e a saída mudam; no meio basta notar a hora de sumir.
            if (chrome::TOAST_IN..chrome::TOAST_OUT).contains(&t.elapsed().as_secs_f32()) {
                fx::frame_at(*t + Duration::from_secs_f32(chrome::TOAST_OUT));
            } else {
                moving = true;
            }
            if t.elapsed() > Duration::from_millis(2600) {
                self.toast = None;
            }
        }
        moving
    }

    /// Desenha o modo portátil inteiro (ou só as configurações, se o modo tela as abriu).
    /// `true` = algo que anda durante o desenho ainda não chegou ao fim (pedir outro quadro).
    pub fn draw(&mut self, p: &mut Painter<'_>, games: &[Game], scanning: bool, scale: f32) -> bool {
        library::UI_SCALE.store(self.prefs.ui_scale.to_bits(), std::sync::atomic::Ordering::Relaxed);
        if self.is_active() {
            library::draw(self, p, games, scanning, scale);
            chrome::draw(self, p, games, scale);
        } else {
            // Em qualquer estilo o painel PrismHub é o mesmo, desenhado por cima da tela.
            chrome::draw_overlay(self, p);
        }
        if self.settings_open() {
            let t = self.settings_t.value.clamp(0.0, 1.0);
            if let Some(s) = self.settings.as_mut().or(self.settings_out.as_mut()) {
                s.draw(p, &self.prefs, &self.dev, games, t, scale);
            }
        }
        let hl = self.draw_highlight(p);
        let rows = self.style() == LibraryStyle::Gallery && (self.grid_row - self.grid_top).abs() > 0.002;
        hl || rows
    }

    /// Quanto o botão `h` está aceso (foco ou mouse), 0..1.
    fn lit(&self, h: Hit) -> f32 {
        if self.hl_hit.get() == Some(h) { self.hl_a.get() } else { 0.0 }
    }

    /// Destaque único e animado: segue o foco do teclado/controle ou o botão sob o mouse,
    /// apagando no botão atual e acendendo no próximo (fade, sem deslizar). `true` = ainda mudando.
    fn draw_highlight(&self, p: &mut Painter<'_>) -> bool {
        let now = Instant::now();
        let dt = self.hl_t.get().map_or(0.016, |t| now.duration_since(t).as_secs_f32()).clamp(0.001, 0.1);
        self.hl_t.set(Some(now));
        let u = (p.size().1 / 800.0).max(0.5);
        let mut target: Option<(u32, paint::Rect, Hit)> = None;
        if !(self.sheet || self.quick || self.settings_open()) {
            let want = if let Some(i) = self.hf {
                if i == 0 { None } else if i == self.tabs.len() + 1 { Some(Hit::StyleCycle) } else if i > self.tabs.len() { Some(Hit::Pc) } else { Some(Hit::Tab(i - 1)) }
            } else {
                self.bar.map(|i| [Hit::Fav, Hit::More][i.min(1)])
            };
            if let Some(want) = want {
                target = p.hits.iter().filter(|(_, _, h)| *h == want).max_by_key(|(z, _, _)| *z).map(|(z, r, _)| (*z, *r, want));
                if let Some((_, r, _)) = target {
                    crate::ui::fx::mark_focus(r);
                }
            }
        }
        if target.is_none() && self.hf.is_none() && self.bar.is_none() {
            if let Some([x, y]) = self.hover.filter(|_| !self.hover_idle && !self.drag.as_ref().is_some_and(|d| d.moved)) {
                let mut best: Option<(u32, paint::Rect, Hit)> = None;
                for (z, r, h) in p.hits.iter() {
                    if x >= r.x && x <= r.right() && y >= r.y && y <= r.bottom() && best.is_none_or(|(bz, _, _)| *z >= bz) {
                        best = Some((*z, *r, *h));
                    }
                }
                if let Some((hz, r, h)) = best {
                    let button = matches!(
                        h,
                        Hit::Tab(_) | Hit::Fav | Hit::More | Hit::Panel(_) | Hit::Edit | Hit::StyleCycle | Hit::Pc | Hit::Menu | Hit::SheetBack
                            | Hit::ConfirmYes | Hit::ConfirmNo | Hit::SetCat(_) | Hit::SetClose | Hit::SetRow(_) | Hit::SetOption(..)
                    );
                    // Fechar e desligar têm o próprio efeito (esticam, o X fica vermelho).
                    let own = matches!(h, Hit::Quick(QuickItem::Close | QuickItem::Shutdown));
                    let quick_row = matches!(h, Hit::Quick(_)) && !own;
                    if (button || quick_row) && !own {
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
        if target.is_none() && alpha < 0.02 {
            alpha = 0.0;
        } else if target.is_some() && alpha > 0.995 {
            alpha = 1.0;
        }
        let busy = alpha != self.hl_a.get();
        self.hl_hit.set(hit);
        self.hl.set(cur);
        self.hl_a.set(alpha);
        self.hl_z.set(z);
        if alpha < 0.02 {
            return busy;
        }
        // Botões de apertar ficam brancos no próprio desenho; o realce fica para os seletores.
        if hit.is_some_and(push_button) {
            return busy;
        }
        let r = paint::Rect::new(cur[0], cur[1], cur[2], cur[3]);
        let fu = library::Frame::new(p).u;
        let radius = match hit {
            // O destaque tem o mesmo raio do bloco que ele cobre.
            Some(Hit::Quick(QuickItem::Suspend | QuickItem::Hibernate | QuickItem::Lock | QuickItem::Restart)) => 16.0 * fu,
            Some(Hit::Quick(QuickItem::Power)) => r.h * 0.5,
            Some(Hit::Quick(_)) => 20.0 * fu,
            // Blocos quadrados: a curva do próprio bloco (nada de virar pílula ou círculo).
            Some(Hit::Panel(_)) => 18.0 * fu,
            Some(Hit::SetCat(_)) => r.h * (20.0 / 64.0),
            Some(Hit::SetRow(_)) => 14.0 * u,
            // O resto é redondo ou pílula.
            _ => r.h.min(r.w) * 0.5,
        };
        p.rect(z + 2, r, radius, [1.0, 1.0, 1.0, 0.13 * alpha]);
        p.stroke(z + 3, r, radius, 1.5 * u, [1.0, 1.0, 1.0, 0.5 * alpha]);
        busy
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
    /// Transmitir para o celular (ou parar).
    Stream,
    /// Linha inteira "Adicionar jogos", logo abaixo dos blocos.
    Add,
    Volume,
    Brightness,
    /// Fechar o hub (botão redondo com X).
    Close,
    /// Botão redondo de desligar (abre a pergunta; a seta '^' abre o menu de energia).
    Shutdown,
    Suspend,
    Hibernate,
    Lock,
    Restart,
}

/// Ações de energia que pedem confirmação.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerAct {
    Shutdown,
    Suspend,
    Hibernate,
    Restart,
    /// Desligar o Wi-Fi: é o primeiro foco do painel, e um Enter a mais derrubava a rede.
    WifiOff,
}

impl PowerAct {
    pub fn title(self) -> &'static str {
        match self {
            PowerAct::Shutdown => "Desligar o computador?",
            PowerAct::Suspend => "Suspender o computador?",
            PowerAct::Hibernate => "Hibernar o computador?",
            PowerAct::Restart => "Reiniciar o computador?",
            PowerAct::WifiOff => "Desligar o Wi-Fi?",
        }
    }
    pub fn body(self) -> &'static str {
        match self {
            PowerAct::Shutdown => "O Windows fecha todos os apps e desliga. Salve o que estiver aberto antes.",
            PowerAct::Suspend => "O computador entra em espera e volta de onde parou ao ser acordado.",
            PowerAct::Hibernate => "Tudo é salvo no disco e o computador desliga. Ao ligar, o Windows volta como estava.",
            PowerAct::Restart => "O Windows fecha todos os apps e reinicia. Salve o que estiver aberto antes.",
            PowerAct::WifiOff => "O computador sai da rede: downloads, jogos online e o celular param até você religar.",
        }
    }
    pub fn button(self) -> &'static str {
        match self {
            PowerAct::Shutdown => "Desligar",
            PowerAct::Suspend => "Suspender",
            PowerAct::Hibernate => "Hibernar",
            PowerAct::Restart => "Reiniciar",
            PowerAct::WifiOff => "Desligar",
        }
    }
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
    [&a.cover, &a.wide, &a.hero].into_iter().flatten().find(|p| is_image(p)).cloned().or_else(|| crate::ui::procedural::cover(g))
}

/// Arte larga para a Órbita e a folha.
pub(crate) fn wide_art(g: &Game) -> Option<PathBuf> {
    let a = &g.art;
    [&a.hero, &a.wide, &a.cover].into_iter().flatten().find(|p| is_image(p)).cloned().or_else(|| crate::ui::procedural::wide(g))
}

/// Rótulo curto da aba de plataforma, o mesmo em todos os estilos (a pill não muda de largura).
pub fn short_platform(label: &str) -> String {
    label.replace("Nintendo ", "").replace("PlayStation ", "PS").replace("PlayStation", "PS1")
}

fn net_of(i: QuickItem) -> Option<RadioWhich> {
    match i {
        QuickItem::Wifi => Some(RadioWhich::Wifi),
        QuickItem::Bluetooth => Some(RadioWhich::Bluetooth),
        _ => None,
    }
}

fn push_button(h: Hit) -> bool {
    match h {
        Hit::Menu | Hit::Fav | Hit::More | Hit::Panel(_) | Hit::Edit | Hit::StyleCycle | Hit::Pc | Hit::SheetBack | Hit::ConfirmYes | Hit::ConfirmNo | Hit::SetClose => true,
        Hit::Quick(i) => !matches!(i, QuickItem::Wifi | QuickItem::Bluetooth),
        _ => false,
    }
}
