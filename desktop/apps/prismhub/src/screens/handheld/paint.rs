//! Pincel do modo portátil: junta compositor 2D, texto, imagens e vidro do prism-engine numa
//! API pequena em px de tela (canto superior esquerdo + tamanho), parecida com o CSS do canvas.

use std::collections::HashMap;
use std::path::Path;

use prism_engine::compositor::{BlendKind, Canvas, Compositor2D, GradientKind, QuadInstance, QuadKind, TextureId};
use prism_engine::glass::{hash_str, GlassBackdrop, GlassDraw, GlassLayer, GlassMode, GlassParams};
use prism_engine::images::ImageCache;
use prism_engine::text::{TextAlignment, TextLayout, TextSpec, TextSystem};

pub const IDENTITY: [f32; 4] = [1.0, 0.0, 0.0, 1.0];

/// Fontes do canvas. Sem elas instaladas, o motor cai na sans do sistema (Segoe UI).
pub const DISPLAY: &str = "Outfit";
pub const BODY: &str = "Inter";

/// Retângulo em px de tela (canto superior esquerdo).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn into_ui(self) -> prism_ui::Rect {
        prism_ui::Rect::new(self.x, self.y, self.w, self.h)
    }
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn center(&self) -> [f32; 2] {
        [self.x + self.w * 0.5, self.y + self.h * 0.5]
    }
    pub fn half(&self) -> [f32; 2] {
        [self.w * 0.5, self.h * 0.5]
    }
    pub fn inset(&self, d: f32) -> Self {
        Self::new(self.x + d, self.y + d, (self.w - 2.0 * d).max(0.0), (self.h - 2.0 * d).max(0.0))
    }
    pub fn outset(&self, d: f32) -> Self {
        self.inset(-d)
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    /// Escala em torno do centro.
    pub fn scaled(&self, k: f32) -> Self {
        let c = self.center();
        Self::new(c[0] - self.w * k * 0.5, c[1] - self.h * k * 0.5, self.w * k, self.h * k)
    }
    pub fn lerp(a: Rect, b: Rect, t: f32) -> Self {
        Self::new(lerp(a.x, b.x, t), lerp(a.y, b.y, t), lerp(a.w, b.w, t), lerp(a.h, b.h, t))
    }
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn rgba(r: u8, g: u8, b: u8, a: f32) -> [f32; 4] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a]
}

pub fn alpha(c: [f32; 4], k: f32) -> [f32; 4] {
    [c[0], c[1], c[2], c[3] * k]
}

/// Base afim `[m00, m10, m01, m11]` com escala `sx`/`sy` e rotação `angle` (rad).
pub fn basis(sx: f32, sy: f32, angle: f32) -> [f32; 4] {
    let (s, c) = angle.sin_cos();
    [c * sx, s * sx, -s * sy, c * sy]
}

/// Estilo de texto: família, tamanho em px de tela e peso.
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

/// Z a partir do qual o desenho vai para o palco da frente. Tudo abaixo (biblioteca, modo tela)
/// é a "cena": ela é desenhada numa textura e o vidro da frente borra essa textura de verdade.
pub const FRONT_Z: u32 = 200;

pub struct Painter<'a> {
    /// Palco de trás (a cena que o vidro borra).
    pub canvas: &'a mut Canvas,
    /// Palco da frente (barras, painéis, folha, configurações).
    pub front: &'a mut Canvas,
    /// A cena deste quadro como backdrop do vidro da frente.
    pub scene: Option<GlassBackdrop>,
    /// Índices de vidro de cada palco (preparados em etapas no quadro).
    pub back_markers: &'a mut Vec<u32>,
    pub front_markers: &'a mut Vec<u32>,
    /// Perspectiva ativa (card girado em 3D): profundidade por px de tela e pivô.
    pub persp: Option<([f32; 2], [f32; 2])>,
    /// Áreas clicáveis deste quadro (Z, retângulo em px de tela, o quê). Mouse e toque.
    pub hits: &'a mut Vec<(u32, Rect, super::Hit)>,
    pub compositor: &'a mut Compositor2D,
    pub text: &'a mut TextSystem,
    pub text_tex: &'a mut HashMap<String, (TextureId, u64)>,
    pub images: &'a mut ImageCache,
    pub glass: &'a mut GlassLayer,
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub viewport: (u32, u32),
    /// Backdrop do vidro neste quadro (a arte de fundo do jogo em foco).
    pub backdrop: Option<GlassBackdrop>,
}

