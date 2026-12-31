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
// a = cor principal, b = cor do detalhe (só na borda), c = tamanho em px, d.x = padrão (0..4),
// d.y = variação 0..1 do jogo.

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

fn spin(q: vec2<f32>, a: f32) -> vec2<f32> {
    return vec2<f32>(q.x * cos(a) - q.y * sin(a), q.x * sin(a) + q.y * cos(a));
}

// Cristal lapidado: a célula de Voronoi mais próxima (id) e a distância até a divisa.
fn shards(g: vec2<f32>) -> vec3<f32> {
    let base = floor(g);
    var best = 8.0;
    var next = 8.0;
    var id = vec2<f32>(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = base + vec2<f32>(f32(x), f32(y));
            let d = distance(g, c + vec2<f32>(hash2(c), hash2(c + 19.7)));
            if (d < best) {
                next = best;
                best = d;
                id = c;
            } else if (d < next) {
                next = d;
            }
        }
    }
    return vec3<f32>(id, next - best);
}

// Quanto o padrão acende o ponto `q` (px a partir do meio): x = preenchimento, y = fios.
fn pattern(q: vec2<f32>, small: f32) -> vec2<f32> {
    let kind = i32(p.d.x);
    let v = p.d.y;
    if (kind == 0) {
        // Cristais.
        let s = shards(spin(q, v * 6.28) / (small * (0.17 + 0.08 * v)) + v * 31.0);
        let facet = hash2(s.xy);
        return vec2<f32>(facet * facet, 1.0 - smoothstep(0.0, 0.05, s.z));
    }
    if (kind == 1) {
        // Ondas de duas fontes que se cruzam.
        let a = length(q - vec2<f32>(-0.55 + v * 0.3, -0.7) * small) / (small * 0.085);
        let b = length(q - vec2<f32>(0.6, 0.55 + v * 0.3) * small) / (small * 0.085);
        let w = sin(a * 3.14159) * sin(b * 3.14159);
        return vec2<f32>(smoothstep(-0.2, 1.0, w), pow(1.0 - abs(w), 14.0));
    }
    if (kind == 2) {
        // Colmeia.
        let g = spin(q, v * 1.05) / (small * 0.11);
        let cell = vec2<f32>(1.0, 1.7320508);
        let a = (fract(g / cell) - 0.5) * cell;
        let b = (fract((g - cell * 0.5) / cell) - 0.5) * cell;
        var h = a;
        if (dot(b, b) < dot(a, a)) {
            h = b;
        }
        let edge = max(abs(h.x), dot(abs(h), vec2<f32>(0.5, 0.8660254)));
        let id = floor((g - h) * 2.0 + 0.5);
        let lit = hash2(id);
        return vec2<f32>(lit * lit * lit, smoothstep(0.43, 0.49, edge));
    }
    if (kind == 3) {
        // Curvas de nível que ondulam (aurora).
        let g = spin(q, v * 6.28) / small;
        let h = g.y * 5.0 + sin(g.x * (3.0 + 3.0 * v)) * 1.3 + sin(g.x * 7.0 + g.y * 4.0 + v * 9.0) * 0.45;
        let band = 0.5 + 0.5 * sin(h * 3.14159);
        return vec2<f32>(band * band, pow(1.0 - abs(fract(h * 1.5) * 2.0 - 1.0), 18.0));
    }
    // Prismas: triângulos em três eixos.
    let g = spin(q, v * 1.05) / (small * 0.15);
    let t = vec3<f32>(g.x, dot(g, vec2<f32>(-0.5, 0.8660254)), dot(g, vec2<f32>(-0.5, -0.8660254)));
    let f = abs(fract(t) - 0.5);
    let lit = hash2(vec2<f32>(floor(t.x) * 3.0 + floor(t.y), floor(t.z) * 5.0 + floor(t.x)));
    return vec2<f32>(lit * lit, 1.0 - smoothstep(0.0, 0.035, 0.5 - max(f.x, max(f.y, f.z))));
}

