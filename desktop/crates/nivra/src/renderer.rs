//! O quadro inteiro pronto: [`Renderer`] junta GPU, compositor, texto, imagens e vidro e cuida da
//! ordem das etapas. Quem precisa de outra ordem usa os módulos direto.
//!
//! São dois palcos. O de trás é a **cena** (fundo, biblioteca, papel de parede) e vai para uma
//! textura; o da **frente** (barras, painéis, janelas) é desenhado por cima, e o vidro dele borra a
//! cena de verdade. Vidro dentro de vidro borra o painel que está logo atrás.
//!
//! ```no_run
//! # fn quadro(r: &mut nivra::Renderer, janela: &mut nivra::gpu::WindowSurface) {
//! use nivra::{Font, GlassLook, Rect};
//!
//! r.begin(janela.size());
//! let mut p = r.back(1.0);
//! p.gradient(0, Rect::new(0.0, 0.0, 1280.0, 720.0), 0.0, [0.2, 0.1, 0.5, 1.0], [0.0, 0.4, 0.6, 1.0], [1.0, 1.0]);
//!
//! let mut p = r.front(1.0);
//! let cartao = Rect::new(80.0, 80.0, 420.0, 200.0);
//! p.glass_plate(10, cartao, 28.0, GlassLook { blur: 28.0, ..Default::default() });
//! p.text(11, "titulo", "Olá, Nivra", Font::new("Segoe UI", 40.0, 700), [112.0, 112.0], [1.0; 4]);
//!
//! r.finish();
//! r.present(janela, [0.0, 0.0, 0.0, 1.0]);
//! # }
//! ```

use crate::compositor::{BlendKind, Canvas, Compositor2D, QuadInstance, QuadKind, TextureId};
use crate::geom::IDENTITY;
use crate::glass::{hash_combine, hash_str, GlassBackdrop, GlassLayer, GlassRenderer};
use crate::gpu::{FrameStatus, GpuContext, WindowSurface};
use crate::images::ImageCache;
use crate::painter::{Painter, TextTextures, Tools};
use crate::stages::{GlassStages, StageGpu, StageTarget};
use crate::text::TextSystem;

pub struct Renderer {
    // Ordem de queda: recursos da GPU antes do contexto.
    pub compositor: Compositor2D,
    pub text: TextSystem,
    text_tex: TextTextures,
    pub images: ImageCache,
    glass: GlassRenderer,
    layer: GlassLayer,
    back: Canvas,
    front: Canvas,
    blit: Canvas,
    targets: Option<Targets>,
    back_glass: GlassStages,
    front_glass: GlassStages,
    frame_token: u64,
    pub gpu: GpuContext,
}

/// Texturas do tamanho da janela.
struct Targets {
    size: (u32, u32),
    /// A cena.
    scene: Target,
    /// Cópia do que já foi desenhado: fundo do vidro que fica dentro de outro vidro.
    snap: Target,
    /// Palco da frente quando há vidro dentro de vidro (depois vai para a tela).
    front: Target,
}

struct Target {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    id: TextureId,
}

impl Renderer {
    /// `format` = formato da superfície onde o quadro sai (`WindowSurface::format`). No Windows as
    /// fontes instaladas já são encontradas pelo nome.
    pub fn new(gpu: GpuContext, format: wgpu::TextureFormat) -> Self {
        let (device, queue) = (gpu.device(), gpu.queue());
        let compositor = Compositor2D::new(device, queue, format);
        let glass = GlassRenderer::new(device, format);
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut text = TextSystem::new(device, queue);
        #[cfg(windows)]
        text.set_font_resolver(Box::new(crate::system_fonts::resolve_font_files));
        Self {
            text,
            text_tex: TextTextures::default(),
            images: ImageCache::new(),
            layer: glass.create_layer(device),
            glass,
            back: compositor.create_canvas(device),
            front: compositor.create_canvas(device),
            blit: compositor.create_canvas(device),
            targets: None,
            back_glass: GlassStages::new(),
            front_glass: GlassStages::new(),
            frame_token: 0,
            compositor,
            gpu,
        }
    }

    // ───────────────────────── Desenhar ─────────────────────────

    /// Começa um quadro de `size` px. Tudo o que foi desenhado no anterior sai.
    pub fn begin(&mut self, size: (u32, u32)) {
        let size = (size.0.max(1), size.1.max(1));
        self.ensure_targets(size);
        self.back.begin(size.0, size.1);
        self.front.begin(size.0, size.1);
        self.glass.begin_build();
        self.layer.begin(size.0, size.1);
        self.images.begin_frame();
    }