impl Painter<'_> {
    pub fn size(&self) -> (f32, f32) {
        (self.viewport.0 as f32, self.viewport.1 as f32)
    }

    /// Enfileira um quad no palco do seu Z, aplicando a perspectiva do card atual.
    pub fn quad(&mut self, z: u32, tex: TextureId, mut q: QuadInstance) {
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
        if z >= FRONT_Z {
            self.front.push(z, BlendKind::Normal, tex, q);
        } else {
            self.canvas.push(z, BlendKind::Normal, tex, q);
        }
    }

    fn push(&mut self, z: u32, tex: TextureId, q: QuadInstance) {
        self.quad(z, tex, q);
    }

    /// Começa um card girado `angle` rad em Y (como `rotateY` do CSS: positivo afasta a
    /// borda direita), com escala `sc` e base `xf` já com o cosseno. Câmera a `dist` px.
    /// Tudo o que for desenhado até `end_card` entra no mesmo plano em perspectiva.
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

    /// Registra uma área clicável (a de maior Z ganha; empate: a registrada por último).
    pub fn hit(&mut self, z: u32, r: Rect, what: super::Hit) {
        self.hits.push((z, r, what));
    }

    pub fn end_card(&mut self) {
        self.persp = None;
    }

    /// Contorno com transformação (anel de foco de cards girados): `outset` em px de tela.
    #[allow(clippy::too_many_arguments)]
    pub fn stroke_xf(&mut self, z: u32, center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, width: f32, outset: f32, color: [f32; 4]) {
        if color[3] <= 0.001 {
            return;
        }
        let k = ((xf[0] * xf[0] + xf[1] * xf[1]).sqrt()).max(1e-3);
        let ky = ((xf[2] * xf[2] + xf[3] * xf[3]).sqrt()).max(1e-3);
        let q = QuadInstance::new(center, [half[0] + outset / k, half[1] + outset / ky], xf, ky)
            .radius(radius / ky)
            .color([0.0; 4])
            .border(width / ky, color);
        self.push(z, TextureId::WHITE, q);
    }

    /// Gradiente com transformação (véu sobre cards girados).
    #[allow(clippy::too_many_arguments)]
    pub fn gradient_xf(&mut self, z: u32, center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, kind: GradientKind, a: [f32; 4], b: [f32; 4], dir: [f32; 2]) {
        let q = QuadInstance::new(center, half, xf, 1.0).radius(radius).color(a).gradient(kind, b, dir);
        self.push(z, TextureId::WHITE, q);
    }

    /// Retângulo arredondado sólido com base `xf`.
    #[allow(clippy::too_many_arguments)]
    pub fn rect_xf(&mut self, z: u32, center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, color: [f32; 4]) {
        let q = QuadInstance::new(center, half, xf, 1.0).radius(radius).color(color);
        self.push(z, TextureId::WHITE, q);
    }

    /// Retângulo arredondado sólido.
    pub fn rect(&mut self, z: u32, r: Rect, radius: f32, color: [f32; 4]) {
        if color[3] <= 0.001 {
            return;
        }
        let q = QuadInstance::new(r.center(), r.half(), IDENTITY, 1.0).radius(radius).color(color);
        self.push(z, TextureId::WHITE, q);
    }

    /// Retângulo com gradiente linear (`dir` = direção de `a` para `b`) ou radial.
    pub fn gradient(&mut self, z: u32, r: Rect, radius: f32, kind: GradientKind, a: [f32; 4], b: [f32; 4], dir: [f32; 2]) {
        let q = QuadInstance::new(r.center(), r.half(), IDENTITY, 1.0)
            .radius(radius)
            .color(a)
            .gradient(kind, b, dir);
        self.push(z, TextureId::WHITE, q);
    }

    /// Só a borda (contorno), sem preenchimento. Também é o anel de foco.
    /// Retângulo girado em torno do centro (`angle` em rad).
    pub fn rect_rot(&mut self, z: u32, r: Rect, radius: f32, color: [f32; 4], angle: f32) {
        if color[3] <= 0.001 {
            return;
        }
        let (c, s) = (angle.cos(), angle.sin());
        let q = QuadInstance::new(r.center(), r.half(), [c, s, -s, c], 1.0).radius(radius).color(color);
        self.push(z, TextureId::WHITE, q);
    }

    pub fn stroke(&mut self, z: u32, r: Rect, radius: f32, width: f32, color: [f32; 4]) {
        if color[3] <= 0.001 {
            return;
        }
        let q = QuadInstance::new(r.center(), r.half(), IDENTITY, 1.0)
            .radius(radius)
            .color([0.0; 4])
            .border(width, color);
        self.push(z, TextureId::WHITE, q);
    }

    /// Preenchimento + borda fina.
    pub fn panel(&mut self, z: u32, r: Rect, radius: f32, fill: [f32; 4], border: f32, border_color: [f32; 4]) {
        let q = QuadInstance::new(r.center(), r.half(), IDENTITY, 1.0)
            .radius(radius)
            .color(fill)
            .border(border, border_color);
        self.push(z, TextureId::WHITE, q);
    }

    /// Sombra suave sob `r` (deslocada `dy` para baixo).
    pub fn shadow(&mut self, z: u32, r: Rect, radius: f32, blur: f32, dy: f32, color: [f32; 4]) {
        if color[3] <= 0.001 {
            return;
        }
        let c = r.center();
        let q = QuadInstance::new([c[0], c[1] + dy], r.half(), IDENTITY, 1.0)
            .radius(radius)
            .color(color)
            .shadow(blur);
        self.push(z, TextureId::WHITE, q);
    }

    /// Sombra com transformação (cards girados/escalados).
    pub fn shadow_xf(&mut self, z: u32, center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, blur: f32, color: [f32; 4]) {
        if color[3] <= 0.001 {
            return;
        }
        let q = QuadInstance::new(center, half, xf, 1.0).radius(radius).color(color).shadow(blur);
        self.push(z, TextureId::WHITE, q);
    }

    /// Imagem carregada (ou `None` enquanto decodifica / se falhou).
    pub fn image_entry(&mut self, path: &Path) -> Option<prism_engine::images::ImageEntry> {
        self.images.get(path, self.viewport, self.compositor, self.device, self.queue)
    }

    /// Imagem em "cover" num quad de centro/meio-tamanho locais e base afim `xf`.
    /// Devolve `false` se a imagem ainda não está pronta (nada é desenhado).
    #[allow(clippy::too_many_arguments)]
    pub fn image_cover_xf(&mut self, z: u32, path: &Path, center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, tint: [f32; 4]) -> bool {
        let Some(img) = self.image_entry(path) else { return false };
        let uv = cover_uv((img.w as f32, img.h as f32), (half[0] * 2.0, half[1] * 2.0));
        let q = QuadInstance::new(center, half, xf, 1.0)
            .kind(QuadKind::Texture)
            .uv(uv)
            .radius(radius)
            .color(tint);
        self.push(z, img.id, q);
        true
    }

    /// Imagem inteira (contain) numa caixa local `box_half` centrada em `center`, com base `xf`.
    /// Devolve o meio-tamanho local realmente usado.
    #[allow(clippy::too_many_arguments)]
    pub fn image_contain_xf(&mut self, z: u32, path: &Path, center: [f32; 2], box_half: [f32; 2], xf: [f32; 4], tint: [f32; 4]) -> Option<[f32; 2]> {
        let img = self.image_entry(path)?;
        let (iw, ih) = (img.w.max(1) as f32, img.h.max(1) as f32);
        let k = (box_half[0] / iw).min(box_half[1] / ih);
        let half = [iw * k, ih * k];
        let q = QuadInstance::new(center, half, xf, 1.0).kind(QuadKind::Texture).color(tint);
        self.push(z, img.id, q);
        Some(half)
    }

    /// Imagem inteira (contain) encostada no canto de baixo à esquerda do card (`center`/`half`, base `xf`),
    /// numa caixa `box_wh` com recuo `pad` (x, baixo). Devolve se desenhou.
    #[allow(clippy::too_many_arguments)]
    pub fn image_contain_lb_xf(&mut self, z: u32, path: &Path, center: [f32; 2], half: [f32; 2], xf: [f32; 4], box_wh: [f32; 2], pad: [f32; 2], tint: [f32; 4]) -> bool {
        let Some(img) = self.image_entry(path) else { return false };
        let (iw, ih) = (img.w.max(1) as f32, img.h.max(1) as f32);
        let k = (box_wh[0] / iw).min(box_wh[1] / ih);
        let hs = [iw * k * 0.5, ih * k * 0.5];
        let local = [-half[0] + pad[0] + hs[0], half[1] - pad[1] - hs[1]];
        let c = [center[0] + xf[0] * local[0] + xf[2] * local[1], center[1] + xf[1] * local[0] + xf[3] * local[1]];
        let q = QuadInstance::new(c, hs, xf, 1.0).kind(QuadKind::Texture).color(tint);
        self.push(z, img.id, q);
        true
    }

    pub fn image_cover(&mut self, z: u32, path: &Path, r: Rect, radius: f32, opacity: f32) -> bool {
        self.image_cover_xf(z, path, r.center(), r.half(), IDENTITY, radius, [1.0, 1.0, 1.0, opacity])
    }

    /// Imagem inteira dentro de `r` (contain), alinhada à esquerda e embaixo (logos).
    pub fn image_contain_left_bottom(&mut self, z: u32, path: &Path, r: Rect, opacity: f32) -> Option<Rect> {
        let img = self.image_entry(path)?;
        let (iw, ih) = (img.w.max(1) as f32, img.h.max(1) as f32);
        let k = (r.w / iw).min(r.h / ih);
        let (w, h) = (iw * k, ih * k);
        let dst = Rect::new(r.x, r.bottom() - h, w, h);
        let q = QuadInstance::new(dst.center(), dst.half(), IDENTITY, 1.0)
            .kind(QuadKind::Texture)
            .color([1.0, 1.0, 1.0, opacity]);
        self.push(z, img.id, q);
        Some(dst)
    }

    /// Mede um texto sem desenhar (mesmo slot do desenho: o layout fica em cache).
    pub fn measure(&mut self, slot: &str, text: &str, font: Font, max_w: f32) -> TextLayout {
        self.text.update(
            self.device,
            slot,
            &TextSpec {
                text,
                font_id: font.family,
                size_px: font.size,
                weight: font.weight,
                line_spacing: 0.0,
                letter_spacing_em: font.letter_em,
                align: TextAlignment::Start,
                max_width_px: max_w,
                stretch: 1.0,
                stem_compensation: 0.0,
            },
        )
    }

    /// Texto com o canto superior esquerdo da caixa em `pos`. Devolve (largura, altura) da caixa.
    pub fn text(&mut self, z: u32, slot: &str, text: &str, font: Font, pos: [f32; 2], color: [f32; 4]) -> (f32, f32) {
        self.text_xf(z, slot, text, font, 0.0, pos, IDENTITY, color)
    }

    /// Texto com quebra em `max_w`.
    pub fn text_wrapped(&mut self, z: u32, slot: &str, text: &str, font: Font, max_w: f32, pos: [f32; 2], color: [f32; 4]) -> (f32, f32) {
        self.text_xf(z, slot, text, font, max_w, pos, IDENTITY, color)
    }

    /// Texto centrado em `center` (caixa medida).
    pub fn text_centered(&mut self, z: u32, slot: &str, text: &str, font: Font, center: [f32; 2], color: [f32; 4]) -> (f32, f32) {
        let l = self.measure(slot, text, font, 0.0);
        self.text(z, slot, text, font, [center[0] - l.width * 0.5, center[1] - l.height * 0.5], color)
    }

    /// Texto cortado com reticências para caber em `max_w` (uma linha).
    pub fn text_ellipsis(&mut self, z: u32, slot: &str, text: &str, font: Font, max_w: f32, pos: [f32; 2], color: [f32; 4]) -> (f32, f32) {
        let l = self.measure(slot, text, font, 0.0);
        if l.width <= max_w || text.chars().count() < 4 {
            return self.text(z, slot, text, font, pos, color);
        }
        // Corta por proporção e ajusta uma vez (evita medir dezenas de vezes por quadro).
        let keep = ((text.chars().count() as f32) * (max_w / l.width.max(1.0)) * 0.95) as usize;
        let short: String = text.chars().take(keep.saturating_sub(1).max(1)).collect::<String>().trim_end().to_string() + "…";
        self.text(z, slot, &short, font, pos, color)
    }

    /// Texto com transformação: `pos` é o centro quando `xf` não é identidade? Não: `pos` é o
    /// canto superior esquerdo na base sem rotação; com `xf`, a caixa gira em torno do seu centro.
    #[allow(clippy::too_many_arguments)]
    pub fn text_xf(&mut self, z: u32, slot: &str, text: &str, font: Font, max_w: f32, pos: [f32; 2], xf: [f32; 4], color: [f32; 4]) -> (f32, f32) {
        let layout = self.measure(slot, text, font, max_w);
        if layout.empty || color[3] <= 0.001 {
            return (layout.width, layout.height);
        }
        let half = [layout.quad_width * 0.5, layout.quad_height * 0.5];
        self.text_quad(z, slot, &layout, [pos[0] + half[0], pos[1] + half[1]], xf, color);
        (layout.width, layout.height)
    }

    /// Texto girado com centro em `center`.
    #[allow(clippy::too_many_arguments)]
    pub fn text_at_center_xf(&mut self, z: u32, slot: &str, text: &str, font: Font, center: [f32; 2], xf: [f32; 4], color: [f32; 4]) -> (f32, f32) {
        let layout = self.measure(slot, text, font, 0.0);
        if layout.empty || color[3] <= 0.001 {
            return (layout.width, layout.height);
        }
        self.text_quad(z, slot, &layout, center, xf, color);
        (layout.width, layout.height)
    }

    /// Texto com quebra de linha, girado/transformado, com centro em `center`.
    #[allow(clippy::too_many_arguments)]
    pub fn text_at_center_xf_wrapped(&mut self, z: u32, slot: &str, text: &str, font: Font, max_w: f32, center: [f32; 2], xf: [f32; 4], color: [f32; 4]) {
        let layout = self.measure(slot, text, font, max_w);
        if layout.empty || color[3] <= 0.001 {
            return;
        }
        self.text_quad(z, slot, &layout, center, xf, color);
    }

    fn text_quad(&mut self, z: u32, slot: &str, layout: &TextLayout, center: [f32; 2], xf: [f32; 4], color: [f32; 4]) {
        let Some(view) = self.text.texture_view(slot) else { return };
        let id = match self.text_tex.get(slot).copied() {
            Some((id, gen)) if gen == layout.tex_gen => id,
            existing => {
                let id = self.compositor.bind_view(self.device, existing.map(|(id, _)| id), view);
                self.text_tex.insert(slot.to_string(), (id, layout.tex_gen));
                id
            }
        };
        let half = [layout.quad_width * 0.5, layout.quad_height * 0.5];
        let q = QuadInstance::new(center, half, xf, 1.0)
            .kind(QuadKind::Mask)
            .color(color)
            .uv([0.0, 0.0, layout.uv_max[0], layout.uv_max[1]]);
        self.push(z, id, q);
    }

    /// Prepara o backdrop do vidro a partir de uma imagem (cover sobre a janela inteira).
    pub fn set_backdrop(&mut self, path: Option<&Path>) {
        self.backdrop = path.and_then(|p| {
            let img = self.image_entry(p)?;
            let (iw, ih) = (img.w.max(1) as f32, img.h.max(1) as f32);
            let (vw, vh) = self.size();
            let uv = cover_uv((iw, ih), (vw, vh));
            let cover = (vw / iw).max(vh / ih);
            Some(GlassBackdrop {
                texture: img.id,
                size: (img.w, img.h),
                uv_rect: uv,
                src_per_screen_px: 1.0 / cover.max(1e-4),
                content_hash: hash_str(&p.to_string_lossy()),
                live: false,
                opaque: true,
            })
        });
    }

    /// Placa de vidro (blur + refração do fundo). Sem backdrop pronto, cai num véu escuro
    /// translúcido com a mesma borda, para nunca sumir.
    pub fn glass(&mut self, z: u32, r: Rect, radius: f32, look: GlassLook) {
        self.glass_xf(z, r.center(), r.half(), IDENTITY, radius, look);
    }

    pub fn glass_xf(&mut self, z: u32, center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, look: GlassLook) {
        if look.opacity <= 0.001 {
            return;
        }
        let front = z >= FRONT_Z;
        let source = if front { self.scene } else { self.backdrop };
        match source {
            Some(backdrop) => {
                let idx = self.glass.push(GlassDraw {
                    mode: GlassMode::Plate,
                    backdrop,
                    params: GlassParams {
                        blur_px: look.blur,
                        refraction_px: look.refraction,
                        bevel_px: look.bevel,
                        radius_px: radius,
                        chroma_px: 0.0,
                        frost: look.veil,
                        tint: [look.tint[0], look.tint[1], look.tint[2]],
                        noise: 0.0,
                        specular: look.specular,
                        border: look.border,
                        brightness: look.brightness,
                        contrast: 1.0,
                        saturation: look.saturation,
                        opacity: look.opacity,
                        light_angle_deg: 229.0,
                        pigment: [1.0, 1.0, 1.0, 0.0],
                    },
                    center,
                    half,
                    basis: xf,
                    glyph: None,
                });
                if front {
                    self.front.push_marker(z, idx);
                    self.front_markers.push(idx);
                } else {
                    self.canvas.push_marker(z, idx);
                    self.back_markers.push(idx);
                }
            }
            None => {
                let fill = [look.tint[0], look.tint[1], look.tint[2], (look.veil + 0.35).min(0.92) * look.opacity];
                let q = QuadInstance::new(center, half, xf, 1.0)
                    .radius(radius)
                    .color(fill)
                    ;
                self.push(z, TextureId::WHITE, q);
            }
        }
        // Borda de 1 px do `.glass` do canvas (branco 14%), por cima do vidro.
        if look.edge > 0.0 {
            let q = QuadInstance::new(center, half, xf, 1.0)
                .radius(radius)
                .color([0.0; 4])
                .border(1.0, [1.0, 1.0, 1.0, look.edge * look.opacity]);
            self.push(z + 1, TextureId::WHITE, q);
        }
    }
}

