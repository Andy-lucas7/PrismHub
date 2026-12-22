// Base dos desenhos "assados" uma vez numa textura (ver bake.rs). Alpha sempre pré-multiplicado.
// O WGSL de um `Effect` do app é colado depois deste arquivo: usa `Params`, `V`, `t0`, `t1`, `samp`.

struct Params {
    // copy: uv_rect da fonte. gauss: (passo u, passo v, sigma, 0). Nos efeitos do app, livre.
    a: vec4<f32>,
    // copy: (brilho, 0, 0, 0).
    b: vec4<f32>,
    c: vec4<f32>,
    d: vec4<f32>,
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var t0: texture_2d<f32>;
@group(0) @binding(2) var t1: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;

struct V {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> V {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return V(vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0), uv);
}

// Recorte da fonte (os mips fazem a redução sem cintilar), com brilho.
@fragment
fn fs_copy(v: V) -> @location(0) vec4<f32> {
    let c = textureSample(t0, samp, mix(p.a.xy, p.a.zw, v.uv));
    return vec4<f32>(c.rgb * p.b.x, c.a);
}

// Gaussiana separável, núcleo de 2 sigmas como `image::imageops::blur`, bordas repetidas.
@fragment
fn fs_gauss(v: V) -> @location(0) vec4<f32> {
    let sigma = max(p.a.z, 0.5);
    let r = i32(ceil(sigma * 2.0));
    var acc = vec4<f32>(0.0);
    var sum = 0.0;
    for (var i = -r; i <= r; i++) {
        let w = exp(-f32(i * i) / (2.0 * sigma * sigma));
        acc += textureSampleLevel(t0, samp, v.uv + p.a.xy * f32(i), 0.0) * w;
        sum += w;
    }
    return acc / sum;
}
