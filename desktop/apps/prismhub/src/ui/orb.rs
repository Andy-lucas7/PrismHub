//! Carregamento de um jogo abrindo: um ponto só, dividido em pedaços que acendem e apagam em onda.
//! Os pedaços se encaixam sem vão nem contorno (juntos são sempre um disco) e a borda entre eles é
//! difusa. Cada um é uma máscara assada uma vez; por quadro são só `PIECES` quads.

use std::f32::consts::TAU;
use std::sync::OnceLock;

use nivra::compositor::{BlendKind, Compositor2D, QuadKind, TextureId};
use nivra::{Painter, Rect};

/// Volta da onda, no mesmo ciclo de luz do gato.
const WAVE_SECS: f32 = 2.43;
/// Volta completa da direção em que a onda anda.
const TURN_SECS: f32 = WAVE_SECS * 4.0;
const PIECES: usize = 13;
/// Lado da máscara e raio do disco dentro dela (a folga guarda o antialias).
const N: usize = 128;
const DISC: f32 = 62.0;
/// Largura da passagem de um pedaço para o outro, em raios do disco.
const SOFT: f32 = 0.075;

static MASKS: OnceLock<[TextureId; PIECES]> = OnceLock::new();

/// Centro de cada pedaço (em raios do disco): um no meio, quatro em volta e oito na borda, fora de
/// esquadro para não virar desenho geométrico.
fn seed(i: usize) -> [f32; 2] {
    let (radius, turns) = match i {
        0 => (0.06, 0.6),
        1..=4 => (0.43, (i - 1) as f32 / 4.0 + 0.07),
        _ => (0.80, (i - 5) as f32 / 8.0 + if i.is_multiple_of(2) { 0.025 } else { -0.012 }),
    };
    let (sin, cos) = (TAU * turns).sin_cos();
    [cos * radius, sin * radius]
}

/// Brilho de um pedaço no instante `t`, de 0 a 1.
fn glow(i: usize, t: f32) -> f32 {
    let pos = seed(i);
    let (sin, cos) = (TAU * t / TURN_SECS).sin_cos();
    let along = pos[0] * cos + pos[1] * sin;
    // Um atraso próprio e pequeno: os pedaços piscam um a um, sem sair da onda.
    let own = ((i * 5) % PIECES) as f32 / PIECES as f32 - 0.5;
    let crest = 0.5 + 0.5 * (TAU * t / WAVE_SECS - along * 2.8 + own * 1.4).cos();
    crest * crest
}

/// Cobertura do ponto `p` (em raios) por cada pedaço. A soma é 1: os pedaços não deixam vão.
fn weights(p: [f32; 2]) -> [f32; PIECES] {
    let dist: [f32; PIECES] = std::array::from_fn(|i| {
        let s = seed(i);
        (p[0] - s[0]).hypot(p[1] - s[1])
    });
    let near = dist.iter().copied().fold(f32::MAX, f32::min);
    let mut w: [f32; PIECES] = std::array::from_fn(|i| ((near - dist[i]) / SOFT).exp());
    let sum: f32 = w.iter().sum();
    w.iter_mut().for_each(|v| *v /= sum);
    w
}

/// Máscaras brancas pré-multiplicadas, uma por pedaço.
fn bake() -> Vec<Vec<u8>> {
    let mut masks = vec![vec![0u8; N * N * 4]; PIECES];
    let c = N as f32 * 0.5;
    for y in 0..N {
        for x in 0..N {
            let d = [x as f32 + 0.5 - c, y as f32 + 0.5 - c];
            let cover = (DISC - d[0].hypot(d[1]) + 0.5).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            let w = weights([d[0] / DISC, d[1] / DISC]);
            let at = (y * N + x) * 4;
            for (mask, w) in masks.iter_mut().zip(w) {
                mask[at..at + 4].fill((w * cover * 255.0).round() as u8);
            }
        }
    }
    masks
}

pub fn init(c: &mut Compositor2D, device: &wgpu::Device, queue: &wgpu::Queue) {
    let ids: Vec<TextureId> = bake().iter().filter_map(|px| c.create_texture_rgba_mipped(device, queue, N as u32, N as u32, px)).collect();
    if let Ok(ids) = ids.try_into() {
        let _ = MASKS.set(ids);
    }
}

/// Desenha o ponto de diâmetro `size` centrado em `center`. `pull` é o quanto cada pedaço é
/// arrastado (o dedo ou o analógico puxam a luz, cada um com o seu atraso); parado, é zero.
pub fn draw(p: &mut Painter<'_>, z: u32, center: [f32; 2], size: f32, t: f32, opacity: f32, pull: [f32; 2]) {
    let Some(masks) = MASKS.get() else { return };
    let side = size * N as f32 / (DISC * 2.0);
    for (i, &mask) in masks.iter().enumerate() {
        let lag = 1.0 + i as f32 * 0.08;
        let spot = Rect::new(center[0] + pull[0] * lag - side * 0.5, center[1] + pull[1] * lag - side * 0.5, side, side);
        // Apagado, o pedaço ainda aparece: o ponto nunca perde o contorno.
        let alpha = (0.10 + 0.90 * glow(i, t)) * opacity;
        let q = p.shape(spot).kind(QuadKind::Texture).color([1.0, 1.0, 1.0, alpha]);
        // Soma, não sobreposição: na passagem entre dois pedaços a luz é a média exata, sem risco.
        p.canvas_at(z).push(z, BlendKind::Plus, mask, q);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_onda_anda_sem_saltos_e_nunca_apaga_o_ponto() {
        let dt = 1.0 / 240.0;
        for n in 0..(TURN_SECS / dt) as usize {
            let t = n as f32 * dt;
            let mut best = 0.0f32;
            for i in 0..PIECES {
                let a = glow(i, t);
                assert!((a - glow(i, t + dt)).abs() < 0.03, "salto de brilho em t={t}");
                best = best.max(a);
            }
            assert!(best > 0.3, "ponto apagado em t={t}");
        }
    }

    #[test]
    fn os_pedacos_cobrem_o_ponto_sem_vao_e_todos_aparecem() {
        for y in -10..=10 {
            for x in -10..=10 {
                let sum: f32 = weights([x as f32 / 10.0, y as f32 / 10.0]).iter().sum();
                assert!((sum - 1.0).abs() < 1e-4);
            }
        }
        for i in 0..PIECES {
            assert!(weights(seed(i))[i] > 0.9, "pedaço {i} sem área própria");
        }
    }
}
