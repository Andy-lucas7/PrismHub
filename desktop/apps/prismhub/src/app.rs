//! Estado do hub: GPU + compositor (Nivra), biblioteca (prism-library), entrada
//! (prism-ui) e as telas.
//!
//! Dois palcos por quadro:
//! 1. **Cena** (`canvas`, renderizada numa textura): o modo tela (Destaque) ou o modo portátil.
//!    O vidro da cena borra a arte do jogo.
//! 2. **Frente** (`front`, na janela): a cena como um quad de tela cheia e, por cima, o que tem
//!    vidro sobre ela (configurações, adicionar, busca, edição, primeira abertura), o gato
//!    (entrada, splash, tutorial). O vidro da frente borra a cena já pronta deste quadro.
//!
//! A sobreposição (por cima do jogo) tem janela e superfície próprias, pré-criadas e escondidas.

#[path = "app/tour.rs"]
mod tour;

use crate::ui::fx;
use crate::ui::keys::{Keys, Press as KeyPress, COMBOS};
use prism_stream::live::Frost;
use prism_ui::input::PadButton;
use crate::system::radios::RadioWhich;
use windows::Win32::Graphics::Gdi::{InvalidateRect, MonitorFromRect, MONITOR_DEFAULTTONEAREST};
use crate::launch_wait::LaunchWait;
use crate::textwatch::TextWatch;
use std::sync::Arc;
use std::time::{Duration, Instant};

use nivra::compositor::Canvas;
use nivra::gpu::{FrameStatus, GpuContext, NativeHandles, WindowSurface};
use nivra::Renderer;
use prism_library::{Game, Library};
use prism_ui::input::{InputRouter, NavAction};
use prism_ui::motion::FrameClock;
use prism_ui::Direction;
use windows::Win32::Foundation::HWND;

use crate::overlay::{self, Overlay};
use crate::saber::SaberHum;
use crate::sfx;
use crate::prof;
use crate::screens::cat::{CatLayer, CatOut};
use crate::screens::handheld::paint::{Painter as HhPainter, Rect as HitRect, FRONT_Z};
use crate::screens::handheld::{Command, Handheld, Hit};
use crate::screens::pc::{self, PcScreen};
use crate::screens::tv::paint::{Painter as TvPainter, R as TvRect};
use crate::screens::tv::{TvRequest, TvScreen};
use crate::system::StatusMonitor;
use crate::ui::add_menu::{self, AddMenuView};
use crate::ui::edit::{self, EditView};
use crate::ui::paint::Painter as UiPainter;
use crate::ui::search::{self, SearchView};
use crate::ui::service::{Cmd, LibraryService, Reply};
use crate::ui::setup::{self, SetupView};
use crate::ui::stream::StreamView;
use crate::ui::Toast;

/// Fundo da janela.
const CLEAR: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
/// Tamanho do design do modo tela.
const DESIGN: (f32, f32) = (1920.0, 1080.0);
/// As telas por cima (adicionar, busca…) ficam acima das configurações do modo portátil.
const VIEWS_Z: u32 = 1000;

struct MouseMode {
    started: Instant,
    /// A thread que anda o cursor; parada enquanto o teclado de tela usa o controle.
    drive: Option<crate::mouse::Drive>,
    /// O programa que estava na frente quando o modo começou, e quando se conferiu a frente.
    seen: Option<(u32, Instant)>,
    /// Ligou sozinho porque o Windows abriu a tela de permissão; sai com ela.
    for_prompt: bool,
}

impl MouseMode {
    fn new(for_prompt: bool) -> Self {
        Self { started: Instant::now(), drive: None, seen: None, for_prompt }
    }
}

/// Acorda o laço da janela (InvalidateRect) a partir de qualquer thread.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// Janela da sobreposição com superfície e canvas próprios (pré-criados, escondidos).
struct OverlayWindow {
    hwnd: isize,
    canvas: Canvas,
    surface: WindowSurface,
    size: (u32, u32),
    clock: FrameClock,
    /// O último quadro não pediu outro.
    rested: bool,
    shown: Shown,
}

impl OverlayWindow {
    /// Espera a vez na tela e devolve quanto as animações andam neste quadro.
    fn pace(&mut self, gfx: &Renderer) -> f32 {
        if self.rested {
            self.clock.set_refresh(refresh_hz(self.hwnd));
        }
        gfx.wait_frame(&mut self.surface);
        self.clock.tick(Instant::now(), self.rested)
    }
}

/// Atualização do monitor onde a janela está; 60 se o Windows não disser.
fn refresh_hz(hwnd: isize) -> f32 {
    use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsW, GetMonitorInfoW, MonitorFromWindow, DEVMODEW, ENUM_CURRENT_SETTINGS, MONITORINFOEXW};
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    let mut mode = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
    // SAFETY: estruturas com o tamanho declarado; um `hwnd` inválido cai no monitor mais próximo.
    let known = unsafe {
        let monitor = MonitorFromWindow(HWND(hwnd as _), MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info.monitorInfo).as_bool()
            && EnumDisplaySettingsW(windows::core::PCWSTR(info.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode).as_bool()
    };
    // 0 e 1 significam "o padrão do hardware".
    if known && mode.dmDisplayFrequency > 1 { mode.dmDisplayFrequency as f32 } else { 60.0 }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    Hidden,
    Hud,
    Full,
    /// Teclado de tela sobre outro programa.
    Keys,
}

/// O portal cresce e depois se apaga, em segundos.
pub const PORTAL_GROW: f32 = 0.42;
pub const PORTAL_FADE: f32 = 0.35;

/// Tempo sem uso até uma imagem poder sair, e quanto delas fica mesmo sem uso.
const IMAGE_IDLE: Duration = Duration::from_secs(15);
const IMAGES_KEPT: u64 = 24 << 20;
const SWEEP_EVERY: Duration = Duration::from_millis(200);

/// Portal de lançamento (como no Android): a capa do jogo cresce do cartão até a tela inteira,
/// o jogo abre por baixo e o preto some.
struct Portal {
    art: Option<std::path::PathBuf>,
    /// Retângulo de origem, em px da janela: x, y, largura, altura.
    from: (f32, f32, f32, f32),
    t: f32,
    fade: f32,
}

/// O fundo da sobreposição (fraco, forte e nítido) já na memória que a GPU lê. A nítida tem o tamanho da
/// tela e chega até 60 vezes por segundo: a cópia é feita na thread da captura.
struct FrostPixels([Option<nivra::compositor::Pixels>; 3]);

impl FrostPixels {
    fn new(up: &nivra::compositor::Uploader, f: &Frost) -> Self {
        Self([Some(&f.weak), Some(&f.strong), f.sharp.as_ref()].map(|i| i.and_then(|i| up.pixels(i.w, i.h, &i.rgba))))
    }
}

/// O relógio das animações logo depois de acordar: parado no primeiro quadro e um passo só no seguinte.
#[derive(Clone, Copy, Default, PartialEq)]
enum Held {
    #[default]
    No,
    First,
    Next,
}

/// Recurso de GPU, vazio até o primeiro `wake`. Dormindo, as superfícies saem e o renderer fica só
/// com o device e os shaders ([`App::doze`]); ele cai de vez quando o driver o derruba.
struct Awake<T>(Option<T>);

impl<T> std::ops::Deref for Awake<T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.0.as_ref().expect("GPU usada com o PrismHub dormindo")
    }
}

impl<T> std::ops::DerefMut for Awake<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.0.as_mut().expect("GPU usada com o PrismHub dormindo")
    }
}

/// Cópia de teste com os controles ligados, para medir o que eles custam, mas surda a eles.
fn deaf_pads() -> bool {
    cfg!(feature = "medir-memoria") && std::env::var_os("PRISM_CONTROLES").is_some()
}

/// Fechado por este tempo, sem sobreposição nem teclado na tela, o PrismHub dorme.
const SLEEP_AFTER: Duration = Duration::from_secs(10);
/// Abertura da sobreposição mais lenta que isto vai para o `inicio.log`.
const SLOW_OPEN: Duration = Duration::from_millis(250);
/// Quanto tempo uma GPU integrada continua desenhando depois do último comando. Custa bateria só nesse
/// intervalo.
const HOT: Duration = Duration::from_secs(3);
/// Espera antes de recriar a GPU perdida.
const GPU_RETRY: Duration = Duration::from_secs(3);

pub struct App {
    // Ordem de queda: recursos da GPU antes do contexto.
    /// Áreas clicáveis do modo portátil no último quadro.
    hits: Vec<(u32, HitRect, Hit)>,
    /// Passo do tutorial em andamento.
    tour: Option<tour::TourMemo>,
    /// O toque atual é a ação que o tutorial pediu (chega ao hub até o soltar).
    tour_touch: bool,
    /// Áreas clicáveis das telas por cima (adicionar, busca, editar, primeira abertura).
    ui_hot: Vec<(u32, crate::ui::paint::Rect, u32)>,
    /// Áreas clicáveis da sobreposição aberta.
    ov_hot: Vec<(u32, crate::ui::paint::Rect, u32)>,
    /// Alvo apertado pelo ponteiro: o clique sai ao soltar em cima dele (como no Android).
    pending: Option<u64>,
    ov_pending: Option<u64>,
    down_at: (f32, f32),
    ov: Option<OverlayWindow>,
    surface: Awake<WindowSurface>,
    gfx: Awake<Renderer>,
    handles: NativeHandles,
    ov_handles: Option<(isize, NativeHandles)>,
    /// Desde quando não há nada nosso na tela.
    idle_since: Option<Instant>,
    /// Com o app dormindo.
    slim: Option<crate::system::slim::Slim>,
    /// Quando a GPU foi ligada.
    woke: Instant,
    size: (u32, u32),
    scale: f32,
    /// Escala do Windows (DPI); `scale` é ela vezes a escala escolhida nas configurações.
    dpi_scale: f32,

    games: Vec<Game>,
    scanning: bool,
    svc: LibraryService,
    hwnd: isize,

    tv: TvScreen,
    /// Home PC: a página de apps e widgets, ao lado do Console.
    pc: PcScreen,
    /// O clique começou na Home PC.
    pc_down: bool,
    handheld: Handheld,
    cat: CatLayer,
    add: AddMenuView,
    search: SearchView,
    portal: Option<Portal>,
    /// Jogo pedido e ainda não na tela: a abertura espera por ele.
    waiting: Option<LaunchWait>,
    /// Processo do último jogo aberto que chegou à tela: coberto por ele, o hub não desenha.
    game_pid: Option<u32>,
    /// Arrasto do dedo/mouse no Destaque e na Grade: (início, último ponto, já arrastou, velocidade).
    tv_drag: Option<TvDrag>,
    /// Inércia depois de soltar (unidades do desenho por segundo).
    tv_fling: (f32, f32),
    /// O último apertar veio do dedo (toque), não do mouse.
    touch_down: bool,
    edit: EditView,
    setup: SetupView,
    toast: Toast,
    /// Card "Voltar ao jogo" do hub.
    resume: crate::screens::resume::ResumeCard,
    overlay: Overlay,
    stream: StreamView,
    /// Menu rápido de Wi-Fi/Bluetooth: um só, sobre o hub ou sobre a sobreposição.
    net: crate::ui::netmenu::NetMenu,
    net_was_open: bool,
    /// As configurações já estavam abertas no quadro anterior.
    settings_were_open: bool,
    /// Controle movendo o cursor (pedido na sobreposição).
    mouse: Option<MouseMode>,
    cast: crate::cast::Cast,
    /// Tela do PC coberta durante a transmissão (privacidade).
    cover: Option<crate::cover::Cover>,
    /// O Windows recusou a cobertura: avisar uma vez.
    cover_failed: Arc<std::sync::atomic::AtomicBool>,
    /// Protetor de tela por inatividade.
    saver: crate::saver::Saver,
    /// A onda de quando um celular entra.
    wave: Option<crate::wave::Wave>,
    waker: Waker,
    /// Teclado de quem está no controle: no hub, nas notas ou sobre outro programa.
    keys: Keys,
    watch: Option<TextWatch>,
    /// Campo de fora que o teclado atende, e o que a pessoa fechou com B.
    field: u32,
    dismissed: u32,
    /// Um campo do hub já estava em foco no quadro anterior.
    had_text: bool,
    had_search: bool,
    /// A sobreposição acabou de fechar: o campo que já estava em foco no programa não chama o
    /// teclado de tela.
    overlay_left: Option<Instant>,
    /// Relógio do Windows no último uso do controle (0 = nunca).
    pad_tick: u32,
    /// Captura contínua atrás da sobreposição ou do teclado.
    ov_live: Option<prism_stream::live::Live<FrostPixels>>,
    /// Onde está a janela do teclado sobre outro programa.
    keys_rect: windows::Win32::Foundation::RECT,
    /// Teclado aberto a pedido (atalho ou botão): não depende de um campo de texto.
    keys_pinned: bool,
    /// Quando o teclado sobre outro programa apareceu.
    keys_since: Instant,
    /// Desde quando o campo sumiu (a automação de interface falha por instantes).
    field_gone: Option<Instant>,
    /// Janela da frente e se ela dispensa o teclado (Steam tem o dela).
    front: (isize, bool),
    quit: bool,
    /// A sobreposição fechou e a janela some aos poucos (fade) antes de ser escondida.
    ov_closing: bool,

    input: InputRouter,
    pads: Option<prism_ui::sdl::SdlGamepads>,
    saber: Option<SaberHum>,
    /// Mixer dos sons da interface (o stream de áudio fica vivo enquanto o app roda).
    _sfx: Option<sfx::Engine>,
    first_frame: Held,
    snd: SoundTrack,
    actions: Vec<NavAction>,
    /// Passo de cada quadro da janela principal, no ritmo da tela.
    clock: FrameClock,
    /// O campo do código ainda mostra o visto e fecha depois dele.
    closing: bool,
    /// O último quadro não pediu outro: o próximo começa uma animação do zero.
    idle: bool,
    /// Até quando continuar desenhando depois de um comando (ver `HOT`).
    hot_until: Instant,
    /// Quando a GPU foi perdida pela última vez neste processo.
    gpu_lost: Option<Instant>,
    /// Começo do último quadro do hub e do da sobreposição.
    drew: [Instant; 2],
    /// Próxima vez de soltar imagens de telas que já saíram.
    sweep: Instant,
    fps_checked: Instant,
}

impl App {
    pub fn new(
        handles: NativeHandles,
        hwnd: isize,
        overlay_handles: Option<(isize, NativeHandles)>,
        width: u32,
        height: u32,
        scale: f32,
        waker: Waker,
        asleep: bool,
    ) -> Result<Self, String> {
        let image_waker = Arc::clone(&waker);
        nivra::images::set_image_waker(Arc::new(move || image_waker()));

        // Primeiro quadro vem do snapshot (na hora); a varredura e a arte rodam no serviço.
        let games = Library::open(&Library::default_dir()).games().to_vec();
        crate::ui::dialogs::com_init();
        let svc = LibraryService::start(Arc::clone(&waker));
        svc.send(Cmd::Menu); // pré-carrega o menu de Adicionar: abre na hora
        svc.send(Cmd::Refresh);
        crate::update::watch(Arc::clone(&waker));
        crate::wave::warm();
        crate::mouse_driver::refresh();

        let status_waker = Arc::clone(&waker);
        let monitor = StatusMonitor::start(Duration::from_secs(3), Arc::new(move || status_waker()));
        let mut handheld = Handheld::new(monitor, "");
        handheld.sync_games(&games);

        let mut overlay = Overlay::new();
        overlay.set_games(&games);
        crate::system::playtime::set_games(&games);
        overlay.restore_gamma();
        let cast = {
            let w = Arc::clone(&waker);
            crate::cast::Cast::new(Arc::new(move || w()))
        };
        let mut setup = SetupView::new();
        setup.open_first_run_if_needed();

        let mut input = InputRouter::new();
        let pads = if crate::system::test_copy() && !deaf_pads() { Err("cópia de teste".into()) } else { prism_ui::sdl::SdlGamepads::new() }
            .map_err(|e| eprintln!("[prismhub] controles indisponíveis: {e}"))
            .ok();
        if let Some(p) = &pads {
            input.set_pad_kind(p.kind());
        }
        sfx::configure(handheld.prefs.sound, handheld.prefs.sound_volume);
        sfx::prepare(handheld.prefs.sound);

        let mut app = Self {
            hits: Vec::new(),
            tour: None,
            tour_touch: false,
            ui_hot: Vec::new(),
            ov_hot: Vec::new(),
            pending: None,
            ov_pending: None,
            down_at: (0.0, 0.0),
            ov: None,
            surface: Awake(None),
            gfx: Awake(None),
            handles,
            ov_handles: overlay_handles,
            idle_since: None,
            slim: asleep.then(crate::system::slim::Slim::start),
            woke: Instant::now(),
            size: (width, height),
            scale,
            dpi_scale: scale,
            tv: TvScreen::new(games.clone(), true),
            pc: PcScreen::new(),
            pc_down: false,
            games,
            scanning: true,
            svc,
            hwnd,
            handheld,
            cat: CatLayer::new(),
            add: AddMenuView::new(),
            search: SearchView::new(),
            portal: None,
            waiting: None,
            game_pid: None,
            tv_drag: None,
            tv_fling: (0.0, 0.0),
            touch_down: false,
            edit: EditView::new(),
            setup,
            toast: Toast::default(),
            resume: Default::default(),
            overlay,
            stream: StreamView::new(),
            net: Default::default(),
            net_was_open: false,
            settings_were_open: false,
            mouse: None,
            cast,
            cover: None,
            cover_failed: Arc::default(),
            saver: Default::default(),
            wave: None,
            waker: Arc::clone(&waker),
            keys: Keys::default(),
            watch: TextWatch::start(),
            field: 0,
            dismissed: 0,
            had_text: false,
            had_search: false,
            overlay_left: None,
            pad_tick: 0,
            ov_live: None,
            keys_rect: Default::default(),
            keys_pinned: false,
            keys_since: Instant::now(),
            field_gone: None,
            front: (0, false),
            quit: false,
            ov_closing: false,
            input,
            pads,
            saber: None,
            _sfx: None,
            first_frame: Held::No,
            snd: SoundTrack::default(),
            actions: Vec::with_capacity(16),
            clock: FrameClock::default(),
            closing: false,
            idle: true,
            hot_until: Instant::now(),
            gpu_lost: None,
            drew: [Instant::now(); 2],
            sweep: Instant::now(),
            fps_checked: Instant::now(),
        };
        if !asleep {
            app.wake()?;
        }
        Ok(app)
    }