/// Aparência de uma placa de vidro.
#[derive(Clone, Copy, Debug)]
pub struct GlassLook {
    pub blur: f32,
    pub refraction: f32,
    pub bevel: f32,
    /// Véu de tint (0 = cristal, 1 = opaco).
    pub veil: f32,
    pub tint: [f32; 4],
    pub saturation: f32,
    pub brightness: f32,
    pub specular: f32,
    pub border: f32,
    /// Contorno de 1 px por cima (alpha do branco).
    pub edge: f32,
    pub opacity: f32,
}

impl GlassLook {
    /// `.glass` do canvas: rgba(28,28,34,.42) + blur(28px) saturate(1.5) + borda plana branca 10%.
    pub fn chrome(scale: f32) -> Self {
        Self {
            blur: 28.0 * scale,
            // Só blur de verdade + tint + borda plana: sem lente, bisel, brilho de canto ou
            // reflexo (nada de "imitar vidro" com luz).
            refraction: 0.0,
            bevel: 0.0,
            veil: 0.42,
            tint: rgba(28, 28, 34, 1.0),
            saturation: 1.5,
            brightness: 1.0,
            specular: 0.0,
            border: 0.0,
            edge: 0.10,
            opacity: 1.0,
        }
    }
    /// Painel rápido: o mesmo vidro com véu mais escuro (rgba(18,18,22,.72)).
    pub fn deep(scale: f32) -> Self {
        Self { veil: 0.72, tint: rgba(18, 18, 22, 1.0), ..Self::chrome(scale) }
    }
    /// Fundo da biblioteca: a arte do jogo em foco borrada (blur 56px), sem lente nem borda.
    pub fn backdrop(scale: f32) -> Self {
        Self {
            blur: 56.0 * scale,
            refraction: 0.0,
            bevel: 0.0,
            veil: 0.0,
            tint: [0.0, 0.0, 0.0, 1.0],
            saturation: 0.9,
            brightness: 1.0,
            specular: 0.0,
            border: 0.0,
            edge: 0.0,
            opacity: 1.0,
        }
    }
    pub fn with_opacity(mut self, k: f32) -> Self {
        self.opacity *= k.clamp(0.0, 1.0);
        self
    }
}

/// UV que corta a imagem ao centro para cobrir `dst` (object-fit: cover).
pub fn cover_uv(img: (f32, f32), dst: (f32, f32)) -> [f32; 4] {
    let img_aspect = img.0 / img.1.max(1.0);
    let dst_aspect = dst.0 / dst.1.max(1e-3);
    if img_aspect > dst_aspect {
        let u = dst_aspect / img_aspect;
        [(1.0 - u) * 0.5, 0.0, (1.0 + u) * 0.5, 1.0]
    } else {
        let v = img_aspect / dst_aspect;
        [0.0, (1.0 - v) * 0.5, 1.0, (1.0 + v) * 0.5]
    }
}