@fragment
fn fs_back(v: V) -> @location(0) vec4<f32> {
    let size = p.c.xy;
    let q = v.uv * size - size * 0.5;
    let small = min(size.x, size.y);
    let main = p.a.rgb;
    let lift = mix(main, vec3<f32>(1.0), 0.45);

    // Fundo fundo e escuro na cor principal, com uma luz vinda de um canto que muda por jogo.
    let lamp = vec2<f32>((p.d.y - 0.5) * 0.9, -0.28) * size;
    var c = main * (0.10 + 0.34 * exp(-pow(length(q - lamp) / (small * 0.85), 2.0)));
    c += main * 0.12 * exp(-pow(length(q + lamp) / (small * 0.6), 2.0));

    let pat = pattern(q, small);
    let fall = 0.45 + 0.55 * exp(-pow(length(q - lamp * 0.4) / (small * 1.1), 2.0));
    c += main * pat.x * 0.26 * fall;
    c += lift * pat.y * 0.30 * fall;

    // Sombra macia atrás da logo, sem contorno.
    c *= 1.0 - 0.55 * exp(-pow(length(q * vec2<f32>(1.0, 1.6)) / (small * 0.55), 4.0));

    // Borda de metal na cor do detalhe: faixa, fio interno e cantoneiras.
    let sweep = 0.5 + 0.5 * sin((q.x + q.y * 0.8) / small * 6.5 + p.d.y * 6.0);
    let metal = mix(p.b.rgb * 0.55, mix(p.b.rgb, vec3<f32>(1.0), 0.65), pow(sweep, 3.0));
    let out = box_sdf(q, size * 0.5 - vec2<f32>(small * 0.042), small * 0.052);
    if (out > 0.0) {
        c = main * 0.09;
    }
    c = mix(c, metal, line_at(out, small * 0.022));
    let inner = box_sdf(q, size * 0.5 - vec2<f32>(small * 0.076), small * 0.03);
    c = mix(c, metal, 0.75 * line_at(inner, 1.4));
    let at = abs(q) - (size * 0.5 - vec2<f32>(small * 0.076));
    let gem = abs(at.x + small * 0.035) + abs(at.y + small * 0.035);
    c = mix(c, metal, clamp(small * 0.020 - gem + 0.5, 0.0, 1.0));
    return vec4<f32>(c, 1.0);
}

// A folha é 1,5 vez a carta: faixas de luz na cor principal e faíscas brancas. Soma luz.
@fragment
fn fs_foil(v: V) -> @location(0) vec4<f32> {
    let px = v.uv * p.c.xy * 1.5;
    let small = min(p.c.x, p.c.y);
    let turn = 0.4 + p.d.y * 0.8;
    let along = (px.x * cos(turn) + px.y * sin(turn)) / small;
    let warp = 0.09 * sin((px.x * sin(turn) - px.y * cos(turn)) / small * 7.0);
    let band = pow(0.5 + 0.5 * sin((along + warp) * 9.0), 5.0);
    let fine = 0.5 + 0.5 * sin((px.x - px.y) * 0.55);
    let pearl = mix(p.a.rgb, vec3<f32>(1.0), 0.25 + 0.3 * sin(along * 4.0));
    var light = pearl * band * (0.16 + 0.08 * fine);

    let g = px / (small * 0.055);
    let cell = floor(g);
    let h = hash2(cell + p.d.y * 50.0);
    if (h > 0.9) {
        let d = fract(g) - vec2<f32>(0.3) - 0.4 * vec2<f32>(hash2(cell + 3.1), hash2(cell + 7.7));
        let star = max(exp(-dot(d, d) * 160.0), exp(-abs(d.x) * 40.0 - abs(d.y) * 7.0) + exp(-abs(d.y) * 40.0 - abs(d.x) * 7.0));
        light += mix(p.a.rgb, vec3<f32>(1.0), 0.7) * min(star, 1.0) * (0.2 + 0.8 * band);
    }
    let a = clamp(max(max(light.r, light.g), light.b) * 0.35, 0.0, 1.0);
    return vec4<f32>(light, a);
}
