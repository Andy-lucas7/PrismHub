//! Estado do hub: GPU + compositor (prism-engine), biblioteca (prism-library),
//! entrada (prism-ui) e a tela atual (modo tela, `screens::tv`).

use std::sync::{mpsc, Arc};
use std::time::Instant;

use prism_engine::compositor::{Canvas, Compositor2D};
use prism_engine::glass::{GlassLayer, GlassRenderer};
use prism_engine::gpu::{FrameStatus, GpuContext, NativeHandles, WindowSurface};
use prism_engine::images::ImageCache;
use prism_engine::platform::windows::resolve_font_files;
use prism_engine::text::TextSystem;
use prism_library::{Game, Library};
use prism_ui::input::{InputRouter, Key, NavAction};

use crate::launch;
use crate::saber::SaberHum;
use crate::screens::tv::paint::{Painter, TextBindings};
use crate::screens::tv::{TvRequest, TvScreen};

/// Fundo da janela.
const CLEAR: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
/// Tamanho do design do modo tela.
const DESIGN: (f32, f32) = (1920.0, 1080.0);

/// Outfit (títulos) e Inter (corpo) por peso, como no canvas.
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

pub struct App {
    // Ordem de queda: recursos da GPU antes do contexto.
    canvas: Canvas,
    compositor: Compositor2D,
    text: TextSystem,
    bindings: TextBindings,
    images: ImageCache,
    glass: GlassRenderer,
    glass_layer: GlassLayer,
    frame_token: u64,
    surface: WindowSurface,
    gpu: GpuContext,
    size: (u32, u32),
    scale: f32,

    scanning: bool,
    library_rx: Option<mpsc::Receiver<Vec<Game>>>,
    tv: TvScreen,
    quit: bool,

    input: InputRouter,
    pads: Option<prism_ui::sdl::SdlGamepads>,
    saber: Option<SaberHum>,
    actions: Vec<NavAction>,
    last_frame: Instant,
}

