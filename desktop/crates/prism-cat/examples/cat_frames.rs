//! Renderiza quadros do gato fora da tela (GPU, sem janela) e salva PNGs para conferir:
//! `cargo run -p prism-cat --example cat_frames -- <pasta> [outfit.ttf]`.
//!
//! * `hero-*.png`: a entrada (com "PrismHub", frase e botão desenhados como o app faria).
//! * `load-*.png`, `guide-*.png`: o gato nos mesmos instantes do protótipo, para comparar.

use prism_cat::intro::{PHRASES, REVEAL_STOPS};
use prism_cat::{
    draw_loading_grid, title_font_px, Cat, CatAssets, CatMode, CatPlacement, HeroIntro,
};
use prism_engine::compositor::{
    BlendKind, Canvas, Compositor2D, GradientKind, QuadInstance, QuadKind,
};
use prism_engine::gpu::GpuContext;
use prism_engine::text::{TextAlignment, TextSpec, TextSystem};

const W: u32 = 1920;
const H: u32 = 1080;

struct Ctx {
    gpu: GpuContext,
    compositor: Compositor2D,
    canvas: Canvas,
    text: TextSystem,
    target: wgpu::Texture,
    view: wgpu::TextureView,
    readback: wgpu::Buffer,
    text_ids: Vec<(String, prism_engine::compositor::TextureId)>,
}

impl Ctx {
    fn text_quad(
        &mut self,
        slot: &str,
        s: &str,
        font: &str,
        px: f32,
        weight: u16,
        spacing: f32,
    ) -> Option<(
        prism_engine::compositor::TextureId,
        prism_engine::text::TextLayout,
    )> {
        let device = self.gpu.device();
        let layout = self.text.update(
            device,
            slot,
            &TextSpec {
                text: s,
                font_id: font,
                size_px: px,
                weight,
                line_spacing: 0.0,
                letter_spacing_em: spacing,
                align: TextAlignment::Center,
                max_width_px: 0.0,
                stretch: 1.0,
                stem_compensation: 0.0,
            },
        );
        self.text.flush(device, self.gpu.queue());
        if layout.empty {
            return None;
        }
        let view = self.text.texture_view(slot)?;
        let existing = self.text_ids.iter().position(|(k, _)| k == slot);
        let id = self
            .compositor
            .bind_view(device, existing.map(|i| self.text_ids[i].1), view);
        match existing {
            Some(i) => self.text_ids[i].1 = id,
            None => self.text_ids.push((slot.to_owned(), id)),
        }
        Some((id, layout))
    }