    /// Cria as superfícies e o áudio e, na primeira vez, o device. Nada a fazer se já acordado.
    fn wake(&mut self) -> Result<(), String> {
        self.idle_since = None;
        self.slim = None;
        if self.surface.0.is_some() {
            return Ok(());
        }
        let t = Instant::now();
        let (width, height) = (self.size.0.max(1), self.size.1.max(1));
        // Criar o device leva perto de um segundo: o guardado ao dormir volta em milissegundos.
        let kept = self
            .gfx
            .0
            .as_ref()
            .filter(|g| {
                // Uma perda durante o sono só aparece quando a wgpu olha.
                g.gpu.device().poll(wgpu::Maintain::Poll);
                !g.gpu.is_device_lost()
            })
            .map(|g| g.gpu.create_surface(self.handles, width, height));
        let resumed = matches!(kept, Some(Ok(_)));
        let surface = match kept {
            Some(Ok(surface)) => surface,
            failed => {
                if let Some(Err(e)) = failed {
                    eprintln!("[prismhub] a GPU guardada não voltou: {e}");
                }
                if self.gfx.0.is_some() {
                    self.drop_gpu();
                }
                self.start_gpu(width, height)?
            }
        };
        let gfx = &self.gfx;
        self.ov = self.ov_handles.and_then(|(h, nh)| {
            let (w, hgt) = (640, 360);
            match gfx.gpu.create_surface(nh, w, hgt) {
                Ok(surface) => Some(OverlayWindow {
                    hwnd: h,
                    canvas: gfx.create_canvas(),
                    surface,
                    size: (w, hgt),
                    clock: FrameClock::default(),
                    rested: true,
                    shown: Shown::Hidden,
                }),
                Err(e) => {
                    eprintln!("[prismhub] sobreposição indisponível: {e}");
                    None
                }
            }
        });
        self.surface = Awake(Some(surface));

        let audio = self.pads.as_ref().and_then(|p| p.audio().map_err(|e| eprintln!("[prismhub] sem áudio: {e}")).ok());
        if let Some(a) = &audio {
            self.saber = SaberHum::new(a).map_err(|e| eprintln!("[prismhub] sem áudio: {e}")).ok();
            self._sfx = sfx::Engine::new(a).map_err(|e| eprintln!("[prismhub] sons da interface: {e}")).ok();
        }
        self.idle = true;
        self.woke = Instant::now();
        self.first_frame = Held::First;
        self.handheld.status.rest(false);
        crate::window::input_pace(self.hwnd, false);
        eprintln!("[prismhub] acordou em {} ms{}", t.elapsed().as_millis(), if resumed { " (device guardado)" } else { "" });
        Ok(())
    }

    /// Cria o device, o renderer e as texturas fixas. Devolve a superfície da janela do hub.
    fn start_gpu(&mut self, width: u32, height: u32) -> Result<WindowSurface, String> {
        // As fontes ficam prontas ao lado, e não no primeiro quadro.
        let fonts = std::thread::Builder::new().name("prismhub-fonts".into()).spawn(|| {
            crate::screens::status::wifi_files();
            crate::ui::ink::font_book()
        });
        let (gpu, surface) = GpuContext::new(self.handles, width, height).map_err(|e| e.to_string())?;
        eprintln!("[prismhub] adapter: {}", gpu.adapter_name());
        self.handheld.gpu_name = gpu.adapter_name().to_string();
        let mut gfx = Renderer::new(gpu, surface.format());
        crate::ui::baked::register(&mut gfx.images);
        crate::prof::listen();
        #[cfg(feature = "medir-memoria")]
        let classic = std::env::var_os("PRISM_BLUR_ANTIGO").is_some();
        #[cfg(not(feature = "medir-memoria"))]
        let classic = false;
        if !classic {
            gfx.set_blur_mode(nivra::glass::BlurMode::Lean);
        }
        gfx.warm();
        gfx.text.set_fonts(fonts.ok().and_then(|t| t.join().ok()).unwrap_or_else(crate::ui::ink::font_book));
        // O quadro tem prioridade: numa tela nova, as letras que não couberem nele entram no seguinte.
        gfx.text.set_budget(Some(Duration::from_micros(1500)));
        // Compositor novo, mesma ordem: as texturas voltam com os mesmos ids guardados em `OnceLock`.
        crate::ui::star::init(&mut gfx.compositor, gfx.gpu.device(), gfx.gpu.queue());
        crate::ui::star::init_pencil(&mut gfx.compositor, gfx.gpu.device(), gfx.gpu.queue());
        crate::ui::star::init_sparkles(&mut gfx.compositor, gfx.gpu.device(), gfx.gpu.queue());
        crate::ui::goo::init(&mut gfx.compositor, gfx.gpu.device());
        crate::screens::style_icon::init(&mut gfx.compositor, gfx.gpu.device(), gfx.gpu.queue());
        let assets = prism_cat::CatAssets::new(&mut gfx.compositor, gfx.gpu.device(), gfx.gpu.queue(), crate::system::desktop_height());
        if assets.is_none() {
            eprintln!("[prismhub] texturas do gato recusadas pela GPU");
        }
        if let Some(a) = &assets {
            let _ = crate::screens::tv::MARK.set(a.clone());
        }
        self.cat.set_assets(assets);
        self.gfx = Awake(Some(gfx));
        Ok(surface)
    }

    fn wake_or_log(&mut self) -> bool {
        self.wake().map_err(|e| eprintln!("[prismhub] não acordou: {e}")).is_ok()
    }

    /// Dorme quando a janela está fechada e nada nosso aparece: solta as superfícies, as texturas e o
    /// áudio, e para de desenhar. Controles, atalhos, biblioteca e celular continuam.
    fn sleep_when_idle(&mut self) {
        let seen = self.on_screen();
        if self.surface.0.is_none() {
            if self.slim.as_mut().is_some_and(|s| s.tick()) {
                self.settle_gpu();
            }
            // Voltou a aparecer sem o Windows pedir pintura (o jogo saiu da frente).
            if seen {
                let _ = unsafe { windows::Win32::Graphics::Gdi::InvalidateRect(HWND(self.hwnd as _), None, false) };
            }
            return;
        }
        let busy = seen
            || self.overlay.open
            || self.ov_closing
            || self.keys.open
            || self.ov_live.is_some()
            || self.ov.as_ref().is_some_and(|o| o.shown != Shown::Hidden);
        if busy {
            self.idle_since = None;
            return;
        }
        if self.idle_since.get_or_insert_with(Instant::now).elapsed() < SLEEP_AFTER {
            return;
        }
        self.idle_since = None;
        self.doze();
        self.saber = None;
        self._sfx = None;
        self.handheld.status.rest(true);
        crate::window::input_pace(self.hwnd, true);
        self.slim = Some(crate::system::slim::Slim::start());
        eprintln!("[prismhub] dormindo");
    }

    /// Fica com o device e os shaders, o que leva perto de um segundo para refazer; janelas, imagens,
    /// letras e papéis de parede saem da memória e voltam sob demanda.
    fn doze(&mut self) {
        self.end_frost();
        self.ov = None;
        self.surface = Awake(None);
        self.pc.doze();
        self.overlay.doze();
        self.sync_deck();
        if let Some(g) = &mut self.gfx.0 {
            pc::walls::close(&mut g.compositor);
            crate::ui::goo::rest(&mut g.compositor, g.gpu.device());
            g.release_memory();
        }
        self.settle_gpu();
        crate::system::trim_heaps();
    }

    /// Os quadros são contados com o hub acordado ou com um jogo aberto.
    fn keep_fps(&mut self) {
        if self.fps_checked.elapsed() >= Duration::from_secs(1) {
            self.fps_checked = Instant::now();
            let wanted = self.surface.0.is_some() || self.overlay.open || crate::system::playtime::playing() || crate::launch_wait::full_front();
            overlay::fps::keep(wanted);
        }
    }

    /// O que já saiu só volta ao Windows quando a wgpu olha, e dormindo ninguém mais olha.
    fn settle_gpu(&mut self) {
        if let Some(g) = &self.gfx.0 {
            g.gpu.queue().submit([]);
            g.gpu.device().poll(wgpu::Maintain::Wait);
        }
    }

    /// As artes de uma tela fechada ficam um pouco, para a volta ser na hora, e depois saem aos poucos.
    fn sweep_images(&mut self) {
        let now = Instant::now();
        if now < self.sweep || self.surface.0.is_none() {
            return;
        }
        self.sweep = now + SWEEP_EVERY;
        let overlay = self.ov.as_ref().is_some_and(|o| o.shown != Shown::Hidden);
        let shown = if overlay { self.drew[0].min(self.drew[1]) } else { self.drew[0] };
        let Some(old) = now.checked_sub(IMAGE_IDLE) else { return };
        let g: &mut Renderer = &mut self.gfx;
        g.images.release_unused(old.min(shown), IMAGES_KEPT, &mut g.compositor);
    }

    /// Superfícies antes do device.
    fn drop_gpu(&mut self) {
        self.end_frost();
        self.ov = None;
        self.surface = Awake(None);
        crate::ui::goo::release();
        pc::walls::release();
        self.gfx = Awake(None);
    }

    /// Driver reiniciado ou GPU trocada. O processo novo assume; se ele não pode abrir (acabou de
    /// acontecer), solta tudo e tenta criar a GPU de novo aqui, sem insistir a cada quadro.
    fn gpu_lost(&mut self) {
        eprintln!("[prismhub] GPU perdida");
        crate::window::restart_after_gpu_loss(self.hwnd);
        if let Some(ov) = &self.ov {
            overlay::win::hide(HWND(ov.hwnd as _));
        }
        self.ov_closing = false;
        self.overlay.open = false;
        self.overlay.give_back();
        self.keys.open = false;
        self.drop_gpu();
        self.gpu_lost = Some(Instant::now());
    }

    fn behind_game(&self) -> bool {
        self.game_pid.is_some_and(|pid| crate::launch_wait::covers(pid, self.hwnd))
    }

