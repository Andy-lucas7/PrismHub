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
// c = tamanho em px (xy) e se há capa (z). t0 = capa minúscula e borrada.

// Três tons vivos: os da capa, ou violeta, ciano e rosa do PrismHub.
fn tone(i: i32) -> vec3<f32> {
    var own = array<vec3<f32>, 3>(vec3<f32>(0.55, 0.45, 1.0), vec3<f32>(0.35, 0.82, 1.0), vec3<f32>(1.0, 0.52, 0.82));
    var at = array<vec2<f32>, 3>(vec2<f32>(0.28, 0.24), vec2<f32>(0.72, 0.52), vec2<f32>(0.36, 0.8));
    let s = textureSampleLevel(t0, samp, at[i], 0.0).rgb;
    let lum = dot(s, vec3<f32>(0.299, 0.587, 0.114));
    let vivid = max(mix(vec3<f32>(lum), s, 1.8), vec3<f32>(0.0));
    let top = max(max(vivid.r, vivid.g), max(vivid.b, 0.12));
    // Capa quase cinza ou preta: puxa um pouco do tom padrão para o brilho não sumir.
    let cover = mix(own[i], vivid / top, clamp(top * 2.2, 0.25, 1.0));
    return select(own[i], cover, p.c.z > 0.5);
}

// Os três tons em roda, t em voltas.
fn wheel(t: f32) -> vec3<f32> {
    let x = fract(t) * 3.0;
    let i = i32(floor(x)) % 3;
    return mix(tone(i), tone((i + 1) % 3), smoothstep(0.0, 1.0, fract(x)));
}

fn hash2(c: vec2<f32>) -> f32 {
    return fract(sin(dot(c, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn box_sdf(q: vec2<f32>, half: vec2<f32>, r: f32) -> f32 {
    let d = abs(q) - half + vec2<f32>(r);
    return length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0) - r;
}

fn line_at(d: f32, width: f32) -> f32 {
    return clamp(width * 0.5 + 0.5 - abs(d), 0.0, 1.0);
}

@fragment
fn fs_back(v: V) -> @location(0) vec4<f32> {
    let size = p.c.xy;
    let px = v.uv * size;
    let q = px - size * 0.5;
    let small = min(size.x, size.y);
    let r = length(q);
    let diag = (v.uv.x + v.uv.y) * 0.5;

    var c = vec3<f32>(0.030, 0.032, 0.048);
    c += tone(0) * 0.20 * exp(-pow(length(q - vec2<f32>(-0.3, -0.34) * size) / (small * 0.75), 2.0));
    c += tone(1) * 0.16 * exp(-pow(length(q - vec2<f32>(0.34, 0.36) * size) / (small * 0.75), 2.0));
    c += tone(2) * 0.08 * exp(-pow(r / (small * 0.55), 2.0));

    // Raios a partir do centro e malha de losangos.
    let ray = smoothstep(0.55, 1.0, cos(atan2(q.y, q.x) * 28.0));
    let medal = small * 0.33;
    c += wheel(diag) * ray * 0.055 * smoothstep(medal, medal * 1.6, r);
    let cell = small * 0.085;
    let net = abs(fract(vec2<f32>(q.x + q.y, q.x - q.y) / cell) - vec2<f32>(0.5)) * cell;
    c += wheel(diag + 0.3) * 0.075 * clamp(1.2 - (cell * 0.5 - max(net.x, net.y)), 0.0, 1.0);

    // Medalhão do logo: disco escuro e dois anéis.
    c = mix(c, c * 0.45, 1.0 - smoothstep(medal * 0.92, medal, r));
    c = mix(c, wheel(diag + atan2(q.y, q.x) / 6.2831853), 0.75 * line_at(r - medal, small * 0.008));
    c = mix(c, vec3<f32>(1.0), 0.16 * line_at(r - medal * 1.12, 1.2));

    // Moldura de carta: faixa holográfica e um fio claro por dentro.
    let out = box_sdf(q, size * 0.5 - vec2<f32>(small * 0.045), small * 0.055);
    c = mix(c, wheel(diag * 2.0), 0.9 * line_at(out, small * 0.016));
    let inner = box_sdf(q, size * 0.5 - vec2<f32>(small * 0.078), small * 0.035);
    c = mix(c, vec3<f32>(1.0), 0.20 * line_at(inner, 1.2));
    if (out > 0.0) {
        c = mix(c, wheel(diag) * 0.22, 0.65);
    }
    return vec4<f32>(c, 1.0);
}

// A folha é 1,5 vez a carta: faixas de arco-íris nos tons da capa e faíscas. Soma luz (alfa baixo).
@fragment
fn fs_foil(v: V) -> @location(0) vec4<f32> {
    let px = v.uv * p.c.xy * 1.5;
    let small = min(p.c.x, p.c.y);
    let along = (px.x * 0.82 + px.y * 0.57) / small;
    let warp = 0.09 * sin((px.x * 0.57 - px.y * 0.82) / small * 7.0);
    let band = pow(0.5 + 0.5 * sin((along + warp) * 9.0), 5.0);
    let fine = 0.5 + 0.5 * sin((px.x - px.y) * 0.55);
    var light = wheel(along * 0.9 + warp) * band * (0.20 + 0.09 * fine);

    let g = px / (small * 0.055);
    let cell = floor(g);
    let h = hash2(cell);
    if (h > 0.86) {
        let d = fract(g) - vec2<f32>(0.3) - 0.4 * vec2<f32>(hash2(cell + 3.1), hash2(cell + 7.7));
        let star = max(exp(-dot(d, d) * 160.0), exp(-abs(d.x) * 40.0 - abs(d.y) * 7.0) + exp(-abs(d.y) * 40.0 - abs(d.x) * 7.0));
        light += mix(wheel(h * 9.0), vec3<f32>(1.0), 0.6) * min(star, 1.0) * (0.25 + 0.75 * band);
    }
    let a = clamp(max(max(light.r, light.g), light.b) * 0.35, 0.0, 1.0);
    return vec4<f32>(light, a);
}