impl App {
    pub fn new(handles: NativeHandles, width: u32, height: u32, scale: f32, waker: Waker) -> Result<Self, String> {
        let (gpu, surface) = GpuContext::new(handles, width.max(1), height.max(1)).map_err(|e| e.to_string())?;
        eprintln!("[prismhub] adapter: {}", gpu.adapter_name());
        let compositor = Compositor2D::new(gpu.device(), gpu.queue(), surface.format());
        let canvas = compositor.create_canvas(gpu.device());
        let mut text = TextSystem::new(gpu.device(), gpu.queue());
        text.set_font_resolver(Box::new(|family: &str| resolve_font_files(family)));
        // Fontes do canvas (Outfit nos títulos, Inter no corpo), embutidas no executável.
        // Instâncias estáticas por peso (o motor de texto não aplica o eixo `wght` de fontes variáveis).
        for data in FONTS {
            text.register_font_data(data.to_vec());
        }
        let glass = GlassRenderer::new(gpu.device(), surface.format());
        let glass_layer = glass.create_layer(gpu.device());

        let image_waker = Arc::clone(&waker);
        prism_engine::images::set_image_waker(Arc::new(move || image_waker()));

        // Primeiro quadro vem do snapshot (na hora); a varredura roda numa thread.
        let dir = Library::default_dir();
        let games = Library::open(&dir).games().to_vec();
        let (tx, rx) = mpsc::channel();
        let scan_waker = Arc::clone(&waker);
        let _ = std::thread::Builder::new().name("prismhub-library".into()).spawn(move || {
            let mut lib = Library::open(&dir);
            let report = lib.refresh();
            eprintln!("[prismhub] biblioteca: {report:?}");
            let _ = tx.send(lib.games().to_vec());
            scan_waker();
        });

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

        Ok(Self {
            canvas,
            compositor,
            text,
            bindings: TextBindings::default(),
            images: ImageCache::new(),
            glass,
            glass_layer,
            frame_token: 0,
            surface,
            gpu,
            size: (width, height),
            scale,
            scanning: true,
            library_rx: Some(rx),
            tv: TvScreen::new(games, true),
            quit: false,
            input,
            pads,
            saber,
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
            self.scale = scale;
        }
    }

    /// `true` quando a tela pediu para sair (Home › Área de trabalho).
    pub fn wants_quit(&self) -> bool {
        self.quit
    }

    /// Tecla pressionada (código virtual do Windows); `repeat` = auto-repetição do SO.
    pub fn key_down(&mut self, vk: u32, repeat: bool) {
        if let Some(k) = Key::from_vk(vk) {
            self.input.key_down(k, repeat);
        }
    }

    pub fn key_up(&mut self, vk: u32) {
        if let Some(k) = Key::from_vk(vk) {
            self.input.key_up(k);
        }
    }

    /// Roda do mouse em "dentes" (WM_MOUSEWHEEL / 120).
    pub fn wheel(&mut self, notches: f32, horizontal: bool) {
        if horizontal {
            self.input.hwheel(notches);
        } else {
            self.input.wheel(notches);
        }
    }

    /// Clique em pixels da área cliente.
    pub fn click(&mut self, x: f32, y: f32) {
        self.input.pointer_moved();
        let k = self.design_k();
        self.tv.click(x / k, y / k);
    }

    /// Janela perdeu o foco: solta teclas presas.
    pub fn focus_lost(&mut self) {
        self.input.reset();
    }

    /// Janela voltou ao primeiro plano (ex.: o jogo fechou).
    pub fn focus_gained(&mut self) {
        self.tv.resumed();
    }

    /// Lê os controles (SDL3). `true` = algo chegou e a tela deve redesenhar.
    pub fn poll_gamepads(&mut self) -> bool {
        if let Some(p) = &mut self.pads {
            p.pump(&mut self.input);
        }
        self.input.wants_tick()
    }

    fn design_k(&self) -> f32 {
        let (w, h) = (self.size.0.max(1) as f32, self.size.1.max(1) as f32);
        (w / DESIGN.0).min(h / DESIGN.1)
    }

    /// Desenha e apresenta um quadro. `true` = pedir outro quadro logo (animação ou swapchain).
    pub fn render(&mut self) -> bool {
        let (w, h) = self.size;
        if w == 0 || h == 0 {
            return false; // minimizada
        }
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;

        self.poll_library();
        let mut actions = std::mem::take(&mut self.actions);
        self.input.poll(dt, &mut actions);
        let moving = self.tv.update(dt, &actions, &self.input);
        if let Some(s) = &self.saber {
            let (gain, vowel, pitch) = self.tv.saber();
            s.update(gain, vowel, pitch);
        }
        self.actions = actions;
        for req in self.tv.take_requests() {
            match req {
                TvRequest::Launch(g) => {
                    if let Err(e) = launch::launch(&g) {
                        eprintln!("[prismhub] não abriu {}: {e}", g.title);
                    }
                    self.input.reset();
                }
                TvRequest::Quit => self.quit = true,
            }
        }

        self.build_frame();
        self.frame_token = self.frame_token.wrapping_add(1);
        let token = self.frame_token;
        let compositor = &self.compositor;
        let canvas = &self.canvas;
        let glass = &mut self.glass;
        let layer = &mut self.glass_layer;
        let gpu = &self.gpu;
        let status = self.surface.render_with(gpu, |encoder, view| {
            if !layer.is_empty() {
                glass.prepare(
                    gpu.device(),
                    gpu.queue(),
                    encoder,
                    layer,
                    token,
                    |id| compositor.texture_view(id).map(|v| (v, compositor.texture_version(id))),
                    |_| None,
                );
            }
            let (glass, layer) = (&*glass, &*layer);
            compositor.render_with(encoder, view, CLEAR, canvas, |pass, marker| glass.draw(layer, pass, marker));
        });
        let retry = match status {
            FrameStatus::Presented => false,
            FrameStatus::Retry => true,
            FrameStatus::Unavailable | FrameStatus::DeviceLost => {
                eprintln!("[prismhub] superfície indisponível: {status:?}");
                false
            }
        };
        let images = self.images.take_completed();
        retry || moving || self.input.wants_tick() || images
    }

    fn poll_library(&mut self) {
        let Some(rx) = &self.library_rx else { return };
        if let Ok(games) = rx.try_recv() {
            self.scanning = false;
            self.library_rx = None;
            self.tv.set_games(games);
        }
    }

    fn build_frame(&mut self) {
        let k = self.design_k();
        let (w, h) = (self.size.0 as f32 / k, self.size.1 as f32 / k);
        self.canvas.begin(self.size.0, self.size.1);
        self.glass.begin_build();
        self.glass_layer.begin(self.size.0, self.size.1);
        {
            let mut p = Painter {
                canvas: &mut self.canvas,
                compositor: &mut self.compositor,
                text: &mut self.text,
                bindings: &mut self.bindings,
                images: &mut self.images,
                glass: &mut self.glass_layer,
                device: self.gpu.device(),
                queue: self.gpu.queue(),
                k,
                w,
                h,
                viewport: self.size,
            };
            self.tv.draw(&mut p, &self.input, self.scanning);
        }
        self.canvas.flush(&self.compositor, self.gpu.device(), self.gpu.queue());
        self.glass.flush(&mut self.glass_layer, self.gpu.device(), self.gpu.queue());
    }
}
