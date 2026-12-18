//! Estado do hub: GPU + compositor (prism-engine), biblioteca (prism-library) e
//! layout/foco/molas (prism-ui).
//!
//! Tela atual: fileira de capas com foco por teclado/controle, nome e plataforma do jogo
//! em foco, Enter/A abre o jogo. É a primeira tela real; Destaque, modo portátil e o gato
//! entram sobre esta mesma ligação.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use prism_engine::compositor::{
    BlendKind, Canvas, Compositor2D, GradientKind, QuadInstance, QuadKind, TextureId,
};
use prism_engine::glass::{GlassBackdrop, GlassLayer, GlassRenderer};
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
use crate::overlay::{self, Overlay};
use crate::ui::add_menu::{self, AddMenuView};
use crate::ui::edit::{self, EditView};
use crate::ui::paint::{Painter, TextTex};
use crate::ui::search::{self, SearchView};
use crate::ui::service::{Cmd, LibraryService, Reply};
use crate::ui::setup::{self, SetupView};
use crate::ui::Toast;
use windows::Win32::Foundation::HWND;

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

/// Janela da sobreposição com superfície e canvas próprios (pré-criados, escondidos).
struct OverlayWindow {
    hwnd: isize,
    canvas: Canvas,
    surface: WindowSurface,
    size: (u32, u32),
    last: Instant,
    /// Modo da janela agora: fechada, HUD ou sobreposição.
    shown: Shown,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    Hidden,
    Hud,
    Full,
}

pub struct App {
    // Ordem de queda: recursos da GPU antes do contexto.
    canvas: Canvas,
    glass: GlassRenderer,
    glass_layer: GlassLayer,
    /// Id do backdrop composto (tudo abaixo do primeiro painel) no compositor.
    backdrop_tex: Option<TextureId>,
    frame_no: u64,
    compositor: Compositor2D,
    text: TextSystem,
    text_tex: HashMap<&'static str, (TextureId, u64)>,
    card_slots: Vec<&'static str>,
    images: ImageCache,
    surface: WindowSurface,
    gpu: GpuContext,
    size: (u32, u32),
    scale: f32,

    games: Vec<Game>,
    scanning: bool,
    svc: LibraryService,
    status: Option<String>,
    hwnd: isize,
    ui_text: TextTex,
    add: AddMenuView,
    search: SearchView,
    edit: EditView,
    setup: SetupView,
    toast: Toast,
    overlay: Overlay,
    ov: Option<OverlayWindow>,

    tree: UiTree,
    layout_dirty: bool,
    focus: FocusGraph,
    input: InputRouter,
    pads: Option<prism_ui::sdl::SdlGamepads>,
    actions: Vec<NavAction>,
    scroll: Spring,
    focus_pop: Spring,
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
        let compositor = Compositor2D::new(gpu.device(), gpu.queue(), surface.format());
        let canvas = compositor.create_canvas(gpu.device());
        let mut text = TextSystem::new(gpu.device(), gpu.queue());
        text.set_font_resolver(Box::new(|family: &str| resolve_font_files(family)));

        let image_waker = Arc::clone(&waker);
        prism_engine::images::set_image_waker(Arc::new(move || image_waker()));

        // Primeiro quadro vem do snapshot (na hora); a varredura e a arte rodam no serviço.
        let games = Library::open(&Library::default_dir()).games().to_vec();
        crate::ui::dialogs::com_init();
        let svc = LibraryService::start(Arc::clone(&waker));
        svc.send(Cmd::Refresh);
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

        let mut focus = FocusGraph::new();
        focus.configure_group(ROW_GROUP, GroupConfig { wrap: false, remember: true });

