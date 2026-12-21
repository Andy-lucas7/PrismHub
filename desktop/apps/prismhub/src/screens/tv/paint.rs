//! Pincel do modo tela: desenha em coordenadas do design (1920×1080) e converte para pixels.
//!
//! Cores em RGBA "reto" (o shader pré-multiplica). Vidro = GlassRenderer do motor sobre a arte de
//! fundo, como o `.glass` do canvas (`blur(28px) saturate(1.5)`, `rgba(28,28,34,.42)`, borda
//! `rgba(255,255,255,.14)`).

use std::collections::HashMap;
use std::path::Path;

use prism_engine::compositor::{
    BlendKind, Canvas, Compositor2D, GradientKind, QuadInstance, QuadKind, TextureId,
};
use prism_engine::glass::{hash_str, GlassBackdrop, GlassDraw, GlassLayer, GlassMode, GlassParams};
use prism_engine::images::ImageCache;
use prism_engine::text::{TextAlignment, TextSpec, TextSystem};

const IDENTITY: [f32; 4] = [1.0, 0.0, 0.0, 1.0];

/// Fontes do canvas, embutidas no executável (ver `app::register_fonts`).
pub const HEAD_FONT: &str = "Outfit";
pub const BODY_FONT: &str = "Inter";
/// Símbolos (▶ ▾ ★ ⋯ ✕ ○ △ □ ⌂) que a Segoe UI não tem.
pub const SYMBOL_FONT: &str = "Segoe UI Symbol";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Start,
    Center,
    End,
}

/// Retângulo em unidades de design.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl R {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
    pub fn lerp(a: R, b: R, t: f32) -> R {
        let l = |p: f32, q: f32| p + (q - p) * t;
        R::new(l(a.x, b.x), l(a.y, b.y), l(a.w, b.w), l(a.h, b.h))
    }
}

/// Texturas de texto já associadas ao compositor, por slot.
#[derive(Default)]
pub struct TextBindings {
    map: HashMap<String, (TextureId, u64)>,
}

pub struct Painter<'a> {
    pub canvas: &'a mut Canvas,
    pub compositor: &'a mut Compositor2D,
    pub text: &'a mut TextSystem,
    pub bindings: &'a mut TextBindings,
    pub images: &'a mut ImageCache,
    pub glass: &'a mut GlassLayer,
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    /// Pixels por unidade de design.
    pub k: f32,
    /// Tamanho da janela em unidades de design (largura ≥ 1920 em telas mais largas que 16:9).
    pub w: f32,
    pub h: f32,
    pub viewport: (u32, u32),
}

impl<'a> Painter<'a> {
    fn px(&self, r: R) -> ([f32; 2], [f32; 2]) {
        let k = self.k;
        ([(r.x + r.w * 0.5) * k, (r.y + r.h * 0.5) * k], [r.w * 0.5 * k, r.h * 0.5 * k])
    }

    pub fn push(&mut self, z: u32, tex: TextureId, q: QuadInstance) {
        self.canvas.push(z, BlendKind::Normal, tex, q);
    }

    pub fn quad(&self, r: R) -> QuadInstance {
        let (c, h) = self.px(r);
        QuadInstance::new(c, h, IDENTITY, 1.0)
    }

    pub fn rect(&mut self, z: u32, r: R, radius: f32, color: [f32; 4]) {
        let q = self.quad(r).radius(radius * self.k).color(color);
        self.push(z, TextureId::WHITE, q);
    }

    /// Gradiente linear de `a` para `b` ao longo de `dir` (ex.: [1,0] = da esquerda para a direita).
    pub fn gradient(&mut self, z: u32, r: R, radius: f32, a: [f32; 4], b: [f32; 4], dir: [f32; 2]) {
        let q = self.quad(r).radius(radius * self.k).color(a).gradient(GradientKind::Linear, b, dir);
        self.push(z, TextureId::WHITE, q);
    }

    pub fn radial(&mut self, z: u32, r: R, a: [f32; 4], b: [f32; 4]) {
        let q = self.quad(r).color(a).gradient(GradientKind::Radial, b, [1.0, 0.0]);
        self.push(z, TextureId::WHITE, q);
    }

    /// Só a borda (preenchimento transparente).
    pub fn stroke(&mut self, z: u32, r: R, radius: f32, width: f32, color: [f32; 4]) {
        let q = self.quad(r).radius(radius * self.k).color([0.0; 4]).border(width * self.k, color);
        self.push(z, TextureId::WHITE, q);
    }

