//! Estrela de favorito desenhada como textura (a glifo da fonte saía torta e desalinhada).

use nivra::compositor::{Compositor2D, TextureId};
use std::sync::OnceLock;

/// (cheia, contorno), quadradas e centradas.
pub static STARS: OnceLock<(TextureId, TextureId)> = OnceLock::new();

const N: usize = 128;

fn inside(p: [f32; 2], pts: &[[f32; 2]]) -> bool {
    let mut c = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}

fn star(scale: f32) -> Vec<[f32; 2]> {
    let (c, r) = (N as f32 * 0.5, N as f32 * 0.5 * 0.94 * scale);
    // Centro óptico da estrela fica um pouco abaixo do centro da caixa.
    let cy = N as f32 * 0.5 + N as f32 * 0.03 * scale;
    (0..10)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let rr = if i % 2 == 0 { r } else { r * 0.50 };
            [c + rr * a.cos(), cy + rr * a.sin()]
        })
        .collect()
}

fn bake(outline: bool) -> Vec<u8> {
    let outer = star(1.0);
    let inner = star(0.68);
    let mut px = vec![0u8; N * N * 4];
    for y in 0..N {
        for x in 0..N {
            let mut hit = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let p = [x as f32 + (sx as f32 + 0.5) / 4.0, y as f32 + (sy as f32 + 0.5) / 4.0];
                    let on = inside(p, &outer) && !(outline && inside(p, &inner));
                    hit += on as u32;
                }
            }
            let a = (hit * 255 / 16) as u8;
            let i = (y * N + x) * 4;
            px[i..i + 4].copy_from_slice(&[a, a, a, a]);
        }
    }
    px
}

pub fn init(c: &mut Compositor2D, device: &wgpu::Device, queue: &wgpu::Queue) {
    let full = c.create_texture_rgba_mipped(device, queue, N as u32, N as u32, &bake(false));
    let line = c.create_texture_rgba_mipped(device, queue, N as u32, N as u32, &bake(true));
    if let (Some(a), Some(b)) = (full, line) {
        let _ = STARS.set((a, b));
    }
}

/// Lápis de editar (textura única, branca).
pub static PENCIL: OnceLock<TextureId> = OnceLock::new();

fn pencil_polys() -> Vec<Vec<[f32; 2]>> {
    let rot = |pts: &[[f32; 2]]| -> Vec<[f32; 2]> {
        let (s, c) = (std::f32::consts::FRAC_PI_4.sin(), std::f32::consts::FRAC_PI_4.cos());
        pts.iter().map(|p| [64.0 + (p[0] * c - p[1] * s) * 1.05, 64.0 + (p[0] * s + p[1] * c) * 1.05]).collect()
    };
    vec![
        // corpo (com um vão do borracha) e ponta
        rot(&[[-11.0, -50.0], [11.0, -50.0], [11.0, -40.0], [-11.0, -40.0]]),
        rot(&[[-11.0, -34.0], [11.0, -34.0], [11.0, 24.0], [-11.0, 24.0]]),
        rot(&[[-11.0, 30.0], [11.0, 30.0], [0.0, 56.0]]),
    ]
}

/// Textura branca dos polígonos (em px da textura), com 16 amostras por ponto.
fn bake_polys(c: &mut Compositor2D, device: &wgpu::Device, queue: &wgpu::Queue, polys: &[Vec<[f32; 2]>]) -> Option<TextureId> {
    let mut px = vec![0u8; N * N * 4];
    for y in 0..N {
        for x in 0..N {
            let mut hit = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let p = [x as f32 + (sx as f32 + 0.5) / 4.0, y as f32 + (sy as f32 + 0.5) / 4.0];
                    hit += polys.iter().any(|poly| inside(p, poly)) as u32;
                }
            }
            let a = (hit * 255 / 16) as u8;
            let i = (y * N + x) * 4;
            px[i..i + 4].copy_from_slice(&[a, a, a, a]);
        }
    }
    c.create_texture_rgba_mipped(device, queue, N as u32, N as u32, &px)
}

pub fn init_pencil(c: &mut Compositor2D, device: &wgpu::Device, queue: &wgpu::Queue) {
    if let Some(t) = bake_polys(c, device, queue, &pencil_polys()) {
        let _ = PENCIL.set(t);
    }
}

/// Os brilhos do Android (`PrismSparkles`): o ícone `AutoAwesome` e a centelha de quatro pontas.
pub static SPARKLES: OnceLock<(TextureId, TextureId)> = OnceLock::new();

/// O desenho do `AutoAwesome`, na caixa de 24 do ícone.
fn awesome_polys() -> Vec<Vec<[f32; 2]>> {
    // Estrela de quatro pontas: meia-altura `r` e meio lado `k` do quadrado entre as pontas.
    let star = |cx: f32, cy: f32, r: f32, k: f32| -> Vec<[f32; 2]> {
        [[0.0, -r], [k, -k], [r, 0.0], [k, k], [0.0, r], [-k, k], [-r, 0.0], [-k, -k]].iter().map(|p| [cx + p[0], cy + p[1]]).collect()
    };
    [star(19.0, 5.0, 4.0, 1.25), star(9.0, 12.0, 8.0, 2.5), star(19.0, 19.0, 4.0, 1.25)]
        .into_iter()
        .map(|poly| poly.iter().map(|p| p.map(|v| v / 24.0 * N as f32)).collect())
        .collect()
}

/// Centelha: quatro curvas que passam pelo centro (`√|x| + √|y| = 1`).
fn glint_poly() -> Vec<[f32; 2]> {
    const STEPS: usize = 12;
    let half = N as f32 * 0.5;
    (0..4 * STEPS)
        .map(|i| {
            let (side, t) = (i / STEPS, (i % STEPS) as f32 / STEPS as f32);
            let (a, b) = (t * t, (1.0 - t) * (1.0 - t));
            let [x, y] = [[a, -b], [b, a], [-a, b], [-b, -a]][side];
            [half + x * half, half + y * half]
        })
        .collect()
}

pub fn init_sparkles(c: &mut Compositor2D, device: &wgpu::Device, queue: &wgpu::Queue) {
    let icon = bake_polys(c, device, queue, &awesome_polys());
    let glint = bake_polys(c, device, queue, &[glint_poly()]);
    if let (Some(icon), Some(glint)) = (icon, glint) {
        let _ = SPARKLES.set((icon, glint));
    }
}
