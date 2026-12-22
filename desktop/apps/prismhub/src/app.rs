//! Estado do hub: GPU + compositor (prism-engine), biblioteca (prism-library), entrada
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

use crate::ui::fx;
use std::sync::Arc;
use std::time::{Duration, Instant};

use prism_engine::compositor::{BlendKind, Canvas, Compositor2D, QuadInstance, QuadKind, TextureId};
use prism_engine::glass::{hash_str, GlassBackdrop, GlassLayer, GlassRenderer};
use prism_engine::gpu::{FrameStatus, GpuContext, NativeHandles, WindowSurface};
use prism_engine::images::ImageCache;
use prism_engine::platform::windows::resolve_font_files;
use prism_engine::text::TextSystem;
use prism_library::{Game, Library};
use prism_ui::input::{InputRouter, NavAction};
use prism_ui::Direction;
use windows::Win32::Foundation::HWND;

use crate::launch;
use crate::overlay::{self, Overlay};
use crate::saber::SaberHum;
use crate::sfx;
use crate::prof;
use crate::screens::cat::{CatLayer, CatOut};
use crate::screens::handheld::paint::{Painter as HhPainter, Rect as HitRect};
use crate::screens::handheld::{Command, Handheld, Hit};
use crate::screens::tv::paint::{Painter as TvPainter, TextBindings};
use crate::screens::tv::{TvRequest, TvScreen};
use crate::system::StatusMonitor;
use crate::ui::add_menu::{self, AddMenuView};
use crate::ui::edit::{self, EditView};
use crate::ui::paint::{Painter as UiPainter, TextTex};
use crate::ui::search::{self, SearchView};
use crate::ui::service::{Cmd, LibraryService, Reply};
use crate::ui::setup::{self, SetupView};
use crate::ui::Toast;

/// Fundo da janela.
const CLEAR: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const IDENTITY: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
/// Tamanho do design do modo tela.
const DESIGN: (f32, f32) = (1920.0, 1080.0);
/// As telas por cima (adicionar, busca…) ficam acima das configurações do modo portátil.
const VIEWS_Z: u32 = 1000;

/// Outfit (títulos) e Inter (corpo) por peso, como no canvas. Instâncias estáticas: o motor de
/// texto não aplica o eixo `wght` de fontes variáveis.
const FONTS: [&[u8]; 10] = [
    include_bytes!("../assets/fonts/outfit-300.ttf"),
    include_bytes!("../assets/fonts/outfit-400.ttf"),
    include_bytes!("../assets/fonts/outfit-500.ttf"),
    include_bytes!("../assets/fonts/outfit-600.ttf"),
    include_bytes!("../assets/fonts/outfit-700.ttf"),
    include_bytes!("../assets/fonts/outfit-800.ttf"),
    include_bytes!("../assets/fonts/inter-400.ttf"),
    include_bytes!("../assets/fonts/inter-500.ttf"),
    include_bytes!("../assets/fonts/inter-600.ttf"),
    include_bytes!("../assets/fonts/inter-700.ttf"),
];

/// Acorda o laço da janela (InvalidateRect) a partir de qualquer thread.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// Janela da sobreposição com superfície e canvas próprios (pré-criados, escondidos).
struct OverlayWindow {
    hwnd: isize,
    canvas: Canvas,
    surface: WindowSurface,
    size: (u32, u32),
    last: Instant,
    shown: Shown,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    Hidden,
    Hud,
    Full,
}

struct Scene {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    id: TextureId,
    size: (u32, u32),
    /// Cópia do que já foi desenhado: backdrop do vidro que fica dentro de outro vidro.
    snap_tex: wgpu::Texture,
    snap_view: wgpu::TextureView,
    snap_id: TextureId,
    /// Alvo do palco da frente quando há vidro dentro de vidro (depois vai para a tela).
    front_tex: wgpu::Texture,
    front_view: wgpu::TextureView,
    front_id: TextureId,
}

/// Portal de lançamento (como no Android): a capa do jogo cresce do cartão até a tela inteira,
/// o jogo abre por baixo e o preto some.
struct Portal {
    game: Game,
    art: Option<std::path::PathBuf>,
    /// Retângulo de origem, em px da janela: x, y, largura, altura.
    from: (f32, f32, f32, f32),
    t: f32,
    launched: bool,
    fade: f32,
}

pub struct App {
    // Ordem de queda: recursos da GPU antes do contexto.
    canvas: Canvas,
    front: Canvas,
    blit: Canvas,
    scene: Option<Scene>,
    /// Nível de cada vidro (0 = sobre a arte, 1 = dentro de um vidro, 2 = dentro de dois) e as listas por nível.
    back_lv: Vec<u32>,
    back_by: Vec<Vec<u32>>,
    front_lv: Vec<u32>,
    front_by: Vec<Vec<u32>>,
    back_markers: Vec<u32>,
    front_markers: Vec<u32>,
    /// Áreas clicáveis do modo portátil no último quadro.
    hits: Vec<(u32, HitRect, Hit)>,
    /// Áreas clicáveis das telas por cima (adicionar, busca, editar, primeira abertura).
    ui_hot: Vec<(u32, crate::ui::paint::Rect, u32)>,
    /// Áreas clicáveis da sobreposição aberta.
    ov_hot: Vec<(u32, crate::ui::paint::Rect, u32)>,
    /// Alvo apertado pelo ponteiro: o clique sai ao soltar em cima dele (como no Android).
    pending: Option<u64>,
    ov_pending: Option<u64>,
    down_at: (f32, f32),
    glass_layer: GlassLayer,
    glass: GlassRenderer,
    compositor: Compositor2D,
    text: TextSystem,
    tv_text: TextBindings,
    hh_text: std::collections::HashMap<String, (TextureId, u64)>,
    ui_text: TextTex,
    images: ImageCache,
    ov: Option<OverlayWindow>,
    surface: WindowSurface,
    gpu: GpuContext,
    size: (u32, u32),
    scale: f32,
    /// Escala do Windows (DPI); `scale` é ela vezes a escala escolhida nas configurações.
    dpi_scale: f32,
    frame_token: u64,

    games: Vec<Game>,
    scanning: bool,
    svc: LibraryService,
    hwnd: isize,

