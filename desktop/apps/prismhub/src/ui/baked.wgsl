// Efeitos do PrismHub para o `nivra::bake` (colados depois da base `bake.wgsl` da lib).

// Sombra suave da Espiral, como no Android: borrão médio de 42% a 78% da altura, muito borrado de
// 62% a 100%, os dois sumindo para a direita. t0 = médio, t1 = forte.
@fragment
fn fs_fade(v: V) -> @location(0) vec4<f32> {
    let mid = textureSample(t0, samp, v.uv).rgb;
    let heavy = textureSample(t1, samp, v.uv).rgb;
    let corner = clamp(1.0 - v.uv.x / 0.62, 0.0, 1.0);
    let a1 = clamp((v.uv.y - 0.45) / 0.33, 0.0, 1.0) * corner;
    let a2 = clamp((v.uv.y - 0.6) / 0.4, 0.0, 1.0) * corner;
    return vec4<f32>(heavy * a2 + mid * a1 * (1.0 - a2), a2 + a1 * (1.0 - a2));
}

fn segment(p0: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let d = b - a;
    let t = clamp(dot(p0 - a, d) / max(dot(d, d), 1e-6), 0.0, 1.0);
    return length(p0 - a - d * t);
}

// a = cor 1, b = cor 2, c = tamanho da saída (xy) e canto do logo em px (zw), d.xy = tamanho do logo
// em px (0 = sem logo).
// Arte de um console sem capa (o `ProceduralConsoleBackdrop` do Android): carbono, duas luzes nas
// cores do console, faceta e anel claros, logo apagado no canto e escurecido embaixo. t0 = logo.
@fragment
fn fs_console(v: V) -> @location(0) vec4<f32> {
    let size = p.c.xy;
    let px = v.uv * size;
    let big = max(size.x, size.y);
    let small = min(size.x, size.y);
    var c = vec3<f32>(13.0, 13.0, 15.0) / 255.0;
    let d1 = min(distance(px, size * vec2<f32>(0.78, 0.25)) / (big * 0.8), 1.0);
    c = mix(c, p.a.rgb, 0.42 * (1.0 - d1));
    let d2 = min(distance(px, size * vec2<f32>(0.20, 0.78)) / (big * 0.7), 1.0);
    c = mix(c, p.b.rgb, 0.24 * (1.0 - d2));

    let line = 1.5 * max(small / 400.0, 1.0);
    // Faceta convexa: (0.56w, 0) → (w, 0) → (w, 0.72h) → (0.72w, h).
    let q0 = size * vec2<f32>(0.56, 0.0);
    let q1 = size * vec2<f32>(1.0, 0.0);
    let q2 = size * vec2<f32>(1.0, 0.72);
    let q3 = size * vec2<f32>(0.72, 1.0);
    let e = q3 - q0;
    let inside = e.x * (px.y - q0.y) - e.y * (px.x - q0.x) < 0.0 && px.x <= q1.x && px.y >= q0.y
        && (q3.x - q2.x) * (px.y - q2.y) - (q3.y - q2.y) * (px.x - q2.x) >= 0.0;
    if (inside) {
        c = mix(c, vec3<f32>(1.0), 0.03);
    }
    let edge = min(min(segment(px, q0, q1), segment(px, q1, q2)), min(segment(px, q2, q3), segment(px, q3, q0)));
    c = mix(c, vec3<f32>(1.0), 0.07 * clamp(line * 0.5 + 0.5 - edge, 0.0, 1.0));
    let ring = abs(distance(px, size * vec2<f32>(0.76, 0.38)) - small * 0.42);
    c = mix(c, vec3<f32>(1.0), 0.06 * clamp(line * 0.5 + 0.5 - ring, 0.0, 1.0));

    let t = v.uv.y;
    var dark = 0.333 * t / 0.45;
    if (t >= 0.45) {
        dark = 0.333 + (0.91 - 0.333) * (t - 0.45) / 0.55;
    }
    c = c * (1.0 - clamp(dark, 0.0, 1.0));

    let uv = (px - p.c.zw) / max(p.d.xy, vec2<f32>(1.0));
    let logo = textureSample(t0, samp, uv);
    if (p.d.x > 0.0 && all(uv >= vec2<f32>(0.0)) && all(uv <= vec2<f32>(1.0))) {
        c = mix(c, vec3<f32>(1.0), logo.a * 0.10);
    }
    return vec4<f32>(c, 1.0);
}

// ── Verso das cartas ──
// a = cor principal, c = tamanho em px. A estampa e a holografia são desenhadas por cima.

fn box_sdf(q: vec2<f32>, half: vec2<f32>, r: f32) -> f32 {
    let d = abs(q) - half + vec2<f32>(r);
    return length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0) - r;
}

// Fundo do verso: tom escuro da cor `a`, com uma luz macia. É o tom da carta inclinada; parada,
// quem desenha o escurece. O ruído de 1/255 tira as faixas de um degradê tão escuro. c.xy = saída.
@fragment
fn fs_back(v: V) -> @location(0) vec4<f32> {
    let size = p.c.xy;
    let q = v.uv * size - size * 0.5;
    let small = min(size.x, size.y);
    let soft = exp(-pow(length(q * vec2<f32>(1.0, 0.8) - size * vec2<f32>(-0.08, -0.14)) / (small * 0.6), 2.0));
    let grain = fract(sin(dot(v.uv * size, vec2<f32>(12.9898, 78.233))) * 43758.547) - 0.5;
    return vec4<f32>(p.a.rgb * (0.04 + 0.10 * soft) + vec3<f32>(grain / 255.0), 1.0);
}

// Máscara branca da borda: faixa fina junto ao contorno arredondado. c.xy = saída, c.z = raio.
@fragment
fn fs_ring(v: V) -> @location(0) vec4<f32> {
    let size = p.c.xy;
    let q = v.uv * size - size * 0.5;
    let width = min(size.x, size.y) * 0.018;
    // 1 px para dentro: a beirada é suavizada pela própria textura, e os pedaços podem se sobrepor.
    let d = box_sdf(q, size * 0.5 - vec2<f32>(1.0), p.c.z);
    let a = clamp(0.5 - d, 0.0, 1.0) * clamp(d + width + 0.5, 0.0, 1.0);
    return vec4<f32>(a);
}

// A silhueta (alfa) de t0 inclinada: desenhada com a base cisalhada ao contrário, sai em pé, e um
// reflexo reto no plano dela aparece em diagonal. c.xy = saída, c.zw = figura, d.x = inclinação.
@fragment
fn fs_shear(v: V) -> @location(0) vec4<f32> {
    let q = v.uv * p.c.xy - p.c.xy * 0.5;
    let uv = vec2<f32>(q.x - p.d.x * q.y, q.y) / p.c.zw + vec2<f32>(0.5);
    let a = textureSample(t0, samp, uv).a;
    let inside = all(uv >= vec2<f32>(0.0)) && all(uv <= vec2<f32>(1.0));
    return vec4<f32>(select(0.0, a, inside));
}
