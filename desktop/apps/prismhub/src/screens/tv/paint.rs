//! Pincel do modo tela: o da Nivra em unidades do design (1920×1080), com o que só esta tela tem
//! (texto ancorado, vidro sobre a arte de fundo e o cartão para arte pequena).

use std::ops::{Deref, DerefMut};
use std::path::Path;

use nivra::compositor::{QuadKind, TextureId};
use nivra::geom::cover_uv;
use nivra::text::{TextAlignment, TextLayout};
use nivra::{Font, GlassLook, Need};
pub use nivra::Rect as R;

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

impl Anchor {
    fn align(self) -> TextAlignment {
        match self {
            Self::Start => TextAlignment::Start,
            Self::Center => TextAlignment::Center,
            Self::End => TextAlignment::End,
        }
    }
}

pub struct Painter<'a> {
    pen: nivra::Painter<'a>,
    /// Tamanho da janela em unidades de design (largura ≥ 1920 em telas mais largas que 16:9).
    pub w: f32,
    pub h: f32,
    /// Espaço extra entre letras (em) dos próximos `text`; 0 = normal. Quem usa volta a 0 depois.
    pub letter_em: f32,
}

impl<'a> Deref for Painter<'a> {
    type Target = nivra::Painter<'a>;
    fn deref(&self) -> &Self::Target {
        &self.pen
    }
}

impl DerefMut for Painter<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.pen
    }
}

impl<'a> Painter<'a> {
    pub fn new(pen: nivra::Painter<'a>) -> Self {
        let (w, h) = pen.size();
        Self { pen, w, h, letter_em: 0.0 }
    }

    /// Imagem cobrindo `r` (`object-fit: cover`, `object-position` = `focus`). `false` se ainda não carregou.
    pub fn image_cover(&mut self, z: u32, path: &Path, r: R, radius: f32, opacity: f32, focus: (f32, f32), clip: Option<(R, f32)>) -> bool {
        let size = Need::Cover(r.w * self.k, r.h * self.k);
        let Some(img) = crate::prof::span("imagem", || self.image_for(path, size)) else { return false };
        let tint = [1.0, 1.0, 1.0, opacity];
        // Fundo de tela cheia com arte pequena ou vertical (só o ícone do exe): o fundo é a própria
        // arte desfocada e a imagem nítida fica num cartão à direita, sem esticar nem pixelar.
        let ratio = img.w as f32 / (img.h.max(1) as f32);
        if r.w > 1200.0 && r.h > 600.0 && clip.is_none() && (img.w < 800 || ratio < 1.3) {
            self.glass(z, r, radius, Some(path), [0.0, 0.0, 0.0, 0.25], opacity, false);
            let h = r.h * 0.36;
            let w = (h * ratio).clamp(h * 0.6, h * 1.5);
            let ir = R::new(r.x + r.w * 0.72 - w * 0.5, r.y + r.h * 0.56 - h * 0.5, w, h);
            self.texture(z + 1, img.id, ir, [0.0, 0.0, 1.0, 1.0], h * 0.07, tint);
            return true;
        }
        let uv = cover_uv((img.w as f32, img.h as f32), (r.w, r.h), focus);
        let k = self.k;
        let mut q = self.shape(r).kind(QuadKind::Texture).uv(uv).radius(radius * k).color(tint);
        if let Some((c, cr)) = clip {
            q = q.clip([(c.x + c.w * 0.5) * k, (c.y + c.h * 0.5) * k], [c.w * 0.5 * k, c.h * 0.5 * k], cr * k);
        }
        self.push(z, img.id, q);
        true
    }

    /// Vidro sobre o fundo `backdrop`, que cobre a tela inteira, com a borda clara do `.glass` do
    /// canvas. Só blur real, tinta e borda plana: sem lente nem luz de canto imitando vidro. Sem
    /// fundo carregado, cai numa placa de tinta sólida.
    pub fn glass(&mut self, z: u32, r: R, radius: f32, backdrop: Option<&Path>, tint: [f32; 4], opacity: f32, focused: bool) {
        if opacity <= 0.001 {
            return;
        }
        if let Some(b) = backdrop.and_then(|p| self.image_backdrop(p)) {
            let look = GlassLook {
                blur: 28.0,
                veil: (tint[3] * 1.25).min(0.9),
                tint: [tint[0], tint[1], tint[2]],
                saturation: 1.5,
                // O fundo da tela está escurecido pelos gradientes; o vidro, que borra a arte crua,
                // escurece junto para não "acender" sobre ela.
                brightness: 0.62,
                opacity,
                ..GlassLook::default()
            };
            self.glass_plate_over(z, r, radius, look, b);
        } else {
            self.rect(z, r, radius, [tint[0], tint[1], tint[2], (tint[3] + 0.25).min(0.92) * opacity]);
        }
        let (width, a) = if focused { (2.0, 0.9) } else { (1.0, 0.14) };
        self.stroke(z, r, radius, width, white(a * opacity));
    }

