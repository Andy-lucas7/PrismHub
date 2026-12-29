//! O movimento do carregamento e o desenho dele na GPU. O gato estoura em fluido, o fluido se
//! junta em quatro bolinhas lado a lado e elas trocam de lugar em meia-lua (1↔2, 2↔3, 3↔4),
//! esticando com a velocidade. Só depende do `wgpu`: a ligação com a tela fica em `mod.rs`.
//!
//! Tudo está nas unidades do desenho do gato (o corpo tem 100), com a origem no centro dele. Cada
//! forma é uma cápsula de dois raios, e a GPU as funde com uma união suave: é o que faz o fluido.

use std::f32::consts::{PI, TAU};

/// Gato parado, estouro e reunião, em segundos.
pub const T_CAT: f32 = 0.35;
const T_OUT: f32 = 0.52;
const T_IN: f32 = 0.95;
/// Começo das trocas.
pub const T_SWAP: f32 = T_CAT + T_OUT + T_IN;
/// Quanto o gato leva para se desfazer depois que o fluido começa.
const DISSOLVE: f32 = 0.22;
const SWAP: f32 = 0.52;
const PAIRS: [(usize, usize); 3] = [(0, 1), (1, 2), (2, 3)];
const GAP: f32 = 34.0;
const DOT: f32 = 10.5;

/// Área desenhada, em unidades.
pub const AREA: [f32; 2] = [400.0, 240.0];
const MAX_PRIMS: usize = 128;

type V = [f32; 2];

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1]]
}
fn mul(a: V, k: f32) -> V {
    [a[0] * k, a[1] * k]
}
fn len(a: V) -> f32 {
    a[0].hypot(a[1])
}
fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}
fn ease_out(u: f32) -> f32 {
    1.0 - (1.0 - u).powi(4)
}
fn ease_in_out(u: f32) -> f32 {
    if u < 0.5 {
        4.0 * u * u * u
    } else {
        1.0 - (-2.0 * u + 2.0).powi(3) / 2.0
    }
}

/// Cápsula de `a` (raio `ra`) até `b` (raio `rb`). Pontas iguais = círculo.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Prim {
    pub a: V,
    pub b: V,
    pub ra: f32,
    pub rb: f32,
    pad: V,
}

fn capsule(a: V, b: V, ra: f32, rb: f32) -> Prim {
    Prim { a, b, ra, rb, pad: [0.0; 2] }
}

/// Um quadro: as formas, o quanto elas se fundem e como o gato nítido aparece por cima.
pub struct Scene {
    pub prims: Vec<Prim>,
    pub blend: f32,
    pub cat_scale: f32,
}

struct Drop_ {
    from: V,
    burst: V,
    size: f32,
    dot: usize,
}

/// As gotas em que o gato se parte.
pub struct Fluid {
    drops: Vec<Drop_>,
}

