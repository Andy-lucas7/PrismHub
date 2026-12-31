//! Pincel do modo portátil: o da Nivra em px de tela, com as áreas clicáveis e o vidro desta tela.

use std::ops::{Deref, DerefMut};
use std::path::Path;

use nivra::text::{TextAlignment, TextLayout};
pub use nivra::geom::{basis, lerp, IDENTITY};
pub use nivra::{Font, Rect};

use crate::ui::ink;

/// Fontes do canvas. Sem elas instaladas, o motor cai na sans do sistema (Segoe UI).
pub const DISPLAY: &str = "Outfit";
pub const BODY: &str = "Inter";

pub fn rgba(r: u8, g: u8, b: u8, a: f32) -> [f32; 4] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a]
}

pub fn alpha(c: [f32; 4], k: f32) -> [f32; 4] {
    [c[0], c[1], c[2], c[3] * k]
}

/// Z a partir do qual o desenho vai para o palco da frente. Tudo abaixo (biblioteca, modo tela)
/// é a "cena": ela é desenhada numa textura e o vidro da frente borra essa textura de verdade.
pub const FRONT_Z: u32 = 200;

pub struct Painter<'a> {
    pen: nivra::Painter<'a>,
    /// Áreas clicáveis deste quadro (Z, retângulo em px de tela, o quê). Mouse e toque.
    pub hits: &'a mut Vec<(u32, Rect, super::Hit)>,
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
    pub fn new(pen: nivra::Painter<'a>, hits: &'a mut Vec<(u32, Rect, super::Hit)>) -> Self {
        Self { pen, hits }
    }

    /// Registra uma área clicável (a de maior Z ganha; empate: a registrada por último).
    pub fn hit(&mut self, z: u32, r: Rect, what: super::Hit) {
        self.hits.push((z, r, what));
    }

    pub fn image_cover(&mut self, z: u32, path: &Path, r: Rect, radius: f32, opacity: f32) -> bool {
        self.pen.image_cover(z, path, r, radius, [1.0, 1.0, 1.0, opacity])
    }

    /// Mede um texto sem desenhar (mesmo slot do desenho: o layout fica em cache).
    pub fn measure(&mut self, slot: &str, text: &str, font: Font, max_w: f32) -> TextLayout {
        crate::prof::span(format_args!("texto {text:?}"), || self.pen.layout(slot, text, font, max_w, TextAlignment::Start))
    }

    // Os textos passam pelo `ink`, que tira a folga da textura e centra pelo desenho.

    pub fn text(&mut self, z: u32, slot: &str, text: &str, font: Font, pos: [f32; 2], color: [f32; 4]) -> (f32, f32) {
        ink::text(&mut self.pen, z, slot, text, font, 0.0, pos, color)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text_wrapped(&mut self, z: u32, slot: &str, text: &str, font: Font, max_w: f32, pos: [f32; 2], color: [f32; 4]) -> (f32, f32) {
        ink::text(&mut self.pen, z, slot, text, font, max_w, pos, color)
    }

    pub fn text_centered(&mut self, z: u32, slot: &str, text: &str, font: Font, center: [f32; 2], color: [f32; 4]) -> (f32, f32) {
        ink::centered(&mut self.pen, z, slot, text, font, center, color)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text_ellipsis(&mut self, z: u32, slot: &str, text: &str, font: Font, max_w: f32, pos: [f32; 2], color: [f32; 4]) -> (f32, f32) {
        ink::ellipsis(&mut self.pen, z, slot, text, font, max_w, pos, color)
    }

    /// Placa de vidro com o contorno de 1 px do `.glass` do canvas. Sem fundo pronto, cai num véu
    /// escuro translúcido com a mesma borda, para nunca sumir.
    pub fn glass(&mut self, z: u32, r: Rect, radius: f32, look: GlassLook) {
        if look.opacity <= 0.001 {
            return;
        }
        let t = look.tint;
        let plate = nivra::GlassLook {
            blur: look.blur,
            veil: look.veil,
            tint: [t[0], t[1], t[2]],
            saturation: look.saturation,
            brightness: look.brightness,
            opacity: look.opacity,
            ..nivra::GlassLook::default()
        };
        if !self.glass_plate(z, r, radius, plate) {
            self.rect(z, r, radius, [t[0], t[1], t[2], (look.veil + 0.35).min(0.92) * look.opacity]);
        }
        if look.edge > 0.0 {
            self.stroke(z + 1, r, radius, 1.0, [1.0, 1.0, 1.0, look.edge * look.opacity]);
        }
    }
}

/// Aparência de uma placa de vidro: só blur de verdade, tinta e borda plana (sem lente, bisel,
/// brilho de canto ou reflexo imitando vidro).
#[derive(Clone, Copy, Debug)]
pub struct GlassLook {
    pub blur: f32,
    /// Véu de tint (0 = cristal, 1 = opaco).
    pub veil: f32,
    pub tint: [f32; 4],
    pub saturation: f32,
    pub brightness: f32,
    /// Contorno de 1 px por cima (alpha do branco).
    pub edge: f32,
    pub opacity: f32,
}

impl GlassLook {
    /// `.glass` do canvas: rgba(28,28,34,.42) + blur(28px) saturate(1.5) + borda plana branca 10%.
    pub fn chrome(scale: f32) -> Self {
        Self { blur: 28.0 * scale, veil: 0.42, tint: rgba(28, 28, 34, 1.0), saturation: 1.5, brightness: 1.0, edge: 0.10, opacity: 1.0 }
    }
    /// Painel rápido: o mesmo vidro com véu mais escuro (rgba(18,18,22,.72)).
    pub fn deep(scale: f32) -> Self {
        Self { veil: 0.72, tint: rgba(18, 18, 22, 1.0), ..Self::chrome(scale) }
    }
    /// Fundo da biblioteca: a arte do jogo em foco borrada (blur 56px), sem borda.
    pub fn backdrop(scale: f32) -> Self {
        Self { blur: 56.0 * scale, veil: 0.0, tint: [0.0, 0.0, 0.0, 1.0], saturation: 0.9, brightness: 1.0, edge: 0.0, opacity: 1.0 }
    }
    pub fn with_opacity(mut self, k: f32) -> Self {
        self.opacity *= k.clamp(0.0, 1.0);
        self
    }
}
