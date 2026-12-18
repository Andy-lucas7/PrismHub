//! Estado do hub: GPU + compositor (prism-engine), biblioteca (prism-library) e
//! layout/foco/molas (prism-ui).
//!
//! Tela atual: fileira de capas com foco por teclado/controle, nome e plataforma do jogo
//! em foco, Enter/A abre o jogo. É a primeira tela real; Destaque, modo portátil e o gato
//! entram sobre esta mesma ligação.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use prism_engine::compositor::{
    BlendKind, Canvas, Compositor2D, GradientKind, QuadInstance, QuadKind, TextureId,
};
use prism_engine::glass::{hash_str, GlassBackdrop, GlassLayer, GlassRenderer};
use prism_engine::gpu::{FrameStatus, GpuContext, NativeHandles, WindowSurface};
use prism_engine::images::ImageCache;
use prism_engine::platform::windows::resolve_font_files;
use prism_engine::text::{TextAlignment, TextSpec, TextSystem};
use prism_library::{Game, Library};
use prism_ui::focus::{FocusGraph, GroupConfig, Move};
use prism_ui::input::{InputRouter, Key, NavAction};
use prism_ui::layout::helpers::{column, pad_xy, row, size};
use prism_ui::layout::{Node, Style, UiTree};
use prism_ui::motion::Spring;
use prism_ui::Direction;

use crate::launch;
use crate::screens::handheld::paint::{Painter, Rect as HitRect};
use crate::screens::handheld::{Command, Handheld, Hit};
use crate::system::StatusMonitor;

/// Fundo da janela (RGBA linear, alpha pré-multiplicado).
const CLEAR: [f32; 4] = [0.02, 0.02, 0.03, 1.0];
const IDENTITY: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const ROW_GROUP: u32 = 1;
const ROOT_ID: u64 = u64::MAX;
const ROW_ID: u64 = u64::MAX - 1;
const CARD_W: f32 = 200.0;
const CARD_H: f32 = 300.0;
const GAP: f32 = 28.0;
const MARGIN_X: f32 = 72.0;

/// Acorda o laço da janela (InvalidateRect) a partir de qualquer thread.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

pub struct App {
    // Ordem de queda: recursos da GPU antes do contexto.
    canvas: Canvas,
    /// Palco da frente: compõe a cena (textura) e desenha o que tem vidro por cima dela.
    front: Canvas,
    /// A cena (palco de trás) renderizada numa textura, para o vidro borrar de verdade.
    scene: Option<Scene>,
    back_markers: Vec<u32>,
    front_markers: Vec<u32>,
    /// Áreas clicáveis do último quadro (mouse e toque).
    hits: Vec<(u32, HitRect, Hit)>,
    glass_layer: GlassLayer,
    glass: GlassRenderer,
    compositor: Compositor2D,
    text: TextSystem,
    text_tex: HashMap<&'static str, (TextureId, u64)>,
    card_slots: Vec<&'static str>,
    hh_text_tex: HashMap<String, (TextureId, u64)>,
    images: ImageCache,
    surface: WindowSurface,
    gpu: GpuContext,
    size: (u32, u32),
    scale: f32,

    games: Vec<Game>,
    scanning: bool,
    library_rx: Option<mpsc::Receiver<Vec<Game>>>,
    status: Option<String>,

    tree: UiTree,
    layout_dirty: bool,
    focus: FocusGraph,
    input: InputRouter,
    pads: Option<prism_ui::sdl::SdlGamepads>,
    actions: Vec<NavAction>,
    scroll: Spring,
    focus_pop: Spring,
    last_frame: Instant,
    frame_token: u64,
    waker: Waker,

    /// Modo portátil (canvas) e as configurações, que abrem por cima de qualquer modo.
    handheld: Handheld,
}