    fn save(&mut self, path: &str) -> Result<(), Box<dyn std::error::Error>> {
        let (device, queue) = (self.gpu.device(), self.gpu.queue());
        self.canvas.flush(&self.compositor, device, queue);
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        self.compositor
            .render(&mut encoder, &self.view, [0.0, 0.0, 0.0, 1.0], &self.canvas);
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(W * 4),
                    rows_per_image: Some(H),
                },
            },
            wgpu::Extent3d {
                width: W,
                height: H,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(Some(encoder.finish()));
        let slice = self.readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = device.poll(wgpu::Maintain::Wait);
        let pixels = slice.get_mapped_range().to_vec();
        self.readback.unmap();
        image::save_buffer(path, &pixels, W, H, image::ExtendedColorType::Rgba8)?;
        println!("{path}");
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "cat-frames".into());
    let font = std::env::args().nth(2);
    std::fs::create_dir_all(&out)?;
    let gpu = GpuContext::new_headless().map_err(|e| format!("{e:?}"))?;
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut compositor = Compositor2D::new(gpu.device(), gpu.queue(), format);
    let canvas = compositor.create_canvas(gpu.device());
    let assets =
        CatAssets::new(&mut compositor, gpu.device(), gpu.queue()).ok_or("texturas recusadas")?;
    let mut text = TextSystem::new(gpu.device(), gpu.queue());
    if let Some(f) = &font {
        text.register_font_file(std::path::Path::new(f));
    }
    let target = gpu.device().create_texture(&wgpu::TextureDescriptor {
        label: Some("cat_frames"),
        size: wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let readback = gpu.device().create_buffer(&wgpu::BufferDescriptor {
        label: Some("cat_readback"),
        size: u64::from(W * H * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut cx = Ctx {
        gpu,
        compositor,
        canvas,
        text,
        target,
        view,
        readback,
        text_ids: Vec::new(),
    };

    // ── Entrada ──
    let font_px = title_font_px(H);
    let title_font = if font.is_some() { "Outfit" } else { "Segoe UI" };
    let (title_tex, title_layout) = cx
        .text_quad("title", "PrismHub", title_font, font_px, 200, -0.012)
        .ok_or("sem texto")?;
    let shots = [0.45, 1.0, 1.25, 1.6, 2.75, 3.3, 3.85, 4.4, 5.2, 6.4];
    for (i, secs) in shots.iter().enumerate() {
        let mut hero = HeroIntro::new();
        let mut t = 0.0;
        while t < *secs {
            hero.update(1.0 / 60.0);
            t += 1.0 / 60.0;
        }
        let frame = hero.frame((W, H), [title_layout.width, title_layout.height]);
        cx.canvas.begin(W, H);
        hero.draw(&mut cx.canvas, &assets, 10, (W, H), &frame);
        // "PrismHub": máscara do texto com o degradê de revelação (aproximado em dois tons).
        let tl = frame.title;
        if tl.opacity > 0.0 {
            let (qw, qh) = (
                title_layout.quad_width * tl.scale,
                title_layout.quad_height * tl.scale,
            );
            let c = [tl.left + qw * 0.5, tl.top + qh * 0.5];
            let reveal_mid = (tl.reveal_x[0] + tl.reveal_x[1]) * 0.5;
            let tint = if reveal_mid > title_layout.width * 1.05 {
                REVEAL_STOPS[0].1
            } else {
                REVEAL_STOPS[2].1
            };
            let q = QuadInstance::new(c, [qw * 0.5, qh * 0.5], [1.0, 0.0, 0.0, 1.0], 1.0)
                .kind(QuadKind::Mask)
                .color([1.0, 1.0, 1.0, tl.opacity])
                .gradient(
                    GradientKind::Linear,
                    [tint[0], tint[1], tint[2], tl.opacity],
                    [1.0, 0.0],
                )
                .uv([0.0, 0.0, title_layout.uv_max[0], title_layout.uv_max[1]]);
            cx.canvas.push(15, BlendKind::Normal, title_tex, q);
        }
        if frame.tagline.opacity > 0.0 {
            let (quote, who) = PHRASES[frame.tagline.current];
            let line = format!("\u{201C}{quote}\u{201D}");
            if let Some((id, l)) = cx.text_quad("quote", &line, title_font, font_px * 0.3, 300, 0.0)
            {
                let q = QuadInstance::new(
                    frame.tagline.center,
                    [l.quad_width * 0.5, l.quad_height * 0.5],
                    [1.0, 0.0, 0.0, 1.0],
                    1.0,
                )
                .kind(QuadKind::Mask)
                .color([1.0, 1.0, 1.0, 0.9 * frame.tagline.opacity])
                .uv([0.0, 0.0, l.uv_max[0], l.uv_max[1]]);
                cx.canvas.push(15, BlendKind::Normal, id, q);
            }
            if let Some((id, l)) = cx.text_quad(
                "who",
                &format!("\u{2014} {who}"),
                "Segoe UI",
                font_px * 0.2,
                500,
                0.16,
            ) {
                let c = [
                    frame.tagline.center[0],
                    frame.tagline.center[1] + font_px * 0.5,
                ];
                let q = QuadInstance::new(
                    c,
                    [l.quad_width * 0.5, l.quad_height * 0.5],
                    [1.0, 0.0, 0.0, 1.0],
                    1.0,
                )
                .kind(QuadKind::Mask)
                .color([1.0, 1.0, 1.0, 0.6 * frame.tagline.opacity])
                .uv([0.0, 0.0, l.uv_max[0], l.uv_max[1]]);
                cx.canvas.push(15, BlendKind::Normal, id, q);
            }
        }
        if frame.cta.opacity > 0.0 {
            let c = frame.cta.center;
            let pill = QuadInstance::new(c, [190.0, 34.0], [1.0, 0.0, 0.0, 1.0], 1.0)
                .radius(34.0)
                .color([1.0, 1.0, 1.0, frame.cta.opacity]);
            cx.canvas.push(
                15,
                BlendKind::Normal,
                prism_engine::compositor::TextureId::WHITE,
                pill,
            );
            if let Some((id, l)) =
                cx.text_quad("cta", "Entrar no PrismHub", title_font, 26.0, 700, 0.0)
            {
                let q = QuadInstance::new(
                    c,
                    [l.quad_width * 0.5, l.quad_height * 0.5],
                    [1.0, 0.0, 0.0, 1.0],
                    1.0,
                )
                .kind(QuadKind::Mask)
                .color([0.0, 0.0, 0.0, frame.cta.opacity])
                .uv([0.0, 0.0, l.uv_max[0], l.uv_max[1]]);
                cx.canvas.push(16, BlendKind::Normal, id, q);
            }
        }
        cx.save(&format!("{out}/hero-{i:02}-{secs:.2}s.png"))?;
    }

    // ── Gato isolado, nos instantes do protótipo (para comparar lado a lado) ──
    let shots: &[(&str, CatMode, f32)] = &[
        ("load-a", CatMode::Loading, 0.5),
        ("load-b-piscadela", CatMode::Loading, 1.73),
        ("load-c-olhando", CatMode::Loading, 2.2),
        ("guide-a", CatMode::Guide, 0.3),
        ("guide-b-piscada", CatMode::Guide, 1.76),
    ];
    for (name, mode, secs) in shots {
        let mut cat = Cat::new(*mode);
        let mut t = 0.0;
        while t < *secs {
            cat.update(1.0 / 120.0);
            t += 1.0 / 120.0;
        }
        // Mesma escala do recorte do protótipo: 6 px por unidade, gato no centro.
        let place = CatPlacement::centered([W as f32 * 0.5, H as f32 * 0.5], 600.0);
        cx.canvas.begin(W, H);
        assets.draw(&mut cx.canvas, 10, place, &cat.pose());
        if *mode == CatMode::Loading {
            draw_loading_grid(
                &mut cx.canvas,
                10,
                [W as f32 * 0.5, H as f32 * 0.93],
                80.0,
                *secs,
                false,
            );
        }
        cx.save(&format!("{out}/{name}.png"))?;
    }
    assets.release(&mut cx.compositor);
    Ok(())
}