    tv: TvScreen,
    handheld: Handheld,
    cat: CatLayer,
    add: AddMenuView,
    search: SearchView,
    portal: Option<Portal>,
    /// Arrasto do dedo/mouse no Destaque e na Grade: (início, último ponto, já arrastou, velocidade).
    tv_drag: Option<TvDrag>,
    /// Inércia depois de soltar (unidades do desenho por segundo).
    tv_fling: (f32, f32),
    /// O último apertar veio do dedo (toque), não do mouse.
    touch_down: bool,
    edit: EditView,
    setup: SetupView,
    toast: Toast,
    overlay: Overlay,
    quit: bool,
    /// A sobreposição fechou e a janela some aos poucos (fade) antes de ser escondida.
    ov_closing: bool,

    input: InputRouter,
    pads: Option<prism_ui::sdl::SdlGamepads>,
    saber: Option<SaberHum>,
    /// Mixer dos sons da interface (o stream de áudio fica vivo enquanto o app roda).
    _sfx: Option<sfx::Engine>,
    snd: SoundTrack,
    actions: Vec<NavAction>,
    last_frame: Instant,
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
    ) -> Result<Self, String> {
        let (gpu, surface) = GpuContext::new(handles, width.max(1), height.max(1)).map_err(|e| e.to_string())?;
        eprintln!("[prismhub] adapter: {}", gpu.adapter_name());
        let mut compositor = Compositor2D::new(gpu.device(), gpu.queue(), surface.format());
        let canvas = compositor.create_canvas(gpu.device());
        let front = compositor.create_canvas(gpu.device());
        let blit = compositor.create_canvas(gpu.device());
        let glass = GlassRenderer::new(gpu.device(), surface.format());
        let glass_layer = glass.create_layer(gpu.device());
        let mut text = TextSystem::new(gpu.device(), gpu.queue());
        text.set_font_resolver(Box::new(|family: &str| resolve_font_files(family)));
        for data in FONTS {
            text.register_font_data(data.to_vec());
        }

        let image_waker = Arc::clone(&waker);
        prism_engine::images::set_image_waker(Arc::new(move || image_waker()));

        // Primeiro quadro vem do snapshot (na hora); a varredura e a arte rodam no serviço.
        let games = Library::open(&Library::default_dir()).games().to_vec();
        crate::ui::dialogs::com_init();
        let svc = LibraryService::start(Arc::clone(&waker));
        svc.send(Cmd::Menu); // pré-carrega o menu de Adicionar: abre na hora
        svc.send(Cmd::Refresh);

        let status_waker = Arc::clone(&waker);
        let monitor = StatusMonitor::start(Duration::from_secs(3), Arc::new(move || status_waker()));
        let mut handheld = Handheld::new(monitor, gpu.adapter_name());
        handheld.sync_games(&games);

        let mut overlay = Overlay::new();
        overlay.set_games(&games);
        overlay.restore_gamma();
        let ov = overlay_handles.and_then(|(h, nh)| {
            let (w, hgt) = (640, 360);
            match gpu.create_surface(nh, w, hgt) {
                Ok(surface) => Some(OverlayWindow {
                    hwnd: h,
                    canvas: compositor.create_canvas(gpu.device()),
                    surface,
                    size: (w, hgt),
                    last: Instant::now(),
                    shown: Shown::Hidden,
                }),
                Err(e) => {
                    eprintln!("[prismhub] sobreposição indisponível: {e}");
                    None
                }
            }
        });
        let mut setup = SetupView::new();
        setup.open_first_run_if_needed();

        crate::ui::star::init(&mut compositor, gpu.device(), gpu.queue());
        crate::ui::star::init_pencil(&mut compositor, gpu.device(), gpu.queue());
        let assets = prism_cat::CatAssets::new(&mut compositor, gpu.device(), gpu.queue());
        if assets.is_none() {
            eprintln!("[prismhub] texturas do gato recusadas pela GPU");
        }

        if let Some(a) = &assets {
            let _ = crate::screens::tv::MARK.set(a.clone());
        }
        let mut input = InputRouter::new();
        let pads = prism_ui::sdl::SdlGamepads::new()
            .map_err(|e| eprintln!("[prismhub] controles indisponíveis: {e}"))
            .ok();
        if let Some(p) = &pads {
            input.set_pad_kind(p.kind());
        }
        let saber = pads
            .as_ref()
            .and_then(|p| p.audio().and_then(|a| SaberHum::new(&a)).map_err(|e| eprintln!("[prismhub] sem áudio: {e}")).ok());

        let sfx_engine = pads
            .as_ref()
            .and_then(|p| p.audio().and_then(|a| sfx::Engine::new(&a)).map_err(|e| eprintln!("[prismhub] sons da interface: {e}")).ok());
        sfx::configure(handheld.prefs.sound, handheld.prefs.sound_volume);
        sfx::prepare(handheld.prefs.sound);

        Ok(Self {
            canvas,
            front,
            blit,
            scene: None,
            back_lv: Vec::new(),
            back_by: Vec::new(),
            front_lv: Vec::new(),
            front_by: Vec::new(),
            back_markers: Vec::new(),
            front_markers: Vec::new(),
            hits: Vec::new(),
            ui_hot: Vec::new(),
            ov_hot: Vec::new(),
            pending: None,
            ov_pending: None,
            down_at: (0.0, 0.0),
            glass_layer,
            glass,
            compositor,
            text,
            tv_text: TextBindings::default(),
            hh_text: std::collections::HashMap::new(),
            ui_text: TextTex::new(),
            images: ImageCache::new(),
            ov,
            surface,
            gpu,
            size: (width, height),
            scale,
            dpi_scale: scale,
            frame_token: 0,
            tv: TvScreen::new(games.clone(), true),
            games,
            scanning: true,
            svc,
            hwnd,
            handheld,
            cat: CatLayer::new(assets),
            add: AddMenuView::new(),
            search: SearchView::new(),
            portal: None,
            tv_drag: None,
            tv_fling: (0.0, 0.0),
            touch_down: false,
            edit: EditView::new(),
            setup,
            toast: Toast::default(),
            overlay,
            quit: false,
            ov_closing: false,
            input,
            pads,
            saber,
            _sfx: sfx_engine,
            snd: SoundTrack::default(),
            actions: Vec::with_capacity(16),
            last_frame: Instant::now(),
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
        self.surface.resize(width, height);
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

    /// Tela cheia escolhida nas configurações (a janela aplica quando muda).
    pub fn wants_fullscreen(&self) -> bool {
        self.handheld.prefs.fullscreen
    }

    /// F11 mudou a tela cheia: guarda a escolha para a próxima abertura.
    pub fn set_fullscreen_pref(&mut self, on: bool) {
        if self.handheld.prefs.fullscreen != on {
            self.handheld.prefs.fullscreen = on;
            self.handheld.prefs.save();
        }
    }

    fn design_k(&self) -> f32 {
        let (w, h) = (self.size.0.max(1) as f32, self.size.1.max(1) as f32);
        (w / DESIGN.0).min(h / DESIGN.1)
    }

    /// Escala do Destaque e da Grade originais: a do desenho vezes a escala da interface
    /// escolhida nas configurações (100% = o mesmo de antes).
    fn tv_k(&self) -> f32 {
        self.design_k() * self.handheld.prefs.ui_scale.clamp(0.5, 2.0)
    }

    // ───────────────────────── Entrada ─────────────────────────

    /// Alguma tela quer o teclado como texto (busca, endereço, nota, chave).
    fn wants_text(&self) -> bool {
        self.overlay.wants_text()
            || (!self.overlay.open
                && (self.setup.wants_text() || self.edit.wants_text() || self.search.wants_text() || self.add.wants_text()))
    }

    fn any_view_open(&self) -> bool {
        self.setup.is_open() || self.edit.is_open() || self.search.is_open() || self.add.is_open()
    }

    /// Algo cobre o hub (a entrada, o tutorial, uma tela, as configurações)?
    fn covered(&self) -> bool {
        self.covered_by_views() || self.handheld.settings_open() || self.handheld.quick_open()
    }

    fn covered_by_views(&self) -> bool {
        self.cat.intro_active() || self.cat.tutorial_active() || self.any_view_open() || self.portal.is_some()
    }

    /// Tecla pressionada (código virtual do Windows); `repeat` = auto-repetição do SO.
    pub fn key_down(&mut self, vk: u32, repeat: bool) {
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
                0x72 => return self.search.open(),       // F3
                0x70 => return self.cat.open_tutorial(), // F1
                _ => {}
            }
            // Esc abre o painel PrismHub quando não há nada por cima (em qualquer estilo).
            if vk == 0x1B && !self.handheld.settings_open() && !self.handheld.quick_open() {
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
        let svc = &self.svc;
        if self.overlay.open {
            let h = self.ov.as_ref().map_or(self.hwnd, |o| o.hwnd);
            self.overlay.char_in(c, h);
            return;
        }
        if self.cat.intro_active() || self.cat.tutorial_active() {
            return;
        }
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
        }
    }

    fn backspace(&mut self, word: bool) {
        if self.overlay.open {
            self.overlay.backspace(word);
        } else if self.setup.is_open() {
            self.setup.backspace(word);
        } else if self.edit.is_open() {
            self.edit.backspace(word);
        } else if self.search.is_open() {
            self.search.backspace(word, &self.svc);
        } else if self.add.is_open() {
            self.add.backspace(word);
        }
    }

    /// O hub ou a sobreposição estão na frente.
    fn we_are_foreground(&self) -> bool {
        let fg = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0 as isize;
        fg == self.hwnd || self.ov.as_ref().is_some_and(|o| o.hwnd == fg)
    }

    /// Lê os controles (SDL3). `true` = algo chegou e a tela deve redesenhar.
    ///
    /// Com um jogo na frente, o hub não reage ao controle (o A do jogo não pode abrir outro
    /// jogo): só o Guide passa, e abre a sobreposição.
    pub fn poll_gamepads(&mut self) -> bool {
        if let Some(p) = &mut self.pads {
            p.pump(&mut self.input);
        }
        if !self.overlay.open && !self.we_are_foreground() {
            let mut acts = std::mem::take(&mut self.actions);
            self.input.poll(0.016, &mut acts);
            let guide = acts.contains(&NavAction::Home);
            acts.clear();
            self.actions = acts;
            if guide {
                self.input.reset();
                self.open_overlay();
                return true;
            }
            return false;
        }
        self.input.wants_tick()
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
        if act {
            sfx::intent(prism_cat::sound::Sfx::Select);
        }
        if !act {
            self.snd.hover_ui = Some(id);
        }
        let svc = &self.svc;
        let hwnd = self.hwnd;
        if self.setup.is_open() {
            if self.setup.click(id, act, &setup::Ctx { svc, hwnd }) == setup::Out::OpenAdd {
                self.add.open(svc);
            }
        } else if self.edit.is_open() {
            self.edit.click(id, act, &edit::Ctx { svc, hwnd });
        } else if self.search.is_open() {
            if let search::Out::Launch(g) = self.search.click(id, act) {
                let _ = self.launch_game(&g);
            }
        } else if self.add.is_open() {
            self.add.click(id, act, &add_menu::Ctx { svc, hwnd });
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
        if self.cat.intro_active() || self.cat.tutorial_active() {
            if self.cat.tutorial_active() {
                sfx::intent(prism_cat::sound::Sfx::Select);
            }
            let k = self.design_k();
            return self.cat.click(x / k, y / k, self.size.0 as f32 / k);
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
        if self.covered() || self.overlay.open {
            return false;
        }
        self.tv_drag = None;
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
            self.toast.show(&format!("Interface em {}%", (want * 100.0).round()));
        }
        true
    }

    /// `held` = botão esquerdo apertado; sem ele, um arrasto que perdeu o soltar é descartado.
    pub fn pointer_move(&mut self, x: f32, y: f32, held: bool) -> bool {
        crate::ui::mark::pointer(x, y);
        self.snd.ptr_at = Some(Instant::now());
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
                None => self.snd.hover_ui = None,
            }
            return true;
        }
        self.snd.hover_ui = None;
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
            if self.handheld_pointer() || self.covered_by_views() {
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
        if !self.handheld_pointer() || self.covered_by_views() {
            return false;
        }
        if let Some(c) = self.handheld.pointer_up(x, y, &self.games) {
            self.run_command(c);
        }
        true
    }

    /// Roda do mouse em "dentes" (+ = para cima / esquerda).
    pub fn wheel(&mut self, notches: f32, horizontal: bool) -> bool {
        if self.any_view_open() && !self.overlay.open {
            let a = NavAction::Move(if notches > 0.0 { Direction::Up } else { Direction::Down });
            for _ in 0..(notches.abs().ceil() as usize).clamp(1, 4) {
                self.nav_views(a);
            }
            return true;
        }
        if self.handheld_pointer() && !self.covered_by_views() {
            if let Some(c) = self.handheld.wheel(notches, &self.games) {
                self.run_command(c);
            }
            return true;
        }
        if !horizontal && self.tv.row_scrolls() && !self.covered_by_views() {
            // Destaque: a roda passa os jogos um por um, mesmo com o mouse sobre um botão.
            self.tv.wheel_row(notches);
            return true;
        }
        if !horizontal && self.tv.grid_scrolls() && !self.covered_by_views() {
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

    /// Janela voltou ao primeiro plano (ex.: o jogo fechou).
    pub fn focus_gained(&mut self) {
        self.tv.resumed();
    }

    // ───────────────────────── Sobreposição ─────────────────────────

    pub fn toggle_overlay(&mut self) {
        if self.overlay.open {
            self.close_overlay();
        } else {
            self.open_overlay();
        }
    }

    fn open_overlay(&mut self) {
        let Some(ov) = &mut self.ov else { return };
        let t = Instant::now();
        let own = [self.hwnd, ov.hwnd];
        // Esconde o HUD antes da captura para ele não sair no fundo.
        if ov.shown == Shown::Hud {
            overlay::win::hide(HWND(ov.hwnd as _));
        }
        let fg = self.overlay.open(&own);
        if let Some(old) = self.overlay.take_backdrop_texture() {
            self.compositor.release_texture(old);
        }
        if let Some(f) = self.overlay.backdrop_frame() {
            let px = f.rgba.clone();
            let (w, h) = (f.w, f.h);
            if let Some(id) = self.compositor.create_texture_rgba(self.gpu.device(), self.gpu.queue(), w, h, &px) {
                self.overlay.set_backdrop_texture(id);
            }
        }
        let r = match &fg {
            Some(f) => overlay::sys::monitor_rect(f.hwnd),
            None => overlay::sys::monitor_rect(self.hwnd),
        };
        ov.shown = Shown::Full;
        ov.last = Instant::now();
        self.ov_closing = false;
        self.input.reset();
        overlay::win::show_full(HWND(ov.hwnd as _), r);
        // O WM_SIZE do SetWindowPos chega com o App emprestado e é ignorado: ajusta aqui.
        let (w, h) = ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32);
        self.overlay_resize(w, h);
        if self.overlay.vibration() {
            if let Some(p) = &mut self.pads {
                p.rumble(0x3000, 0x3000, 60);
            }
        }
        eprintln!("[prismhub] sobreposição pronta em {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
    }

    pub fn close_overlay(&mut self) {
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
        let Some(ov) = &mut self.ov else { return };
        self.input.reset();
        let hud = self.overlay.hud();
        match (hud, self.overlay.monitor_of_game()) {
            (overlay::settings::Hud::Off, _) | (_, None) => {
                overlay::win::hide(HWND(ov.hwnd as _));
                ov.shown = Shown::Hidden;
            }
            (_, Some(r)) => {
                let size = self.overlay.hud_size(self.scale);
                overlay::win::show_hud(HWND(ov.hwnd as _), r, size);
                ov.shown = Shown::Hud;
                self.overlay_resize(size.0.max(1) as u32, size.1.max(1) as u32);
            }
        }
        // O fundo capturado não serve para a próxima vez: libera a memória da GPU.
        if let Some(old) = self.overlay.take_backdrop_texture() {
            self.compositor.release_texture(old);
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
            overlay::Out::ShowHub => {
                self.after_overlay_closed();
                self.show_hub();
            }
            overlay::Out::Launch(g) => {
                self.overlay.launched(&g);
                self.after_overlay_closed();
                // O jogo atual recebeu WM_CLOSE; dá um instante para ele salvar e fechar.
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(1500));
                    if let Err(e) = launch::launch(&g) {
                        eprintln!("[prismhub] trocar de jogo: {e}");
                    }
                });
            }
        }
    }

    /// Mouse/toque na janela da sobreposição. `down` = botão apertado; `act` = clique/arrasto.
    pub fn overlay_pointer(&mut self, x: f32, y: f32, down: bool, drag: bool) -> bool {
        if !self.overlay.open {
            return false;
        }
        let hit = self
            .ov_hot
            .iter()
            .filter(|(_, r, _)| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
            .max_by_key(|(z, _, _)| *z)
            .map(|(_, r, id)| (*r, *id));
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
            let screen = (self.setup.is_open(), self.edit.is_open(), self.search.is_open(), self.add.is_open());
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
                        Hit::Tab(_) | Hit::Fav | Hit::More | Hit::Edit | Hit::StyleCycle | Hit::Menu | Hit::Panel(_) | Hit::SheetBack
                            | Hit::SetCat(_) | Hit::SetClose | Hit::SetOption(..) | Hit::ConfirmYes | Hit::ConfirmNo | Hit::PowerExpand
                            | Hit::Quick(Q::Close | Q::Shutdown | Q::Suspend | Q::Hibernate | Q::Lock | Q::Restart)
                    )
                })
                .map(|(z, r, h)| (fx::key(("hh", format!("{h:?}"))), *z, r.into_ui()))
                .collect();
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

    pub fn show_hub(&self) {
        use windows::Win32::UI::WindowsAndMessaging::{IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW};
        unsafe {
            // Restaurar só a minimizada: numa maximizada, SW_RESTORE a encolheria.
            let min = IsIconic(HWND(self.hwnd as _)).as_bool();
            let _ = ShowWindow(HWND(self.hwnd as _), if min { SW_RESTORE } else { SW_SHOW });
            let _ = SetForegroundWindow(HWND(self.hwnd as _));
        }
    }

    /// Desenha a janela da sobreposição (aberta ou como HUD). `true` = outro quadro logo.
    pub fn render_overlay(&mut self) -> bool {
        let Some(ovw) = &mut self.ov else { return false };
        if ovw.shown == Shown::Hidden {
            return false;
        }
        let now = Instant::now();
        let dt = now.duration_since(ovw.last).as_secs_f32().min(0.1);
        ovw.last = now;
        self.poll_library();
        if self.overlay.open {
            self.handle_input(dt);
            self.sound_tick();
        }
        let mut moving = self.overlay.tick(dt);
        if self.ov_closing && !self.overlay.fading() {
            self.after_overlay_closed();
            return false;
        }
        let Some(ovw) = &mut self.ov else { return false };
        if ovw.shown == Shown::Hidden {
            return false;
        }
        let full = self.overlay.open || self.ov_closing;
        let (w, h) = ovw.size;
        ovw.canvas.begin(w, h);
        fx::frame(1);
        crate::ui::paint::ring_begin(1);
        {
            let mut p = UiPainter {
                canvas: &mut ovw.canvas,
                compositor: &mut self.compositor,
                text: &mut self.text,
                text_tex: &mut self.ui_text,
                images: &mut self.images,
                gpu: &self.gpu,
                viewport: (w, h),
                s: self.scale,
                glass: None,
                hot: Vec::new(),
                last: None,
                flat_tint: None,
            };
            self.overlay.zoom = self.handheld.prefs.ui_scale;
            if full {
                crate::ui::paint::set_fade(self.overlay.alpha());
                self.overlay.draw(&mut p);
                moving |= p.ring_end();
                crate::ui::paint::set_fade(1.0);
                self.ov_hot = std::mem::take(&mut p.hot);
            } else {
                let s = self.scale;
                crate::ui::paint::ring_clear(1);
                self.overlay.draw_hud_box(&mut p, s, w as f32, 0.0, false);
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
        ovw.canvas.flush(&self.compositor, self.gpu.device(), self.gpu.queue());
        let compositor = &self.compositor;
        let canvas = &ovw.canvas;
        let status = ovw.surface.render_with(&self.gpu, |encoder, view| compositor.render(encoder, view, [0.0, 0.0, 0.0, 1.0], canvas));
        let open = full;
        (open && (moving || self.input.wants_tick() || self.images.take_completed())) || status == FrameStatus::Retry
    }

    // ───────────────────────── Quadro ─────────────────────────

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
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        prof::frame_start(now);
        self.images.begin_frame();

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
        if !self.overlay.open {
            moving |= self.handle_input(dt);
        }
        self.sound_tick();
        let views = self.add.step(dt) | self.search.animating(dt) | self.step_portal(dt) | self.edit.animating(dt) | self.setup.animating(dt) | self.toast.active();
        moving |= views | self.handheld.step(dt) | self.handheld.tick_style(dt);
        let (cat_moving, cat_out) = self.cat.update(dt, if self.handheld.is_active() { 0.0 } else { self.tv.splash_alpha() });
        moving |= cat_moving | crate::ui::mark::animating() | crate::screens::style_icon::name_active();
        if cat_out == CatOut::Entered {
            self.input.reset();
        }
        let free = !self.any_view_open() && !self.handheld.settings_open();
        crate::ui::mark::home(free);
        self.cat.maybe_start_tutorial(free);
        self.cat.set_badge(self.setup.badge().is_some());
        if let Some(s) = &self.saber {
            let (gain, vowel, pitch) = if self.cat.intro_active() { (0.0, 0.0, 0.0) } else { self.tv.saber() };
            s.update(gain, vowel, pitch);
        }

        moving |= self.build_frame();
        prof::mark_built();
        self.frame_token = self.frame_token.wrapping_add(1);
        let Some(scene) = self.scene.as_ref() else { return true };
        let compositor = &self.compositor;
        let canvas = &self.canvas;
        let front = &self.front;
        let glass = &mut self.glass;
        let layer = &mut self.glass_layer;
        let device = self.gpu.device();
        let queue = self.gpu.queue();
        let token = self.frame_token;
        let (back_lv, back_by, front_lv, front_by) = (&self.back_lv, &self.back_by, &self.front_lv, &self.front_by);
        let blit = &self.blit;
        let size = scene.size;
        let (scene_tex, scene_view) = (&scene.texture, &scene.view);
        let (snap_tex, snap_view, snap_id) = (&scene.snap_tex, &scene.snap_view, scene.snap_id);
        let (front_tex, front_view) = (&scene.front_tex, &scene.front_view);
        let scene_id = scene.id;
        let scene_version = compositor.texture_version(scene_id);
        let snap_version = compositor.texture_version(snap_id);
        let nested_front = front_by.iter().skip(1).any(|l| !l.is_empty());
        let status = self.surface.render_with(&self.gpu, |encoder, view| {
            let backdrop = |id: TextureId| {
                if id == scene_id {
                    Some((scene_view, scene_version))
                } else if id == snap_id {
                    Some((snap_view, snap_version))
                } else {
                    compositor.texture_view(id).map(|v| (v, compositor.texture_version(id)))
                }
            };
            let none: Vec<u32> = Vec::new();
            // 1) Cena numa textura; o vidro dela usa a arte do jogo (e a cópia, quando aninhado).
            glass.begin_prepare();
            glass.prepare_markers(device, queue, encoder, layer, back_by.first().unwrap_or(&none), token, &backdrop, |_| None);
            run_stages(compositor, glass, layer, encoder, (device, queue, token), &backdrop, canvas, (scene_tex, scene_view), snap_tex, size, (back_lv, back_by));
            // 2) Frente: a cena composta e o vidro que borra o que já está pronto neste quadro.
            glass.prepare_markers(device, queue, encoder, layer, front_by.first().unwrap_or(&none), token, &backdrop, |_| None);
            if nested_front {
                run_stages(compositor, glass, layer, encoder, (device, queue, token), &backdrop, front, (front_tex, front_view), snap_tex, size, (front_lv, front_by));
                glass.finish_prepare();
                compositor.render(encoder, view, CLEAR, blit);
            } else {
                glass.finish_prepare();
                let (g, l) = (&*glass, &*layer);
                compositor.render_with(encoder, view, CLEAR, front, |pass, marker| g.draw(l, pass, marker));
            }
        });
        prof::frame_end();
        let retry = match status {
            FrameStatus::Presented => false,
            FrameStatus::Retry => true,
            // Driver reiniciado ou GPU trocada: nada mais desenha neste processo.
            FrameStatus::DeviceLost => {
                eprintln!("[prismhub] GPU perdida");
                crate::window::restart_after_gpu_loss(self.hwnd);
                false
            }
            FrameStatus::Unavailable => {
                eprintln!("[prismhub] superfície indisponível: {status:?}");
                false
            }
        };
        retry || moving || self.input.wants_tick() || self.images.take_completed()
    }

    fn poll_library(&mut self) {
        while let Some(r) = self.svc.try_recv() {
            if let Reply::Games { games, scanning } = &r {
                self.games = games.clone();
                self.scanning = *scanning;
                self.overlay.set_games(&self.games);
                self.handheld.sync_games(&self.games);
                self.tv.set_games(self.games.clone());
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
                NavAction::Start | NavAction::Help | NavAction::Options | NavAction::Home => Sfx::Open,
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
            | u32::from(self.setup.is_open()) << 1
            | u32::from(self.edit.is_open()) << 2
            | u32::from(self.search.is_open()) << 3
            | u32::from(self.add.is_open()) << 4
            | u32::from(self.cat.tutorial_active()) << 5;
        layers |= u32::from(self.handheld.layer_bits()) << 8 | u32::from(self.tv.layer_bits()) << 16;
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

        let key = if self.overlay.open {
            (1, 0, self.overlay.focus_key())
        } else if self.setup.is_open() {
            (2, 0, self.setup.focus_key())
        } else if self.edit.is_open() {
            (3, 0, self.edit.focus_key())
        } else if self.search.is_open() {
            (4, 0, self.search.focus_key())
        } else if self.add.is_open() {
            (5, 0, self.add.focus_key())
        } else if self.handheld.is_active() || self.handheld.settings_open() || self.handheld.quick_open() {
            let (l, k) = self.handheld.focus_key();
            (6, l, k)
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

    fn launch_game(&mut self, g: &Game) -> Result<(), String> {
        if self.portal.is_some() {
            return Ok(());
        }
        // O portátil tem a própria tela de abertura; sem movimento, abre direto.
        if self.handheld.is_active() || self.handheld.prefs.reduced_motion {
            return self.launch_now(g);
        }
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let k = self.tv_k();
        let from = self.tv.focused_rect().map(|(x, y, rw, rh)| (x * k, y * k, rw * k, rh * k)).unwrap_or((w * 0.38, h * 0.3, w * 0.24, h * 0.4));
        let art = g.art.hero.clone().or_else(|| g.art.wide.clone()).or_else(|| g.art.cover.clone()).or_else(|| crate::ui::procedural::wide(g));
        sfx::intent(prism_cat::sound::Sfx::Enter);
        self.portal = Some(Portal { game: g.clone(), art, from, t: 0.0, launched: false, fade: 0.0 });
        Ok(())
    }

    fn launch_now(&mut self, g: &Game) -> Result<(), String> {
        self.overlay.launched(g);
        let r = launch::launch(g).map_err(|e| e.to_string());
        match &r {
            Ok(()) => self.input.reset(),
            Err(e) => self.toast.show(format!("Não abriu: {e}")),
        }
        r
    }

    /// Anda o portal: cresce, abre o jogo e some. `true` = mexeu.
    fn step_portal(&mut self, dt: f32) -> bool {
        let Some(mut pt) = self.portal.take() else { return false };
        if !pt.launched {
            pt.t = (pt.t + dt / 0.42).min(1.0);
            if pt.t >= 1.0 {
                pt.launched = true;
                if self.launch_now(&pt.game.clone()).is_err() {
                    return true; // falhou: o portal some e o toast explica
                }
            }
        } else {
            pt.fade += dt / 0.55;
            if pt.fade >= 1.0 {
                return true;
            }
        }
        self.portal = Some(pt);
        true
    }

    /// Lê a entrada e reparte entre as camadas (a de cima fica com a ação). `true` = mexeu.
    fn handle_input(&mut self, dt: f32) -> bool {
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
        // Analógico direito: o mesmo efeito da roda nas grades (linhas visíveis).
        let rows = self.input.take_scroll(dt);
        if rows != 0 && !self.overlay.open && !self.cat.intro_active() && !self.any_view_open() {
            if self.handheld.is_active() {
                self.handheld.scroll_rows(rows, true);
            } else if !self.covered() {
                self.tv.scroll_rows(rows, true);
            }
        }
        let mut tv_actions = Vec::new();
        if actions.contains(&NavAction::Confirm) {
            self.tap_focus();
        }
        for a in actions.iter().copied() {
            // A sobreposição aberta fica com tudo.
            if self.overlay.open {
                let out = self.overlay.nav(a);
                self.handle_overlay_out(out);
                continue;
            }
            if self.cat.action(a).0 {
                continue;
            }
            if self.nav_views(a) {
                continue;
            }
            if self.handheld.is_active() || self.handheld.settings_open() || self.handheld.quick_open() {
                if let Some(cmd) = self.handheld.action(a, &self.games) {
                    self.run_command(cmd);
                }
                continue;
            }
            tv_actions.push(a);
        }
        self.actions = actions;

        // Modo tela (Destaque): também anima sem ação.
        if self.handheld.is_active() {
            return false;
        }
        let tv_in: &[NavAction] = if self.covered() { &[] } else { &tv_actions };
        self.tv.sync_favs(&self.handheld.prefs.favorites);
        let moving = self.tv.update(dt, tv_in, &self.input);
        for req in self.tv.take_requests() {
            match req {
                TvRequest::Launch(g) => {
                    let _ = self.launch_game(&g);
                }
                TvRequest::Menu => self.handheld.open_quick(),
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
                let _ = self.launch_game(&g);
            }
            return true;
        }
        if self.add.is_open() {
            self.add.nav(a, &add_menu::Ctx { svc, hwnd });
            return true;
        }
        false
    }

    fn run_command(&mut self, cmd: Command) {
        match self.handheld.resolve(cmd, &self.games) {
            Some(Command::Launch(i)) => {
                if let Some(g) = self.games.get(i).cloned() {
                    let r = self.launch_game(&g);
                    self.handheld.launch_result(r);
                }
            }
            Some(Command::Rescan) => self.svc.send(Cmd::Refresh),
            Some(Command::Setup) => self.setup.open_settings(&self.svc),
            Some(Command::Add) => self.add.open(&self.svc),
            Some(Command::Quit) => self.quit = true,
            Some(Command::Edit) => {
                if let Some(g) = self.handheld.focused(&self.games).cloned() {
                    self.edit.open(g);
                }
            }
            None => {}
        }
    }

    /// Textura da cena no tamanho da janela (recriada só quando o tamanho muda).
    fn ensure_scene(&mut self) {
        let size = (self.size.0.max(1), self.size.1.max(1));
        if self.scene.as_ref().is_some_and(|s| s.size == size) {
            return;
        }
        let device = self.gpu.device();
        let format = self.surface.format();
        let make = |label: &str, usage: wgpu::TextureUsages| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            (texture, view)
        };
        let rt = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC;
        let (texture, view) = make("prismhub_scene", rt);
        let (snap_tex, snap_view) = make("prismhub_snap", wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        let (front_tex, front_view) = make("prismhub_front", rt);
        let old = self.scene.as_ref();
        let id = self.compositor.bind_view(device, old.map(|s| s.id), &view);
        let snap_id = self.compositor.bind_view(device, old.map(|s| s.snap_id), &snap_view);
        let front_id = self.compositor.bind_view(device, old.map(|s| s.front_id), &front_view);
        self.scene = Some(Scene { texture, view, id, size, snap_tex, snap_view, snap_id, front_tex, front_view, front_id });
    }

    #[allow(clippy::too_many_arguments)]
    fn tv_painter<'a>(
        canvas: &'a mut Canvas,
        compositor: &'a mut Compositor2D,
        text: &'a mut TextSystem,
        bindings: &'a mut TextBindings,
        images: &'a mut ImageCache,
        glass: &'a mut GlassLayer,
        gpu: &'a GpuContext,
        size: (u32, u32),
        zoom: f32,
    ) -> TvPainter<'a> {
        let k = (size.0.max(1) as f32 / DESIGN.0).min(size.1.max(1) as f32 / DESIGN.1) * zoom;
        TvPainter {
            canvas,
            compositor,
            text,
            bindings,
            images,
            glass,
            device: gpu.device(),
            queue: gpu.queue(),
            k,
            w: size.0 as f32 / k,
            h: size.1 as f32 / k,
            viewport: size,
        }
    }

    fn build_frame(&mut self) -> bool {
        fx::frame(0);
        let mut rings_busy = false;
        self.ensure_scene();
        let size = self.size;
        let (w, h) = (size.0 as f32, size.1 as f32);
        self.canvas.begin(size.0, size.1);
        self.front.begin(size.0, size.1);
        self.back_markers.clear();
        self.front_markers.clear();
        self.hits.clear();
        self.glass.begin_build();
        self.glass_layer.begin(size.0, size.1);
        let scene_backdrop = self.scene.as_ref().map(|s| GlassBackdrop {
            texture: s.id,
            size,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            src_per_screen_px: 1.0,
            content_hash: hash_str("prismhub.scene"),
            live: true,
            opaque: true,
        });

        // 1) Modo tela (Destaque) na cena, quando o portátil não está ativo.
        if !self.handheld.is_active() {
            let start = self.glass_layer.len() as u32;
            self.tv.grid = self.handheld.style() == crate::screens::handheld::prefs::LibraryStyle::Grid;
            self.tv.style = self.handheld.style();
            self.tv.dev = self.handheld.dev.clone();
            let zoom = self.handheld.prefs.ui_scale.clamp(0.5, 2.0);
            let mut p = Self::tv_painter(&mut self.canvas, &mut self.compositor, &mut self.text, &mut self.tv_text, &mut self.images, &mut self.glass_layer, &self.gpu, size, zoom);
            self.tv.draw(&mut p, &self.input, self.scanning);
            rings_busy |= self.tv.scroll_pending();
            let end = self.glass_layer.len() as u32;
            self.back_markers.extend(start..end);
        }

        // 2) Modo portátil (ou só as configurações por cima do modo tela).
        {
            let mut p = HhPainter {
                canvas: &mut self.canvas,
                front: &mut self.front,
                scene: scene_backdrop,
                back_markers: &mut self.back_markers,
                front_markers: &mut self.front_markers,
                persp: None,
                hits: &mut self.hits,
                compositor: &mut self.compositor,
                text: &mut self.text,
                text_tex: &mut self.hh_text,
                images: &mut self.images,
                glass: &mut self.glass_layer,
                device: self.gpu.device(),
                queue: self.gpu.queue(),
                viewport: size,
                backdrop: None,
            };
            rings_busy |= self.handheld.draw(&mut p, &self.games, self.scanning, self.scale);
        }

        // 3) Telas por cima (adicionar, busca, edição, primeira abertura) com vidro sobre a cena.
        {
            let start = self.glass_layer.len() as u32;
            let s = self.scale;
            crate::ui::paint::ring_begin(0);
            let mut p = UiPainter {
                canvas: &mut self.front,
                compositor: &mut self.compositor,
                text: &mut self.text,
                text_tex: &mut self.ui_text,
                images: &mut self.images,
                gpu: &self.gpu,
                viewport: size,
                s,
                glass: scene_backdrop.map(|b| (&mut self.glass_layer, b)),
                hot: Vec::new(),
                last: None,
                flat_tint: None,
            };
            if self.handheld.style_fade > 0.01 {
                // Desfoque que sobe, troca o estilo no pico e desce, com curva suave.
                let f = self.handheld.style_fade.clamp(0.0, 1.0);
                let e = f * f * (3.0 - 2.0 * f);
                p.blur_wash(VIEWS_Z + 50, e);
            }
            self.add.draw(&mut p, VIEWS_Z + 100);
            self.search.draw(&mut p, VIEWS_Z + 200, self.edit.level());
            if let Some(pt) = &self.portal {
                let e = 1.0 - (1.0 - pt.t).powi(3);
                let a = 1.0 - pt.fade.clamp(0.0, 1.0);
                let (fx, fy, fw, fh) = pt.from;
                let r = crate::ui::paint::Rect::new(fx + (0.0 - fx) * e, fy + (0.0 - fy) * e, fw + (w - fw) * e, fh + (h - fh) * e);
                // Como no Android, o portal inteiro (preto e arte) some junto por opacidade.
                crate::ui::paint::set_fade(a);
                p.rect(VIEWS_Z + 600, crate::ui::paint::Rect::new(0.0, 0.0, w, h), 0.0, [0.0, 0.0, 0.0, e]);
                match &pt.art {
                    Some(path) => {
                        p.image_cover(VIEWS_Z + 601, path, r, 22.0 * s * (1.0 - e), 1.0);
                    }
                    None => p.rect(VIEWS_Z + 601, r, 22.0 * s * (1.0 - e), [0.12, 0.12, 0.16, 1.0]),
                }
                crate::ui::paint::set_fade(1.0);
            }
            self.edit.draw(&mut p, VIEWS_Z + 300);
            self.setup.draw(&mut p, VIEWS_Z + 400);
            let badge = self.setup.badge();
            self.toast.draw(&mut p, VIEWS_Z + 500, w * 0.5, h - 96.0 * s);
            rings_busy |= p.ring_end();
            self.ui_hot = std::mem::take(&mut p.hot);
            drop(p);
            if let Some((c, hgt)) = badge {
                self.cat.draw_badge(&mut self.front, VIEWS_Z + 405, c, hgt);
            }
            let end = self.glass_layer.len() as u32;
            self.front_markers.extend(start..end);
        }

        // 4) O gato: entrada, splash e tutorial, acima de tudo.
        {
            let scene_id = self.scene.as_ref().map(|s| s.id);
            let splash = if self.handheld.is_active() { 0.0 } else { self.tv.splash_alpha() };
            let mut p = Self::tv_painter(&mut self.front, &mut self.compositor, &mut self.text, &mut self.tv_text, &mut self.images, &mut self.glass_layer, &self.gpu, size, 1.0);
            self.cat.draw(&mut p, scene_id, splash);
        }

        // Botão apertado: encolhe o que está dentro dele, em qualquer tela.
        if let Some(key) = fx::pressed_key(0) {
            match self.targets().into_iter().find(|t| t.0 == key) {
                Some((_, z, r)) => {
                    if let Some((scale, veil, busy)) = fx::press_step(0) {
                        let rect = [r.x, r.y, r.w, r.h];
                        let m = 10.0 * self.scale;
                        for c in [&mut self.canvas, &mut self.front] {
                            c.press(rect, (z.saturating_sub(12), z + 8), m, scale, veil);
                        }
                        self.glass_layer.press(rect, m, scale);
                        rings_busy |= busy;
                    }
                }
                None => fx::drop_press(0),
            }
        }

        // A cena entra no palco da frente como um quad de tela cheia, por baixo de tudo.
        if let Some(scene) = &self.scene {
            let q = QuadInstance::new([w * 0.5, h * 0.5], [w * 0.5, h * 0.5], IDENTITY, 1.0).kind(QuadKind::Opaque);
            self.front.push(0, BlendKind::Normal, scene.id, q);
        }
        let (device, queue) = (self.gpu.device(), self.gpu.queue());
        self.text.flush(device, queue);
        self.canvas.flush(&self.compositor, device, queue);
        self.front.flush(&self.compositor, device, queue);
        // Vidro dentro de vidro: quem borra deve pegar o que está logo atrás (o painel), não a arte.
        if let Some(scene) = &self.scene {
            let snap = |tag: &str, lvl: u32| GlassBackdrop {
                texture: scene.snap_id,
                size,
                uv_rect: [0.0, 0.0, 1.0, 1.0],
                src_per_screen_px: 1.0,
                content_hash: hash_str(&format!("prismhub.snap.{tag}.{lvl}")),
                live: true,
                opaque: true,
            };
            let back_ids = self.canvas.stage_markers.clone();
            let front_ids = self.front.stage_markers.clone();
            (self.back_lv, self.back_by) = glass_levels(&mut self.glass_layer, &back_ids, |l| snap("back", l));
            (self.front_lv, self.front_by) = glass_levels(&mut self.glass_layer, &front_ids, |l| snap("front", l));
            let q = QuadInstance::new([w * 0.5, h * 0.5], [w * 0.5, h * 0.5], IDENTITY, 1.0).kind(QuadKind::Opaque);
            self.blit.begin(size.0, size.1);
            self.blit.push(0, BlendKind::Normal, scene.front_id, q);
            self.blit.flush(&self.compositor, device, queue);
        }
        self.glass.flush(&mut self.glass_layer, device, queue);
        rings_busy
    }
}

/// Ctrl apertado agora.
fn ctrl_down() -> bool {
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x11) < 0 }
}

