//! Carregamento de um jogo abrindo: um ponto só, com luzes difusas por dentro que acendem e apagam
//! em onda. A luz atravessa o disco e a direção dela gira devagar, então nada salta nem reaparece.

use std::f32::consts::TAU;

use nivra::compositor::{GradientKind, TextureId};
use nivra::{Painter, Rect};

/// Volta da onda, no mesmo ciclo de luz do gato.
const WAVE_SECS: f32 = 2.43;
/// Volta completa da direção em que a onda anda.
const TURN_SECS: f32 = WAVE_SECS * 4.0;
/// Focos de luz: um no meio e um anel em volta dele.
const RING: usize = 6;
const LIGHTS: usize = RING + 1;

/// Um foco no instante `t`: centro (em raios do disco) e brilho de 0 a 1.
fn light(i: usize, t: f32) -> ([f32; 2], f32) {
    let pos = if i == 0 {
        [0.0, 0.0]
    } else {
        // O anel gira ao contrário da onda, bem devagar: o desenho não se repete a cada volta.
        let a = TAU * ((i - 1) as f32 / RING as f32 - t / (TURN_SECS * 2.0));
        [a.cos() * 0.62, a.sin() * 0.62]
    };
    let (sin, cos) = (TAU * t / TURN_SECS).sin_cos();
    let along = pos[0] * cos + pos[1] * sin;
    let crest = 0.5 + 0.5 * (TAU * t / WAVE_SECS - along * 3.8).cos();
    (pos, crest * crest)
}

/// Desenha o ponto de diâmetro `size` centrado em `center`. `pull` é o quanto cada foco é arrastado
/// (o dedo ou o analógico puxam a luz, cada um com o seu atraso); parado, é zero.
pub fn draw(p: &mut Painter<'_>, z: u32, center: [f32; 2], size: f32, t: f32, opacity: f32, pull: [f32; 2]) {
    let r = size * 0.5;
    let white = |a: f32| [1.0, 1.0, 1.0, a * opacity];
    p.rect(z, Rect::new(center[0] - r, center[1] - r, size, size), r, white(0.09));
    let k = p.k;
    for i in 0..LIGHTS {
        let (pos, glow) = light(i, t);
        let lag = 1.0 + i as f32 * 0.15;
        let disc = [center[0] + pull[0] * lag, center[1] + pull[1] * lag];
        let spot = Rect::new(disc[0] + pos[0] * r - r * 0.85, disc[1] + pos[1] * r - r * 0.85, r * 1.7, r * 1.7);
        // Cada luz é um degradê que some nas bordas, recortado pelo disco: parece vir de dentro dele.
        let q = p
            .shape(spot)
            .color(white(0.04 + 0.92 * glow))
            .gradient(GradientKind::Radial, white(0.0), [1.0, 0.0])
            .clip([disc[0] * k, disc[1] * k], [r * k, r * k], r * k);
        p.push(z, TextureId::WHITE, q);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_onda_anda_sem_saltos_e_nunca_apaga_o_ponto() {
        let dt = 1.0 / 240.0;
        for n in 0..(TURN_SECS * 2.0 / dt) as usize {
            let t = n as f32 * dt;
            let mut best = 0.0f32;
            for i in 0..LIGHTS {
                let (a, b) = (light(i, t).1, light(i, t + dt).1);
                assert!((a - b).abs() < 0.03, "salto de brilho em t={t}");
                best = best.max(a);
            }
            assert!(best > 0.3, "ponto apagado em t={t}");
        }
    }
}