    pub fn shadow(&mut self, z: u32, r: R, radius: f32, blur: f32, color: [f32; 4]) {
        let q = self.quad(r).radius(radius * self.k).color(color).shadow(blur * self.k);
        self.push(z, TextureId::WHITE, q);
    }

    fn uv_cover(img: (f32, f32), box_: (f32, f32), focus: (f32, f32)) -> [f32; 4] {
        let (iw, ih) = (img.0.max(1.0), img.1.max(1.0));
        let ia = iw / ih;
        let ba = box_.0.max(1e-3) / box_.1.max(1e-3);
        if ia > ba {
            let u = ba / ia;
            let x0 = (1.0 - u) * focus.0;
            [x0, 0.0, x0 + u, 1.0]
        } else {
            let v = ia / ba;
            let y0 = (1.0 - v) * focus.1;
            [0.0, y0, 1.0, y0 + v]
        }
    }

    /// Imagem cobrindo `r` (`object-fit: cover`, `object-position` = `focus`). `false` se ainda não carregou.
    #[allow(clippy::too_many_arguments)]
    pub fn image_cover(&mut self, z: u32, path: &Path, r: R, radius: f32, opacity: f32, focus: (f32, f32), clip: Option<(R, f32)>) -> bool {
        let Some(img) = self.images.get(path, self.viewport, self.compositor, self.device, self.queue) else {
            return false;
        };
        // Fundo de tela cheia com arte pequena ou quadrada (só o ícone do exe): em vez de esticar
        // e pixelar, fica uma base escura com o ícone em tamanho moderado.
        let ratio = img.w as f32 / (img.h.max(1) as f32);
        if r.w > 1200.0 && r.h > 600.0 && clip.is_none() && (img.w < 800 || ratio < 1.3) {
            let (tid, iw, ih) = (img.id, img.w as f32, img.h as f32);
            // Arte pequena ou vertical: o fundo é a própria arte desfocada (cobrindo a tela) e a
            // imagem nítida fica num cartão no lado direito, sem esticar nem pixelar.
            self.glass(z, r, radius, Some(path), [0.0, 0.0, 0.0, 0.25], opacity, false);
            let h = r.h * 0.36;
            let w = (h * (iw / ih.max(1.0))).clamp(h * 0.6, h * 1.5);
            let ir = R::new(r.x + r.w * 0.72 - w * 0.5, r.y + r.h * 0.56 - h * 0.5, w, h);
            let q = self.quad(ir).kind(QuadKind::Texture).uv([0.0, 0.0, 1.0, 1.0]).radius(h * 0.07 * self.k).color([1.0, 1.0, 1.0, opacity]);
            self.push(z + 1, tid, q);
            return true;
        }
        let uv = Self::uv_cover((img.w as f32, img.h as f32), (r.w, r.h), focus);
        let mut q = self.quad(r).kind(QuadKind::Texture).uv(uv).radius(radius * self.k).color([1.0, 1.0, 1.0, opacity]);
        if let Some((c, cr)) = clip {
            let (cc, ch) = self.px(c);
            q = q.clip(cc, ch, cr * self.k);
        }
        self.push(z, img.id, q);
        true
    }

    /// Imagem inteira dentro de `max` (`object-fit: contain`), ancorada embaixo à esquerda.
    /// Devolve o retângulo ocupado.
    pub fn image_contain_lb(&mut self, z: u32, path: &Path, max: R, opacity: f32) -> Option<R> {
        let img = self.images.get(path, self.viewport, self.compositor, self.device, self.queue)?;
        let (iw, ih) = (img.w as f32, img.h as f32);
        let s = (max.w / iw).min(max.h / ih);
        let r = R::new(max.x, max.y + max.h - ih * s, iw * s, ih * s);
        let q = self.quad(r).kind(QuadKind::Texture).uv([0.0, 0.0, 1.0, 1.0]).color([1.0, 1.0, 1.0, opacity]);
        self.push(z, img.id, q);
        Some(r)
    }

