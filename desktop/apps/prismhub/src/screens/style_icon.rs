//! Ícone de cada estilo de home (botão de estilo do topo), desenhado com as mesmas primitivas
//! do ícone de rede, então serve ao modo portátil e ao modo tela.

use super::handheld::paint::Rect;
use super::handheld::prefs::LibraryStyle;
use super::status::StatusPaint;

/// (x, y, w, h, raio) numa caixa de 0 a 1; `true` = cheio, `false` = só contorno.
type Shape = (f32, f32, f32, f32, f32, bool);

fn shapes(style: LibraryStyle) -> Vec<Shape> {
    // Traço fino e uma única peça cheia (o card em foco): leve, igual em todos os estilos.
    match style {
        // Destaque cheio e a fileira de capas em contorno.
        LibraryStyle::Spotlight => {
            let mut v = vec![(0.0, 0.0, 1.0, 0.56, 0.16, true)];
            for i in 0..3 {
                v.push((i as f32 * 0.37, 0.7, 0.26, 0.3, 0.1, false));
            }
            v
        }
        // 2 x 2, com o primeiro cheio.
        LibraryStyle::Grid => vec![
            (0.0, 0.0, 0.44, 0.44, 0.14, true),
            (0.56, 0.0, 0.44, 0.44, 0.14, false),
            (0.0, 0.56, 0.44, 0.44, 0.14, false),
            (0.56, 0.56, 0.44, 0.44, 0.14, false),
        ],
        // Capa do meio cheia e alta, laterais em contorno.
        LibraryStyle::Carousel => vec![
            (0.0, 0.24, 0.2, 0.52, 0.1, false),
            (0.3, 0.0, 0.4, 1.0, 0.14, true),
            (0.8, 0.24, 0.2, 0.52, 0.1, false),
        ],
        // Prateleira: duas fileiras em contorno com uma capa cheia.
        LibraryStyle::Shelf => vec![
            (0.0, 0.0, 0.26, 0.4, 0.1, false),
            (0.37, 0.0, 0.26, 0.4, 0.1, true),
            (0.74, 0.0, 0.26, 0.4, 0.1, false),
            (0.0, 0.6, 0.26, 0.4, 0.1, false),
            (0.37, 0.6, 0.26, 0.4, 0.1, false),
            (0.74, 0.6, 0.26, 0.4, 0.1, false),
        ],
        // Anel com uma capa cheia na frente.
        LibraryStyle::Orbit => vec![
            (0.0, 0.14, 1.0, 0.72, 0.36, false),
            (0.36, 0.3, 0.28, 0.4, 0.12, true),
        ],
        // Fileira de capas planas, a do meio cheia.
        LibraryStyle::Row => vec![
            (0.0, 0.22, 0.28, 0.56, 0.1, false),
            (0.36, 0.22, 0.28, 0.56, 0.1, true),
            (0.72, 0.22, 0.28, 0.56, 0.1, false),
        ],
        // Galeria: 3 x 2 capas pequenas, a primeira cheia.
        LibraryStyle::Gallery => {
            let mut v = Vec::new();
            for r in 0..2 {
                for c in 0..3 {
                    v.push((c as f32 * 0.37, r as f32 * 0.56, 0.26, 0.44, 0.1, r == 0 && c == 0));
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
    let line = (s * 0.075).max(1.2);
    for (x, y, w, h, r, fill) in shapes(style) {
        let rect = Rect::new(ox + x * s, oy + y * s, w * s, h * s);
        if fill {
            p.s_rect(z, rect, r * s, color);
        } else {
            p.s_stroke(z, rect, r * s, line, color);
        }
    }
}

/// Nome do estilo ao lado do botão por 1,5 s depois de trocar: (opacidade, espalhamento do borrão em
/// fração, 0 = nítido). Entra e sai com fade e borrão. `None` quando não há nada a mostrar.
pub fn name_phase(style: LibraryStyle) -> Option<(f32, f32)> {
    use std::sync::Mutex;
    use std::time::Instant;
    static STATE: Mutex<Option<(LibraryStyle, Option<Instant>)>> = Mutex::new(None);
    let mut g = STATE.lock().ok()?;
    let now = Instant::now();
    match g.as_mut() {
        None => *g = Some((style, None)),
        Some((last, at)) => {
            if *last != style {
                *last = style;
                // O nome entra depois da transição entre estilos.
                *at = Some(now + std::time::Duration::from_millis(650));
            }
        }
    }
    let at = g.as_ref()?.1?;
    if now < at {
        return None;
    }
    let t = now.duration_since(at).as_secs_f32();
    const IN: f32 = 0.25;
    const HOLD: f32 = 1.5;
    const OUT: f32 = 0.3;
    if t >= HOLD + OUT {
        return None;
    }
    let k = if t < IN { t / IN } else if t < HOLD { 1.0 } else { 1.0 - (t - HOLD) / OUT };
    let k = k.clamp(0.0, 1.0);
    let e = k * k * (3.0 - 2.0 * k);
    Some((e, 1.0 - e))
}