        let glass = GlassRenderer::new(gpu.device(), surface.format());
        let glass_layer = glass.create_layer(gpu.device());
        Ok(Self {
            canvas,
            glass,
            glass_layer,
            backdrop_tex: None,
            frame_no: 0,
            compositor,
            text,
            text_tex: HashMap::new(),
            card_slots: Vec::new(),
            images: ImageCache::new(),
            surface,
            gpu,
            size: (width, height),
            scale,
            games,
            scanning: true,
            svc,
            status: None,
            hwnd,
            ui_text: TextTex::new(),
            add: AddMenuView::new(),
            search: SearchView::new(),
            edit: EditView::new(),
            setup,
            toast: Toast::default(),
            overlay,
            ov,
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

    /// Alguma tela quer o teclado como texto (busca, endereço, nota, chave).
    fn wants_text(&self) -> bool {
        self.overlay.wants_text()
            || (!self.overlay.open
                && (self.setup.wants_text() || self.edit.wants_text() || self.search.wants_text() || self.add.wants_text()))
    }

    /// Tecla pressionada (código virtual do Windows); `repeat` = auto-repetição do SO.
    pub fn key_down(&mut self, vk: u32, repeat: bool) {
        if self.wants_text() {
            if vk == 0x08 {
                let ctrl = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x11) } < 0;
                self.backspace(ctrl);
                return;
            }
            // Com texto, só setas, Enter, Esc e PgUp/PgDn navegam; letras e espaço viram texto.
            if !matches!(vk, 0x0D | 0x1B | 0x21 | 0x22 | 0x25..=0x28 | 0x5D) {
                return;
            }
        } else if !self.overlay.open && !self.any_view_open() {
            match vk {
                0x2D => return self.open_add(),    // Insert
                0x72 => return self.search.open(), // F3
                _ => {}
            }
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

    /// Caractere digitado (WM_CHAR). Ctrl+N abre o menu de adicionar, Ctrl+F a busca.
    pub fn char_in(&mut self, c: char) {
        let svc = &self.svc;
        if self.overlay.open {
            let h = self.ov.as_ref().map_or(self.hwnd, |o| o.hwnd);
            self.overlay.char_in(c, h);
            return;
        }
        match c {
            '\u{0E}' if !self.any_view_open() => return self.open_add(),
            '\u{06}' if !self.wants_text() => return self.search.open(),
            '\u{08}' | '\r' | '\u{1B}' | '\t' => return,
            _ => {}
        }
        if c.is_control() && c != '\u{16}' {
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

    fn any_view_open(&self) -> bool {
        self.setup.is_open() || self.edit.is_open() || self.search.is_open() || self.add.is_open()
    }

    fn open_add(&mut self) {
        self.add.open(&self.svc);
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

    /// Janela perdeu o foco: solta teclas presas.
    pub fn focus_lost(&mut self) {
        self.input.reset();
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
                self.after_overlay_closed();
                // O jogo atual recebeu WM_CLOSE; dá um instante para ele salvar e fechar.
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    if let Err(e) = launch::launch(&g) {
                        eprintln!("[prismhub] trocar de jogo: {e}");
                    }
                });
            }
        }
    }

    fn show_hub(&self) {
        use windows::Win32::UI::WindowsAndMessaging::{SetForegroundWindow, ShowWindow, SW_RESTORE};
        unsafe {
            let _ = ShowWindow(HWND(self.hwnd as _), SW_RESTORE);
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
        }
        let moving = self.overlay.tick(dt);
        let Some(ovw) = &mut self.ov else { return false };
        if ovw.shown == Shown::Hidden {
            return false;
        }
        let (w, h) = ovw.size;
        ovw.canvas.begin(w, h);
        {
            let mut p = Painter {
                canvas: &mut ovw.canvas,
                compositor: &mut self.compositor,
                text: &mut self.text,
                text_tex: &mut self.ui_text,
                images: &mut self.images,
                gpu: &self.gpu,
                viewport: (w, h),
                s: self.scale,
                glass: None,
            };
            if self.overlay.open {
                self.overlay.draw(&mut p);
            } else {
                let s = self.scale;
                self.overlay.draw_hud_box(&mut p, s, w as f32, 0.0, false);
            }
        }
        ovw.canvas.flush(&self.compositor, self.gpu.device(), self.gpu.queue());
        let compositor = &self.compositor;
        let canvas = &ovw.canvas;
        let status = ovw.surface.render_with(&self.gpu, |encoder, view| compositor.render(encoder, view, [0.0, 0.0, 0.0, 1.0], canvas));
        let open = self.overlay.open;
        (open && (moving || self.input.wants_tick() || self.images.take_completed())) || status == FrameStatus::Retry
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
        if !self.overlay.open {
            self.handle_input(dt);
        }
        let views = self.add.step(dt) | self.search.animating(dt) | self.edit.animating(dt) | self.setup.animating(dt) | self.toast.active();
        let moving = self.scroll.step(dt) | self.focus_pop.step(dt) | views;

        self.build_frame();
        let compositor = &self.compositor;
        let canvas = &self.canvas;
        let glass = &mut self.glass;
        let layer = &mut self.glass_layer;
        let token = self.frame_no;
        let bt = self.backdrop_tex;
        let gpu = &self.gpu;
        let status = self.surface.render_with(gpu, |encoder, view| {
            if !layer.is_empty() {
                if let Some(b) = canvas.backdrop.as_ref() {
                    // Tudo abaixo do primeiro painel vira o fundo; o vidro borra isso na GPU.
                    compositor.render_before_first_marker(encoder, &b.view, CLEAR, canvas);
                    glass.prepare(gpu.device(), gpu.queue(), encoder, layer, token, |id| (Some(id) == bt).then_some((&b.view, b.version)), |_| None);
                }
            }
            let (glass, layer) = (&*glass, &*layer);
            compositor.render_with(encoder, view, CLEAR, canvas, |pass, m| glass.draw(layer, pass, m));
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
        while let Some(r) = self.svc.try_recv() {
            if let Reply::Games { games, scanning } = &r {
                let keep = self.focused_game().map(|g| g.id.clone());
                self.games = games.clone();
                self.scanning = *scanning;
                self.overlay.set_games(&self.games);
                self.layout_dirty = true;
                self.update_layout();
                if let Some(id) = keep {
                    if let Some(i) = self.games.iter().position(|g| g.id == id) {
                        self.focus.focus(i as u64);
                    }
                }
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

    fn launch_game(&mut self, g: &Game) {
        let title = g.title.clone();
        self.overlay.launched(g);
        match launch::launch(g) {
            Ok(()) => {
                self.input.reset();
                self.status = Some(format!("Abrindo {title}…"));
            }
            Err(e) => self.toast.show(format!("Não abriu: {e}")),
        }
    }

    fn handle_input(&mut self, dt: f32) {
        let mut actions = std::mem::take(&mut self.actions);
        self.input.poll(dt, &mut actions);
        for a in actions.iter().copied() {
            // A sobreposição aberta fica com tudo.
            if self.overlay.open {
                let out = self.overlay.nav(a);
                self.handle_overlay_out(out);
                continue;
            }
            let svc = &self.svc;
            let hwnd = self.hwnd;
            if self.setup.is_open() {
                if self.setup.nav(a, &setup::Ctx { svc, hwnd }) == setup::Out::OpenAdd {
                    self.add.open(svc);
                }
                continue;
            }
            if self.edit.is_open() {
                self.edit.nav(a, &edit::Ctx { svc, hwnd });
                continue;
            }
            if self.search.is_open() {
                if a == NavAction::Options {
                    if let Some(g) = self.search.focused().cloned() {
                        self.edit.open(g);
                    }
                    continue;
                }
                if let search::Out::Launch(g) = self.search.nav(a) {
                    self.launch_game(&g);
                }
                continue;
            }
            if self.add.is_open() {
                self.add.nav(a, &add_menu::Ctx { svc, hwnd });
                continue;
            }
            match a {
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
                    if let Some(g) = self.focused_game().cloned() {
                        self.launch_game(&g);
                    }
                }
                NavAction::Start => self.open_add(),
                NavAction::Help => self.search.open(),
                NavAction::Options => {
                    if let Some(g) = self.focused_game().cloned() {
                        self.edit.open(g);
                    }
                }
                NavAction::Home => self.setup.open_settings(&self.svc),
                _ => {}
            }
        }
        self.actions = actions;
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

    /// Capa ou arte larga do jogo; o ícone do exe vem à parte (desenhado no centro do card).
    fn cover_path(game: &Game) -> (Option<std::path::PathBuf>, Option<std::path::PathBuf>) {
        match game.art.picture() {
            Some(prism_library::Picture::Cover(p)) | Some(prism_library::Picture::Wide(p)) => (Some(p.to_path_buf()), None),
            Some(prism_library::Picture::Icon(p)) => (None, Some(p.to_path_buf())),
            None => (None, None),
        }
    }

    fn build_frame(&mut self) {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let s = self.scale;
        self.canvas.begin(self.size.0, self.size.1);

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

            let (cover, icon) = Self::cover_path(&self.games[i]);
            let image = cover.and_then(|p| {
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
            if let Some(img) = icon.and_then(|p| self.images.get(&p, vw, &mut self.compositor, self.gpu.device(), self.gpu.queue())) {
                // Ícone do exe (256 px) no centro do card, acima do nome.
                let side = (half[0] * 1.1).min(128.0 * s * k);
                let q = QuadInstance::new([center[0], center[1] - half[1] * 0.18], [side * 0.5, side * 0.5], IDENTITY, 1.0)
                    .kind(QuadKind::Texture)
                    .uv([0.0, 0.0, 1.0, 1.0])
                    .color([dim, dim, dim, 1.0]);
                self.canvas.push(22, BlendKind::Normal, img.id, q);
            }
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
        let legend = self.status.clone().unwrap_or_else(|| {
            "A  Jogar     X  Editar     Start / Insert  Adicionar     View / Ctrl+F  Buscar     Guide  Configurações".into()
        });
        self.draw_text("prismhub.legend", &legend, 15.0 * s, 500, [MARGIN_X * s, h - 56.0 * s], [0.63, 0.63, 0.67, 1.0], 30);

        // Telas por cima do hub, com vidro de blur real sobre o hub.
        self.glass.begin_build();
        self.glass_layer.begin(self.size.0, self.size.1);
        let views_open = self.any_view_open();
        let backdrop = if views_open {
            let fmt = self.surface.format();
            if self.canvas.ensure_backdrop(self.gpu.device(), self.size, fmt) || self.backdrop_tex.is_none() {
                if let Some(b) = self.canvas.backdrop.as_ref() {
                    self.backdrop_tex = Some(self.compositor.bind_view(self.gpu.device(), self.backdrop_tex, &b.view));
                }
            }
            self.frame_no = self.frame_no.wrapping_add(1);
            self.backdrop_tex.map(|texture| GlassBackdrop {
                texture,
                size: self.size,
                uv_rect: [0.0, 0.0, 1.0, 1.0],
                src_per_screen_px: 1.0,
                content_hash: 0x6875_625f_6261_636b,
                live: true,
                opaque: true,
            })
        } else {
            None
        };
        {
            let mut p = Painter {
                canvas: &mut self.canvas,
                compositor: &mut self.compositor,
                text: &mut self.text,
                text_tex: &mut self.ui_text,
                images: &mut self.images,
                gpu: &self.gpu,
                viewport: self.size,
                s,
                glass: backdrop.map(|b| (&mut self.glass_layer, b)),
            };
            self.add.draw(&mut p, 100);
            self.search.draw(&mut p, 200);
            self.edit.draw(&mut p, 300);
            self.setup.draw(&mut p, 400);
            self.toast.draw(&mut p, 500, w * 0.5, h - 96.0 * s);
        }
        self.glass.flush(&mut self.glass_layer, self.gpu.device(), self.gpu.queue());

        self.canvas.flush(&self.compositor, self.gpu.device(), self.gpu.queue());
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