/// Nível de cada vidro pela ordem de desenho: 0 sobre a arte; +1 para cada vidro maior que o
/// contém por baixo. Os de nível ≥ 1 passam a usar a cópia do que já foi desenhado como backdrop.
fn glass_levels(layer: &mut GlassLayer, order: &[u32], snap: impl Fn(u32) -> GlassBackdrop) -> (Vec<u32>, Vec<Vec<u32>>) {
    let mut by_marker = vec![0u32; layer.len()];
    let upright = |b: [f32; 4]| (b[0] - 1.0).abs() < 1e-3 && (b[3] - 1.0).abs() < 1e-3 && b[1].abs() < 1e-3 && b[2].abs() < 1e-3;
    for (j, &m) in order.iter().enumerate() {
        let Some((c, h, b)) = layer.extent(m as usize) else { continue };
        if !upright(b) {
            continue;
        }
        let mut lv = 0u32;
        for &e in &order[..j] {
            let Some((ec, eh, eb)) = layer.extent(e as usize) else { continue };
            let inside = (c[0] - ec[0]).abs() + h[0] <= eh[0] + 1.5 && (c[1] - ec[1]).abs() + h[1] <= eh[1] + 1.5;
            let smaller = h[0] + 2.0 < eh[0] || h[1] + 2.0 < eh[1];
            if upright(eb) && inside && smaller {
                lv = lv.max(by_marker.get(e as usize).copied().unwrap_or(0) + 1);
            }
        }
        by_marker[m as usize] = lv.min(3);
    }
    let mut by_level: Vec<Vec<u32>> = vec![Vec::new(); 4];
    for &m in order {
        let l = by_marker.get(m as usize).copied().unwrap_or(0);
        if l >= 1 {
            layer.set_backdrop(m as usize, snap(l));
        }
        by_level[l as usize].push(m);
    }
    (by_marker, by_level)
}

