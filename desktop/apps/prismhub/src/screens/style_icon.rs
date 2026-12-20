//! Ícone de cada estilo de home (botão de estilo do topo), desenhado com as mesmas primitivas
//! do ícone de rede, então serve ao modo portátil e ao modo tela.

use super::handheld::paint::Rect;
use super::handheld::prefs::LibraryStyle;
use super::status::StatusPaint;

/// (x, y, w, h, raio) numa caixa de 0 a 1; `true` = cheio, `false` = só contorno.
type Shape = (f32, f32, f32, f32, f32, bool);

fn shapes(style: LibraryStyle) -> Vec<Shape> {
    match style {
        // Um destaque grande e a fileira de capas pequenas embaixo.
        LibraryStyle::Spotlight => {
            let mut v = vec![(0.0, 0.0, 1.0, 0.55, 0.14, true)];
            for i in 0..3 {
                v.push((i as f32 * 0.37, 0.68, 0.26, 0.32, 0.08, true));
            }
            v
        }
        // 2 x 2.
        LibraryStyle::Grid => vec![
            (0.0, 0.0, 0.44, 0.44, 0.12, true),
            (0.56, 0.0, 0.44, 0.44, 0.12, true),
            (0.0, 0.56, 0.44, 0.44, 0.12, true),
            (0.56, 0.56, 0.44, 0.44, 0.12, true),
        ],
        // Capa do meio alta e as laterais menores.
        LibraryStyle::Carousel => vec![
            (0.0, 0.26, 0.17, 0.48, 0.06, true),
            (0.22, 0.12, 0.2, 0.76, 0.07, true),
            (0.46, 0.0, 0.28, 1.0, 0.09, true),
            (0.78, 0.12, 0.2, 0.76, 0.07, false),
        ],
        // Duas prateleiras com capas em pé.
        LibraryStyle::Shelf => vec![
            (0.0, 0.0, 0.26, 0.38, 0.06, true),
            (0.37, 0.0, 0.26, 0.38, 0.06, true),
            (0.74, 0.0, 0.26, 0.38, 0.06, true),
            (0.0, 0.5, 1.0, 0.08, 0.04, true),
            (0.0, 0.62, 0.26, 0.38, 0.06, true),
            (0.37, 0.62, 0.26, 0.38, 0.06, true),
            (0.74, 0.62, 0.26, 0.38, 0.06, true),
        ],
        // Anel com uma capa em cada ponta.
        LibraryStyle::Orbit => vec![
            (0.12, 0.2, 0.76, 0.6, 0.3, false),
            (0.0, 0.34, 0.24, 0.32, 0.12, true),
            (0.76, 0.34, 0.24, 0.32, 0.12, true),
            (0.38, 0.04, 0.24, 0.32, 0.12, true),
        ],
        // Fileira de capas planas.
        LibraryStyle::Row => vec![
            (0.0, 0.2, 0.28, 0.6, 0.08, true),
            (0.36, 0.2, 0.28, 0.6, 0.08, true),
            (0.72, 0.2, 0.28, 0.6, 0.08, true),
        ],
        // Galeria: 3 x 2 capas pequenas.
        LibraryStyle::Gallery => {
            let mut v = Vec::new();
            for r in 0..2 {
                for c in 0..3 {
                    v.push((c as f32 * 0.37, r as f32 * 0.56, 0.26, 0.44, 0.07, true));
                }
            }
            v
        }
    }
}

/// Desenha o ícone do estilo dentro de `box_` (quadrada, centralizada).
pub fn draw<P: StatusPaint>(p: &mut P, z: u32, box_: Rect, style: LibraryStyle, color: [f32; 4]) {
    let s = box_.w.min(box_.h);
    let (ox, oy) = (box_.x + (box_.w - s) * 0.5, box_.y + (box_.h - s) * 0.5);
    let line = (s * 0.09).max(1.2);
    for (x, y, w, h, r, fill) in shapes(style) {
        let rect = Rect::new(ox + x * s, oy + y * s, w * s, h * s);
        if fill {
            p.s_rect(z, rect, r * s, color);
        } else {
            p.s_stroke(z, rect, r * s, line, color);
        }
    }
}
