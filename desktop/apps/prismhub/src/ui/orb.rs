//! A luz de "abrindo o jogo" (modo tela e portátil): um ponto só, com partes que acendem e apagam
//! em luz difusa, como uma onda de luzes juntas atravessando-o.

use std::f32::consts::TAU;

use nivra::{Painter, Rect};

/// Luzes dentro do ponto: uma no meio e seis em volta.
const LAMPS: usize = 7;
/// Segundos entre uma crista da onda e a seguinte.
const PERIOD: f32 = 1.5;
/// Distância das luzes de fora ao centro, em frações do diâmetro.
const RING: f32 = 0.26;
/// Radianos por segundo em que a direção da onda gira, para o desenho não se repetir igual.
const TURN: f32 = 1.1;

/// Posição (frações do diâmetro, a partir do centro) e brilho (0 a 1) da luz `n` no instante `t`.
fn lamp(n: usize, t: f32) -> ([f32; 2], f32) {
    let at = if n == 0 {
        [0.0, 0.0]
    } else {
        let a = TAU * (n - 1) as f32 / (LAMPS - 1) as f32;
        [a.cos() * RING, a.sin() * RING]
    };
    let (dy, dx) = (t * TURN).sin_cos();
    let along = at[0] * dx + at[1] * dy;
    let crest = 0.5 + 0.5 * (TAU * (t / PERIOD - along * 1.3)).cos();
    (at, 0.05 + 0.95 * crest * crest * crest)
}

/// As manchas do ponto: `(x, y, tamanho, opacidade no meio, opacidade na borda)`, do fundo para a frente.
fn glows(center: [f32; 2], d: f32, t: f32, pull: [f32; 2]) -> Vec<(f32, f32, f32, f32, f32)> {
    // Corpo do ponto: um véu fraco que o mantém inteiro mesmo nas partes apagadas.
    let mut out = vec![(center[0], center[1], d, 0.16, 0.09)];
    for n in 0..LAMPS {
        let (at, b) = lamp(n, t);
        let drag = 1.0 + n as f32 * 0.15;
        let (x, y) = (center[0] + at[0] * d + pull[0] * drag, center[1] + at[1] * d + pull[1] * drag);
        // Halo largo e miolo: a luz se difunde para além da parte acesa.
        out.push((x, y, d * 0.68, 0.28 * b, 0.0));
        out.push((x, y, d * 0.46, 0.95 * b, 0.0));
    }
    out
}

/// Desenha o ponto de diâmetro `d` em `center`. `pull` arrasta as luzes (dedo ou analógico), cada
/// uma com um atraso diferente; parado é `[0, 0]`.
pub fn draw(p: &mut Painter<'_>, z: u32, center: [f32; 2], d: f32, t: f32, alpha: f32, pull: [f32; 2]) {
    for (x, y, size, a, edge) in glows(center, d, t, pull) {
        let r = Rect::new(x - size * 0.5, y - size * 0.5, size, size);
        p.radial(z, r, size * 0.5, [1.0, 1.0, 1.0, a * alpha], [1.0, 1.0, 1.0, edge * alpha]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_light_up_and_go_out_in_turn() {
        for n in 0..LAMPS {
            let seen: Vec<f32> = (0..600).map(|i| lamp(n, i as f32 / 100.0).1).collect();
            assert!(seen.iter().all(|b| (0.0..=1.0).contains(b)));
            assert!(seen.iter().any(|b| *b > 0.9) && seen.iter().any(|b| *b < 0.15), "luz {n}");
        }
        // Num mesmo instante um lado está mais aceso que o outro.
        let (a, b) = (lamp(1, 0.3).1, lamp(4, 0.3).1);
        assert!((a - b).abs() > 0.3, "{a} {b}");
    }
}
