//! Pincel: retângulo, gradiente, sombra, imagem, texto e vidro num só lugar.
//!
//! O [`Painter`] empresta o canvas, o texto, as imagens e o vidro do app só durante o quadro.
//! Posições e tamanhos são em **unidades**; `k` diz quantos px tem cada uma (1 = desenhar direto em
//! px; outra escala = desenhar num tamanho de projeto, ex. 1920×1080). As funções `*_xf` recebem
//! centro, meio tamanho e base afim já em px, para cards girados ou escalados.
//!
//! Estado que vale para tudo o que vier depois: `opacity` (some com uma tela inteira), a
//! perspectiva aberta por [`Painter::begin_card`] e, com um segundo canvas em `front`, a divisão
//! entre a cena (`z < front_z`) e o que fica na frente dela.

use std::collections::HashMap;
use std::path::Path;

use crate::compositor::{BlendKind, Canvas, Compositor2D, GradientKind, QuadInstance, QuadKind, TextureId};
use crate::geom::{contain, cover_uv, Rect, IDENTITY};
use crate::glass::{hash_str, GlassBackdrop, GlassDraw, GlassLayer, GlassMode, GlassParams};
use crate::gpu::GpuContext;
use crate::images::{ImageCache, ImageEntry};
use crate::text::{TextAlignment, TextLayout, TextSpec, TextSystem};

/// Textura de cada slot de texto no compositor. Uma por `TextSystem`.
#[derive(Default)]
pub struct TextTextures {
    map: HashMap<String, (TextureId, u64)>,
}

/// Estilo de texto: família, tamanho (unidades), peso e espaço entre letras (em).
#[derive(Clone, Copy, Debug)]
pub struct Font {
    pub family: &'static str,
    pub size: f32,
    pub weight: u16,
    pub letter_em: f32,
}

impl Font {
    pub const fn new(family: &'static str, size: f32, weight: u16) -> Self {
        Self { family, size, weight, letter_em: 0.0 }
    }
    pub const fn caps(mut self, letter_em: f32) -> Self {
        self.letter_em = letter_em;
        self
    }
}

/// Aparência de uma placa de vidro. `blur`, `refraction` e `bevel` em unidades.
#[derive(Clone, Copy, Debug)]
pub struct GlassLook {
    pub blur: f32,
    pub refraction: f32,
    pub bevel: f32,
    /// Véu de tinta (0 = cristal, 1 = opaco).
    pub veil: f32,
    pub tint: [f32; 3],
    pub saturation: f32,
    pub brightness: f32,
    pub specular: f32,
    pub border: f32,
    pub opacity: f32,
}

impl Default for GlassLook {
    /// Só blur: sem lente, tinta, brilho ou borda.
    fn default() -> Self {
        Self {
            blur: 0.0,
            refraction: 0.0,
            bevel: 0.0,
            veil: 0.0,
            tint: [1.0; 3],
            saturation: 1.0,
            brightness: 1.0,
            specular: 0.0,
            border: 0.0,
            opacity: 1.0,
        }
    }
}

impl GlassLook {
    fn params(&self, k: f32, radius_px: f32) -> GlassParams {
        GlassParams {
            blur_px: self.blur * k,
            refraction_px: self.refraction * k,
            bevel_px: self.bevel * k,
            radius_px,
            frost: self.veil,
            tint: self.tint,
            specular: self.specular,
            border: self.border,
            brightness: self.brightness,
            saturation: self.saturation,
            opacity: self.opacity,
            ..GlassParams::default()
        }
    }
}

/// O que o app guarda entre quadros e empresta ao pincel.
pub struct Tools<'a> {
    pub gpu: &'a GpuContext,
    pub compositor: &'a mut Compositor2D,
    pub text: &'a mut TextSystem,
    pub text_tex: &'a mut TextTextures,
    pub images: &'a mut ImageCache,
    pub glass: &'a mut GlassLayer,
}