    /// Imagem inteira dentro de `max` (contain), ancorada embaixo e centrada na horizontal
    /// (o `BottomCenter` da logo do card da Grade no Android). Devolve o retângulo ocupado.
    pub fn image_contain_bc(&mut self, z: u32, path: &Path, max: R, opacity: f32) -> Option<R> {
        let img = self.images.get(path, self.viewport, self.compositor, self.device, self.queue)?;
        let (iw, ih) = (img.w as f32, img.h as f32);
        let s = (max.w / iw).min(max.h / ih);
        let (w, h) = (iw * s, ih * s);
        let r = R::new(max.x + (max.w - w) * 0.5, max.y + max.h - h, w, h);
        let q = self.quad(r).kind(QuadKind::Texture).uv([0.0, 0.0, 1.0, 1.0]).color([1.0, 1.0, 1.0, opacity]);
        self.push(z, img.id, q);
        Some(r)
    }

    /// Vidro (GlassRenderer: só o blur Dual Kawase, sem efeitos de lente) sobre o fundo
    /// `backdrop`, que cobre a tela inteira, + véu de tinta e borda clara como o `.glass` do canvas.
    /// Sem fundo carregado, cai numa placa de tinta sólida.
    #[allow(clippy::too_many_arguments)]
    pub fn glass(&mut self, z: u32, r: R, radius: f32, backdrop: Option<&Path>, tint: [f32; 4], opacity: f32, focused: bool) {
        if opacity <= 0.001 {
            return;
        }
        let k = self.k;
        let mut drew = false;
        if let Some(path) = backdrop {
            if let Some(img) = self.images.get(path, self.viewport, self.compositor, self.device, self.queue) {
                let (iw, ih) = (img.w as f32, img.h as f32);
                let uv = Self::uv_cover((iw, ih), (self.w, self.h), (0.5, 0.5));
                // texels da fonte por px de tela
                let src_per_px = ((uv[2] - uv[0]) * iw) / self.viewport.0.max(1) as f32;
                let (center, half) = self.px(r);
                let draw = GlassDraw {
                    mode: GlassMode::Plate,
                    backdrop: GlassBackdrop {
                        texture: img.id,
                        size: (img.w, img.h),
                        uv_rect: uv,
                        src_per_screen_px: src_per_px,
                        content_hash: hash_str(&path.to_string_lossy()),
                        live: false,
                        opaque: true,
                    },
                    params: GlassParams {
                        blur_px: 28.0 * k,
                        // Regra do app: só blur real, tinta e borda plana. Sem refração, dispersão,
                        // especular ou luz de canto imitando vidro.
                        refraction_px: 0.0,
                        bevel_px: 0.0,
                        radius_px: radius * k,
                        chroma_px: 0.0,
                        // O fundo da tela está escurecido pelos gradientes; o vidro, que refrata a
                        // arte crua, escurece junto para não "acender" sobre ela.
                        frost: (tint[3] * 1.25).min(0.9),
                        brightness: 0.62,
                        tint: [tint[0], tint[1], tint[2]],
                        noise: 0.0,
                        specular: 0.0,
                        border: 0.0,
                        saturation: 1.5,
                        opacity,
                        ..GlassParams::default()
                    },
                    center,
                    half,
                    basis: IDENTITY,
                    glyph: None,
                };
                let id = self.glass.push(draw);
                self.canvas.push_marker(z, id);
                drew = true;
            }
        }
        if !drew {
            let q = self.quad(r).radius(radius * k).color([tint[0], tint[1], tint[2], (tint[3] + 0.25).min(0.92) * opacity]);
            self.push(z, TextureId::WHITE, q);
        }
        let border = if focused { [1.0, 1.0, 1.0, 0.9 * opacity] } else { [1.0, 1.0, 1.0, 0.14 * opacity] };
        let bw = if focused { 2.0 } else { 1.0 };
        let q = self.quad(r).radius(radius * k).color([0.0; 4]).border(bw * k, border);
        self.push(z, TextureId::WHITE, q);
    }

    /// Tamanho (largura, altura) que `text` ocuparia, sem desenhar (o layout fica em cache,
    /// então o `text` seguinte com os mesmos parâmetros não refaz nada).
    #[allow(clippy::too_many_arguments)]
    pub fn measure(&mut self, slot: &str, s: &str, font: &str, size: f32, weight: u16, anchor: Anchor, max_w: f32) -> (f32, f32) {
        if s.is_empty() {
            return (0.0, 0.0);
        }
        let k = self.k;
        let layout = self.text.update(self.device, slot, &Self::spec(s, font, size * k, weight, anchor, max_w * k));
        if layout.empty {
            (0.0, 0.0)
        } else {
            (layout.width / k, layout.height / k)
        }
    }