fn inside(p: V, pts: &[V]) -> bool {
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

/// Número de 0 a 1 fixo para cada par: o estouro sai sempre igual.
fn noise(i: usize, salt: u32) -> f32 {
    let mut x = (i as u32).wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

fn dot_at(i: usize) -> V {
    [(i as f32 - 1.5) * GAP, 0.0]
}

impl Fluid {
    /// `shapes` = silhueta do gato nas unidades do desenho (0..100).
    pub fn new(shapes: &[&[V]]) -> Self {
        let mut from = Vec::new();
        let mut n = 0;
        let mut y = -46.0;
        while y < 48.0 {
            let mut x = -48.0;
            while x < 50.0 {
                let p = [x + noise(n, 1) * 4.0 - 2.0, y + noise(n, 2) * 4.0 - 2.0];
                n += 1;
                if shapes.iter().any(|s| inside(add(p, [50.0, 50.0]), s)) {
                    from.push(p);
                }
                x += 8.5;
            }
            y += 8.5;
        }
        from.truncate(MAX_PRIMS - 4);
        // Cada gota vai para a bolinha do seu lado: da esquerda para a direita, em partes iguais.
        let mut order: Vec<usize> = (0..from.len()).collect();
        order.sort_by(|&a, &b| (from[a][0] + noise(a, 3) * 12.0).total_cmp(&(from[b][0] + noise(b, 3) * 12.0)));
        let mut dot = vec![0; from.len()];
        for (k, &i) in order.iter().enumerate() {
            dot[i] = k * 4 / from.len();
        }
        let drops = from
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                let angle = p[1].atan2(p[0]) + noise(i, 4) - 0.5;
                let reach = 14.0 + noise(i, 5) * 30.0 + len(p) * 0.3;
                let out = add(p, [angle.cos() * reach, angle.sin() * reach]);
                Drop_ { from: p, burst: [out[0] * 1.3, out[1] * 0.78], size: 4.4 + noise(i, 6) * 4.2, dot: dot[i] }
            })
            .collect();
        Self { drops }
    }

    /// Posição e raio de uma gota no estouro e na reunião.
    fn drop_at(&self, i: usize, t: f32) -> (V, f32) {
        let d = &self.drops[i];
        if t < T_CAT + T_OUT {
            let w = clamp01((t - T_CAT) / T_OUT);
            // Um resto de avanço no fim do estouro: o fluido nunca para no ar.
            let u = 0.82 * ease_out(w) + 0.18 * w;
            return (add(d.from, mul(sub(d.burst, d.from), u)), d.size * (1.0 - 0.12 * u));
        }
        let late = (i % 7) as f32 / 7.0 * 0.18;
        let u = ease_in_out(clamp01((t - T_CAT - T_OUT - late * T_IN) / (T_IN * (1.0 - late))));
        let (a, b) = (d.burst, dot_at(d.dot));
        let side = [-(b[1] - a[1]) * 0.28, (b[0] - a[0]) * 0.28];
        let m = add(mul(add(a, b), 0.5), side);
        let v = 1.0 - u;
        let p = add(add(mul(a, v * v), mul(m, 2.0 * u * v)), mul(b, u * u));
        (p, d.size * 0.88 * v + DOT * 0.62 * u)
    }

    /// `t` em segundos desde que o gato aparece; `pull` arrasta a luz (dedo ou analógico).
    pub fn scene(&self, t: f32, pull: V) -> Scene {
        let cat_scale = if t < T_CAT { 1.0 } else { (1.0 - (t - T_CAT) / DISSOLVE).max(0.0) };
        let mut prims = Vec::with_capacity(self.drops.len() + 8);
        let mut blend = 2.0;
        if (T_CAT..T_SWAP).contains(&t) {
            let settle = clamp01((t - (T_SWAP - 0.3)) / 0.3);
            blend = 7.0 * (1.0 - settle) + 2.0 * settle;
            for i in 0..self.drops.len() {
                let (p, r) = self.drop_at(i, t);
                let (q, _) = self.drop_at(i, t - 0.035);
                let shift = mul(pull, 1.0 + (i % 8) as f32 * 0.08);
                prims.push(capsule(add(q, shift), add(p, shift), r * 0.45, r));
            }
            if settle > 0.0 {
                for j in 0..4 {
                    let c = add(dot_at(j), mul(pull, 1.0 + j as f32 * 0.15));
                    prims.push(capsule(c, c, DOT * settle, DOT * settle));
                }
            }
        } else if t >= T_SWAP {
            let s = t - T_SWAP;
            let dt = 1.0 / 120.0;
            let (now, before, tail) = (swap(s), swap((s - dt).max(0.0)), swap((s - 0.035).max(0.0)));
            for j in 0..4 {
                let shift = mul(pull, 1.0 + j as f32 * 0.15);
                let v = mul(sub(now[j], before[j]), 1.0 / dt);
                let speed = len(v);
                let stretch = 1.0 + 0.34 * (speed / 260.0).min(1.0);
                let e = if speed > 1e-3 { mul(v, 1.0 / speed) } else { [1.0, 0.0] };
                // Gota: a frente avança um pouco, a traseira fica mais comprida e mais fina.
                let wide = DOT / stretch.powf(0.3);
                let thin = wide * (1.0 - 1.25 * (stretch - 1.0));
                let head = add(now[j], mul(e, DOT * (1.0 + (stretch - 1.0) * 0.5) - wide));
                // Passa pelo ponto onde a bolinha está e acompanha a curva: nem quina, nem degrau.
                let mid = add(now[j], shift);
                prims.push(capsule(add(tail[j], shift), mid, thin * 0.85, wide));
                prims.push(capsule(mid, add(head, shift), wide, wide));
            }
        }
        Scene { prims, blend, cat_scale }
    }
}

/// Onde está cada bolinha `s` segundos depois do começo das trocas.
fn swap(s: f32) -> [V; 4] {
    let k = (s / SWAP) as usize;
    let u = ease_in_out(clamp01((s - k as f32 * SWAP) / (SWAP * 0.94)));
    // `slot[lugar]` = bolinha. As trocas já feitas se repetem a cada 12.
    let mut slot = [0, 1, 2, 3];
    for j in 0..k % 12 {
        let (a, b) = PAIRS[j % 3];
        slot.swap(a, b);
    }
    let (a, b) = PAIRS[k % 3];
    let mid = mul(add(dot_at(a), dot_at(b)), 0.5);
    let half = GAP * 0.5;
    let mut pos = [[0.0; 2]; 4];
    for (place, &ball) in slot.iter().enumerate() {
        pos[ball] = if place == a {
            // Esta vai por cima...
            let th = PI + PI * u;
            add(mid, [th.cos() * half, th.sin() * half * 1.15])
        } else if place == b {
            // ...e esta por baixo.
            let th = TAU * 0.5 * u;
            add(mid, [th.cos() * half, th.sin() * half * 1.15])
        } else {
            dot_at(place)
        };
    }
    pos
}

const SHADER: &str = r#"
struct Prim { ends: vec4<f32>, radii: vec4<f32> };
struct U { view: vec4<f32>, extra: vec4<f32>, prims: array<Prim, 128> };
@group(0) @binding(0) var<uniform> u: U;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

