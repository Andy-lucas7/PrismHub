//! Estado de render do hub: GPU, superfície da janela, compositor 2D e texto.
//!
//! Por enquanto desenha um quadro de prova (fundo em gradiente, card com sombra e o nome do hub)
//! para validar a cadeia janela → DX12 → quads SDF → texto. A UI de verdade (crate de UI, passo 2)
//! entra em `build_frame`, empurrando quads no `Canvas` do mesmo jeito.

use prism_engine::compositor::{
    BlendKind, Canvas, Compositor2D, GradientKind, QuadInstance, QuadKind, TextureId,
};
use prism_engine::gpu::{FrameStatus, GpuContext, NativeHandles, WindowSurface};
use prism_engine::platform::windows::resolve_font_files;
use prism_engine::text::{TextAlignment, TextSpec, TextSystem};

/// Fundo da janela (RGBA linear, alpha pré-multiplicado).
const CLEAR: [f32; 4] = [0.02, 0.02, 0.03, 1.0];
const IDENTITY: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const TITLE_SLOT: &str = "prismhub.title";

pub struct App {
    // Ordem de queda: recursos da GPU antes do contexto.
    canvas: Canvas,
    compositor: Compositor2D,
    text: TextSystem,
    title_tex: Option<(TextureId, u64)>,
    surface: WindowSurface,
    gpu: GpuContext,
    size: (u32, u32),
    scale: f32,
}

impl App {
    pub fn new(handles: NativeHandles, width: u32, height: u32, scale: f32) -> Result<Self, String> {
        let (gpu, surface) = GpuContext::new(handles, width.max(1), height.max(1)).map_err(|e| e.to_string())?;
        eprintln!("[prismhub] adapter: {}", gpu.adapter_name());
        let compositor = Compositor2D::new(gpu.device(), gpu.queue(), surface.format());
        let canvas = compositor.create_canvas(gpu.device());
        let mut text = TextSystem::new(gpu.device(), gpu.queue());
        text.set_font_resolver(Box::new(|family: &str| resolve_font_files(family)));
        Ok(Self {
            canvas,
            compositor,
            text,
            title_tex: None,
            surface,
            gpu,
            size: (width, height),
            scale,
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

    /// Tecla pressionada (código virtual do Windows). Sem uso no quadro de prova; a navegação
    /// por teclado/controle vem com a crate de UI.
    pub fn key_down(&mut self, _vk: u32) {}

    /// Desenha e apresenta um quadro. `true` = pedir outro quadro logo (swapchain refeita).
    pub fn render(&mut self) -> bool {
        let (w, h) = self.size;
        if w == 0 || h == 0 {
            return false; // minimizada
        }
        self.build_frame();
        let compositor = &self.compositor;
        let canvas = &self.canvas;
        let status = self
            .surface
            .render_with(&self.gpu, |encoder, view| compositor.render(encoder, view, CLEAR, canvas));
        match status {
            FrameStatus::Presented => false,
            FrameStatus::Retry => true,
            FrameStatus::Unavailable | FrameStatus::DeviceLost => {
                // Recriar janela/GPU fica para quando houver estado a preservar; por ora só avisa.
                eprintln!("[prismhub] superfície indisponível: {status:?}");
                false
            }
        }
    }

    fn build_frame(&mut self) {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let s = self.scale;
        let device = self.gpu.device();
        let queue = self.gpu.queue();

        self.canvas.begin(self.size.0, self.size.1);

        // Fundo: gradiente diagonal escuro.
        let bg = QuadInstance::new([w * 0.5, h * 0.5], [w * 0.5, h * 0.5], IDENTITY, 1.0)
            .color([0.05, 0.06, 0.10, 1.0])
            .gradient(GradientKind::Linear, [0.01, 0.01, 0.02, 1.0], [0.6, 0.8]);
        self.canvas.push(0, BlendKind::Normal, TextureId::WHITE, bg);

        // Card central com sombra e borda fina (a "cara" dos cards do hub).
        let card_half = [220.0 * s, 130.0 * s];
        let center = [w * 0.5, h * 0.5];
        let shadow = QuadInstance::new([center[0], center[1] + 12.0 * s], card_half, IDENTITY, 1.0)
            .radius(28.0 * s)
            .color([0.0, 0.0, 0.0, 0.55])
            .shadow(36.0 * s);
        self.canvas.push(1, BlendKind::Normal, TextureId::WHITE, shadow);
        let card = QuadInstance::new(center, card_half, IDENTITY, 1.0)
            .kind(QuadKind::Solid)
            .radius(28.0 * s)
            .color([0.14, 0.15, 0.20, 1.0])
            .gradient(GradientKind::Linear, [0.09, 0.10, 0.14, 1.0], [0.0, 1.0])
            .border(1.0 * s, [1.0, 1.0, 1.0, 0.12]);
        self.canvas.push(2, BlendKind::Normal, TextureId::WHITE, card);

        // Título: textura do slot de texto como máscara do preenchimento branco.
        let layout = self.text.update(
            device,
            TITLE_SLOT,
            &TextSpec {
                text: "PrismHub",
                font_id: "Segoe UI",
                size_px: 44.0 * s,
                weight: 600,
                line_spacing: 0.0,
                letter_spacing_em: 0.0,
                align: TextAlignment::Center,
                max_width_px: 0.0,
                stretch: 1.0,
                stem_compensation: 0.0,
            },
        );
        self.text.flush(device, queue);
        if !layout.empty {
            if let Some(view) = self.text.texture_view(TITLE_SLOT) {
                let id = match self.title_tex {
                    Some((id, gen)) if gen == layout.tex_gen => id,
                    existing => {
                        let id = self.compositor.bind_view(device, existing.map(|(id, _)| id), view);
                        self.title_tex = Some((id, layout.tex_gen));
                        id
                    }
                };
                let half = [layout.quad_width * 0.5, layout.quad_height * 0.5];
                let title = QuadInstance::new(center, half, IDENTITY, 1.0)
                    .kind(QuadKind::Mask)
                    .color([1.0, 1.0, 1.0, 1.0])
                    .uv([0.0, 0.0, layout.uv_max[0], layout.uv_max[1]]);
                self.canvas.push(3, BlendKind::Normal, id, title);
            }
        }

        self.canvas.flush(&self.compositor, device, queue);
    }
}