    /// A janela do hub está à vista: nem escondida, nem minimizada, nem sob o protetor de tela (aí o
    /// hub dorme), nem, durante uma transmissão, atrás de um jogo em tela cheia. A VRAM que ela seguraria faz falta ao jogo.
    fn on_screen(&self) -> bool {
        use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect, IsIconic, IsWindowVisible};
        let hwnd = HWND(self.hwnd as _);
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() || self.behind_game() || self.saver.active() {
                return false;
            }
            if !self.cast.streaming() || self.we_are_foreground() {
                return true;
            }
            let mut m = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let mut r = Default::default();
            if !GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut m).as_bool()
                || GetWindowRect(GetForegroundWindow(), &mut r).is_err()
            {
                return true;
            }
            let m = m.rcMonitor;
            !(r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom)
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
        if let Some(s) = &mut self.surface.0 {
            s.resize(width, height);
        }
    }

    pub fn set_scale(&mut self, scale: f32) {
        if scale.is_finite() && scale > 0.0 {
            self.dpi_scale = scale;
            self.scale = scale * self.handheld.prefs.ui_scale;
        }
    }

    /// `true` uma vez quando a tela pediu para ir à área de trabalho (Home › Área de trabalho):
    /// a janela se esconde e o hub fica na bandeja.
    pub fn wants_quit(&mut self) -> bool {
        std::mem::take(&mut self.quit)
    }

    /// Tela cheia ligada agora (a janela aplica quando muda).
    pub fn wants_fullscreen(&self) -> bool {
        self.handheld.prefs.fullscreen
    }

    /// F11 mudou a tela cheia.
    pub fn set_fullscreen(&mut self, on: bool) {
        self.handheld.prefs.fullscreen = on;
    }

    fn design_k(&self) -> f32 {
        tv_scale(self.size)
    }

    /// Escala do Destaque e da Grade originais: a do desenho vezes a escala da interface
    /// escolhida nas configurações (100% = o mesmo de antes).
    fn tv_k(&self) -> f32 {
        self.design_k() * self.handheld.prefs.ui_scale.clamp(0.5, 2.0)
    }

    // ───────────────────────── Entrada ─────────────────────────

    /// Alguma tela quer o teclado como texto (busca, endereço, nota, chave).
    fn wants_text(&self) -> bool {
        if self.net.is_open() {
            return self.net.net.wants_text();
        }
        if self.pc_top() && self.pc.wants_text() {
            return true;
        }
        self.overlay.wants_text()
            || (!self.overlay.open && !self.any_view_open() && self.handheld.settings.as_ref().is_some_and(|s| s.wants_text()))
            || (!self.overlay.open
                && (self.setup.wants_text()
                    || self.edit.wants_text()
                    // Com o Editar por cima da busca, Q/E voltam a ser as abas dele.
                    || (self.search.wants_text() && !self.edit.is_open())
                    || self.add.wants_text()
                    || self.stream.wants_text()))
    }

    /// Campo de senha aberto nas configurações.
    fn settings_field(&mut self) -> Option<&mut crate::ui::net::Net> {
        if self.overlay.open || self.any_view_open() {
            return None;
        }
        self.handheld.settings.as_mut()?.text_field()
    }

    fn any_view_open(&self) -> bool {
        self.setup.is_open() || self.edit.is_open() || self.search.is_open() || self.add.is_open() || self.stream.is_open() || self.net.is_open()
    }

    /// A biblioteca portátil está à frente, sem nada por cima que use o analógico.
    fn cards_live(&self) -> bool {
        self.handheld.cards_live() && !self.pc_on() && !self.overlay.open && !self.keys.open && !self.any_view_open() && !self.cat.intro_active() && self.mouse.is_none()
    }

    /// A Home PC é a página à vista (um jogo abrindo passa na frente dela).
    fn pc_on(&self) -> bool {
        self.pc.shown && !self.tv.waiting_launch() && self.splash_alpha() <= 0.0
    }

    /// A Home PC está à vista e nada do hub a cobre.
    fn pc_top(&self) -> bool {
        self.pc_on() && !self.overlay.open && !self.covered()
    }

    /// Algo cobre o hub (a entrada, o tutorial, uma tela, as configurações)?
    fn covered(&self) -> bool {
        self.covered_by_views() || self.handheld.settings_open() || self.handheld.quick_open()
    }

    fn covered_by_views(&self) -> bool {
        self.cat.intro_active() || self.cat.tutorial_active() || self.any_view_open() || self.portal.is_some()
    }

    /// Tecla pressionada (código virtual do Windows); `repeat` = auto-repetição do SO.
    /// Comando do usuário (tecla, mouse, toque ou controle): numa GPU integrada, mantém os quadros
    /// saindo por `HOT`.
    pub fn touch(&mut self) {
        if self.gfx.0.as_ref().is_some_and(|g| !g.gpu.is_discrete()) {
            self.hot_until = Instant::now() + HOT;
        }
    }

    pub fn key_down(&mut self, vk: u32, repeat: bool) {
        // A tecla que acorda do protetor não faz mais nada.
        if self.saver.used() {
            return;
        }
        if prism_ui::input::capturing() {
            // Remapeando: a próxima tecla vira o atalho, nada mais reage.
            self.input.key_down_vk(vk, repeat);
            return;
        }
        if self.wants_text() {
            if vk == 0x08 {
                self.backspace(ctrl_down());
                return;
            }
            // Com texto, só setas, Enter, Esc e PgUp/PgDn navegam; letras e espaço viram texto.
            if !matches!(vk, 0x0D | 0x1B | 0x21 | 0x22 | 0x25..=0x28 | 0x5D) {
                return;
            }
        } else if vk != 0x11 && ctrl_down() {
            // Ctrl+letra é atalho (chega em `char_in`): a letra sozinha não vira outra ação junto.
            if (0x41..=0x5A).contains(&vk) {
                return;
            }
        } else if !repeat && !self.overlay.open && !self.covered_by_views() {
            match vk {
                0x2D => return self.add.open(&self.svc), // Insert
                0x72 if self.pc_top() => return self.pc.open_search(true),
                0x72 => return self.search.open(), // F3
                0x70 => {
                    // F1: o tutorial é o do Console.
                    self.pc.go(false);
                    return self.cat.open_tutorial(self.tour_have());
                }
                _ => {}
            }
            if vk == 0x1B && self.pc_top() && self.pc.at_root() && !self.resume.focused() {
                return self.pc.open_quick();
            }
            // Esc abre o painel PrismHub quando não há nada por cima (em qualquer estilo).
            if vk == 0x1B && !self.pc_on() && !self.handheld.settings_open() && !self.handheld.quick_open() && !self.resume.focused() {
                let root = if self.handheld.is_active() { self.handheld.at_root() } else { self.tv.at_root() };
                if root {
                    self.handheld.open_quick();
                    return;
                }
            }
            let hh = self.handheld.is_active() || self.handheld.settings_open() || self.handheld.quick_open();
            if (hh || vk == 0x43) && self.handheld.raw_key(vk) {
                return; // H (painel rápido do portátil) e C (configurações em qualquer modo)
            }
        }
        self.input.key_down_vk(vk, repeat);
    }

    pub fn key_up(&mut self, vk: u32) {
        self.input.key_up_vk(vk);
    }

    /// Caractere digitado (WM_CHAR). Ctrl+N abre o menu de adicionar, Ctrl+F a busca.
    pub fn char_in(&mut self, c: char) {
        if self.net.is_open() {
            // O Enter físico já chega como Confirm.
            if c != '\r' {
                let h = self.ov.as_ref().filter(|_| self.overlay.open).map_or(self.hwnd, |o| o.hwnd);
                self.net.net.char_in(c, h);
            }
            return;
        }
        if self.overlay.open {
            let h = self.ov.as_ref().map_or(self.hwnd, |o| o.hwnd);
            self.overlay.char_in(c, h);
            return;
        }
        if self.cat.intro_active() || self.cat.tutorial_active() {
            return;
        }
        let hwnd = self.hwnd;
        if let Some(net) = self.settings_field() {
            if c != '\r' {
                net.char_in(c, hwnd);
            }
            return;
        }
        if self.pc_top() {
            if c == '\u{06}' {
                return self.pc.open_search(true);
            }
            if self.pc.wants_text() {
                if !c.is_control() || c == '\u{16}' || c == '\u{01}' {
                    self.pc.char_in(c, hwnd);
                }
                return;
            }
        }
        let svc = &self.svc;
        match c {
            '\u{0E}' if !self.any_view_open() => return self.add.open(svc),
            '\u{06}' if !self.any_view_open() => return self.search.open(),
            '\u{08}' | '\r' | '\u{1B}' | '\t' => return,
            _ => {}
        }
        if c.is_control() && c != '\u{16}' && c != '\u{01}' {
            return;
        }
        if self.setup.is_open() {
            self.setup.char_in(c, &setup::Ctx { svc, hwnd: self.hwnd });
        } else if self.edit.is_open() {
            self.edit.char_in(c, &edit::Ctx { svc, hwnd: self.hwnd });
        } else if self.search.is_open() {
            self.search.char_in(c, self.hwnd, svc);
        } else if self.add.is_open() {
            self.add.char_in(c, &add_menu::Ctx { svc, hwnd: self.hwnd });
        } else if self.stream.is_open() {
            self.stream.char_in(c, self.hwnd);
        }
    }

    fn backspace(&mut self, word: bool) {
        if self.net.is_open() {
            self.net.net.backspace(word);
        } else if self.overlay.open {
            self.overlay.backspace(word);
        } else if let Some(net) = self.settings_field() {
            net.backspace(word);
        } else if self.pc_top() && self.pc.wants_text() {
            self.pc.backspace(word);
        } else if self.setup.is_open() {
            self.setup.backspace(word);
        } else if self.edit.is_open() {
            self.edit.backspace(word);
        } else if self.search.is_open() {
            self.search.backspace(word, &self.svc);
        } else if self.add.is_open() {
            self.add.backspace(word);
        } else if self.stream.is_open() {
            self.stream.backspace(word);
        }
    }

    /// O hub ou a sobreposição estão na frente.
    fn we_are_foreground(&self) -> bool {
        let fg = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0 as isize;
        crate::system::test_offscreen() || fg == self.hwnd || self.ov.as_ref().is_some_and(|o| o.hwnd == fg)
    }

    /// Lê os controles (SDL3). `true` = algo chegou e a tela deve redesenhar.
    ///
    /// Com um jogo na frente, o hub não reage ao controle (o A do jogo não pode abrir outro
    /// jogo): só o Guide passa, e abre a sobreposição.
    pub fn poll_gamepads(&mut self) -> bool {
        let cast = prof::span("transmissao", || self.sync_cast());
        let pads = prof::span("controles", || self.poll_pads()) | self.watch_launch();
        let keys = prof::span("teclado", || self.sync_text());
        let saver = self.sync_saver();
        prof::span("dormir", || self.sleep_when_idle());
        self.keep_fps();
        self.sweep_images();
        #[cfg(feature = "medir-memoria")]
        crate::mem::tick(self.gfx.0.as_ref().map(|g| (g.gpu.device(), g.images.bytes())), if self.surface.0.is_some() { "acordado" } else { "dormindo" });
        if pads {
            self.touch();
        }
        let front = self.we_are_foreground();
        // Pedido na Home PC, o mudo termina numa thread da sobreposição.
        let mic = self.overlay.poll_mic();
        if mic {
            self.pc.muted = self.overlay.mic_muted();
        }
        let page = self.pc.poll(front) | mic;
        // O que anda devagar (a onda da bateria), no ritmo dele e só com o hub na frente.
        let slow = fx::take_due_frame() | (self.we_are_foreground() && fx::take_slow_frame());
        prof::why("transmissão", cast) | prof::why("controle", pads) | prof::why("teclado", keys) | prof::why("animação lenta", slow) | prof::why("dados da Home PC", page) | prof::why("protetor de tela", saver)
    }

    /// Põe ou tira o protetor de tela. `true` = redesenhar.
    fn sync_saver(&mut self) -> bool {
        let home = !self.overlay.open
            && !self.ov_closing
            && !self.keys.open
            && !self.covered()
            && (!self.pc_on() || self.pc.at_root())
            && self.waiting.is_none()
            && self.mouse.is_none()
            && !self.cast.streaming()
            && self.we_are_foreground();
        let changed = self.saver.tick(home, self.handheld.prefs.saver, self.handheld.prefs.cover);
        if changed && self.saver.active() {
            // O hub não desenha por baixo: o zumbido do sabre não pode ficar no último quadro.
            if let Some(s) = &self.saber {
                s.update(0.0, 0.0, 0.0);
            }
        }
        changed
    }

    /// Opacidade da abertura do modo tela. No portátil ela não é desenhada nem anda.
    fn splash_alpha(&self) -> f32 {
        if self.handheld.is_active() { 0.0 } else { self.tv.splash_alpha() }
    }

    /// O último comando veio de um controle, e não do mouse ou do teclado.
    fn on_pad(&self) -> bool {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
        if self.pad_tick == 0 {
            return false;
        }
        let mut i = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        // Folga: controle que emula mouse (e as teclas deste teclado) vem logo atrás do botão.
        unsafe { GetLastInputInfo(&mut i) }.as_bool() && (i.dwTime.wrapping_sub(self.pad_tick) as i32) < 350
    }

    /// Teclado de tela nos outros programas, ou no celular. `true` = redesenhar.
    fn sync_text(&mut self) -> bool {
        let fg = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0 as isize;
        let ours = self.overlay.open || self.we_are_foreground();
        let phone = self.cast.phone_types();
        let pad = self.on_pad();
        if fg != self.front.0 {
            let own_keyboard = overlay::sys::foreground()
                .and_then(|f| f.exe)
                .and_then(|e| e.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()))
                .is_some_and(|n| n.starts_with("steam"));
            self.front = (fg, own_keyboard);
        }
        let Some(w) = &self.watch else { return false };
        let shown = self.ov.as_ref().is_some_and(|o| o.shown == Shown::Keys) && self.keys.open;
        // A pedido: só o B, o OK ou o atalho fecham.
        if shown && self.keys_pinned {
            return false;
        }
        // Com o teclado à vista a procura continua, mesmo com o controle parado.
        w.arm(!ours && !crate::system::test_copy() && (pad || phone || shown) && !self.front.1 && !self.cast.is_game(fg));
        let field = w.field().filter(|_| !ours);
        let inside = ours && (self.overlay.wants_text() || (!self.overlay.open && self.wants_text() && !self.stream.popup_open()));
        self.cast.text_focus(phone && (inside || field.is_some()));

        if let (Some(f), Some(t), false) = (&field, self.overlay_left, shown) {
            if t.elapsed() < Duration::from_millis(2500) {
                self.dismissed = f.id;
            }
        }
        let want = field.filter(|f| (pad || shown) && !phone && f.id != self.dismissed);
        match want {
            Some(f) => {
                self.field_gone = None;
                if shown && self.field == f.id {
                    return false;
                }
                self.field = f.id;
                self.open_keys(fg, Some(f.rect));
                true
            }
            // Só fecha se o campo continuar sumido: um instante sem resposta não pisca o teclado.
            None if shown && self.field_gone.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(700) => {
                self.field_gone = None;
                self.close_keys();
                true
            }
            None => false,
        }
    }

    fn open_keys(&mut self, target: isize, field: Option<windows::Win32::Foundation::RECT>) {
        if !self.wake_or_log() {
            return;
        }
        let m = overlay::sys::monitor_rect(target);
        let Some(ov) = &self.ov else { return };
        let (hwnd, shown) = (HWND(ov.hwnd as _), ov.shown);
        let (w, h) = Keys::size(self.scale);
        let (w, h) = (w.min((m.right - m.left) as f32) as i32, h as i32);
        // No alto quando o campo está embaixo.
        let top = field.is_some_and(|f| f.bottom > m.bottom - h - 40 && f.top > m.top + h + 40);
        let y = if top { m.top + 32 } else { m.bottom - h - 32 };
        let x = (m.left + m.right - w) / 2;
        let r = windows::Win32::Foundation::RECT { left: x, top: y, right: x + w, bottom: y + h };
        if shown == Shown::Keys && self.keys.open && r == self.keys_rect {
            return;
        }
        if shown != Shown::Hidden {
            overlay::win::hide(hwnd);
        }
        let still = overlay::sys::capture(r).map(|f| Frost::still(f.w, f.h, f.rgba));
        self.keys_rect = r;
        overlay::win::place(hwnd, r);
        if let Some(ov) = &mut self.ov {
            ov.shown = Shown::Keys;
            ov.rested = true;
        }
        if shown != Shown::Keys {
            self.keys_since = Instant::now();
        }
        self.keys.show();
        self.input.reset();
        self.overlay_resize(w as u32, h as u32);
        self.begin_frost(r, still);
        self.render_keys();
        overlay::win::show_keys(hwnd);
    }

    /// Teclado a pedido (atalho do controle ou botão da sobreposição).
    fn pin_keys(&mut self, target: isize) {
        self.keys_pinned = true;
        self.open_keys(target, None);
    }

    /// Fundo da janela da sobreposição em `r`: a foto de agora e, quando dá, a captura contínua.
    fn begin_frost(&mut self, r: windows::Win32::Foundation::RECT, still: Option<Frost>) {
        self.end_frost();
        let up = self.gfx.compositor.uploader(self.gfx.gpu.device());
        if let Some(f) = still {
            self.set_frost(FrostPixels::new(&up, &f));
        }
        let Some(ov) = &self.ov else { return };
        let hwnd = ov.hwnd;
        // Transmitindo, o Windows já está capturando a tela para o celular: fica a foto.
        // `PRISM_CAPTURAVEL=1`: a janela aparece em capturas de tela (e o fundo fica parado).
        if self.cast.air.phone.is_some() || std::env::var_os("PRISM_CAPTURAVEL").is_some() || !overlay::win::exclude_from_capture(HWND(hwnd as _), true) {
            return;
        }
        let monitor = unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST) };
        self.ov_live = Some(prism_stream::live::Live::start(monitor, r, move |f| FrostPixels::new(&up, &f), move || unsafe {
            let _ = InvalidateRect(HWND(hwnd as _), None, false);
        }));
    }

    fn set_frost(&mut self, f: FrostPixels) {
        let g: &mut Renderer = &mut self.gfx;
        let back = &mut self.overlay.back;
        for (slot, pixels) in [&mut back.weak, &mut back.strong, &mut back.sharp].into_iter().zip(&f.0) {
            if let Some(p) = pixels {
                g.compositor.put_pixels(g.gpu.device(), g.gpu.queue(), slot, p);
            }
        }
    }

    /// Para a captura e solta as texturas.
    fn end_frost(&mut self) {
        self.ov_live = None;
        if let Some(ov) = &self.ov {
            overlay::win::exclude_from_capture(HWND(ov.hwnd as _), false);
        }
        let back = std::mem::take(&mut self.overlay.back);
        for id in [back.sharp, back.weak, back.strong].into_iter().flatten() {
            self.gfx.compositor.release_texture(id);
        }
        self.overlay.drop_thumbs();
        self.sync_thumbs();
    }

    /// Miniaturas das cartas da Home PC.
    fn sync_deck(&mut self) {
        let g: &mut Renderer = &mut self.gfx;
        if let Some((hwnd, f)) = self.pc.take_thumb() {
            if let Some(id) = g.compositor.create_texture_rgba(g.gpu.device(), g.gpu.queue(), f.w, f.h, &f.rgba) {
                self.pc.put_thumb(hwnd, id, f.w, f.h);
            }
        }
        for id in self.pc.take_dead_thumbs() {
            g.compositor.release_texture(id);
        }
    }

    /// Sobe as miniaturas dos apps abertos e solta as que saíram.
    fn sync_thumbs(&mut self) {
        let g: &mut Renderer = &mut self.gfx;
        for (hwnd, f) in self.overlay.take_thumbs() {
            if let Some(id) = g.compositor.create_texture_rgba(g.gpu.device(), g.gpu.queue(), f.w, f.h, &f.rgba) {
                self.overlay.put_thumb(hwnd, id, f.w, f.h);
            }
        }
        for id in self.overlay.take_dead_thumbs() {
            g.compositor.release_texture(id);
        }
    }

    /// Traz o quadro novo da captura. `sharp` = também a imagem nítida (durante um fade).
    fn pull_frost(&mut self, sharp: bool) {
        let Some(live) = &self.ov_live else { return };
        live.set_sharp(sharp);
        if let Some(f) = live.take() {
            let t = Instant::now();
            self.set_frost(f);
            prof::live_frame(t.elapsed());
        }
    }

    fn close_keys(&mut self) {
        self.keys.hide();
        self.keys_pinned = false;
        // A janela fica até o teclado descer (render_keys a esconde).
        if let Some(ov) = &self.ov {
            overlay::win::invalidate(HWND(ov.hwnd as _));
        }
    }

    /// Tecla do teclado de tela num campo de fora.
    fn key_outside(&mut self, k: KeyPress) {
        use prism_stream::input::type_text;
        match k {
            KeyPress::None => {}
            KeyPress::Type(c) => type_text(&c.to_string()),
            KeyPress::Del => type_text("\u{8}"),
            KeyPress::Swap(c) => type_text(&format!("\u{8}{c}")),
            KeyPress::Chord { vk, ctrl, alt, shift } => send_chord(vk, ctrl, alt, shift),
            KeyPress::Enter | KeyPress::Close => {
                if k == KeyPress::Enter {
                    type_text("\n");
                }
                self.dismissed = self.field;
                self.close_keys();
            }
        }
    }

    /// Tecla do teclado de tela num campo do hub ou da sobreposição.
    fn key_inside(&mut self, k: KeyPress) {
        match k {
            KeyPress::None => {}
            KeyPress::Type(c) => self.char_in(c),
            KeyPress::Del => self.backspace(false),
            KeyPress::Swap(c) => {
                self.backspace(false);
                self.char_in(c);
            }
            KeyPress::Enter if self.net.is_open() => {
                self.net.nav(NavAction::Start);
                self.keys.hide();
            }
            KeyPress::Enter if self.settings_field().is_some() => {
                if let Some(net) = self.settings_field() {
                    net.nav_dialog(NavAction::Start);
                }
                self.keys.hide();
            }
            // Na pesquisa o OK só fecha o teclado; o resultado se escolhe na lista.
            KeyPress::Enter if self.overlay.searching() => self.keys.hide(),
            KeyPress::Enter if self.overlay.open => self.char_in('\r'),
            KeyPress::Enter => {
                self.keys.hide();
                // Na busca e na grade o texto já valeu; nos formulários o OK confirma o campo.
                if self.setup.is_open() || self.edit.is_open() || self.add.is_open() {
                    self.nav_views(NavAction::Confirm);
                }
            }
            KeyPress::Close => self.keys.hide(),
            // Os campos do hub não têm atalhos; Win e Alt valem para o Windows, como num teclado.
            KeyPress::Chord { vk, ctrl, alt, shift } => {
                if alt || vk == overlay::sys::vk::WIN {
                    send_chord(vk, ctrl, alt, shift);
                }
            }
        }
    }

    /// Campo do hub onde o teclado abre sozinho.
    fn text_opens(&self) -> bool {
        if self.net.is_open() {
            return self.net.net.wants_text();
        }
        if self.overlay.open {
            return self.overlay.wants_keyboard();
        }
        if !self.any_view_open() && self.handheld.settings.as_ref().is_some_and(|s| s.wants_text()) {
            return true;
        }
        if self.pc_top() && self.pc.asks_keys() {
            return true;
        }
        !self.setup.is_open() && (self.edit.wants_text() || self.add.wants_text() || (!self.edit.is_open() && self.search.wants_text()))
    }

    /// Campo do hub onde o teclado abre a pedido: A no campo da chave, Y na busca e na grade.
    fn text_asked(&self, a: NavAction) -> bool {
        if self.overlay.open || self.edit.is_open() || self.net.is_open() {
            return false;
        }
        match a {
            NavAction::Confirm => self.setup.wants_text(),
            NavAction::Favorite => !self.setup.is_open() && (self.search.is_open() || self.stream.wants_keyboard()),
            _ => false,
        }
    }

    /// Abre e fecha o teclado conforme o campo em foco e o último comando.
    fn track_text(&mut self) {
        if self.ov.as_ref().is_some_and(|o| o.shown == Shown::Keys) {
            self.keys.tabs_outside = false;
            return;
        }
        let pad = self.input.last_source() == prism_ui::input::InputSource::Gamepad && !self.cast.phone_types();
        let auto = self.text_opens();
        if auto && !self.had_text && pad {
            self.keys.show();
        } else if pad && !self.keys.open && self.pc.asks_keys() {
            // Fechou o teclado: a busca ou o nome da pasta fica como está.
            self.pc.typed();
        }
        self.had_text = auto;
        // A pesquisa da sobreposição abre o teclado pelo botão, com controle ou mouse.
        let searching = self.overlay.searching();
        self.keys.tabs_outside = searching && !self.net.is_open();
        if searching && !self.had_search && pad {
            self.keys.show();
        }
        self.had_search = searching;
        let any = auto || searching || (!self.overlay.open && (self.setup.wants_text() || self.stream.wants_keyboard()));
        if self.keys.open && (!any || (!pad && !searching)) {
            self.keys.hide();
        }
    }

    /// Transmissão: leva o que as telas pediram e traz o que mudou. `true` = redesenhar.
    fn sync_cast(&mut self) -> bool {
        use crate::cast::Event;
        use prism_stream::session::Failure;
        if self.overlay.take_stop() {
            self.cast.stop();
        }
        let in_overlay = self.overlay.asking();
        let from_overlay = in_overlay.is_some();
        let asking = in_overlay.or_else(|| self.stream.asking());
        // Só uma captura de tela por vez: a transmissão passa na frente do fundo ao vivo.
        if self.ov_live.is_some() && (asking.is_some() || self.cast.air.phone.is_some()) {
            self.ov_live = None;
            if let Some(ov) = &self.ov {
                overlay::win::exclude_from_capture(HWND(ov.hwnd as _), false);
            }
        }
        let own = [self.hwnd, self.ov.as_ref().map_or(0, |o| o.hwnd)];
        let (mut changed, event) = self.cast.tick(&self.overlay, &own, self.handheld.prefs.share_playing, asking, &self.games);
        if let Some(s) = self.handheld.settings.as_mut() {
            if let Some(id) = s.forget.take() {
                self.cast.forget(&id);
            }
            let list = self.cast.paired();
            if s.phones != list {
                s.phones = list;
                changed = true;
            }
        }
        let air = self.cast.air.clone();
        let mut close = false;
        // Código aceito: conecta e abre o jogo já; só o campo fica na tela até o visto aparecer.
        let code = if from_overlay { Some(&mut self.overlay.code) } else { self.stream.code() };
        if let Some(b) = code {
            // Quem digitou antes de o celular aparecer não precisa digitar de novo.
            let early = matches!(air.failure, Some(Failure::NoPhone | Failure::NoCode)) && air.waiting > 0;
            let send = b.take().or_else(|| b.full().filter(|_| early).map(str::to_owned));
            if let Some(c) = send {
                self.cast.connect(&c);
            } else if air.failure.is_some() && !b.is_empty() && b.full().is_none() {
                self.cast.clear_failure();
            }
            if matches!(event, Some(Event::Refused)) {
                b.refuse();
                changed = true;
            }
            if matches!(event, Some(Event::Connected { remote: false, .. })) && b.full().is_some() {
                b.accept();
                self.closing = true;
                changed = true;
            } else {
                close = self.closing && b.done();
            }
        } else {
            // Fecharam o campo durante o visto.
            close = self.closing;
        }
        if close {
            self.closing = false;
            changed = true;
            self.stream.close();
            if from_overlay {
                self.close_overlay();
            }
        }
        match event {
            Some(Event::Connected { phone, launch, remote }) => {
                self.toast.show(format!("Transmitindo para {phone}"));
                if !self.closing {
                    self.stream.close();
                    if from_overlay {
                        self.close_overlay();
                    }
                }
                match (launch, self.cast.playing()) {
                    // Pedido do celular: o hub vem para a frente (o jogo herda o foco) e abre direto,
                    // porque escondido na bandeja não há quadro para animar a abertura.
                    (Some(g), _) if remote => self.launch_for_phone(&g),
                    (Some(g), _) => {
                        self.launch_game(&g);
                    }
                    (None, Some(t)) if !from_overlay && !self.cast.awaiting() => overlay::sys::focus_window(t.hwnd),
                    _ => {}
                }
                self.start_wave();
            }
            Some(Event::Launch(g)) => self.launch_for_phone(&g),
            Some(Event::Ended(why)) => self.toast.show(why),
            _ => {}
        }
        if changed {
            self.handheld.casting = air.phone.clone();
            self.overlay.air = air;
        }
        changed | self.sync_cover()
    }

    /// A luz e o card na tela, na hora em que o celular entra (mesmo com o hub escondido).
    fn start_wave(&mut self) {
        if self.handheld.prefs.reduced_motion {
            return;
        }
        // A anterior sai antes: duas janelas por cima não.
        self.wave = None;
        let target = self.cast.on_air();
        let title = target.as_ref().map(|t| t.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| "Tela do PC".to_string());
        let cover = target.and_then(|t| t.game).and_then(|g| g.art.cover);
        let waker = Arc::clone(&self.waker);
        self.wave = crate::wave::Wave::start(title, cover, crate::sfx::gain().min(1.0), move || waker());
    }

    /// Cobre ou descobre a tela conforme a transmissão e a preferência. `true` = redesenhar.
    fn sync_cover(&mut self) -> bool {
        use crate::cover::{Cover, Style, Use};
        use std::sync::atomic::Ordering::Relaxed;
        // A cobertura espera a onda acabar: por baixo dela a onda ficaria escondida.
        let waving = self.wave.as_ref().is_some_and(|w| w.playing());
        // Dispensada por Ctrl+Shift+P, continua assim até a transmissão acabar ou o ajuste mudar.
        if self.cast.streaming() && self.cover.as_ref().is_some_and(|c| c.dismissed() && c.style == self.handheld.prefs.cover) {
            return false;
        }
        // Sai da frente enquanto o Windows pede um OK: a janela ficaria por baixo dela.
        let want = if self.cast.watched() && !waving && !self.cast.confirming() { self.handheld.prefs.cover } else { Style::Off };
        if self.cover.as_ref().map_or(Style::Off, |c| c.style) != want {
            self.cover = None;
            if want != Style::Off {
                let failed = Arc::clone(&self.cover_failed);
                self.cover = Cover::start(want, Use::Privacy, move || failed.store(true, Relaxed));
            }
        }
        let failed = self.cover_failed.swap(false, Relaxed);
        if failed {
            self.toast.show("O Windows não deixou cobrir a tela".to_string());
        }
        failed
    }

    fn poll_pads(&mut self) -> bool {
        // Com cartas em foco, o analógico direito é delas.
        let cards = self.cards_live() && self.we_are_foreground();
        self.input.set_card_mode(cards);
        if let Some(p) = &mut self.pads {
            prof::span("pads.pump", || p.pump(&mut self.input));
            if deaf_pads() {
                self.input.reset();
                p.take_presses();
                p.take_activity();
            }
        }
        let pressed = self.pads.as_mut().is_some_and(|p| p.take_activity());
        self.overlay.held = self.pads.as_ref().is_some_and(|p| p.any_held());
        prof::span("overlay.hold_game", || self.overlay.hold_game(self.game_pid));
        if let Some(out) = prof::span("overlay.run_pending", || self.overlay.run_pending()) {
            self.handle_overlay_out(out);
            if let Some(ov) = &self.ov {
                overlay::win::invalidate(HWND(ov.hwnd as _));
            }
        }
        let (sx, sy) = self.input.stick_raw();
        let moved = self.input.wants_tick() || sx.abs().max(sy.abs()) > 0.3;
        if moved {
            self.pad_tick = unsafe { windows::Win32::System::SystemInformation::GetTickCount() };
        }
        if (pressed || moved) && self.saver.used() {
            // O comando só tira o protetor: não abre o que está em foco.
            self.input.reset();
            if let Some(p) = &mut self.pads {
                p.take_presses();
            }
            return true;
        }
        let held = match &self.pads {
            Some(p) => self.keys.open && self.keys.hold(p.is_held(PadButton::RightTrigger), p.is_held(PadButton::LeftTrigger), p.is_held(PadButton::LeftStick)),
            None => false,
        };
        if held {
            if let Some(ov) = self.ov.as_ref().filter(|o| o.shown == Shown::Keys) {
                overlay::win::invalidate(HWND(ov.hwnd as _));
            }
        }
        let prompt = prof::span("follow_prompt", || self.follow_prompt());
        let keys_window = self.ov.as_ref().is_some_and(|o| o.shown == Shown::Keys);
        if self.mouse.is_some() && (prompt || (!self.overlay.open && !keys_window)) {
            return self.drive_mouse(prompt);
        }
        // O teclado de tela usa o controle: o cursor espera.
        if let Some(m) = &mut self.mouse {
            m.drive = None;
        }
        if !self.overlay.open && (keys_window || !self.we_are_foreground()) {
            let mut acts = std::mem::take(&mut self.actions);
            self.input.poll(0.016, &mut acts);
            let guide = acts.contains(&NavAction::Home);
            let presses = self.pads.as_mut().map(|p| p.take_presses()).unwrap_or_default();
            // Atalho do teclado: o último botão da combinação fecha o acorde.
            let combo = COMBOS[self.handheld.prefs.kbd_combo.min(COMBOS.len() - 1)].1;
            let chord = !combo.is_empty()
                && presses.iter().any(|b| combo.contains(b))
                && self.pads.as_ref().is_some_and(|p| combo.iter().all(|&b| p.is_held(b)));
            let shown = self.ov.as_ref().is_some_and(|o| o.shown == Shown::Keys) && self.keys.open;
            if chord {
                acts.clear();
                self.actions = acts;
                self.input.reset();
                // Num campo de texto o primeiro botão do atalho já faz o teclado aparecer sozinho:
                // o acorde que vem logo atrás quer abrir, não fechar.
                if shown && !self.keys_pinned && self.keys_since.elapsed() < Duration::from_secs(1) {
                    self.keys_pinned = true;
                } else if shown {
                    self.dismissed = self.field;
                    self.close_keys();
                } else {
                    let fg = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0 as isize;
                    self.pin_keys(fg);
                }
                return true;
            }
            if !guide && shown {
                for a in acts.drain(..) {
                    let k = self.keys.nav(a);
                    self.key_outside(k);
                }
                self.actions = acts;
                if let Some(ov) = &self.ov {
                    overlay::win::invalidate(HWND(ov.hwnd as _));
                }
                return true;
            }
            acts.clear();
            self.actions = acts;
            if let Some(p) = &self.pads {
                let own = [self.hwnd, self.ov.as_ref().map_or(0, |o| o.hwnd)];
                for b in presses {
                    self.overlay.game_shortcut(b, |h| p.is_held(h), &own);
                }
            }
            if guide {
                self.input.reset();
                self.open_overlay();
                return true;
            }
            return false;
        }
        self.input.wants_tick() || prism_library::info::take_fresh()
    }

    /// O Windows abriu uma pergunta de permissão. Com o mouse USB dá para responder pelo controle:
    /// o modo mouse liga sozinho e, se não estava ligado antes, sai junto com ela.
    fn follow_prompt(&mut self) -> bool {
        let prompt = prism_stream::input::prompt_open();
        if prompt && self.mouse.is_none() && prism_stream::vhid::ready() {
            self.mouse = Some(MouseMode::new(true));
            self.input.reset();
        } else if !prompt && self.mouse.as_ref().is_some_and(|m| m.for_prompt) {
            self.leave_mouse();
            // Era o pedido para remover o próprio mouse USB: ninguém pode estar com ele aberto.
            if crate::mouse_driver::busy() {
                prism_stream::vhid::close();
            }
        }
        prompt && self.mouse.is_some()
    }

    fn leave_mouse(&mut self) {
        // Solta os botões do mouse antes de o controle voltar a valer.
        self.mouse = None;
        self.input.reset();
        if let Some(p) = &mut self.pads {
            p.take_presses();
        }
    }

    /// Modo mouse: analógico esquerdo move, A clica, X botão direito, analógico direito rola
    /// ([`crate::mouse`]); Y abre o teclado, B ou Guide saem, e um jogo que toma a tela também.
    fn drive_mouse(&mut self, prompt: bool) -> bool {
        let Some(mut m) = self.mouse.take() else { return false };
        let mut acts = std::mem::take(&mut self.actions);
        self.input.poll(0.016, &mut acts);
        let guide = acts.contains(&NavAction::Home);
        acts.clear();
        self.actions = acts;
        let presses = self.pads.as_mut().map(|p| p.take_presses()).unwrap_or_default();
        // Na tela de permissão nada do hub aparece: o controle é só mouse.
        if !prompt {
            if guide || presses.contains(&PadButton::East) {
                drop(m);
                self.leave_mouse();
                self.toast.show("Modo mouse desligado");
                if guide {
                    self.open_overlay();
                }
                return true;
            }
            if presses.contains(&PadButton::North) {
                m.drive = None;
                self.input.reset();
                let fg = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0 as isize;
                self.pin_keys(fg);
                // Ao fechar o teclado, o controle volta a ser mouse.
                self.mouse = Some(m);
                return true;
            }
            if self.game_took_over(&mut m) {
                drop(m);
                self.leave_mouse();
                // Por cima do jogo não há aviso na tela: a vibração diz que o controle voltou a ser dele.
                if let Some(p) = &mut self.pads {
                    p.rumble(0x3000, 0x3000, 60);
                }
                return true;
            }
        }
        if m.drive.is_none() {
            m.drive = crate::mouse::Drive::start();
        }
        self.mouse = Some(m);
        false
    }

    /// Um jogo que não estava na frente quando o modo começou agora ocupa a tela. No que já estava, a
    /// pessoa ligou o mouse porque quis.
    fn game_took_over(&self, m: &mut MouseMode) -> bool {
        // A sobreposição acabou de sair, e o foco ainda está voltando para quem estava na frente.
        if m.started.elapsed() < Duration::from_millis(600) {
            return false;
        }
        if m.seen.is_some_and(|(_, at)| at.elapsed() < Duration::from_millis(250)) {
            return false;
        }
        let Some(f) = overlay::sys::foreground() else { return false };
        let first = m.seen.map_or(f.pid, |(pid, _)| pid);
        m.seen = Some((first, Instant::now()));
        f.pid != first && f.pid != std::process::id() && self.overlay.game_on_screen(&f)
    }

    fn handheld_pointer(&self) -> bool {
        self.handheld.is_active() || self.handheld.settings_open() || self.handheld.quick_open()
    }

    /// Área clicável das telas por cima sob o ponteiro (a de maior z).
    fn hot_at(&self, x: f32, y: f32) -> Option<u32> {
        self.ui_hot
            .iter()
            .filter(|(_, r, _)| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
            .max_by_key(|(z, _, _)| *z)
            .map(|(_, _, id)| *id)
    }

    /// Entrega o clique (ou o passar do mouse, `act = false`) à tela aberta de cima.
    fn view_click(&mut self, id: u32, act: bool) {
        if let Some(k) = self.keys.click(id, act) {
            return self.key_inside(k);
        }
        if act {
            sfx::intent(prism_cat::sound::Sfx::Select);
        }
        if !act {
            self.snd.hover_ui = Some(id);
        }
        let svc = &self.svc;
        let hwnd = self.hwnd;
        if self.net.is_open() {
            self.net.click(id, act);
            return;
        }
        if self.setup.is_open() {
            if self.setup.click(id, act, &setup::Ctx { svc, hwnd }) == setup::Out::OpenAdd {
                self.add.open(svc);
            }
        } else if self.edit.is_open() {
            self.edit.click(id, act, &edit::Ctx { svc, hwnd });
        } else if self.search.is_open() {
            if let search::Out::Launch(g) = self.search.click(id, act) {
                self.launch_game(&g);
            }
        } else if self.add.is_open() {
            self.add.click(id, act, &add_menu::Ctx { svc, hwnd });
        } else if self.stream.is_open() {
            self.stream.pad = false;
            self.stream.click(id, act);
        }
    }

    /// Mouse/toque em px da janela. `true` = redesenhar.
    /// Como `pointer_down`, sabendo se veio do dedo: no Destaque e na Grade só o dedo arrasta;
    /// o mouse clica na hora e rola só pela roda.
    pub fn pointer_down_from(&mut self, x: f32, y: f32, touch: bool) -> bool {
        self.touch_down = touch;
        self.pointer_down(x, y)
    }

    pub fn pointer_down(&mut self, x: f32, y: f32) -> bool {
        self.input.pointer_moved();
        if self.resume.pointer_down(x, y) {
            return true;
        }
        self.tour_touch = !self.cat.intro_active() && self.tour_passes(x, y);
        if (self.cat.intro_active() || self.cat.tutorial_active()) && !self.tour_touch {
            if self.cat.tutorial_active() {
                sfx::intent(prism_cat::sound::Sfx::Select);
            }
            let k = self.design_k();
            return self.cat.click(x / k, y / k);
        }
        self.down_at = (x, y);
        let target = self.key_at(x, y);
        if let Some(k) = target {
            fx::press(0, k);
        }
        if self.any_view_open() {
            self.pending = target;
            return true;
        }
        if self.handheld_pointer() {
            if let Some(c) = self.handheld.pointer_down(x, y, &self.hits, &self.games) {
                self.run_command(c);
            }
            return true;
        }
        if self.pc_on() {
            self.pc_down = true;
            self.pc.pointer_down(x, y, self.touch_down);
            return true;
        }
        self.tv_fling = (0.0, 0.0);
        if !self.touch_down {
            self.pending = target;
            return true;
        }
        // Dedo no Destaque/Grade: vira clique só se não arrastar (o soltar decide).
        self.tv_drag = Some(TvDrag { start: (x, y), last: (x, y), at: Instant::now(), moved: false, vel: (0.0, 0.0) });
        true
    }

    /// Toque longo (o Windows o entrega como botão direito) ou botão direito do mouse.
    pub fn pointer_secondary(&mut self, x: f32, y: f32) -> bool {
        // Botão direito ou toque longo num bloco Wi-Fi/Bluetooth do painel: abre a lista.
        if !self.overlay.open && self.handheld.quick_open() && !self.any_view_open() {
            if let Some(w) = self.handheld.net_at(x, y, &self.hits) {
                self.handheld.cancel_drag();
                self.pending = None;
                fx::release(0);
                self.open_net(w);
                return true;
            }
        }
        if self.covered() || self.overlay.open {
            return false;
        }
        self.tv_drag = None;
        if self.pc_on() {
            self.pc_down = false;
            self.pc.secondary(x, y);
            return true;
        }
        if self.handheld_pointer() {
            // Portátil: editar o visual do jogo sob o ponteiro (ou do que está em foco).
            if self.handheld.settings_open() || self.handheld.quick_open() {
                return false;
            }
            self.handheld.focus_card_at(x, y, &self.hits);
            if let Some(g) = self.handheld.focused(&self.games).cloned() {
                self.edit.open(g);
            }
            return true;
        }
        let k = self.tv_k();
        self.tv.long_press(x / k, y / k);
        true
    }

    /// Pinça com dois dedos: muda o tamanho da interface (80% a 120%).
    pub fn pinch(&mut self, factor: f32) -> bool {
        if self.covered() || self.overlay.open || !factor.is_finite() {
            return false;
        }
        let cur = self.handheld.prefs.ui_scale;
        let want = ((cur * factor) * 10.0).round() / 10.0;
        let want = want.clamp(0.8, 1.2);
        if (want - cur).abs() > 0.001 {
            self.handheld.prefs.ui_scale = want;
            self.handheld.prefs.save();
            self.toast.show(format!("Interface em {}%", (want * 100.0).round()));
        }
        true
    }

    /// `held` = botão esquerdo apertado; sem ele, um arrasto que perdeu o soltar é descartado.
    pub fn pointer_move(&mut self, x: f32, y: f32, held: bool) -> bool {
        crate::ui::mark::pointer(x, y);
        self.snd.ptr_at = Some(Instant::now());
        if self.resume.pointer_move(x, y) {
            return true;
        }
        if !held {
            self.handheld.cancel_drag();
        } else if (x - self.down_at.0).abs() + (y - self.down_at.1).abs() > 14.0 {
            // Virou arrasto: o botão volta ao tamanho e não clica.
            fx::release(0);
        }
        if self.cat.intro_active() || self.cat.tutorial_active() {
            return false;
        }
        if self.any_view_open() {
            match self.hot_at(x, y) {
                Some(id) => self.view_click(id, false),
                None => {
                    self.snd.hover_ui = None;
                    self.net.unhover();
                }
            }
            return true;
        }
        self.snd.hover_ui = None;
        if !self.handheld_pointer() && self.pc_on() {
            self.pc.pointer_move(x, y, held);
            return true;
        }
        if !self.handheld_pointer() {
            let k = self.tv_k();
            if !held {
                self.tv_drag = None;
            }
            if self.tv_drag.is_none() {
                // Passar o mouse não toca som: "mover" é só das setas e do controle.
                self.snd.hover_tv = self.tv.hover_key(x / k, y / k);
            }
            if let Some(d) = &mut self.tv_drag {
                let (dx, dy) = (x - d.last.0, y - d.last.1);
                if !d.moved && ((x - d.start.0).abs() + (y - d.start.1).abs()) > 14.0 {
                    d.moved = true;
                }
                let dt = d.at.elapsed().as_secs_f32().max(0.001);
                d.at = Instant::now();
                d.last = (x, y);
                if d.moved {
                    // Velocidade suavizada para a inércia (px/s → desenho/s).
                    d.vel = (d.vel.0 * 0.6 + 0.4 * dx / k / dt, d.vel.1 * 0.6 + 0.4 * dy / k / dt);
                    self.tv.drag(dx / k, dy / k);
                }
                return true;
            }
            self.tv.hover(x / k, y / k);
            return true;
        }
        if !held {
            let hit = self
                .hits
                .iter()
                .filter(|(_, r, _)| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
                .max_by_key(|(z, _, _)| *z)
                .map(|(_, _, h)| *h)
                .filter(|h| !matches!(h, Hit::Block | Hit::QuickSlider(..) | Hit::SetSlider(..)));
            self.snd.hover_hh = hit;
            if let Some(Hit::Card(k)) = hit {
                self.handheld.hover_card(k);
            }
        }
        if let Some(c) = self.handheld.pointer_move(x, y, &self.games) {
            self.run_command(c);
        }
        true
    }

    pub fn pointer_up(&mut self, x: f32, y: f32) -> bool {
        fx::release(0);
        if self.resume.pointer_up(x, y) {
            return true;
        }
        if std::mem::take(&mut self.pc_down) {
            if self.pc.pointer_up(x, y) {
                return true;
            }
            if self.pc_on() && (x - self.down_at.0).abs() + (y - self.down_at.1).abs() <= 14.0 {
                self.pc.click(x, y);
            }
            return true;
        }
        if let Some(k) = self.pending.take() {
            if self.key_at(x, y) == Some(k) {
                if self.any_view_open() {
                    if let Some(id) = self.hot_at(x, y) {
                        self.view_click(id, true);
                    }
                } else if !self.handheld_pointer() {
                    let k = self.tv_k();
                    self.tv.click(x / k, y / k);
                }
            }
            return true;
        }
        if let Some(d) = self.tv_drag.take() {
            if self.handheld_pointer() || (self.covered_by_views() && !self.tour_touch) {
                return false;
            }
            let k = self.tv_k();
            if d.moved {
                // Soltou rápido: a fileira continua andando e freia sozinha.
                let fresh = d.at.elapsed().as_secs_f32() < 0.08;
                self.tv_fling = if fresh { d.vel } else { (0.0, 0.0) };
                if !fresh {
                    self.tv.drag_end();
                }
            } else {
                self.tv.click(x / k, y / k);
            }
            return true;
        }
        if !self.handheld_pointer() || (self.covered_by_views() && !self.tour_touch) {
            return false;
        }
        if let Some(c) = self.handheld.pointer_up(x, y, &self.games) {
            self.run_command(c);
        }
        true
    }

    /// Roda do mouse em "dentes" (+ = para cima / esquerda).
    pub fn wheel(&mut self, notches: f32, horizontal: bool) -> bool {
        if self.net.is_open() && !self.overlay.open {
            self.net.wheel(if notches > 0.0 { -1 } else { 1 });
            return true;
        }
        // No passo dos jogos do tutorial a roda é a própria ação.
        let blocked = self.covered_by_views() && self.cat.tutorial_step() != Some(prism_cat::tutorial::Step::Games);
        if self.any_view_open() && !self.overlay.open {
            let a = NavAction::Move(if notches > 0.0 { Direction::Up } else { Direction::Down });
            for _ in 0..(notches.abs().ceil() as usize).clamp(1, 4) {
                self.nav_views(a);
            }
            return true;
        }
        if !self.handheld_pointer() && self.pc_top() {
            self.pc.wheel(notches, false);
            return true;
        }
        if self.handheld_pointer() && !blocked {
            if let Some(c) = self.handheld.wheel(notches, &self.games) {
                self.run_command(c);
            }
            return true;
        }
        if !horizontal && self.tv.row_scrolls() && !blocked {
            // Destaque: a roda passa os jogos um por um, mesmo com o mouse sobre um botão.
            self.tv.wheel_row(notches);
            return true;
        }
        if !horizontal && self.tv.grid_scrolls() && !blocked {
            // Grade: a roda rola as linhas visíveis; quem seleciona é o mouse (hover).
            self.tv.wheel(notches);
            return true;
        }
        if horizontal {
            self.input.hwheel(notches);
        } else {
            self.input.wheel(notches);
        }
        true
    }

    /// Janela perdeu o foco: solta teclas presas.
    pub fn focus_lost(&mut self) {
        self.input.reset();
    }

    // ───────────────────────── Sobreposição ─────────────────────────

    /// Troca entre a Home de jogos e a Home PC.
    pub fn switch_home(&mut self) {
        self.pc.go(!self.pc.shown);
    }

    pub fn toggle_overlay(&mut self) {
        if self.overlay.open {
            self.close_overlay();
        } else {
            self.open_overlay();
        }
    }

    fn open_overlay(&mut self) {
        let t = Instant::now();
        if !self.wake_or_log() {
            return;
        }
        let woke = t.elapsed();
        let Some(ov) = &self.ov else { return };
        let (hwnd, shown) = (HWND(ov.hwnd as _), ov.shown);
        let own = [self.hwnd, ov.hwnd];
        // Esconde o HUD antes da captura para ele não sair no fundo.
        if shown != Shown::Hidden {
            self.keys.hide();
            self.keys_pinned = false;
            overlay::win::hide(hwnd);
        }
        self.end_frost();
        let fg = self.overlay.open(&own);
        let read = t.elapsed();
        // Jogo reconhecido na frente: o hub passa a oferecer a volta para ele.
        if let Some(r) = self.overlay.running(true) {
            self.resume.set(r, false);
        }
        let r = match &fg {
            Some(f) => overlay::sys::monitor_rect(f.hwnd),
            None => overlay::sys::monitor_rect(self.hwnd),
        };
        let still = self.overlay.backdrop_frame().map(|f| Frost::still(f.w, f.h, f.rgba.clone()));
        if let Some(ov) = &mut self.ov {
            ov.shown = Shown::Full;
            ov.rested = true;
        }
        self.ov_closing = false;
        self.input.reset();
        self.mouse = None;
        overlay::win::place(hwnd, r);
        // O WM_SIZE do SetWindowPos chega com o App emprestado e é ignorado: ajusta aqui.
        let (w, h) = ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32);
        self.overlay_resize(w, h);
        self.begin_frost(r, still);
        self.render_overlay();
        // A GPU caiu neste quadro: mostrar a janela poria por cima do jogo uma tela que ninguém pinta.
        if self.ov.is_none() {
            return;
        }
        overlay::win::show_full(hwnd, r);
        if self.overlay.vibration() {
            if let Some(p) = &mut self.pads {
                p.rumble(0x3000, 0x3000, 60);
            }
        }
        let total = t.elapsed();
        eprintln!("[prismhub] sobreposição pronta em {:.1} ms", total.as_secs_f64() * 1000.0);
        if total >= SLOW_OPEN {
            crate::startlog::write(format_args!(
                "sobreposição demorou {} ms: acordar {}, ler a tela {}, mostrar {}",
                total.as_millis(),
                woke.as_millis(),
                (read - woke).as_millis(),
                (total - read).as_millis()
            ));
        }
    }

    pub fn close_overlay(&mut self) {
        self.keys.hide();
        self.net.close();
        self.overlay.close();
        self.after_overlay_closed();
    }

    /// Esconde a janela, ou a deixa como HUD se ele estiver ligado.
    fn after_overlay_closed(&mut self) {
        // Fechou com fade: a janela fica até sumir (render_overlay chama de novo no fim).
        if self.overlay.fading() && self.ov.is_some() {
            self.ov_closing = true;
            if let Some(ov) = &self.ov {
                overlay::win::invalidate(HWND(ov.hwnd as _));
            }
            return;
        }
        self.ov_closing = false;
        self.overlay.give_back();
        self.overlay.pointer = None;
        self.overlay_left = Some(Instant::now());
        // O hub não desenha enquanto está coberto: atualiza o que ficou para trás.
        overlay::win::invalidate(HWND(self.hwnd as _));
        let Some(ov) = &mut self.ov else { return };
        self.input.reset();
        let hud = self.overlay.hud();
        match (hud, self.overlay.monitor_of_game()) {
            (overlay::settings::Hud::Off, _) | (_, None) => {
                overlay::win::hide(HWND(ov.hwnd as _));
                ov.shown = Shown::Hidden;
                // O fundo capturado não serve para a próxima vez: libera a memória da GPU.
                self.end_frost();
            }
            (_, Some(r)) => {
                let size = self.overlay.hud_size(self.scale);
                overlay::win::show_hud(HWND(ov.hwnd as _), r, size);
                ov.shown = Shown::Hud;
                self.end_frost();
                self.overlay_resize(size.0.max(1) as u32, size.1.max(1) as u32);
            }
        }
    }

    pub fn overlay_resize(&mut self, w: u32, h: u32) {
        if let Some(ov) = &mut self.ov {
            if w > 0 && h > 0 && (w, h) != ov.size {
                ov.size = (w, h);
                ov.surface.resize(w, h);
            }
        }
    }

    fn handle_overlay_out(&mut self, out: overlay::Out) {
        match out {
            overlay::Out::None => {
                if !self.overlay.open {
                    self.after_overlay_closed();
                }
            }
            overlay::Out::ExitGame(hwnd) => {
                match self.overlay.running(false) {
                    Some(r) => self.resume.close(r),
                    None => overlay::sys::end_window(hwnd, |_| {}),
                }
                crate::startlog::write(format_args!("janela mostrada: pedido da sobreposição"));
                self.overlay.keep_focus();
                self.after_overlay_closed();
                self.show_hub();
            }
            overlay::Out::Keyboard(target) => {
                // Sem esperar o sumiço: a mesma janela vira o teclado.
                self.overlay.finish();
                self.ov_closing = false;
                self.pin_keys(target);
            }
            overlay::Out::NetMenu(w) => self.open_net(w),
            overlay::Out::Keys => {
                if self.keys.open {
                    self.keys.hide();
                } else {
                    self.keys.show();
                }
            }
            overlay::Out::Mouse => {
                self.overlay.finish();
                self.overlay.give_back();
                self.after_overlay_closed();
                self.input.reset();
                if let Some(p) = &mut self.pads {
                    p.take_presses();
                }
                self.mouse = Some(MouseMode::new(false));
                crate::mouse_driver::refresh();
            }
            overlay::Out::Suspend => {
                crate::startlog::write(format_args!("janela mostrada: jogo suspenso pela sobreposição"));
                self.overlay.keep_focus();
                // O jogo fica aberto; o hub vem para a frente com o card já em foco.
                if let Some(r) = self.overlay.running(false) {
                    self.resume.set(r, true);
                }
                self.after_overlay_closed();
                self.show_hub();
            }
        }
    }

    pub fn overlay_wheel(&mut self, rows: isize) {
        let under = self.overlay.pointer.and_then(|(x, y)| {
            self.ov_hot
                .iter()
                .filter(|(_, r, _)| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
                .max_by_key(|(z, _, _)| *z)
                .map(|(_, _, id)| *id)
        });
        if self.net.is_open() {
            self.net.wheel(rows.signum());
        } else if !under.is_some_and(|id| self.overlay.wheel_slider(id, rows)) {
            self.overlay.wheel(rows);
        }
    }

    /// Microfone, luz noturna e controles: o estado é do app, a aba Sistema só mostra.
    fn sync_settings(&mut self) {
        let open = self.handheld.settings_open();
        if open {
            if !self.settings_were_open {
                self.overlay.read_mic();
            }
            let mut shared = self.overlay.system_state();
            shared.pads = self.pads.as_ref().map(|p| p.names()).unwrap_or_default();
            self.handheld.sync_system(self.hwnd, shared);
            if let Some(e) = self.handheld.take_system_error() {
                self.toast.show(e);
            }
        }
        self.settings_were_open = open;
    }

    pub fn open_net(&mut self, which: RadioWhich) {
        self.net.pad = self.input.last_source() == prism_ui::input::InputSource::Gamepad;
        let milk = (!self.overlay.open && self.pc_on()).then(|| self.pc.milk());
        self.net.open(which, milk);
        self.net_was_open = true;
    }

    /// Anda o menu de rede; ao fechar, o painel relê os rádios. `true` = redesenhar.
    fn step_net(&mut self, dt: f32) -> bool {
        let moving = self.net.tick(dt);
        if self.net_was_open && !self.net.is_open() {
            self.net_was_open = false;
            self.handheld.refresh_radios();
            self.overlay.refresh_radios();
            self.pc.refresh_radios();
            return true;
        }
        moving
    }

    /// Botão direito ou toque longo na sobreposição.
    pub fn overlay_secondary(&mut self, x: f32, y: f32) -> bool {
        if !self.overlay.open || self.net.is_open() {
            return false;
        }
        let hit = self
            .ov_hot
            .iter()
            .filter(|(_, r, _)| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
            .max_by_key(|(z, _, _)| *z)
            .map(|(_, _, id)| *id);
        let Some(w) = hit.and_then(|id| self.overlay.net_of(id)) else { return false };
        fx::release(1);
        self.ov_pending = None;
        self.open_net(w);
        true
    }

    /// Mouse/toque na janela da sobreposição. `down` = botão apertado; `act` = clique/arrasto.
    pub fn overlay_pointer(&mut self, x: f32, y: f32, down: bool, drag: bool) -> bool {
        self.overlay.pointer = Some((x, y));
        let hit = self
            .ov_hot
            .iter()
            .filter(|(_, r, _)| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
            .max_by_key(|(z, _, _)| *z)
            .map(|(_, r, id)| (*r, *id));
        // Teclado de tela: age ao tocar, como um teclado.
        if let Some(k) = hit.and_then(|(_, id)| self.keys.click(id, down && !drag)) {
            if self.overlay.open {
                self.key_inside(k);
            } else {
                self.key_outside(k);
            }
            return true;
        }
        if !self.overlay.open {
            return false;
        }
        if self.net.is_open() {
            if let Some((_, id)) = hit {
                if down && !drag {
                    sfx::intent(prism_cat::sound::Sfx::Select);
                }
                self.net.click(id, down && !drag);
            } else {
                self.net.unhover();
            }
            return true;
        }
        match hit {
            Some(_) if down && !drag => sfx::intent(prism_cat::sound::Sfx::Select),
            _ => {}
        }
        self.snd.hover_ov = if down { self.snd.hover_ov } else { hit.map(|(_, id)| id) };
        if let Some((r, id)) = hit {
            let mut act = down;
            if down && !drag && !self.overlay.is_slider(id) {
                // Botões apertam agora e agem ao soltar.
                let k = fx::key(("ov", id));
                fx::press(1, k);
                self.ov_pending = Some(k);
                act = false;
            } else if drag && self.ov_pending.is_some() {
                act = false;
            }
            let out = self.overlay.click(id, r, x, act, drag);
            self.handle_overlay_out(out);
        }
        true
    }

    /// Soltou o botão na sobreposição: o alvo apertado age se o ponteiro ainda está nele.
    pub fn overlay_release(&mut self, x: f32, y: f32) -> bool {
        fx::release(1);
        let Some(k) = self.ov_pending.take() else { return false };
        let hit = self
            .ov_hot
            .iter()
            .filter(|(_, r, _)| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
            .max_by_key(|(z, _, _)| *z)
            .map(|(_, r, id)| (*r, *id));
        if let Some((r, id)) = hit.filter(|(_, id)| fx::key(("ov", *id)) == k) {
            let out = self.overlay.click(id, r, x, true, false);
            self.handle_overlay_out(out);
        }
        true
    }

    /// Clicáveis da janela principal na tela de agora: (identidade, camada, retângulo em px).
    fn targets(&self) -> Vec<(u64, u32, crate::ui::paint::Rect)> {
        use crate::ui::paint::Rect;
        if self.any_view_open() {
            let screen = (self.setup.is_open(), self.edit.is_open(), self.search.is_open(), self.add.is_open(), self.stream.popup_open());
            return self.ui_hot.iter().map(|(z, r, id)| (fx::key(("ui", screen, id)), *z, *r)).collect();
        }
        if self.handheld_pointer() {
            use crate::screens::handheld::QuickItem as Q;
            // Fora: o que já tem a própria pressão (cards, Jogar, blocos, linhas) e o que se arrasta.
            return self
                .hits
                .iter()
                .filter(|(_, _, h)| {
                    matches!(
                        h,
                        Hit::Tab(_) | Hit::Fav | Hit::More | Hit::Edit | Hit::StyleCycle | Hit::Pc | Hit::Menu | Hit::Panel(_) | Hit::SheetBack
                            | Hit::SetCat(_) | Hit::SetClose | Hit::SetOption(..) | Hit::SetBind(..) | Hit::SetDialog(_) | Hit::SetTrial(_) | Hit::ConfirmYes | Hit::ConfirmNo | Hit::PowerExpand
                            | Hit::Quick(Q::Close | Q::Shutdown | Q::Suspend | Q::Hibernate | Q::Lock | Q::Restart)
                    )
                })
                .map(|(z, r, h)| (h.key(), *z, *r))
                .collect();
        }
        if self.pc_on() {
            return Vec::new(); // a Home PC encolhe os próprios botões
        }
        let k = self.tv_k();
        self.tv.targets().map(|(key, z, r)| (key, z, Rect::new(r.x * k, r.y * k, r.w * k, r.h * k))).collect()
    }

    fn key_at(&self, x: f32, y: f32) -> Option<u64> {
        self.targets()
            .into_iter()
            .filter(|(_, _, r)| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
            .max_by_key(|(_, z, _)| *z)
            .map(|(k, _, _)| k)
    }

    /// Enter / A do controle apertam o botão em foco, como o clique.
    fn tap_focus(&self) {
        if self.overlay.open {
            let Some(r) = fx::focus(1) else { return };
            let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
            if let Some((_, _, id)) = self.ov_hot.iter().filter(|(_, h, _)| x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h).max_by_key(|(z, _, _)| *z) {
                fx::tap(1, fx::key(("ov", *id)));
            }
        } else if let Some(k) = fx::focus(0).and_then(|r| self.key_at(r.x + r.w * 0.5, r.y + r.h * 0.5)) {
            fx::tap(0, k);
        }
    }

    pub fn show_hub(&mut self) {
        // Antes de mostrar: a janela já aparece desenhada.
        self.wake_or_log();
        use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW};
        unsafe {
            // Reaberta da bandeja: sempre em tela cheia sem borda, mesmo que tenha saído com F11.
            if !IsWindowVisible(HWND(self.hwnd as _)).as_bool() {
                self.set_fullscreen(true);
            }
            // Restaurar só a minimizada: numa maximizada, SW_RESTORE a encolheria.
            let min = IsIconic(HWND(self.hwnd as _)).as_bool();
            let _ = ShowWindow(HWND(self.hwnd as _), if min { SW_RESTORE } else { SW_SHOW });
            if !crate::system::test_offscreen() {
                let _ = SetForegroundWindow(HWND(self.hwnd as _));
            }
        }
    }

    /// Desenha a janela da sobreposição (aberta ou como HUD). `true` = outro quadro logo.
    pub fn render_overlay(&mut self) -> bool {
        let Some(ovw) = &mut self.ov else { return false };
        if ovw.shown == Shown::Hidden {
            return false;
        }
        if ovw.shown == Shown::Keys {
            return self.render_keys();
        }
        let dt = ovw.pace(&self.gfx);
        prof::overlay_start();
        self.poll_library();
        if self.overlay.open {
            self.handle_input(dt);
            self.sound_tick();
        }
        let mut moving = prof::why("sobreposição", self.overlay.tick(dt)) | (self.overlay.open && prof::why("menu de rede", self.step_net(dt)));
        if self.ov_closing && !self.overlay.fading() {
            self.after_overlay_closed();
            return false;
        }
        prof::mark("passos");
        self.pull_frost(!self.overlay.open || self.overlay.alpha() < 0.99);
        self.sync_thumbs();
        prof::mark("fundo ao vivo");
        let Some(ovw) = &mut self.ov else { return false };
        if ovw.shown == Shown::Hidden {
            return false;
        }
        let full = self.overlay.open || self.ov_closing;
        let (w, h) = ovw.size;
        self.drew[1] = Instant::now();
        ovw.canvas.begin(w, h);
        // O orçamento de envios de imagem zera no quadro da janela principal, que não roda agora:
        // sem isto os ícones param no terceiro e a janela redesenha sem parar.
        self.gfx.images.begin_frame();
        fx::frame(1);
        crate::ui::paint::ring_begin(1);
        {
            let mut p = UiPainter::new(self.gfx.on(&mut ovw.canvas, (w, h), 1.0), self.scale);
            self.overlay.zoom = self.handheld.prefs.ui_scale;
            if full {
                self.overlay.keys_open = self.keys.open;
                self.overlay.draw(&mut p);
                moving |= prof::why("desenho da sobreposição", self.overlay.take_dirty()) | prof::why("teclado de tela", self.keys.step(dt));
                self.net.draw(&mut p, 60);
                if self.overlay.searching() {
                    // Na pesquisa o teclado mora logo abaixo do cartão, não no pé da tela.
                    if self.keys.visible() {
                        let (kw, kh) = Keys::size(self.scale);
                        let card = self.overlay.search_card;
                        let y = (card.y + card.h + 14.0 * self.scale).min(p.h() - kh - 8.0 * self.scale);
                        // Alinhado pela direita com o cartão da pesquisa.
                        let r = nivra::Rect::new((card.x + card.w - kw).max(8.0 * self.scale), y, kw, kh);
                        self.keys.draw_panel(&mut p, 80, self.scale, r, 24.0 * self.scale);
                    }
                } else {
                    self.keys.draw_docked(&mut p, 80, self.scale);
                }
                crate::ui::tip::draw(&mut p, 1, 100, self.keys.open || self.net.is_open());
                moving |= prof::why("foco da sobreposição", p.ring_end());
                p.set_opacity(1.0);
                self.ov_hot = std::mem::take(&mut p.hot);
            } else {
                let s = self.scale;
                crate::ui::paint::ring_clear(1);
                self.overlay.draw_hud_box(&mut p, s, w as f32, 0.0);
            }
        }
        if let Some(key) = fx::pressed_key(1) {
            match self.ov_hot.iter().find(|(_, _, id)| fx::key(("ov", *id)) == key).filter(|_| full) {
                Some((z, r, _)) => {
                    if let Some((scale, veil, busy)) = fx::press_step(1) {
                        ovw.canvas.press([r.x, r.y, r.w, r.h], (z.saturating_sub(40), z + 8), 10.0 * self.scale, scale, veil);
                        moving |= busy;
                    }
                }
                None => fx::drop_press(1),
            }
        }
        prof::mark("montar");
        let status = self.gfx.present_canvas(&mut ovw.canvas, &mut ovw.surface, [0.0, 0.0, 0.0, 1.0]);
        prof::mark("enviar");
        if status == FrameStatus::DeviceLost {
            self.gpu_lost();
            return false;
        }
        let again = (full && (moving | prof::why("direção segurada", self.input.wants_tick()) | prof::why("imagem chegou", self.gfx.images.take_completed()))) || status == FrameStatus::Retry || prof::why("letras", self.gfx.text.has_pending());
        ovw.rested = !again;
        again
    }

    /// Quadro do teclado sobre outro programa.
    fn render_keys(&mut self) -> bool {
        // Os cantos redondos mostram o que está atrás, nítido.
        self.pull_frost(true);
        let Some(ovw) = &mut self.ov else { return false };
        let dt = ovw.pace(&self.gfx);
        let mut moving = self.keys.step(dt);
        if !self.keys.visible() {
            self.after_overlay_closed();
            return false;
        }
        let (w, h) = ovw.size;
        self.drew[1] = Instant::now();
        ovw.canvas.begin(w, h);
        fx::frame(1);
        crate::ui::paint::ring_begin(1);
        {
            let back = self.overlay.back;
            let mut p = UiPainter::new(self.gfx.on(&mut ovw.canvas, (w, h), 1.0), self.scale);
            let r = crate::ui::paint::Rect::new(0.0, 0.0, w as f32, h as f32);
            match back.sharp {
                Some(id) => p.texture(0, id, r, [0.0, 0.0, 1.0, 1.0], 0.0, [1.0; 4]),
                None => p.rect(0, r, 0.0, [0.055, 0.055, 0.07, 1.0]),
            }
            p.frost = back.strong;
            self.keys.draw_panel(&mut p, 1, self.scale, r, 60.0 * self.scale);
            moving |= p.ring_end();
            self.ov_hot = std::mem::take(&mut p.hot);
        }
        let status = self.gfx.present_canvas(&mut ovw.canvas, &mut ovw.surface, [0.0, 0.0, 0.0, 1.0]);
        if status == FrameStatus::DeviceLost {
            self.gpu_lost();
            return false;
        }
        let again = moving || status == FrameStatus::Retry || prof::why("letras", self.gfx.text.has_pending());
        ovw.rested = !again;
        again
    }

    // ───────────────────────── Quadro ─────────────────────────

    fn hidden_by_overlay(&self) -> bool {
        use windows::Win32::Graphics::Gdi::MonitorFromWindow;
        self.ov.as_ref().is_some_and(|o| match o.shown {
            Shown::Full => unsafe { MonitorFromWindow(HWND(o.hwnd as _), MONITOR_DEFAULTTONEAREST) == MonitorFromWindow(HWND(self.hwnd as _), MONITOR_DEFAULTTONEAREST) },
            // Teclado sobre outro programa: o hub está atrás dele, e o `present` de cada quadro
            // encoberto segura a mesma thread que anima o teclado.
            Shown::Keys => (unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }).0 as isize != self.hwnd,
            _ => false,
        })
    }

    /// Desenha e apresenta um quadro. `true` = pedir outro quadro logo (animação ou swapchain).
    pub fn render(&mut self) -> bool {
        let want = self.dpi_scale * self.handheld.prefs.ui_scale;
        if (want - self.scale).abs() > 0.001 {
            self.scale = want;
        }
        self.input.set_swap_confirm(self.handheld.prefs.swap_confirm);
        prism_ui::input::set_bindings(&self.handheld.prefs.binds);
        let (w, h) = self.size;
        if w == 0 || h == 0 {
            return false; // minimizada
        }
        let waiting = self.gpu_lost.is_some_and(|t| t.elapsed() < GPU_RETRY);
        if self.surface.0.is_none() && (waiting || !self.on_screen() || !self.wake_or_log()) {
                return false;
            }
        // Coberto pela sobreposição (mesma tela): o Windows segura o `present` de janela encoberta
        // e, na mesma thread, isso engasga a sobreposição.
        if self.hidden_by_overlay() || self.behind_game() || self.saver.active() {
            self.idle = true;
            return false;
        }
        // A entrada espera a primeira vez que a janela aparece (minimizado, só quando abrirem). Um jogo
        // pedido pelo celular passa direto.
        if self.portal.is_none() && self.on_screen() {
            self.cat.begin_intro();
        }
        // A espera pela tela vem antes do relógio, da entrada e da montagem: o quadro é feito para o
        // instante em que vai aparecer.
        if self.idle {
            self.clock.set_refresh(refresh_hz(self.hwnd));
        }
        prof::span("esperar a tela", || self.gfx.wait_frame(&mut self.surface));
        let now = Instant::now();
        self.drew[0] = now;
        // Depois de uma pausa o tempo parado não é tempo de animação: o primeiro quadro anda um só.
        // O primeiro quadro depois de acordar faz tudo pela primeira vez (textos, blur, texturas): sai com
        // o relógio parado, e a abertura só começa a andar com ele pronto.
        let held = std::mem::take(&mut self.first_frame);
        let step = self.clock.tick(now, self.idle || held != Held::No);
        let dt = if held == Held::First { 0.0 } else { step };
        if held == Held::First {
            self.first_frame = Held::Next;
        }
        prof::frame_start(now, self.idle || held != Held::No);
        prof::mark("");

        self.poll_library();
        let mut moving = false;
        if self.tv_fling.0.abs() + self.tv_fling.1.abs() > 60.0 {
            let (vx, vy) = self.tv_fling;
            self.tv.drag(vx * dt, vy * dt);
            let f = (-4.5 * dt).exp();
            self.tv_fling = (vx * f, vy * f);
            moving = true;
        } else if self.tv_fling != (0.0, 0.0) {
            self.tv_fling = (0.0, 0.0);
            self.tv.drag_end();
        }
        // Com outro programa na frente, o controle é dele (ou do teclado de tela), mesmo com o hub à vista.
        let keys_window = self.ov.as_ref().is_some_and(|o| o.shown == Shown::Keys);
        if !self.overlay.open && !keys_window && (self.we_are_foreground() || !self.on_pad()) {
            moving |= prof::why("entrada e Destaque", self.handle_input(dt));
        }
        self.sound_tick();
        // Atrás da abertura o aviso passaria sem ser lido.
        if !self.cat.intro_active() && self.splash_alpha() <= 0.0 {
            if let Some(news) = crate::update::take_news() {
                self.toast.show(news);
            }
        }
        if self.pc.shown {
            self.pc.dev = self.handheld.dev.clone();
        }
        prof::mark("entrada");
        let front = self.we_are_foreground();
        let was = self.pc.shown;
        moving |= prof::why("Home PC", self.pc.step(dt, front, || self.pads.as_ref().and_then(|p| p.battery()), self.overlay.last_game()));
        if self.pc.shown != was {
            self.first_frame = Held::Next;
        }
        self.handheld.away = self.pc.shown;
        self.pc_requests();
        self.sync_deck();
        let views = self.add.step(dt) | self.search.animating(dt) | self.step_portal(dt) | self.edit.animating(dt) | self.setup.animating(dt) | self.stream.animating(dt) | (!keys_window && self.keys.step(dt)) | self.toast.moving();
        self.sync_settings();
        moving |= prof::why("telas por cima", views) | prof::why("portátil", self.handheld.step(dt) | self.handheld.tick_style(dt));
        if !self.overlay.open {
            moving |= prof::why("menu de rede", self.step_net(dt));
        }
        let (cat_moving, cat_out) = self.cat.update(dt, self.splash_alpha());
        moving |= prof::why("gato", cat_moving) | prof::why("gato do logo", crate::ui::mark::animating()) | prof::why("nome do estilo", crate::screens::style_icon::name_active());
        if cat_out == CatOut::Entered {
            self.input.reset();
        }
        let free = !self.any_view_open() && !self.handheld.settings_open();
        crate::ui::mark::home(free);
        // Espera a biblioteca: sem os jogos na tela os passos deles ficariam de fora.
        if free && (!self.games.is_empty() || !self.scanning) {
            self.cat.maybe_start_tutorial(self.tour_have());
        }
        self.tour_tick(dt);
        self.cat.set_badge(self.setup.badge().is_some());
        if let Some(s) = &self.saber {
            let (gain, vowel, pitch) = if self.cat.intro_active() { (0.0, 0.0, 0.0) } else { self.tv.saber() };
            s.update(gain, vowel, pitch);
        }

        // Logo depois de um comando os quadros continuam saindo: uma GPU integrada baixa o clock
        // assim que o hub para, e o toque seguinte pagava a subida. Por isso a cena é redesenhada
        // mesmo parada.
        let hot = now < self.hot_until && self.we_are_foreground();
        prof::mark("passos");
        self.gfx.keep_busy = hot && !moving;
        moving |= prof::why("desenho", self.build_frame());
        moving |= prof::why("voltar ao jogo", self.resume.moving());
        prof::mark_built();
        let g: &mut Renderer = &mut self.gfx;
        crate::ui::goo::flush(&mut g.compositor, g.gpu.device(), g.gpu.queue());
        pc::walls::flush(self.gfx.gpu.device(), self.gfx.gpu.queue());
        let status = self.gfx.present(&mut self.surface, CLEAR);
        prof::frame_end();
        let retry = match status {
            FrameStatus::Presented => false,
            FrameStatus::Retry => true,
            FrameStatus::DeviceLost => {
                self.gpu_lost();
                return false;
            }
            FrameStatus::Unavailable => {
                eprintln!("[prismhub] superfície indisponível: {status:?}");
                false
            }
        };
        let again = retry
            | moving
            | prof::why("direção segurada", self.input.wants_tick())
            | prof::why("imagem chegou", self.gfx.images.take_completed())
            | prof::why("letras", self.gfx.text.has_pending())
            | prof::why("GPU integrada acordada", hot);
        self.idle = !again;
        // Só depois de a primeira tela assentar, para a compilação não disputar com a abertura. Numa
        // tela que nunca para de se mexer, 5 s bastam.
        let settled = (!again && !self.scanning) || self.woke.elapsed() > Duration::from_secs(5);
        if settled && !self.cat.intro_active() && self.splash_alpha() <= 0.0 {
            pc::walls::warm(self.gfx.gpu.device());
        }
        again
    }

    fn poll_library(&mut self) {
        while let Some(r) = self.svc.try_recv() {
            if let Reply::Games { games, scanning } = &r {
                self.games = games.clone();
                self.scanning = *scanning;
                self.overlay.set_games(&self.games);
                crate::system::playtime::set_games(&self.games);
                self.handheld.sync_games(&self.games);
                self.tv.set_games(self.games.clone());
                if self.stream.is_open() {
                    self.stream.set_games(&self.games, self.cast.playing());
                }
            }
            if let Reply::Fetching(ids) = &r {
                crate::ui::shimmer::set_fetching(ids.clone());
            }
            if let Reply::Done(m) = &r {
                if !self.any_view_open() {
                    self.toast.show(m.clone());
                }
            }
            self.add.on_reply(&r);
            self.search.on_reply(&r, &self.svc);
            self.edit.on_reply(&r);
            self.setup.on_reply(&r);
        }
    }

    /// Pedidos de som das ações de teclado e controle. Mover soa quando o foco muda de fato
    /// (`sound_tick`); aqui ficam confirmar, voltar, abas e favoritar.
    fn play_sounds(&mut self, actions: &[NavAction]) {
        use prism_cat::sound::Sfx;
        for a in actions {
            let s = match a {
                NavAction::Confirm => Sfx::Select,
                NavAction::Back => Sfx::Back,
                NavAction::TabPrev | NavAction::TabNext => Sfx::Section,
                NavAction::Favorite => Sfx::Layout,
                NavAction::Start | NavAction::Help | NavAction::Options | NavAction::Home | NavAction::Resume | NavAction::Dismiss => Sfx::Open,
                _ => continue,
            };
            sfx::intent(s);
        }
    }

    /// Fecha o quadro dos sons: foco que andou vira "mover", tela que abriu ou fechou vira
    /// "abrir" ou "voltar", e só o pedido mais marcante toca. A entrada e o portal têm som próprio.
    fn sound_tick(&mut self) {
        use prism_cat::sound::Sfx;
        let p = &self.handheld.prefs;
        sfx::configure(p.sound, p.sound_volume);
        if self.cat.intro_active() {
            sfx::clear_intents();
            self.snd.focus = None;
            self.snd.layers = None;
            return;
        }
        let mut layers = u32::from(self.overlay.open)
            | u32::from(self.net.is_open()) << 31
            | u32::from(self.setup.is_open()) << 1
            | u32::from(self.edit.is_open()) << 2
            | u32::from(self.search.is_open()) << 3
            | u32::from(self.add.is_open()) << 4
            | u32::from(self.cat.tutorial_active()) << 5
            | u32::from(self.stream.is_open()) << 6
            | u32::from(self.stream.popup_open()) << 7;
        layers |= u32::from(self.handheld.layer_bits()) << 8 | u32::from(self.tv.layer_bits()) << 16 | self.pc.layer_bits() << 24;
        if let Some(old) = self.snd.layers {
            let rose = layers & !old;
            let fell = old & !layers;
            if rose != 0 {
                sfx::intent(Sfx::Open);
            } else if fell != 0 {
                sfx::intent(Sfx::Back);
            }
        }
        self.snd.layers = Some(layers);

        let key = if self.keys.open {
            (9, 0, self.keys.focus_key() as u64)
        } else if self.net.is_open() {
            (10, 0, self.net.focus_key())
        } else if self.overlay.open {
            (1, 0, self.overlay.focus_key())
        } else if self.setup.is_open() {
            (2, 0, self.setup.focus_key())
        } else if self.edit.is_open() {
            (3, 0, self.edit.focus_key())
        } else if self.search.is_open() {
            (4, 0, self.search.focus_key())
        } else if self.add.is_open() {
            (5, 0, self.add.focus_key())
        } else if self.stream.is_open() {
            (8, u8::from(self.stream.popup_open()), self.stream.focus_key())
        } else if self.handheld.is_active() || self.handheld.settings_open() || self.handheld.quick_open() {
            let (l, k) = self.handheld.focus_key();
            (6, l, k)
        } else if self.pc_on() {
            let (l, k) = self.pc.focus_key();
            (11, l, k)
        } else {
            let (l, k) = self.tv.focus_key();
            (7, l, k)
        };
        if let Some(old) = self.snd.focus {
            // Mesma camada e outro foco: o foco andou.
            let by_mouse = self.snd.ptr_at.is_some_and(|t| t.elapsed().as_millis() < 250);
            if old.0 == key.0 && old.1 == key.1 && old.2 != key.2 && !by_mouse {
                sfx::intent(Sfx::Move);
            }
        }
        self.snd.focus = Some(key);
        sfx::flush();
    }

    fn launch_game(&mut self, g: &Game) {
        if self.portal.is_some() {
            return;
        }
        let from_pc = self.pc.focused_px().filter(|_| self.pc_on());
        // A abertura aparece venha o pedido de onde vier (Jogar, busca, celular).
        if self.handheld.is_active() {
            self.handheld.show_launch(&g.title);
        } else {
            self.tv.show_launch(g);
        }
        // O portátil tem a própria tela de abertura; sem movimento, abre direto.
        if self.handheld.is_active() || self.handheld.prefs.reduced_motion {
            self.launch_now(g);
            return;
        }
        // O pedido sai no clique, junto com o portal: o jogo começa a abrir sem esperar a animação.
        self.launch_now(g);
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let k = self.tv_k();
        let from = from_pc.or_else(|| self.tv.focused_rect().map(|(x, y, rw, rh)| (x * k, y * k, rw * k, rh * k))).unwrap_or((w * 0.38, h * 0.3, w * 0.24, h * 0.4));
        let art = g.art.hero.clone().or_else(|| g.art.wide.clone()).or_else(|| g.art.cover.clone()).or_else(|| crate::ui::procedural::wide(g));
        sfx::intent(prism_cat::sound::Sfx::Enter);
        self.portal = Some(Portal { art, from, t: 0.0, fade: 0.0 });
    }

    /// Pedido do celular. Com o hub aberto ele vem para a frente (o jogo herda o foco); na bandeja continua
    /// lá, sem criar janela nem GPU: só a onda aparece, e o foco é liberado direto para o jogo.
    fn launch_for_phone(&mut self, g: &Game) {
        if overlay::sys::window_shown(self.hwnd) {
            self.wake_or_log();
            overlay::sys::focus_window(self.hwnd);
        } else {
            overlay::sys::allow_foreground();
        }
        self.launch_now(g);
    }

    /// Pede o jogo ao Windows e volta na hora; a resposta chega em `watch_launch`.
    fn launch_now(&mut self, g: &Game) {
        self.overlay.launched(g);
        self.cast.launched(&g.id);
        self.input.reset();
        self.waiting = Some(LaunchWait::start(g, Arc::clone(&self.waker)));
        self.game_pid = None;
    }

    /// Tira a abertura quando o jogo pedido chega à tela. `true` = redesenhar.
    fn watch_launch(&mut self) -> bool {
        let Some(wait) = &mut self.waiting else { return false };
        if let Some(e) = wait.failed() {
            self.waiting = None;
            self.cast.launch_failed();
            self.portal = None;
            self.toast.show(format!("Não abriu: {e}"));
            self.tv.dismiss_launch();
            self.handheld.dismiss_launch();
            return true;
        }
        // Cancelada por quem está jogando: não há mais o que esperar.
        if wait.answered() && !self.tv.waiting_launch() && !self.handheld.waiting_launch() {
            self.waiting = None;
            return false;
        }
        let own = [self.hwnd, self.ov.as_ref().map_or(0, |o| o.hwnd)];
        let Some(game) = wait.over(&self.overlay, &own) else { return false };
        self.waiting = None;
        self.game_pid = game;
        self.portal = None;
        self.tv.dismiss_launch();
        self.handheld.dismiss_launch();
        true
    }

    /// Anda o portal: cresce até a tela inteira e some. `true` = mexeu.
    fn step_portal(&mut self, dt: f32) -> bool {
        let Some(mut pt) = self.portal.take() else { return false };
        if pt.t < 1.0 {
            pt.t = (pt.t + dt / PORTAL_GROW).min(1.0);
        } else {
            pt.fade += dt / PORTAL_FADE;
            if pt.fade >= 1.0 {
                return true;
            }
        }
        self.portal = Some(pt);
        true
    }

    /// Lê a entrada e reparte entre as camadas (a de cima fica com a ação). `true` = mexeu.
    fn handle_input(&mut self, dt: f32) -> bool {
        // Os botões crus só interessam à captura de atalho; fora dela são descartados.
        if let Some(p) = &mut self.pads {
            let presses = p.take_presses();
            if self.overlay.capturing() {
                let released = !prism_ui::input::PadButton::ALL.into_iter().any(|b| p.is_held(b));
                self.overlay.capture_pad(&presses, released);
            }
        }
        let mut actions = std::mem::take(&mut self.actions);
        self.input.poll(dt, &mut actions);
        self.play_sounds(&actions);
        // A entrada do Android: o analógico/dedo puxa as luzes.
        if self.cat.intro_active() {
            let (sx, sy) = self.input.stick_raw();
            match self.input.touch_point() {
                Some(t) => self.cat.pull((t.x - 0.5) * 2.0, (t.y - 0.5) * 2.0),
                None => self.cat.pull(sx, sy),
            }
        }
        // Analógico direito nas cartas: inclina, e um toque seco para cima ou para baixo vira.
        let (sx, sy) = if self.cards_live() { self.input.right_raw() } else { (0.0, 0.0) };
        self.handheld.lean(sx, sy);
        if let Some(dir) = self.input.take_flick() {
            if self.cards_live() && self.handheld.flick(dir) {
                prof::event("virada");
                sfx::intent(prism_cat::sound::Sfx::Open);
            }
        }
        // Analógico direito: o mesmo efeito da roda nas grades (linhas visíveis).
        let rows = self.input.take_scroll(dt);
        if rows != 0 && !self.overlay.open && !self.cat.intro_active() && !self.any_view_open() {
            if self.handheld.is_active() {
                self.handheld.scroll_rows(rows, true);
            } else if self.pc_top() {
                self.pc.wheel(-rows as f32, true);
            } else if !self.covered() {
                self.tv.scroll_rows(rows, true);
            }
        }
        let mut tv_actions = Vec::new();
        if actions.contains(&NavAction::Confirm) && (self.overlay.open || !self.resume.focused()) {
            self.tap_focus();
        }
        for mut a in actions.iter().copied() {
            let pad = self.input.last_source() == prism_ui::input::InputSource::Gamepad;
            // No controle, Guide (PS) abre a sobreposição de qualquer tela do hub e View (Create), o
            // painel do app. O tutorial e a abertura ficam com os botões deles; no teclado, H e F1
            // não mudam.
            let mut create = false;
            if pad && !self.overlay.open {
                if a == NavAction::Home && !self.cat.intro_active() && !self.cat.tutorial_active() {
                    self.net.close();
                    self.open_overlay();
                    break;
                }
                if a == NavAction::Help && !self.keys.open {
                    (a, create) = (NavAction::Home, true);
                }
            }
            // No teclado da busca de apps, LB/RB continuam trocando a aba da sobreposição.
            let tab_passes = matches!(a, NavAction::TabPrev | NavAction::TabNext) && self.overlay.searching() && !self.net.is_open();
            if self.keys.open && a != NavAction::Home && !tab_passes {
                let k = self.keys.nav(a);
                self.key_inside(k);
                continue;
            }
            if self.input.last_source() == prism_ui::input::InputSource::Gamepad && self.text_asked(a) {
                self.keys.show();
                continue;
            }
            // O menu de rede fica por cima de tudo, inclusive da sobreposição.
            if self.net.is_open() {
                self.net.pad = self.input.last_source() == prism_ui::input::InputSource::Gamepad;
                self.net.nav(a);
                continue;
            }
            // A sobreposição aberta fica com tudo.
            if self.overlay.open {
                self.overlay.pad = self.input.last_source() == prism_ui::input::InputSource::Gamepad;
                let out = self.overlay.nav(a);
                self.handle_overlay_out(out);
                continue;
            }
            if self.pc_top() && a == NavAction::Help {
                self.pc.nav(a);
                continue;
            }
            // RT no Console vai para a Home PC (e o LT de lá volta).
            if pad && a == NavAction::PageNext && !self.pc.shown && !self.covered() && self.console_root() {
                self.pc.go(true);
                continue;
            }
            if self.tour_action(a) || self.cat.action(a) {
                continue;
            }
            if self.nav_views(a) {
                continue;
            }
            // Card "Voltar ao jogo": fica no cabeçalho, ao lado da hora. Para cima no cabeçalho (ou
            // direita depois do último botão dele) leva o foco até lá.
            if self.resume.visible() && !self.resume.focused() {
                let header = if self.pc_on() { self.pc.header_end() } else if self.handheld.is_active() { self.handheld.header_end() } else { self.tv.header_end() };
                let enter = match (a, header) {
                    (NavAction::Move(Direction::Up), Some(_)) => true,
                    (NavAction::Move(Direction::Right), Some(end)) => end,
                    _ => false,
                };
                if enter && !self.handheld.settings_open() && !self.handheld.quick_open() {
                    self.resume.take_focus();
                    continue;
                }
            }
            // Com um jogo aberto, Create também abre o painel: o card fica para as setas.
            if !(create && !self.resume.focused()) && self.resume.nav(a) {
                continue;
            }
            // A busca do Console, no controle, é o L3 como no Android (com um jogo aberto, o L3 é do
            // card). A Home PC tem a dela.
            if pad && a == NavAction::Dismiss && !self.pc_on() {
                a = NavAction::Help;
            }
            if self.handheld.is_active() || self.handheld.settings_open() || self.handheld.quick_open() {
                if let Some(cmd) = self.handheld.action(a, &self.games) {
                    self.run_command(cmd);
                }
                continue;
            }
            if self.pc_on() {
                self.pc.nav(a);
                continue;
            }
            tv_actions.push(a);
        }
        self.pc_requests();
        self.actions = actions;
        self.track_text();

        // Modo tela (Destaque): também anima sem ação.
        if self.handheld.is_active() || self.pc_on() {
            return false;
        }
        // Com o tutorial aberto só chega aqui o que o passo ensina.
        let blocked = self.any_view_open() || self.portal.is_some() || self.cat.intro_active() || self.handheld.settings_open() || self.handheld.quick_open();
        let tv_in: &[NavAction] = if blocked { &[] } else { &tv_actions };
        self.tv.sync_favs(&self.handheld.prefs.favorites);
        let moving = self.tv.update(dt, tv_in, &self.input);
        for req in self.tv.take_requests() {
            match req {
                TvRequest::Launch(g) => {
                    self.launch_game(&g);
                }
                TvRequest::Menu => self.handheld.open_quick(),
                TvRequest::Pc => self.pc.go(true),
                TvRequest::Settings => self.handheld.open_settings(),
                TvRequest::Edit(g) => self.edit.open(g),
                TvRequest::Search => self.search.open(),
                TvRequest::Style => self.handheld.cycle_style(),
                TvRequest::Fav(id) => {
                    let prefs = &mut self.handheld.prefs;
                    if !prefs.favorites.remove(&id) {
                        prefs.favorites.insert(id);
                    }
                    prefs.save();
                    self.handheld.sync_games(&self.games);
                }
            }
        }
        moving
    }

    /// O Console sem nada aberto por cima dos jogos.
    fn console_root(&self) -> bool {
        if self.handheld.is_active() { self.handheld.at_root() } else { self.tv.at_root() }
    }

    /// O que a Home PC pediu ao hub.
    fn pc_requests(&mut self) {
        use pc::Request;
        for r in self.pc.take_requests() {
            match r {
                Request::Game(id) => {
                    if let Some(g) = self.games.iter().find(|g| g.id == id).cloned() {
                        self.launch_game(&g);
                    }
                }
                Request::Settings => self.handheld.open_settings(),
                Request::Stream => self.run_command(Command::Stream),
                Request::Net(w) => self.open_net(w),
                Request::Mute(on) => self.overlay.mute(on),
                Request::Toast(t) => self.toast.show(t),
                Request::PickImage => {
                    if let Some(p) = crate::ui::dialogs::pick(self.hwnd, crate::ui::dialogs::Pick::Image, "Escolher uma imagem") {
                        self.pc.set_picture(p);
                    }
                }
            }
        }
    }

    /// Ação de navegação para a tela aberta de cima. `true` = alguma tela ficou com ela.
    fn nav_views(&mut self, a: NavAction) -> bool {
        let svc = &self.svc;
        let hwnd = self.hwnd;
        if self.setup.is_open() {
            if self.setup.nav(a, &setup::Ctx { svc, hwnd }) == setup::Out::OpenAdd {
                self.add.open(svc);
            }
            return true;
        }
        if self.edit.is_open() {
            self.edit.nav(a, &edit::Ctx { svc, hwnd });
            return true;
        }
        if self.search.is_open() {
            if a == NavAction::Options {
                if let Some(g) = self.search.focused().cloned() {
                    self.edit.open(g);
                }
                return true;
            }
            if let search::Out::Launch(g) = self.search.nav(a) {
                self.launch_game(&g);
            }
            return true;
        }
        if self.add.is_open() {
            self.add.nav(a, &add_menu::Ctx { svc, hwnd });
            return true;
        }
        if self.stream.is_open() {
            self.stream.pad = self.input.last_source() == prism_ui::input::InputSource::Gamepad;
            self.stream.nav(a);
            return true;
        }
        false
    }

    fn export_backup(&mut self) {
        let Some(out) = crate::ui::dialogs::save(self.hwnd, "Salvar o backup do PrismHub", "PrismHub-backup.zip") else { return };
        self.toast.show("Salvando o backup…");
        // As capas passam de dezenas de MB: fora da thread da tela.
        std::thread::spawn(move || {
            crate::saves::flush();
            match prism_library::backup::export(&Library::default_dir(), &out) {
                Ok(m) => crate::update::notify(format!("Backup salvo: {} jogos", m.games)),
                Err(e) => crate::update::notify(format!("Não deu para salvar o backup: {e}")),
            }
        });
    }

    fn pick_backup(&mut self) {
        let Some(path) = crate::ui::dialogs::pick(self.hwnd, crate::ui::dialogs::Pick::Backup, "Escolher o backup do PrismHub") else { return };
        match prism_library::backup::inspect(&path) {
            Ok(m) => self.handheld.offer_restore(path, m.games),
            Err(e) => self.toast.show(e),
        }
    }

    fn run_command(&mut self, cmd: Command) {
        match self.handheld.resolve(cmd, &self.games) {
            Some(Command::Launch(i)) => {
                if let Some(g) = self.games.get(i).cloned() {
                    self.launch_game(&g);
                }
            }
            Some(Command::NetMenu(w)) => self.open_net(w),
            Some(Command::System(c)) => {
                if let Some(e) = self.overlay.system_command(c) {
                    self.toast.show(e);
                }
            }
            Some(Command::Rescan) => self.svc.send(Cmd::Refresh),
            Some(Command::Setup) => self.setup.open_settings(&self.svc),
            Some(Command::Add) => self.add.open(&self.svc),
            Some(Command::ExportBackup) => self.export_backup(),
            Some(Command::PickBackup) => self.pick_backup(),
            Some(Command::RestoreBackup(p)) => match prism_library::backup::request(&Library::default_dir(), &p) {
                Ok(()) => {
                    if !crate::window::restart() {
                        self.toast.show("O backup será restaurado na próxima abertura");
                    }
                }
                Err(e) => self.toast.show(format!("Não deu para restaurar: {e}")),
            },
            Some(Command::Search) => self.search.open(),
            Some(Command::Pc) => self.pc.go(true),
            Some(Command::Quit) => self.quit = true,
            Some(Command::Stream) if self.cast.streaming() => self.cast.stop(),
            Some(Command::Stream) => {
                self.stream.pad = self.input.last_source() == prism_ui::input::InputSource::Gamepad;
                self.stream.open(&self.games, self.cast.playing());
            }
            Some(Command::Edit) => {
                if let Some(g) = self.handheld.focused(&self.games).cloned() {
                    self.edit.open(g);
                }
            }
            None => {}
        }
    }

    fn build_frame(&mut self) -> bool {
        fx::frame(0);
        fx::set_still(self.handheld.prefs.reduced_motion);
        self.handheld.intro = self.cat.intro_active();
        let mut rings_busy = false;
        let size = self.size;
        let (w, h) = (size.0 as f32, size.1 as f32);
        self.hits.clear();
        self.gfx.begin(size);

        // 1) Modo tela (Destaque) na cena, quando o portátil não está ativo.
        if !self.pc.shown {
            pc::walls::close(&mut self.gfx.compositor);
        }
        let pc_on = self.pc_on();
        if pc_on {
            let k = tv_scale(size) * self.handheld.prefs.ui_scale.clamp(0.5, 2.0);
            self.pc.draw_back(TvPainter::new(self.gfx.back(k)));
            self.pc.draw_front(TvPainter::new(self.gfx.front(k)));
        } else if !self.handheld.is_active() {
            self.tv.grid = self.handheld.style() == crate::screens::handheld::prefs::LibraryStyle::Grid;
            self.tv.style = self.handheld.style();
            self.tv.dev = self.handheld.dev.clone();
            let zoom = self.handheld.prefs.ui_scale.clamp(0.5, 2.0);
            let mut p = TvPainter::new(self.gfx.back(tv_scale(size) * zoom));
            self.tv.draw(&mut p, &self.input, self.scanning);
            rings_busy |= self.tv.scroll_pending();
        }

        prof::mark("fundo");
        // 2) Modo portátil (ou só as configurações por cima do modo tela).
        {
            let mut pen = self.gfx.both(1.0, FRONT_Z);
            pen.skip_hidden = true;
            let mut p = HhPainter::new(pen, &mut self.hits);
            rings_busy |= self.handheld.draw(&mut p, &self.games, self.scanning, self.scale);
        }

        prof::mark("portátil");
        // 3) Telas por cima (adicionar, busca, edição, primeira abertura) com vidro sobre a cena.
        {
            let s = self.scale;
            crate::ui::paint::ring_begin(0);
            let mut p = UiPainter::new(self.gfx.front(1.0), s);
            let veil = self.handheld.style_fade.max(self.pc.veil);
            if veil > 0.01 {
                // Desfoque que sobe, troca o estilo no pico e desce, com curva suave.
                let f = veil.clamp(0.0, 1.0);
                let e = f * f * (3.0 - 2.0 * f);
                p.blur_wash(VIEWS_Z + 50, e);
            }
            self.add.draw(&mut p, VIEWS_Z + 100);
            self.stream.draw(&mut p, VIEWS_Z + 100, &self.cast.air);
            self.search.draw(&mut p, VIEWS_Z + 200, self.edit.level());
            if let Some(pt) = &self.portal {
                let e = 1.0 - (1.0 - pt.t).powi(3);
                let a = 1.0 - pt.fade.clamp(0.0, 1.0);
                let (fx, fy, fw, fh) = pt.from;
                let r = crate::ui::paint::Rect::new(fx + (0.0 - fx) * e, fy + (0.0 - fy) * e, fw + (w - fw) * e, fh + (h - fh) * e);
                // Como no Android, o portal inteiro (preto e arte) some junto por opacidade.
                p.set_opacity(a);
                p.rect(VIEWS_Z + 600, crate::ui::paint::Rect::new(0.0, 0.0, w, h), 0.0, [0.0, 0.0, 0.0, e]);
                match &pt.art {
                    Some(path) => {
                        p.image_cover(VIEWS_Z + 601, path, r, 22.0 * s * (1.0 - e), 1.0);
                    }
                    None => p.rect(VIEWS_Z + 601, r, 22.0 * s * (1.0 - e), [0.12, 0.12, 0.16, 1.0]),
                }
                p.set_opacity(1.0);
            }
            if !self.overlay.open {
                self.net.draw(&mut p, VIEWS_Z + 350);
            }
            self.edit.draw(&mut p, VIEWS_Z + 300);
            self.setup.draw(&mut p, VIEWS_Z + 400);
            let free = !self.overlay.open && !self.cat.intro_active() && !self.cat.tutorial_active() && self.portal.is_none()
                && !(self.setup.is_open() || self.edit.is_open() || self.search.is_open() || self.add.is_open() || self.stream.is_open() || self.net.is_open())
                && !self.handheld.settings_open() && !self.handheld.quick_open() && (!pc_on || self.pc.at_root());
            let anchor = if pc_on { self.pc.status_at } else if self.handheld.is_active() { self.handheld.status_at } else { self.tv.status_at };
            self.resume.draw(&mut p, VIEWS_Z + 450, anchor, free, self.handheld.prefs.reduced_motion);
            if !self.overlay.open {
                self.keys.draw_docked(&mut p, VIEWS_Z + 470, s);
            }
            let badge = self.setup.badge();
            self.toast.draw(&mut p, VIEWS_Z + 500, w * 0.5, h - 96.0 * s);
            let covered = self.overlay.open || self.portal.is_some() || self.cat.intro_active() || self.setup.is_open() || self.edit.is_open() || self.search.is_open() || self.add.is_open() || self.stream.is_open() || self.net.is_open() || self.handheld.settings_open();
            crate::ui::tip::draw(&mut p, 0, VIEWS_Z + 550, covered);
            rings_busy |= p.ring_end();
            self.ui_hot = std::mem::take(&mut p.hot);
            drop(p);
            if let Some((c, hgt)) = badge {
                self.cat.draw_badge(self.gfx.front_canvas(), VIEWS_Z + 405, c, hgt);
            }
        }

        // 4) O gato: entrada, splash e tutorial, acima de tudo.
        {
            let scene_id = self.gfx.scene_texture();
            let splash = self.splash_alpha();
            let anchor = self.tour_anchor();
            let hints = self.tour_hints();
            let k = tv_scale(size);
            let anchor = anchor.map(|r| TvRect::new(r.x / k, r.y / k, r.w / k, r.h / k));
            let mut p = TvPainter::new(self.gfx.front(k));
            self.cat.draw(&mut p, scene_id, anchor, hints);
            // O carregamento: acima do nome, por cima do portal; o gato só entra com a tela preta.
            if let Some((t, pull)) = self.tv.splash_anim().filter(|(t, _)| splash > 0.001 && *t >= 0.0) {
                let center = [p.w * 0.5, p.h * 0.5 - 80.0];
                crate::ui::goo::draw(&mut p, crate::screens::cat::CAT_Z, center, 180.0, t, splash * (t / 0.15).min(1.0), pull);
            }
        }

        // Botão apertado: encolhe o que está dentro dele, em qualquer tela.
        if let Some(key) = fx::pressed_key(0) {
            match self.targets().into_iter().find(|t| t.0 == key) {
                Some((_, z, r)) => {
                    if let Some((scale, veil, busy)) = fx::press_step(0) {
                        self.gfx.press([r.x, r.y, r.w, r.h], (z.saturating_sub(12), z + 8), 10.0 * self.scale, scale, veil);
                        rings_busy |= busy;
                    }
                }
                None => fx::drop_press(0),
            }
        }

        prof::mark("telas por cima");
        self.gfx.finish();
        prof::mark("textos e vidro");
        rings_busy
    }
}

/// Ctrl apertado agora.
/// Atalho do teclado de tela: modificadores ligados e a tecla.
fn send_chord(vk: u16, ctrl: bool, alt: bool, shift: bool) {
    use overlay::sys::vk::{ALT, CTRL, SHIFT};
    let keys: Vec<u16> = [ctrl.then_some(CTRL), alt.then_some(ALT), shift.then_some(SHIFT), Some(vk)].into_iter().flatten().collect();
    overlay::sys::send_keys(&keys);
}

fn ctrl_down() -> bool {
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x11) < 0 }
}

/// Px por unidade do desenho (1920×1080) do modo tela.
fn tv_scale(size: (u32, u32)) -> f32 {
    (size.0.max(1) as f32 / DESIGN.0).min(size.1.max(1) as f32 / DESIGN.1)
}

/// O que o app lembra para decidir os sons: onde estava o foco, quais telas estavam abertas e
/// o que o mouse tocava. Só muda de valor quando algo muda, então hover contínuo soa uma vez.
#[derive(Default)]
struct SoundTrack {
    focus: Option<(u8, u8, u64)>,
    layers: Option<u32>,
    hover_tv: Option<u64>,
    hover_hh: Option<Hit>,
    hover_ui: Option<u32>,
    hover_ov: Option<u32>,
    /// Último movimento do mouse: o foco que o mouse move não toca som.
    ptr_at: Option<Instant>,
}

/// Arrasto em andamento no Destaque e na Grade (px da janela).
struct TvDrag {
    start: (f32, f32),
    last: (f32, f32),
    at: Instant,
    moved: bool,
    vel: (f32, f32),
}