impl App {
    pub fn new(handles: NativeHandles, width: u32, height: u32, scale: f32, waker: Waker) -> Result<Self, String> {
        let (gpu, surface) = GpuContext::new(handles, width.max(1), height.max(1)).map_err(|e| e.to_string())?;
        eprintln!("[prismhub] adapter: {}", gpu.adapter_name());
        let compositor = Compositor2D::new(gpu.device(), gpu.queue(), surface.format());
        let canvas = compositor.create_canvas(gpu.device());
        let front = compositor.create_canvas(gpu.device());
        let glass = GlassRenderer::new(gpu.device(), surface.format());
        let glass_layer = glass.create_layer(gpu.device());
        let status_waker = Arc::clone(&waker);
        let monitor = StatusMonitor::start(Duration::from_secs(3), Arc::new(move || status_waker()));
        let mut handheld = Handheld::new(monitor, gpu.adapter_name());
        let mut text = TextSystem::new(gpu.device(), gpu.queue());
        text.set_font_resolver(Box::new(|family: &str| resolve_font_files(family)));

        let image_waker = Arc::clone(&waker);
        prism_engine::images::set_image_waker(Arc::new(move || image_waker()));

        // Primeiro quadro vem do snapshot (na hora); a varredura roda numa thread.
        let dir = Library::default_dir();
        let games = Library::open(&dir).games().to_vec();
        handheld.sync_games(&games);
        let rx = spawn_scan(Arc::clone(&waker));

        let mut focus = FocusGraph::new();
        focus.configure_group(ROW_GROUP, GroupConfig { wrap: false, remember: true });

        Ok(Self {
            canvas,
            front,
            scene: None,
            back_markers: Vec::new(),
            front_markers: Vec::new(),
            hits: Vec::new(),
            glass_layer,
            glass,
            compositor,
            text,
            text_tex: HashMap::new(),
            card_slots: Vec::new(),
            hh_text_tex: HashMap::new(),
            images: ImageCache::new(),
            surface,
            gpu,
            size: (width, height),
            scale,
            games,
            scanning: true,
            library_rx: Some(rx),
            status: None,
            tree: UiTree::new(),
            layout_dirty: true,
            focus,
            input: InputRouter::new(),
            pads: prism_ui::sdl::SdlGamepads::new()
                .map_err(|e| eprintln!("[prismhub] controles indisponíveis: {e}"))
                .ok(),
            actions: Vec::with_capacity(16),
            scroll: Spring::carousel(0.0).with_rest(0.5, 1.0),
            focus_pop: Spring::tactile(1.0),
            last_frame: Instant::now(),
            frame_token: 0,
            waker,
            handheld,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
        self.surface.resize(width, height);
        self.layout_dirty = true;
    }

    pub fn set_scale(&mut self, scale: f32) {
        if scale.is_finite() && scale > 0.0 {
            self.scale = scale;
            self.layout_dirty = true;
        }
    }

    /// Tecla pressionada (código virtual do Windows); `repeat` = auto-repetição do SO.
    pub fn key_down(&mut self, vk: u32, repeat: bool) {
        if !repeat && (self.handheld.is_active() || self.handheld.settings_open()) && self.handheld.raw_key(vk) {
            return;
        }
        if !repeat && vk == 0x43 && self.handheld.raw_key(vk) {
            return; // C abre as configurações também no modo tela
        }
        if let Some(k) = Key::from_vk(vk) {
            self.input.key_down(k, repeat);
        }
    }

    pub fn key_up(&mut self, vk: u32) {
        if let Some(k) = Key::from_vk(vk) {
            self.input.key_up(k);
        }
    }

    /// Lê os controles (SDL3). `true` = algo chegou e a tela deve redesenhar.
    pub fn poll_gamepads(&mut self) -> bool {
        if let Some(p) = &mut self.pads {
            p.pump(&mut self.input);
        }
        self.input.wants_tick()
    }

    fn pointer_target(&self) -> bool {
        self.handheld.is_active() || self.handheld.settings_open()
    }

    /// Mouse/toque em px da janela. `true` = redesenhar.
    pub fn pointer_down(&mut self, x: f32, y: f32) -> bool {
        if !self.pointer_target() {
            return false;
        }
        let cmd = self.handheld.pointer_down(x, y, &self.hits, &self.games);
        if let Some(c) = cmd {
            self.run_command(c);
        }
        true
    }

    pub fn pointer_move(&mut self, x: f32, y: f32) -> bool {
        if !self.pointer_target() {
            return false;
        }
        if let Some(c) = self.handheld.pointer_move(x, y, &self.games) {
            self.run_command(c);
        }
        true
    }

    pub fn pointer_up(&mut self, x: f32, y: f32) -> bool {
        if !self.pointer_target() {
            return false;
        }
        if let Some(c) = self.handheld.pointer_up(x, y, &self.games) {
            self.run_command(c);
        }
        true
    }

    /// Roda do mouse em "dentes" (+ = para cima).
    pub fn wheel(&mut self, notches: f32) -> bool {
        if !self.pointer_target() {
            return false;
        }
        if let Some(c) = self.handheld.wheel(notches, &self.games) {
            self.run_command(c);
        }
        true
    }

    /// Janela perdeu o foco: solta teclas presas.
    pub fn focus_lost(&mut self) {
        self.input.reset();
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
        self.update_layout();
        self.handle_input(dt);
        let moving = self.scroll.step(dt) | self.focus_pop.step(dt) | self.handheld.step(dt);

        self.build_frame();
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
        let (back_markers, front_markers) = (&self.back_markers, &self.front_markers);
        let scene_view = &scene.view;
        let scene_id = scene.id;
        let scene_version = compositor.texture_version(scene_id);
        let status = self.surface.render_with(&self.gpu, |encoder, view| {
            let backdrop = |id: TextureId| {
                if id == scene_id {
                    Some((scene_view, scene_version))
                } else {
                    compositor.texture_view(id).map(|v| (v, compositor.texture_version(id)))
                }
            };
            // 1) Cena (biblioteca ou modo tela) numa textura; o vidro dela usa a arte do jogo.
            glass.begin_prepare();
            glass.prepare_markers(device, queue, encoder, layer, back_markers, token, backdrop, |_| None);
            {
                let (g, l) = (&*glass, &*layer);
                compositor.render_with(encoder, scene_view, CLEAR, canvas, |pass, marker| g.draw(l, pass, marker));
            }
            // 2) Frente: a cena composta e o vidro que borra a cena já pronta deste quadro.
            glass.prepare_markers(device, queue, encoder, layer, front_markers, token, backdrop, |_| None);
            glass.finish_prepare();
            let (g, l) = (&*glass, &*layer);
            compositor.render_with(encoder, view, CLEAR, front, |pass, marker| g.draw(l, pass, marker));
        });
        let retry = match status {
            FrameStatus::Presented => false,
            FrameStatus::Retry => true,
            FrameStatus::Unavailable | FrameStatus::DeviceLost => {
                eprintln!("[prismhub] superfície indisponível: {status:?}");
                false
            }
        };
        retry || moving || self.input.wants_tick() || self.images.take_completed()
    }

    fn poll_library(&mut self) {
        let Some(rx) = &self.library_rx else { return };
        if let Ok(games) = rx.try_recv() {
            let keep = self.focused_game().map(|g| g.id.clone());
            self.games = games;
            self.handheld.sync_games(&self.games);
            self.scanning = false;
            self.library_rx = None;
            self.layout_dirty = true;
            self.update_layout();
            if let Some(id) = keep {
                if let Some(i) = self.games.iter().position(|g| g.id == id) {
                    self.focus.focus(i as u64);
                }
            }
        }
    }

    fn update_layout(&mut self) {
        if !self.layout_dirty {
            return;
        }
        self.layout_dirty = false;
        let s = self.scale;
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        // Card 2:3 que cabe na janela com espaço para o nome embaixo.
        let card_h = (CARD_H * s).min(h * 0.46);
        let card_w = card_h * CARD_W / CARD_H;
        let cards = (0..self.games.len() as u64).map(|i| {
            Node::new(i, Style { size: size(card_w, card_h), flex_shrink: 0.0, ..Default::default() })
                .focusable(ROW_GROUP)
        });
        let root = Node::new(ROOT_ID, Style { size: size(w, h), padding: pad_xy(MARGIN_X * s, 0.0), ..column(0.0) })
            .child(Node::new(ROW_ID, Style { margin: row_margin(h * 0.17), ..row(GAP * s) }).children(cards));
        if self.tree.build(root).and_then(|_| self.tree.compute(w, h)).is_err() {
            eprintln!("[prismhub] layout falhou");
            return;
        }
        self.focus.sync_rects(self.tree.focusables());
        self.retarget_scroll(true);
    }

    fn handle_input(&mut self, dt: f32) {
        let mut actions = std::mem::take(&mut self.actions);
        self.input.poll(dt, &mut actions);
        for a in actions.iter().copied() {
            if self.handheld.is_active() || self.handheld.settings.is_some() {
                if let Some(cmd) = self.handheld.action(a, &self.games) {
                    self.run_command(cmd);
                }
                continue;
            }
            match a {
                NavAction::Start => self.handheld.open_settings(),
                NavAction::Move(dir) => {
                    if let Move::Moved { .. } = self.focus.navigate(dir) {
                        self.focus_pop.snap(0.94);
                        self.focus_pop.set_target(1.0);
                        self.retarget_scroll(false);
                    }
                }
                NavAction::PageNext | NavAction::PagePrev => {
                    let dir = if a == NavAction::PageNext { Direction::Right } else { Direction::Left };
                    for _ in 0..5 {
                        self.focus.navigate(dir);
                    }
                    self.retarget_scroll(false);
                }
                NavAction::Confirm => {
                    let result = self.focused_game().map(|g| (g.title.clone(), launch::launch(g)));
                    if let Some((title, r)) = result {
                        self.status = Some(match r {
                            Ok(()) => {
                                self.input.reset();
                                format!("Abrindo {title}…")
                            }
                            Err(e) => format!("Não abriu: {e}"),
                        });
                    }
                }
                _ => {}
            }
        }
        self.actions = actions;
    }

    /// Textura da cena no tamanho da janela (recriada só quando o tamanho muda).
    fn ensure_scene(&mut self) {
        let size = (self.size.0.max(1), self.size.1.max(1));
        if self.scene.as_ref().is_some_and(|s| s.size == size) {
            return;
        }
        let device = self.gpu.device();
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("prismhub_scene"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.surface.format(),
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let id = self.compositor.bind_view(device, self.scene.as_ref().map(|s| s.id), &view);
        self.scene = Some(Scene { _texture: texture, view, id, size });
    }

    fn run_command(&mut self, cmd: Command) {
        match self.handheld.resolve(cmd, &self.games) {
            Some(Command::Launch(i)) => {
                if let Some(g) = self.games.get(i) {
                    let r = launch::launch(g);
                    if r.is_ok() {
                        self.input.reset();
                    }
                    self.handheld.launch_result(r.map_err(|e| e.to_string()));
                }
            }
            Some(Command::Rescan) => {
                if self.library_rx.is_none() {
                    self.scanning = true;
                    self.library_rx = Some(spawn_scan(Arc::clone(&self.waker)));
                }
            }
            None => {}
        }
    }

    /// Mantém o card em foco a ~1/4 da largura, sem passar do começo da fileira.
    fn retarget_scroll(&mut self, snap: bool) {
        let Some(r) = self.focus.focused_rect() else { return };
        let anchor = self.size.0 as f32 * 0.22;
        let target = (r.x - anchor).max(0.0);
        if snap {
            self.scroll.snap(target);
        } else {
            self.scroll.set_target(target);
        }
    }

    fn focused_game(&self) -> Option<&Game> {
        self.focus.focused().and_then(|i| self.games.get(i as usize))
    }

    fn cover_path(game: &Game) -> Option<PathBuf> {
        let a = &game.art;
        let is_image = |p: &&PathBuf| {
            p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp")
            })
        };
        [&a.cover, &a.wide, &a.hero, &a.icon].into_iter().flatten().find(is_image).cloned()
    }

    fn build_frame(&mut self) {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let s = self.scale;
        self.ensure_scene();
        self.canvas.begin(self.size.0, self.size.1);
        self.front.begin(self.size.0, self.size.1);
        self.back_markers.clear();
        self.front_markers.clear();
        self.hits.clear();
        self.glass.begin_build();
        self.glass_layer.begin(self.size.0, self.size.1);
        if self.handheld.is_active() {
            self.draw_handheld();
            return;
        }

        // Fundo: gradiente diagonal escuro.
        let bg = QuadInstance::new([w * 0.5, h * 0.5], [w * 0.5, h * 0.5], IDENTITY, 1.0)
            .color([0.05, 0.06, 0.10, 1.0])
            .gradient(GradientKind::Linear, [0.01, 0.01, 0.02, 1.0], [0.6, 0.8]);
        self.canvas.push(0, BlendKind::Normal, TextureId::WHITE, bg);

        self.draw_text("prismhub.header", "PrismHub", 30.0 * s, 700, [MARGIN_X * s, 48.0 * s], [1.0; 4], 10);
        let count = if self.scanning && self.games.is_empty() {
            "Procurando jogos…".to_string()
        } else if self.scanning {
            format!("{} jogos · atualizando…", self.games.len())
        } else {
            format!("{} jogos", self.games.len())
        };
        self.draw_text("prismhub.count", &count, 16.0 * s, 500, [MARGIN_X * s, 92.0 * s], [0.63, 0.63, 0.67, 1.0], 10);

        let focused = self.focus.focused();
        let scroll = self.scroll.value;
        let vw = (self.size.0, self.size.1);
        let mut focused_rect = None;
        for i in 0..self.games.len() {
            let Some(r) = self.tree.rect(i as u64) else { continue };
            let x = r.x - scroll;
            if x + r.w < -r.w || x > w + r.w {
                continue; // fora da tela
            }
            let is_focus = focused == Some(i as u64);
            let k = if is_focus { 1.08 * self.focus_pop.value } else { 1.0 };
            let center = [x + r.w * 0.5, r.y + r.h * 0.5];
            let half = [r.w * 0.5 * k, r.h * 0.5 * k];
            let radius = 16.0 * s;
            if is_focus {
                focused_rect = Some((center, half));
            }
            let shadow = QuadInstance::new([center[0], center[1] + 10.0 * s], half, IDENTITY, 1.0)
                .radius(radius)
                .color([0.0, 0.0, 0.0, if is_focus { 0.6 } else { 0.4 }])
                .shadow(28.0 * s);
            self.canvas.push(20, BlendKind::Normal, TextureId::WHITE, shadow);

            let image = Self::cover_path(&self.games[i]).and_then(|p| {
                self.images.get(&p, vw, &mut self.compositor, self.gpu.device(), self.gpu.queue())
            });
            let dim = if is_focus { 1.0 } else { 0.72 };
            let card = match image {
                Some(img) => {
                    // Corta ao centro para cobrir o card 2:3.
                    let (iw, ih) = (img.w as f32, img.h as f32);
                    let card_aspect = r.w / r.h;
                    let img_aspect = iw / ih.max(1.0);
                    let uv = if img_aspect > card_aspect {
                        let u = card_aspect / img_aspect;
                        [(1.0 - u) * 0.5, 0.0, (1.0 + u) * 0.5, 1.0]
                    } else {
                        let v = img_aspect / card_aspect;
                        [0.0, (1.0 - v) * 0.5, 1.0, (1.0 + v) * 0.5]
                    };
                    (img.id, QuadInstance::new(center, half, IDENTITY, 1.0).kind(QuadKind::Texture).uv(uv).color([dim, dim, dim, 1.0]))
                }
                None => (
                    TextureId::WHITE,
                    QuadInstance::new(center, half, IDENTITY, 1.0)
                        .color([0.16 * dim, 0.17 * dim, 0.23 * dim, 1.0])
                        .gradient(GradientKind::Linear, [0.08, 0.09, 0.13, 1.0], [0.0, 1.0]),
                ),
            };
            let no_art = image.is_none();
            let (tex, inst) = card;
            let inst = inst.radius(radius).border(1.0 * s, [1.0, 1.0, 1.0, if is_focus { 0.0 } else { 0.10 }]);
            self.canvas.push(21, BlendKind::Normal, tex, inst);
            if no_art {
                let slot = card_slot(&mut self.card_slots, i);
                let name = self.games[i].title.clone();
                let max_w = half[0] * 2.0 - 28.0 * s;
                self.draw_text_wrapped(slot, &name, 18.0 * s, 600, [center[0] - half[0] + 14.0 * s, center[1] + half[1] - 70.0 * s], max_w, [dim, dim, dim, 1.0], 23);
            }
        }

        // Anel de foco branco, por cima do card em foco.
        if let Some((center, half)) = focused_rect {
            let ring = QuadInstance::new(center, [half[0] + 5.0 * s, half[1] + 5.0 * s], IDENTITY, 1.0)
                .radius(21.0 * s)
                .color([0.0, 0.0, 0.0, 0.0])
                .border(3.0 * s, [1.0, 1.0, 1.0, 1.0]);
            self.canvas.push(22, BlendKind::Normal, TextureId::WHITE, ring);
        }

        // Nome e plataforma do jogo em foco, abaixo da fileira.
        let row_bottom = self.tree.rect(ROW_ID).map(|r| r.bottom()).unwrap_or(h * 0.7);
        let info_y = row_bottom + 36.0 * s;
        match self.focused_game() {
            Some(g) => {
                let title = g.title.clone();
                let meta = format!("{} · {}", g.platform.label(), g.source.label());
                self.draw_text("prismhub.title", &title, 40.0 * s, 700, [MARGIN_X * s, info_y], [1.0; 4], 30);
                self.draw_text("prismhub.meta", &meta, 18.0 * s, 500, [MARGIN_X * s, info_y + 58.0 * s], [0.63, 0.63, 0.67, 1.0], 30);
            }
            None if !self.scanning => {
                self.draw_text("prismhub.title", "Nenhum jogo encontrado", 32.0 * s, 600, [MARGIN_X * s, h * 0.45], [1.0; 4], 30);
            }
            None => {}
        }
        let legend = self.status.clone().unwrap_or_else(|| "Enter / A  Jogar     ← →  Navegar     PgUp / PgDn  Pular".into());
        self.draw_text("prismhub.legend", &legend, 15.0 * s, 500, [MARGIN_X * s, h - 56.0 * s], [0.63, 0.63, 0.67, 1.0], 30);

        self.draw_handheld();
    }

    /// Modo portátil (ou só as configurações por cima do modo tela) e o envio do quadro.
    fn draw_handheld(&mut self) {
        let device = self.gpu.device();
        let queue = self.gpu.queue();
        let (w, h) = self.size;
        let scene = self.scene.as_ref().map(|s| GlassBackdrop {
            texture: s.id,
            size: (w, h),
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            src_per_screen_px: 1.0,
            content_hash: hash_str("prismhub.scene"),
            live: true,
            opaque: true,
        });
        let mut p = Painter {
            canvas: &mut self.canvas,
            front: &mut self.front,
            scene,
            back_markers: &mut self.back_markers,
            front_markers: &mut self.front_markers,
            persp: None,
            hits: &mut self.hits,
            compositor: &mut self.compositor,
            text: &mut self.text,
            text_tex: &mut self.hh_text_tex,
            images: &mut self.images,
            glass: &mut self.glass_layer,
            device,
            queue,
            viewport: self.size,
            backdrop: None,
        };
        self.handheld.draw(&mut p, &self.games, self.scanning, self.scale);
        // A cena entra no palco da frente como um quad de tela cheia, por baixo de tudo.
        if let Some(scene) = &self.scene {
            let (fw, fh) = (w as f32, h as f32);
            let q = QuadInstance::new([fw * 0.5, fh * 0.5], [fw * 0.5, fh * 0.5], IDENTITY, 1.0).kind(QuadKind::Opaque);
            self.front.push(0, BlendKind::Normal, scene.id, q);
        }
        self.text.flush(device, queue);
        self.canvas.flush(&self.compositor, device, queue);
        self.front.flush(&self.compositor, device, queue);
        self.glass.flush(&mut self.glass_layer, device, queue);
    }

    /// Texto alinhado à esquerda com o canto superior esquerdo em `pos`.
    fn draw_text(&mut self, slot: &'static str, text: &str, size_px: f32, weight: u16, pos: [f32; 2], color: [f32; 4], z: u32) {
        self.draw_text_wrapped(slot, text, size_px, weight, pos, 0.0, color, z);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text_wrapped(&mut self, slot: &'static str, text: &str, size_px: f32, weight: u16, pos: [f32; 2], max_width_px: f32, color: [f32; 4], z: u32) {
        let device = self.gpu.device();
        let queue = self.gpu.queue();
        let layout = self.text.update(
            device,
            slot,
            &TextSpec {
                text,
                font_id: "Segoe UI",
                size_px,
                weight,
                line_spacing: 0.0,
                letter_spacing_em: 0.0,
                align: TextAlignment::Start,
                max_width_px,
                stretch: 1.0,
                stem_compensation: 0.0,
            },
        );
        self.text.flush(device, queue);
        if layout.empty {
            return;
        }
        let Some(view) = self.text.texture_view(slot) else { return };
        let id = match self.text_tex.get(slot).copied() {
            Some((id, gen)) if gen == layout.tex_gen => id,
            existing => {
                let id = self.compositor.bind_view(device, existing.map(|(id, _)| id), view);
                self.text_tex.insert(slot, (id, layout.tex_gen));
                id
            }
        };
        let half = [layout.quad_width * 0.5, layout.quad_height * 0.5];
        let q = QuadInstance::new([pos[0] + half[0], pos[1] + half[1]], half, IDENTITY, 1.0)
            .kind(QuadKind::Mask)
            .color(color)
            .uv([0.0, 0.0, layout.uv_max[0], layout.uv_max[1]]);
        self.canvas.push(z, BlendKind::Normal, id, q);
    }
}

fn row_margin(top: f32) -> prism_ui::layout::style::Rect<prism_ui::layout::style::LengthPercentageAuto> {
    use prism_ui::layout::style::{length, zero, Rect};
    Rect { left: zero(), right: zero(), top: length(top), bottom: zero() }
}

/// Nome de slot de texto por card (fixo por índice; cresce só até o total de jogos).
fn card_slot(slots: &mut Vec<&'static str>, i: usize) -> &'static str {
    while slots.len() <= i {
        slots.push(Box::leak(format!("prismhub.card.{}", slots.len()).into_boxed_str()));
    }
    slots[i]
}

/// Varre a biblioteca numa thread e acorda a janela quando termina.
fn spawn_scan(waker: Waker) -> mpsc::Receiver<Vec<Game>> {
    let (tx, rx) = mpsc::channel();
    let dir = Library::default_dir();
    let _ = std::thread::Builder::new().name("prismhub-library".into()).spawn(move || {
        let mut lib = Library::open(&dir);
        let report = lib.refresh();
        eprintln!("[prismhub] biblioteca: {report:?}");
        let _ = tx.send(lib.games().to_vec());
        waker();
    });
    rx
}

struct Scene {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    id: TextureId,
    size: (u32, u32),
}
