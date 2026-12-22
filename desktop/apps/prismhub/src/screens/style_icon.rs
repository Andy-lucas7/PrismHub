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
        // Espiral: desenhada à parte (cards girados).
        LibraryStyle::Orbit => Vec::new(),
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

/// Cards numa espiral (o ícone da Espiral): `n` cards, `step` rad entre eles, o raio caindo para
/// `per_turn` a cada volta, esticada `stretch` na horizontal. Devolve `(x, y, larg, alt, ângulo)`
/// em unidades do raio externo, já centrados; o primeiro é o maior.
pub fn spiral(n: usize, step: f32, per_turn: f32, stretch: f32) -> Vec<(f32, f32, f32, f32, f32)> {
    let k = -per_turn.ln() / std::f32::consts::TAU;
    let mut v: Vec<(f32, f32, f32, f32, f32)> = (0..n)
        .map(|i| {
            let th = i as f32 * step;
            let r = (-k * th).exp();
            let (s, c) = (th + 2.4).sin_cos();
            // Tangente da espiral (já esticada): o card acompanha a curva.
            let angle = (-k * s + c).atan2((-k * c - s) * stretch);
            (r * c * stretch, r * s, r * step * 0.78, r * (1.0 - per_turn) * 0.62, angle)
        })
        .collect();
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for &(x, y, w, h, a) in &v {
        let (s, c) = a.sin_cos();
        let e = [(c * w).abs() * 0.5 + (s * h).abs() * 0.5, (s * w).abs() * 0.5 + (c * h).abs() * 0.5];
        lo = [lo[0].min(x - e[0]), lo[1].min(y - e[1])];
        hi = [hi[0].max(x + e[0]), hi[1].max(y + e[1])];
    }
    for q in &mut v {
        q.0 -= (lo[0] + hi[0]) * 0.5;
        q.1 -= (lo[1] + hi[1]) * 0.5;
    }
    v
}

/// Desenha o ícone do estilo dentro de `box_` (quadrada, centralizada).
pub fn draw<P: StatusPaint>(p: &mut P, z: u32, box_: Rect, style: LibraryStyle, color: [f32; 4]) {
    let s = box_.w.min(box_.h);
    let (ox, oy) = (box_.x + (box_.w - s) * 0.5, box_.y + (box_.h - s) * 0.5);
    let line = (s * 0.075).max(1.2);
    if style == LibraryStyle::Orbit {
        for (i, (x, y, w, h, a)) in spiral(8, 0.82, 0.36, 1.0).into_iter().enumerate() {
            let k = s * 0.52;
            let rect = Rect::new(ox + s * 0.5 + (x - w * 0.5) * k, oy + s * 0.5 + (y - h * 0.5) * k, w * k, h * k);
            let fade = if i == 0 { 1.0 } else { 0.85 - i as f32 * 0.07 };
            p.s_rect_rot(z, rect, k * h * 0.2, [color[0], color[1], color[2], color[3] * fade], a);
        }
        return;
    }
    for (x, y, w, h, r, fill) in shapes(style) {
        let rect = Rect::new(ox + x * s, oy + y * s, w * s, h * s);
        if fill {
            p.s_rect(z, rect, r * s, color);
        } else {
            p.s_stroke(z, rect, r * s, line, color);
        }
    }
}

use std::sync::Mutex;
use std::time::{Duration, Instant};

static NAME: Mutex<Option<(LibraryStyle, Option<Instant>)>> = Mutex::new(None);
/// Espera da transição entre estilos, depois entra, fica e sai.
const WAIT: f32 = 0.65;
const IN: f32 = 0.3;
const HOLD: f32 = 1.5;
const OUT: f32 = 0.35;

/// Nome do estilo ao lado do botão por 1,5 s, depois da transição entre estilos: (opacidade,
/// espalhamento do borrão, 0 = nítido). Entra e sai com fade e borrão. `None` quando não há nada a mostrar.
pub fn name_phase(style: LibraryStyle) -> Option<(f32, f32)> {
    let mut g = NAME.lock().ok()?;
    match g.as_mut() {
        None => *g = Some((style, None)),
        Some((last, at)) => {
            if *last != style {
                *last = style;
                *at = Some(Instant::now());
            }
        }
    }
    let t = g.as_ref()?.1?.elapsed().as_secs_f32() - WAIT;
    if t < 0.0 || t >= IN + HOLD + OUT {
        return None;
    }
    let k = if t < IN { t / IN } else if t < IN + HOLD { 1.0 } else { 1.0 - (t - IN - HOLD) / OUT };
    let e = k.clamp(0.0, 1.0);
    let e = e * e * (3.0 - 2.0 * e);
    Some((e, 1.0 - e))
}

/// O nome do estilo está esperando ou animando? Pede quadros, para a animação não depender do mouse.
pub fn name_active() -> bool {
    NAME.lock().ok().and_then(|g| g.as_ref().and_then(|(_, at)| *at)).is_some_and(|at| at.elapsed() < Duration::from_secs_f32(WAIT + IN + HOLD + OUT + 0.1))
}