pub struct Painter<'a> {
    pub canvas: &'a mut Canvas,
    /// Segundo canvas: recebe o que tiver `z >= front_z`.
    pub front: Option<&'a mut Canvas>,
    pub front_z: u32,
    pub compositor: &'a mut Compositor2D,
    pub text: &'a mut TextSystem,
    pub text_tex: &'a mut TextTextures,
    pub images: &'a mut ImageCache,
    pub glass: &'a mut GlassLayer,
    /// Fundo que o vidro de `canvas` borra. `None` = sem vidro.
    pub backdrop: Option<GlassBackdrop>,
    /// Fundo que o vidro de `front` borra (normalmente a cena já composta).
    pub front_backdrop: Option<GlassBackdrop>,
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    /// Tamanho do alvo em px.
    pub viewport: (u32, u32),
    /// Px por unidade.
    pub k: f32,
    /// Multiplica a opacidade de todo quad.
    pub opacity: f32,
    /// Não enfileira quads de cor invisível.
    pub skip_hidden: bool,
    /// Perspectiva do card atual: profundidade por px de tela e pivô.
    pub persp: Option<([f32; 2], [f32; 2])>,
}

impl<'a> Painter<'a> {
    /// Pincel de `canvas`, num alvo de `viewport` px, com `k` px por unidade. Vidro só aparece
    /// depois de dizer o que ele borra em `backdrop`.
    pub fn new(canvas: &'a mut Canvas, tools: Tools<'a>, viewport: (u32, u32), k: f32) -> Self {
        Self {
            canvas,
            front: None,
            front_z: u32::MAX,
            compositor: tools.compositor,
            text: tools.text,
            text_tex: tools.text_tex,
            images: tools.images,
            glass: tools.glass,
            backdrop: None,
            front_backdrop: None,
            device: tools.gpu.device(),
            queue: tools.gpu.queue(),
            viewport,
            k,
            opacity: 1.0,
            skip_hidden: false,
            persp: None,
        }
    }

    /// Divide o desenho: `z >= front_z` vai para `front`, cujo vidro borra `backdrop` (a cena
    /// deste quadro).
    pub fn with_front(mut self, front: &'a mut Canvas, front_z: u32, backdrop: Option<GlassBackdrop>) -> Self {
        self.front = Some(front);
        self.front_z = front_z;
        self.front_backdrop = backdrop;
        self
    }
}