    fn spec<'t>(s: &'t str, font: &'t str, size_px: f32, weight: u16, anchor: Anchor, max_width_px: f32) -> TextSpec<'t> {
        TextSpec {
            text: s,
            font_id: font,
            size_px,
            weight,
            line_spacing: 0.0,
            letter_spacing_em: 0.0,
            align: match anchor {
                Anchor::Start => TextAlignment::Start,
                Anchor::Center => TextAlignment::Center,
                Anchor::End => TextAlignment::End,
            },
            max_width_px,
            stretch: 1.0,
            stem_compensation: 0.0,
        }
    }

    /// Texto em px (sem a escala do design), para quem desenha o quad por conta própria (ex.: o
    /// título da entrada com degradê). Devolve a textura e o layout.
    #[allow(clippy::too_many_arguments)]
    pub fn text_px(&mut self, slot: &str, s: &str, font: &str, size_px: f32, weight: u16, spacing_em: f32) -> Option<(TextureId, prism_engine::text::TextLayout)> {
        if s.is_empty() {
            return None;
        }
        let mut spec = Self::spec(s, font, size_px, weight, Anchor::Center, 0.0);
        spec.letter_spacing_em = spacing_em;
        let layout = self.text.update(self.device, slot, &spec);
        self.text.flush(self.device, self.queue);
        if layout.empty {
            return None;
        }
        let view = self.text.texture_view(slot)?;
        let id = match self.bindings.map.get(slot).copied() {
            Some((id, gen)) if gen == layout.tex_gen => id,
            existing => {
                let id = self.compositor.bind_view(self.device, existing.map(|(id, _)| id), view);
                self.bindings.map.insert(slot.to_string(), (id, layout.tex_gen));
                id
            }
        };
        Some((id, layout))
    }

    /// Texto numa linha (ou quebrado em `max_w` > 0). `x` é o ponto de ancoragem; `y` o topo.
    /// Devolve (largura, altura) em unidades de design.
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, z: u32, slot: &str, s: &str, font: &str, size: f32, weight: u16, x: f32, y: f32, anchor: Anchor, color: [f32; 4], max_w: f32) -> (f32, f32) {
        if s.is_empty() || color[3] <= 0.001 {
            return (0.0, 0.0);
        }
        let k = self.k;
        let mut spec = Self::spec(s, font, size * k, weight, anchor, max_w * k);
        spec.letter_spacing_em = f32::from_bits(LETTER_EM.load(std::sync::atomic::Ordering::Relaxed));
        let layout = self.text.update(self.device, slot, &spec);
        self.text.flush(self.device, self.queue);
        if layout.empty {
            return (0.0, 0.0);
        }
        let Some(view) = self.text.texture_view(slot) else { return (0.0, 0.0) };
        let id = match self.bindings.map.get(slot).copied() {
            Some((id, gen)) if gen == layout.tex_gen => id,
            existing => {
                let id = self.compositor.bind_view(self.device, existing.map(|(id, _)| id), view);
                self.bindings.map.insert(slot.to_string(), (id, layout.tex_gen));
                id
            }
        };
        let (qw, qh) = (layout.quad_width / k, layout.quad_height / k);
        let left = match anchor {
            Anchor::Start => x,
            Anchor::Center => x - qw * 0.5,
            Anchor::End => x - qw,
        };
        let q = self
            .quad(R::new(left, y, qw, qh))
            .kind(QuadKind::Mask)
            .color(color)
            .uv([0.0, 0.0, layout.uv_max[0], layout.uv_max[1]]);
        self.push(z, id, q);
        (layout.width / k, layout.height / k)
    }
}

/// Branco com alpha.
pub fn white(a: f32) -> [f32; 4] {
    [1.0, 1.0, 1.0, a]
}

/// `#rrggbb` + alpha → RGBA reto.
pub fn rgb(hex: u32, a: f32) -> [f32; 4] {
    let c = |s: u32| ((hex >> s) & 0xFF) as f32 / 255.0;
    [c(16), c(8), c(0), a]
}

/// Espaço extra entre letras (em) do próximo `Painter::text`; 0 = normal. Quem usa volta a 0 depois.
pub static LETTER_EM: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