    /// Pincel da cena, com `k` px por unidade. O vidro daqui precisa que você diga o que ele borra
    /// (`p.backdrop = p.image_backdrop(..)`): a cena ainda não existe para borrar a si mesma.
    pub fn back(&mut self, k: f32) -> Painter<'_> {
        let size = self.size();
        let (back, _, tools) = self.split();
        Painter::new(back, tools, size, k)
    }

    /// Pincel da frente: o vidro borra a cena.
    pub fn front(&mut self, k: f32) -> Painter<'_> {
        let (size, scene) = (self.size(), self.scene_backdrop());
        let (_, front, tools) = self.split();
        let mut p = Painter::new(front, tools, size, k);
        p.backdrop = scene;
        p
    }

    /// Um pincel para os dois palcos: `z >= front_z` vai para a frente.
    pub fn both(&mut self, k: f32, front_z: u32) -> Painter<'_> {
        let (size, scene) = (self.size(), self.scene_backdrop());
        let (back, front, tools) = self.split();
        Painter::new(back, tools, size, k).with_front(front, front_z, scene)
    }

    /// Pincel de um canvas à parte (outra janela). Termine com [`Renderer::present_canvas`].
    pub fn on<'a>(&'a mut self, canvas: &'a mut Canvas, size: (u32, u32), k: f32) -> Painter<'a> {
        Painter::new(canvas, self.split().2, size, k)
    }

    /// Canvas da frente, para quem empurra quads prontos.
    pub fn front_canvas(&mut self) -> &mut Canvas {
        &mut self.front
    }

    /// Canvas novo para uma segunda janela.
    pub fn create_canvas(&self) -> Canvas {
        self.compositor.create_canvas(self.gpu.device())
    }

    /// Encolhe e escurece o que está dentro de `rect`, nas camadas `z` (botão apertado).
    pub fn press(&mut self, rect: [f32; 4], z: (u32, u32), margin: f32, scale: f32, veil: f32) {
        self.back.press(rect, z, margin, scale, veil);
        self.front.press(rect, z, margin, scale, veil);
        self.layer.press(rect, margin, scale);
    }

    /// Textura da cena, para usar como imagem na frente.
    pub fn scene_texture(&self) -> Option<TextureId> {
        self.targets.as_ref().map(|t| t.scene.id)
    }

    fn size(&self) -> (u32, u32) {
        self.targets.as_ref().map_or((1, 1), |t| t.size)
    }

    fn split(&mut self) -> (&mut Canvas, &mut Canvas, Tools<'_>) {
        let tools = Tools {
            gpu: &self.gpu,
            compositor: &mut self.compositor,
            text: &mut self.text,
            text_tex: &mut self.text_tex,
            images: &mut self.images,
            glass: &mut self.layer,
        };
        (&mut self.back, &mut self.front, tools)
    }

    fn scene_backdrop(&self) -> Option<GlassBackdrop> {
        self.targets.as_ref().map(|t| screen_backdrop(t.scene.id, t.size, hash_str("nivra.scene")))
    }

    // ───────────────────────── Enviar ─────────────────────────

    /// Fecha o desenho: manda à GPU só o que mudou.
    pub fn finish(&mut self) {
        let Some(t) = &self.targets else { return };
        let full = |id: TextureId, canvas: &mut Canvas| {
            let half = [t.size.0 as f32 * 0.5, t.size.1 as f32 * 0.5];
            canvas.push(0, BlendKind::Normal, id, QuadInstance::new(half, half, IDENTITY, 1.0).kind(QuadKind::Opaque));
        };
        // A cena entra na frente como um quad de tela cheia, por baixo de tudo.
        full(t.scene.id, &mut self.front);
        let (device, queue) = (self.gpu.device(), self.gpu.queue());
        self.text.flush(device, queue);
        self.back.flush(&self.compositor, device, queue);
        self.front.flush(&self.compositor, device, queue);
        let snap = |tag: &str, level: u32| screen_backdrop(t.snap.id, t.size, hash_combine(hash_str(tag), u64::from(level)));
        self.back_glass.assign(&mut self.layer, &self.back, |l| snap("nivra.snap.back", l));
        self.front_glass.assign(&mut self.layer, &self.front, |l| snap("nivra.snap.front", l));
        self.blit.begin(t.size.0, t.size.1);
        full(t.front.id, &mut self.blit);
        self.blit.flush(&self.compositor, device, queue);
        self.glass.flush(&mut self.layer, device, queue);
    }

    /// Desenha o quadro fechado em `surface` e apresenta.
    pub fn present(&mut self, surface: &mut WindowSurface, clear: [f32; 4]) -> FrameStatus {
        self.frame_token = self.frame_token.wrapping_add(1);
        let Some(t) = &self.targets else { return FrameStatus::Retry };
        let gpu = StageGpu { device: self.gpu.device(), queue: self.gpu.queue(), frame_token: self.frame_token };
        let (compositor, glass, layer) = (&self.compositor, &mut self.glass, &mut self.layer);
        let (scene_version, snap_version) = (compositor.texture_version(t.scene.id), compositor.texture_version(t.snap.id));
        let backdrop = |id: TextureId| {
            if id == t.scene.id {
                Some((&t.scene.view, scene_version))
            } else if id == t.snap.id {
                Some((&t.snap.view, snap_version))
            } else {
                compositor.texture_view(id).map(|v| (v, compositor.texture_version(id)))
            }
        };
        surface.render_with(&self.gpu, |encoder, view| {
            // 1) Cena numa textura.
            glass.begin_prepare();
            self.back_glass.prepare_base(glass, layer, encoder, gpu, &backdrop);
            let to = StageTarget { texture: &t.scene.texture, view: &t.scene.view, snapshot: &t.snap.texture, size: t.size, clear };
            self.back_glass.render(compositor, glass, layer, encoder, gpu, &self.back, to, &backdrop);
            // 2) Frente: a cena composta e o vidro que borra o que já está pronto neste quadro.
            self.front_glass.prepare_base(glass, layer, encoder, gpu, &backdrop);
            if self.front_glass.nested() {
                let to = StageTarget { texture: &t.front.texture, view: &t.front.view, ..to };
                self.front_glass.render(compositor, glass, layer, encoder, gpu, &self.front, to, &backdrop);
                glass.finish_prepare();
                compositor.render(encoder, view, clear, &self.blit);
            } else {
                glass.finish_prepare();
                let (g, l) = (&*glass, &*layer);
                compositor.render_with(encoder, view, clear, &self.front, |pass, marker| g.draw(l, pass, marker));
            }
        })
    }

    /// Fecha e apresenta um canvas à parte (sem vidro).
    pub fn present_canvas(&mut self, canvas: &mut Canvas, surface: &mut WindowSurface, clear: [f32; 4]) -> FrameStatus {
        let (device, queue) = (self.gpu.device(), self.gpu.queue());
        self.text.flush(device, queue);
        canvas.flush(&self.compositor, device, queue);
        surface.render_with(&self.gpu, |encoder, view| self.compositor.render(encoder, view, clear, canvas))
    }

    /// Texturas no tamanho da janela (recriadas só quando ele muda).
    fn ensure_targets(&mut self, size: (u32, u32)) {
        if self.targets.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let device = self.gpu.device();
        let format = self.compositor.format();
        let compositor = &mut self.compositor;
        let mut make = |label: &str, usage: wgpu::TextureUsages, old: Option<TextureId>| {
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
            let id = compositor.bind_view(device, old, &view);
            Target { texture, view, id }
        };
        let old = self.targets.as_ref();
        let sampled = wgpu::TextureUsages::TEXTURE_BINDING;
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT | sampled | wgpu::TextureUsages::COPY_SRC;
        let targets = Targets {
            size,
            scene: make("nivra_scene", drawn, old.map(|t| t.scene.id)),
            snap: make("nivra_snapshot", sampled | wgpu::TextureUsages::COPY_DST, old.map(|t| t.snap.id)),
            front: make("nivra_front", drawn, old.map(|t| t.front.id)),
        };
        self.targets = Some(targets);
    }
}

/// Fundo de vidro que é uma textura do tamanho da tela, refeita a cada quadro.
fn screen_backdrop(texture: TextureId, size: (u32, u32), content_hash: u64) -> GlassBackdrop {
    GlassBackdrop { texture, size, uv_rect: [0.0, 0.0, 1.0, 1.0], src_per_screen_px: 1.0, content_hash, live: true, opaque: true }
}