    /// Tamanho (largura, altura) que `text` ocuparia, sem desenhar.
    pub fn measure(&mut self, slot: &str, s: &str, font: &'static str, size: f32, weight: u16, anchor: Anchor, max_w: f32) -> (f32, f32) {
        let l = crate::prof::span(format_args!("texto {s:?}"), || self.pen.layout(slot, s, Font::new(font, size, weight), max_w, anchor.align()));
        (l.width / self.k, l.height / self.k)
    }

    /// Texto com o tamanho em px (sem a escala do design), para quem desenha o quad por conta
    /// própria (ex.: o título da entrada com degradê). Devolve a textura e o layout.
    pub fn text_px(&mut self, slot: &str, s: &str, font: &'static str, size_px: f32, weight: u16, spacing_em: f32) -> Option<(TextureId, TextLayout)> {
        let k = std::mem::replace(&mut self.k, 1.0);
        let layout = self.pen.layout(slot, s, Font::new(font, size_px, weight).caps(spacing_em), 0.0, TextAlignment::Center);
        self.k = k;
        Some((self.text_texture(slot, &layout)?, layout))
    }

    /// Texto numa linha com o meio da altura em `cy`: rótulo de botão ou selo.
    #[allow(clippy::too_many_arguments)]
    pub fn mid(&mut self, z: u32, slot: &str, s: &str, font: &'static str, size: f32, weight: u16, x: f32, cy: f32, anchor: Anchor, color: [f32; 4]) -> (f32, f32) {
        let h = self.measure(slot, s, font, size, weight, anchor, 0.0).1;
        self.text(z, slot, s, font, size, weight, x, cy - h * 0.5, anchor, color, 0.0)
    }

    /// Texto numa linha (ou quebrado em `max_w` > 0). `x` é o ponto de ancoragem; `y` o topo.
    /// Devolve (largura, altura) em unidades de design.
    pub fn text(&mut self, z: u32, slot: &str, s: &str, font: &'static str, size: f32, weight: u16, x: f32, y: f32, anchor: Anchor, color: [f32; 4], max_w: f32) -> (f32, f32) {
        if color[3] <= 0.001 {
            return (0.0, 0.0);
        }
        let m = crate::ui::fx::morph(crate::ui::fx::key(("tv", slot)), s, true);
        let faded = |a: f32| [color[0], color[1], color[2], color[3] * a];
        if let Some((old, a)) = m.old {
            self.put(z, &format!("{slot}~"), &old, font, size, weight, x, y, anchor, faded(a), max_w);
        }
        self.put(z, slot, s, font, size, weight, x, y, anchor, faded(m.a), max_w)
    }

    #[allow(clippy::too_many_arguments)]
    fn put(&mut self, z: u32, slot: &str, s: &str, font: &'static str, size: f32, weight: u16, x: f32, y: f32, anchor: Anchor, color: [f32; 4], max_w: f32) -> (f32, f32) {
        let font = Font::new(font, size, weight).caps(self.letter_em);
        let l = crate::prof::span(format_args!("texto {s:?}"), || self.pen.layout(slot, s, font, max_w, anchor.align()));
        let k = self.k;
        if !l.empty {
            let left = match anchor {
                Anchor::Start => x * k,
                Anchor::Center => x * k - l.width * 0.5,
                Anchor::End => x * k - l.width,
            };
            let [dx, dy] = crate::ui::ink::shift(font, s, &l, k, matches!(anchor, Anchor::Center));
            self.text_quad(z, slot, &l, [left + dx + l.quad_width * 0.5, y * k + dy + l.quad_height * 0.5], nivra::geom::IDENTITY, color);
        }
        (l.width / k, l.height / k)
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