/// Desenha um palco em camadas: a cada nível de vidro novo, copia o que já está pronto e prepara
/// o blur dos vidros daquele nível contra a cópia.
#[allow(clippy::too_many_arguments)]
fn run_stages<'v, B>(
    compositor: &Compositor2D,
    glass: &mut GlassRenderer,
    layer: &mut GlassLayer,
    encoder: &mut wgpu::CommandEncoder,
    (device, queue, token): (&wgpu::Device, &wgpu::Queue, u64),
    backdrop: &B,
    canvas: &Canvas,
    (tex, view): (&wgpu::Texture, &wgpu::TextureView),
    snap: &wgpu::Texture,
    size: (u32, u32),
    (lv, by): (&[u32], &[Vec<u32>]),
) where
    B: Fn(TextureId) -> Option<(&'v wgpu::TextureView, u64)>,
{
    let cuts = compositor.level_cuts(canvas, |m| lv.get(m as usize).copied().unwrap_or(0));
    let total = compositor.batch_count(canvas);
    let mut start = 0usize;
    let mut clear = Some(CLEAR);
    let mut prepared = 0u32;
    for (cut, level) in cuts {
        {
            let (g, l) = (&*glass, &*layer);
            compositor.render_range_with(encoder, view, clear.take(), canvas, start..cut, |pass, m| g.draw(l, pass, m));
        }
        encoder.copy_texture_to_texture(
            tex.as_image_copy(),
            snap.as_image_copy(),
            wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        );
        for l in (prepared + 1)..=level {
            if let Some(list) = by.get(l as usize) {
                glass.prepare_markers(device, queue, encoder, layer, list, token, backdrop, |_| None);
            }
        }
        prepared = level;
        start = cut;
    }
    let (g, l) = (&*glass, &*layer);
    compositor.render_range_with(encoder, view, clear.take(), canvas, start..total, |pass, m| g.draw(l, pass, m));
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