impl Painter<'_> {
    pub fn set_opacity(&mut self, opacity: f32) {
        self.opacity = opacity.clamp(0.0, 1.0);
    }

    /// Tamanho do alvo em unidades.
    pub fn size(&self) -> (f32, f32) {
        (self.viewport.0 as f32 / self.k, self.viewport.1 as f32 / self.k)
    }

    // ───────────────────────── Quads ─────────────────────────

    /// Enfileira um quad (já em px) no canvas do seu Z, com a opacidade e a perspectiva atuais.
    pub fn push(&mut self, z: u32, tex: TextureId, mut q: QuadInstance) {
        if self.opacity != 1.0 {
            q.color[3] *= self.opacity;
            q.color2[3] *= self.opacity;
            q.border[3] *= self.opacity;
        }
        if let Some((kv, pivot)) = self.persp {
            let b = q.basis; // [m00, m10, m01, m11]
            let det = b[0] * b[3] - b[2] * b[1];
            if det.abs() > 1e-6 {
                let d = [q.center_half[0] - pivot[0], q.center_half[1] - pivot[1]];
                let off = [(b[3] * d[0] - b[2] * d[1]) / det, (-b[1] * d[0] + b[0] * d[1]) / det];
                let kq = [kv[0] * b[0] + kv[1] * b[1], kv[0] * b[2] + kv[1] * b[3]];
                q = q.perspective(kq, off);
            }
        }
        self.canvas_at(z).push(z, BlendKind::Normal, tex, q);
    }

    /// Canvas que recebe o que for desenhado em `z`.
    pub fn canvas_at(&mut self, z: u32) -> &mut Canvas {
        match self.front.as_deref_mut() {
            Some(front) if z >= self.front_z => front,
            _ => self.canvas,
        }
    }

    /// Quad de `r` em px, sem cor: complete com os métodos de `QuadInstance` e enfileire com `push`.
    pub fn shape(&self, r: Rect) -> QuadInstance {
        let k = self.k;
        let c = [(r.x + r.w * 0.5) * k, (r.y + r.h * 0.5) * k];
        QuadInstance::new(c, [r.w * 0.5 * k, r.h * 0.5 * k], IDENTITY, 1.0)
    }

    fn hidden(&self, color: [f32; 4]) -> bool {
        self.skip_hidden && color[3] <= 0.001
    }

    /// Abre um card girado `angle` rad em Y (como `rotateY` do CSS: positivo afasta a borda
    /// direita), com escala `sc` e base `xf` já com o cosseno. Câmera a `dist` px. Tudo o que for
    /// desenhado até `end_card` entra no mesmo plano em perspectiva.
    pub fn begin_card(&mut self, center: [f32; 2], xf: [f32; 4], sc: f32, angle: f32, dist: f32) {
        let det = xf[0] * xf[3] - xf[2] * xf[1];
        if angle.abs() < 1e-4 || det.abs() < 1e-6 {
            self.persp = None;
            return;
        }
        // Profundidade por px local do card = sc·sen(θ)/dist; vira por px de tela com a inversa.
        let kc = sc * angle.sin() / dist.max(1.0);
        let row0 = [xf[3] / det, -xf[2] / det];
        self.persp = Some(([kc * row0[0], kc * row0[1]], center));
    }

    pub fn end_card(&mut self) {
        self.persp = None;
    }

    // ───────────────────────── Formas ─────────────────────────

    pub fn rect(&mut self, z: u32, r: Rect, radius: f32, color: [f32; 4]) {
        if self.hidden(color) {
            return;
        }
        let q = self.shape(r).radius(radius * self.k).color(color);
        self.push(z, TextureId::WHITE, q);
    }

    /// Retângulo girado em torno do centro (`angle` em rad).
    pub fn rect_rot(&mut self, z: u32, r: Rect, radius: f32, color: [f32; 4], angle: f32) {
        if self.hidden(color) {
            return;
        }
        let mut q = self.shape(r).radius(radius * self.k).color(color);
        q.basis = crate::geom::basis(1.0, 1.0, angle);
        self.push(z, TextureId::WHITE, q);
    }

    /// Só o contorno. Também é o anel de foco.
    pub fn stroke(&mut self, z: u32, r: Rect, radius: f32, width: f32, color: [f32; 4]) {
        if self.hidden(color) {
            return;
        }
        let q = self.shape(r).radius(radius * self.k).color([0.0; 4]).border(width * self.k, color);
        self.push(z, TextureId::WHITE, q);
    }

    /// Preenchimento e contorno.
    pub fn panel(&mut self, z: u32, r: Rect, radius: f32, fill: [f32; 4], width: f32, border: [f32; 4]) {
        let q = self.shape(r).radius(radius * self.k).color(fill).border(width * self.k, border);
        self.push(z, TextureId::WHITE, q);
    }

    /// Gradiente linear de `a` para `b` ao longo de `dir` (`[1, 0]` = da esquerda para a direita).
    pub fn gradient(&mut self, z: u32, r: Rect, radius: f32, a: [f32; 4], b: [f32; 4], dir: [f32; 2]) {
        let q = self.shape(r).radius(radius * self.k).color(a).gradient(GradientKind::Linear, b, dir);
        self.push(z, TextureId::WHITE, q);
    }

    /// Gradiente do centro (`a`) para as pontas (`b`).
    pub fn radial(&mut self, z: u32, r: Rect, radius: f32, a: [f32; 4], b: [f32; 4]) {
        let q = self.shape(r).radius(radius * self.k).color(a).gradient(GradientKind::Radial, b, [1.0, 0.0]);
        self.push(z, TextureId::WHITE, q);
    }

    /// Sombra suave sob `r`, deslocada `dy` para baixo.
    pub fn shadow(&mut self, z: u32, r: Rect, radius: f32, blur: f32, dy: f32, color: [f32; 4]) {
        if self.hidden(color) {
            return;
        }
        let r = Rect::new(r.x, r.y + dy, r.w, r.h);
        let q = self.shape(r).radius(radius * self.k).color(color).shadow(blur * self.k);
        self.push(z, TextureId::WHITE, q);
    }

    pub fn rect_xf(&mut self, z: u32, center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, color: [f32; 4]) {
        let q = QuadInstance::new(center, half, xf, 1.0).radius(radius).color(color);
        self.push(z, TextureId::WHITE, q);
    }

    /// Contorno de um card transformado; `outset` afasta o anel, em px de tela.
    #[allow(clippy::too_many_arguments)]
    pub fn stroke_xf(&mut self, z: u32, center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, width: f32, outset: f32, color: [f32; 4]) {
        if self.hidden(color) {
            return;
        }
        let kx = xf[0].hypot(xf[1]).max(1e-3);
        let ky = xf[2].hypot(xf[3]).max(1e-3);
        let q = QuadInstance::new(center, [half[0] + outset / kx, half[1] + outset / ky], xf, ky)
            .radius(radius / ky)
            .color([0.0; 4])
            .border(width / ky, color);
        self.push(z, TextureId::WHITE, q);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn gradient_xf(&mut self, z: u32, center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, kind: GradientKind, a: [f32; 4], b: [f32; 4], dir: [f32; 2]) {
        let q = QuadInstance::new(center, half, xf, 1.0).radius(radius).color(a).gradient(kind, b, dir);
        self.push(z, TextureId::WHITE, q);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn shadow_xf(&mut self, z: u32, center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, blur: f32, color: [f32; 4]) {
        if self.hidden(color) {
            return;
        }
        let q = QuadInstance::new(center, half, xf, 1.0).radius(radius).color(color).shadow(blur);
        self.push(z, TextureId::WHITE, q);
    }

    // ───────────────────────── Imagens ─────────────────────────

    /// Imagem carregada, ou `None` enquanto decodifica (ou se falhou).
    pub fn image(&mut self, path: &Path) -> Option<ImageEntry> {
        self.images.get(path, self.viewport, self.compositor, self.device, self.queue)
    }

    /// Textura em `r` com o recorte `uv` e a tinta `tint`.
    pub fn texture(&mut self, z: u32, id: TextureId, r: Rect, uv: [f32; 4], radius: f32, tint: [f32; 4]) {
        let q = self.shape(r).kind(QuadKind::Texture).uv(uv).radius(radius * self.k).color(tint);
        self.push(z, id, q);
    }

    /// Imagem cobrindo `r`, cortada ao centro. `false` se ainda não está pronta (nada é desenhado).
    pub fn image_cover(&mut self, z: u32, path: &Path, r: Rect, radius: f32, tint: [f32; 4]) -> bool {
        let Some(img) = self.image(path) else { return false };
        let uv = cover_uv((img.w as f32, img.h as f32), (r.w, r.h), (0.5, 0.5));
        self.texture(z, img.id, r, uv, radius, tint);
        true
    }

    /// Imagem inteira dentro de `area`, sem cortar nem esticar (logos). `align` como em
    /// [`contain`](crate::geom::contain). Devolve o retângulo ocupado.
    pub fn image_contain(&mut self, z: u32, path: &Path, area: Rect, align: [f32; 2], tint: [f32; 4]) -> Option<Rect> {
        let img = self.image(path)?;
        let r = contain((img.w as f32, img.h as f32), area, align);
        self.texture(z, img.id, r, [0.0, 0.0, 1.0, 1.0], 0.0, tint);
        Some(r)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn image_cover_xf(&mut self, z: u32, path: &Path, center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, tint: [f32; 4]) -> bool {
        let Some(img) = self.image(path) else { return false };
        let uv = cover_uv((img.w as f32, img.h as f32), (half[0] * 2.0, half[1] * 2.0), (0.5, 0.5));
        let q = QuadInstance::new(center, half, xf, 1.0).kind(QuadKind::Texture).uv(uv).radius(radius).color(tint);
        self.push(z, img.id, q);
        true
    }

    /// Imagem inteira numa caixa local `box_half` centrada em `center`. Devolve o meio tamanho usado.
    pub fn image_contain_xf(&mut self, z: u32, path: &Path, center: [f32; 2], box_half: [f32; 2], xf: [f32; 4], tint: [f32; 4]) -> Option<[f32; 2]> {
        let img = self.image(path)?;
        let (iw, ih) = (img.w.max(1) as f32, img.h.max(1) as f32);
        let k = (box_half[0] / iw).min(box_half[1] / ih);
        let half = [iw * k, ih * k];
        let q = QuadInstance::new(center, half, xf, 1.0).kind(QuadKind::Texture).color(tint);
        self.push(z, img.id, q);
        Some(half)
    }

    /// Imagem inteira encostada no canto de baixo à esquerda do card (`center`/`half`, base `xf`),
    /// numa caixa `box_wh` com recuo `pad` (x, baixo).
    #[allow(clippy::too_many_arguments)]
    pub fn image_contain_lb_xf(&mut self, z: u32, path: &Path, center: [f32; 2], half: [f32; 2], xf: [f32; 4], box_wh: [f32; 2], pad: [f32; 2], tint: [f32; 4]) -> bool {
        let Some(img) = self.image(path) else { return false };
        let (iw, ih) = (img.w.max(1) as f32, img.h.max(1) as f32);
        let k = (box_wh[0] / iw).min(box_wh[1] / ih);
        let hs = [iw * k * 0.5, ih * k * 0.5];
        let local = [-half[0] + pad[0] + hs[0], half[1] - pad[1] - hs[1]];
        let c = [center[0] + xf[0] * local[0] + xf[2] * local[1], center[1] + xf[1] * local[0] + xf[3] * local[1]];
        let q = QuadInstance::new(c, hs, xf, 1.0).kind(QuadKind::Texture).color(tint);
        self.push(z, img.id, q);
        true
    }

    // ───────────────────────── Texto ─────────────────────────

    /// Faz o layout do slot (em cache enquanto nada muda) e devolve as medidas em **px**. Cada
    /// rótulo na tela precisa de um slot próprio: o slot guarda a textura do texto.
    pub fn layout(&mut self, slot: &str, text: &str, font: Font, max_w: f32, align: TextAlignment) -> TextLayout {
        self.text.update(
            self.device,
            slot,
            &TextSpec {
                text,
                font_id: font.family,
                size_px: font.size * self.k,
                weight: font.weight,
                line_spacing: 0.0,
                letter_spacing_em: font.letter_em,
                align,
                max_width_px: max_w * self.k,
                stretch: 1.0,
                stem_compensation: 0.0,
            },
        )
    }

    /// Textura do slot no compositor. O conteúdo é rasterizado no `TextSystem::flush` do quadro.
    pub fn text_texture(&mut self, slot: &str, layout: &TextLayout) -> Option<TextureId> {
        if layout.empty {
            return None;
        }
        let view = self.text.texture_view(slot)?;
        match self.text_tex.map.get(slot).copied() {
            Some((id, gen)) if gen == layout.tex_gen => Some(id),
            existing => {
                let id = self.compositor.bind_view(self.device, existing.map(|(id, _)| id), view);
                self.text_tex.map.insert(slot.to_string(), (id, layout.tex_gen));
                Some(id)
            }
        }
    }

    /// Desenha um slot já medido com o centro em `center` (px) e a base `xf`.
    pub fn text_quad(&mut self, z: u32, slot: &str, layout: &TextLayout, center: [f32; 2], xf: [f32; 4], color: [f32; 4]) {
        let Some(id) = self.text_texture(slot, layout) else { return };
        let half = [layout.quad_width * 0.5, layout.quad_height * 0.5];
        let q = QuadInstance::new(center, half, xf, 1.0)
            .kind(QuadKind::Mask)
            .color(color)
            .uv([0.0, 0.0, layout.uv_max[0], layout.uv_max[1]]);
        self.push(z, id, q);
    }

    /// Tamanho (largura, altura) do texto em unidades, sem desenhar.
    pub fn measure(&mut self, slot: &str, text: &str, font: Font, max_w: f32) -> (f32, f32) {
        let l = self.layout(slot, text, font, max_w, TextAlignment::Start);
        (l.width / self.k, l.height / self.k)
    }

    /// Texto com o canto superior esquerdo em `pos`. Devolve (largura, altura) da caixa.
    pub fn text(&mut self, z: u32, slot: &str, text: &str, font: Font, pos: [f32; 2], color: [f32; 4]) -> (f32, f32) {
        self.text_wrapped(z, slot, text, font, 0.0, pos, color)
    }

    /// Como `text`, com quebra de linha em `max_w` (0 = uma linha).
    #[allow(clippy::too_many_arguments)]
    pub fn text_wrapped(&mut self, z: u32, slot: &str, text: &str, font: Font, max_w: f32, pos: [f32; 2], color: [f32; 4]) -> (f32, f32) {
        let l = self.layout(slot, text, font, max_w, TextAlignment::Start);
        let k = self.k;
        if !l.empty && color[3] > 0.001 {
            self.text_quad(z, slot, &l, [pos[0] * k + l.quad_width * 0.5, pos[1] * k + l.quad_height * 0.5], IDENTITY, color);
        }
        (l.width / k, l.height / k)
    }

    /// Texto numa linha com a caixa centrada em `center`.
    pub fn text_centered(&mut self, z: u32, slot: &str, text: &str, font: Font, center: [f32; 2], color: [f32; 4]) -> (f32, f32) {
        let (w, h) = self.measure(slot, text, font, 0.0);
        self.text(z, slot, text, font, [center[0] - w * 0.5, center[1] - h * 0.5], color)
    }

    /// Texto numa linha, cortado com reticências para caber em `max_w`.
    #[allow(clippy::too_many_arguments)]
    pub fn text_ellipsis(&mut self, z: u32, slot: &str, text: &str, font: Font, max_w: f32, pos: [f32; 2], color: [f32; 4]) -> (f32, f32) {
        let (w, _) = self.measure(slot, text, font, 0.0);
        let count = text.chars().count();
        if w <= max_w || count < 4 {
            return self.text(z, slot, text, font, pos, color);
        }
        // Corta por proporção de uma vez (evita medir dezenas de vezes por quadro).
        let keep = (count as f32 * (max_w / w.max(1.0)) * 0.95) as usize;
        let short: String = text.chars().take(keep.saturating_sub(1).max(1)).collect::<String>().trim_end().to_string() + "…";
        self.text(z, slot, &short, font, pos, color)
    }

    /// Texto transformado, com o centro em `center` (px) e quebra em `max_w` (0 = uma linha).
    #[allow(clippy::too_many_arguments)]
    pub fn text_xf(&mut self, z: u32, slot: &str, text: &str, font: Font, max_w: f32, center: [f32; 2], xf: [f32; 4], color: [f32; 4]) -> (f32, f32) {
        let l = self.layout(slot, text, font, max_w, TextAlignment::Start);
        if !l.empty && color[3] > 0.001 {
            self.text_quad(z, slot, &l, center, xf, color);
        }
        (l.width / self.k, l.height / self.k)
    }

    // ───────────────────────── Vidro ─────────────────────────

    /// Fundo de vidro a partir de uma imagem cobrindo a tela inteira. `None` enquanto decodifica.
    pub fn image_backdrop(&mut self, path: &Path) -> Option<GlassBackdrop> {
        let img = self.image(path)?;
        let (iw, ih) = (img.w.max(1) as f32, img.h.max(1) as f32);
        let (vw, vh) = (self.viewport.0.max(1) as f32, self.viewport.1.max(1) as f32);
        Some(GlassBackdrop {
            texture: img.id,
            size: (img.w, img.h),
            uv_rect: cover_uv((iw, ih), (vw, vh), (0.5, 0.5)),
            src_per_screen_px: 1.0 / (vw / iw).max(vh / ih).max(1e-4),
            content_hash: hash_str(&path.to_string_lossy()),
            live: false,
            opaque: true,
        })
    }

    /// Fundo que o vidro desenhado em `z` borra.
    pub fn backdrop_at(&self, z: u32) -> Option<GlassBackdrop> {
        if self.front.is_some() && z >= self.front_z {
            self.front_backdrop
        } else {
            self.backdrop
        }
    }

    /// Placa de vidro em `r`. `false` se não há fundo para borrar (nada é desenhado: quem chama
    /// decide o que pôr no lugar).
    pub fn glass_plate(&mut self, z: u32, r: Rect, radius: f32, look: GlassLook) -> bool {
        let Some(backdrop) = self.backdrop_at(z) else { return false };
        self.glass_plate_over(z, r, radius, look, backdrop);
        true
    }

    /// Placa de vidro em `r` sobre um fundo escolhido.
    pub fn glass_plate_over(&mut self, z: u32, r: Rect, radius: f32, look: GlassLook, backdrop: GlassBackdrop) {
        let k = self.k;
        let id = self.glass.push(GlassDraw {
            mode: GlassMode::Plate,
            backdrop,
            params: look.params(k, radius * k),
            center: [(r.x + r.w * 0.5) * k, (r.y + r.h * 0.5) * k],
            half: [r.w * 0.5 * k, r.h * 0.5 * k],
            basis: IDENTITY,
            glyph: None,
        });
        self.canvas_at(z).push_marker(z, id);
    }
}