// Cápsula de dois raios (distância assinada).
fn capsule(point: vec2<f32>, a: vec2<f32>, b: vec2<f32>, ra: f32, rb: f32) -> f32 {
    let p = point - a;
    let ab = b - a;
    let h = dot(ab, ab);
    let diff = ra - rb;
    if (h <= diff * diff + 1e-4) {
        return select(length(p - ab) - rb, length(p) - ra, ra >= rb);
    }
    let q = vec2<f32>(abs(dot(p, vec2<f32>(ab.y, -ab.x))), dot(p, ab)) / h;
    let c = vec2<f32>(sqrt(h - diff * diff), diff);
    let k = c.x * q.y - c.y * q.x;
    let n = dot(q, q);
    if (k < 0.0) { return sqrt(h * n) - ra; }
    if (k > c.x) { return sqrt(h * max(n + 1.0 - 2.0 * q.y, 0.0)) - rb; }
    return dot(c, q) - ra;
}

@fragment
fn fs(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let unit = u.view.z;
    let blend = u.view.w;
    let p = (at.xy - u.view.xy * 0.5) / unit;
    var d = 1e4;
    for (var i = 0u; i < u32(u.extra.x); i++) {
        let s = u.prims[i];
        let e = capsule(p, s.ends.xy, s.ends.zw, s.radii.x, s.radii.y);
        let h = max(blend - abs(d - e), 0.0) / blend;
        d = min(d, e) - h * h * blend * 0.25;
    }
    let a = clamp(0.5 - d * unit, 0.0, 1.0);
    return vec4<f32>(a, a, a, a);
}
"#;

#[repr(C)]
#[derive(Clone, Copy)]
struct Uniforms {
    view: [f32; 4],
    extra: [f32; 4],
    prims: [Prim; MAX_PRIMS],
}

/// Desenha uma cena num alvo `Rgba8Unorm` (branco com alpha pré-multiplicado).
pub struct Renderer {
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

impl Renderer {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("goo"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("goo"),
            layout: None,
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"), targets: &[Some(wgpu::TextureFormat::Rgba8Unorm.into())], compilation_options: Default::default() }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("goo"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("goo"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() }],
        });
        Self { pipeline, uniforms, bind }
    }

    /// Desenha no canto `size` de `target`, centrado, com `unit` px por unidade.
    pub fn render(&self, device: &wgpu::Device, queue: &wgpu::Queue, target: &wgpu::TextureView, size: [u32; 2], unit: f32, scene: &Scene) {
        let mut u = Uniforms {
            view: [size[0] as f32, size[1] as f32, unit, scene.blend],
            extra: [scene.prims.len().min(MAX_PRIMS) as f32, 0.0, 0.0, 0.0],
            prims: [Prim::default(); MAX_PRIMS],
        };
        for (slot, p) in u.prims.iter_mut().zip(&scene.prims) {
            *slot = *p;
        }
        // SAFETY: `Uniforms` é `repr(C)` só com `f32`, sem lacunas.
        let bytes = unsafe { std::slice::from_raw_parts((&u as *const Uniforms).cast::<u8>(), std::mem::size_of::<Uniforms>()) };
        queue.write_buffer(&self.uniforms, 0, bytes);
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("goo"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_viewport(0.0, 0.0, size[0] as f32, size[1] as f32, 0.0, 1.0);
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit([encoder.finish()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: [V; 4] = [[5.0, 5.0], [95.0, 5.0], [95.0, 95.0], [5.0, 95.0]];

    #[test]
    fn as_bolinhas_nao_saltam_e_terminam_cada_troca_num_lugar() {
        let dt = 1.0 / 240.0;
        for n in 0..(SWAP * 24.0 / dt) as usize {
            let (a, b) = (swap(n as f32 * dt), swap((n + 1) as f32 * dt));
            for j in 0..4 {
                assert!(len(sub(a[j], b[j])) < 3.0, "salto em {n}");
            }
        }
        for k in 0..24 {
            let p = swap(k as f32 * SWAP);
            for place in 0..4 {
                assert_eq!(p.iter().filter(|q| len(sub(**q, dot_at(place))) < 0.01).count(), 1);
            }
        }
    }

    #[test]
    fn o_gato_se_desfaz_e_tudo_cabe_na_area() {
        let f = Fluid::new(&[&SQUARE]);
        assert!(f.scene(0.0, [0.0; 2]).prims.is_empty());
        for n in 0..600 {
            let s = f.scene(n as f32 / 100.0, [0.0; 2]);
            assert!(s.prims.len() <= MAX_PRIMS);
            for p in &s.prims {
                for (c, r) in [(p.a, p.ra), (p.b, p.rb)] {
                    assert!(c[0].abs() + r < AREA[0] * 0.5 && c[1].abs() + r < AREA[1] * 0.5, "fora em t={}", n as f32 / 100.0);
                }
            }
        }
        assert_eq!(f.scene(T_CAT + 1.0, [0.0; 2]).cat_scale, 0.0);
    }
}
