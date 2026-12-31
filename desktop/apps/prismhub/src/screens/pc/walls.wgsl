// Fundos da Home PC, feitos na GPU. Parado, cada um é desenhado uma vez.
// Luzes é a dança de luzes da entrada (prism_cat::ambient_lights); Mar é o de cover.hlsl.
struct U {
    // largura, altura, tempo, fundo
    a: vec4<f32>,
    // 1 = a base do vidro (ou a última passada do desfoque), opacidade, e o par de cada passada: direção do
    // desfoque, canto da miniatura ou recorte da foto
    b: vec4<f32>,
    place: array<vec4<f32>, 9>,
    color: array<vec4<f32>, 9>,
    turn: array<vec4<f32>, 9>,
}
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn sat(x: f32) -> f32 { return clamp(x, 0.0, 1.0); }

fn h3(x: i32, y: i32, z: i32) -> f32 {
    var n = (u32(x) * 1597334673u) ^ (u32(y) * 3812015801u) ^ (u32(z) * 2798796415u);
    n = (n ^ (n >> 15u)) * 2246822519u;
    n = n ^ (n >> 13u);
    return f32(n >> 8u) / 16777216.0;
}

// Ruído que se repete a cada `per` passos de z.
fn ns(p: vec2<f32>, z: f32, per: i32) -> f32 {
    let i = floor(vec3<f32>(p, z));
    var f = vec3<f32>(p, z) - i;
    f = f * f * (3.0 - 2.0 * f);
    let x = i32(i.x);
    let y = i32(i.y);
    let a = ((i32(i.z) % per) + per) % per;
    let b = (a + 1) % per;
    return mix(
        mix(mix(h3(x, y, a), h3(x + 1, y, a), f.x), mix(h3(x, y + 1, a), h3(x + 1, y + 1, a), f.x), f.y),
        mix(mix(h3(x, y, b), h3(x + 1, y, b), f.x), mix(h3(x, y + 1, b), h3(x + 1, y + 1, b), f.x), f.y),
        f.z);
}

const TAU: f32 = 6.2831853;

// Uma célula de 15 px por texel: claridade da onda e o quanto ela sobe o ponto.
@fragment
fn fs_sea(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let t = u.a.z % 36.0;
    let cell = vec2<i32>(floor(pos.xy)) - vec2<i32>(0, 1);
    let scr = vec2<f32>(1080.0 * u.a.x / u.a.y, 1080.0);
    let ct = (vec2<f32>(cell) + 0.5) * 15.0;
    let p = ct / scr.y;
    let q = (ct - scr * 0.5) / (0.48 * scr.y);
    let warp = vec2<f32>(ns(p * 2.3, t / 3.0, 12), ns(p * 2.3 + vec2<f32>(31.0, 17.0), t / 3.0, 12)) - 0.5;
    let fine = vec2<f32>(ns(p * 9.0, t / 1.5, 24), ns(p * 9.0 + vec2<f32>(5.0, 9.0), t / 1.5, 24)) - 0.5;
    let grain = ns(p * 38.0, t * 2.0, 72);
    var foam = 0.0;
    var swell = 0.0;
    var height = 0.0;
    var slope = vec2<f32>(0.0);
    for (var k = 0; k < 2; k++) {
        var sh = vec4<f32>(0.34, 0.94, 1.9, 1.0);
        var tall = 0.55;
        var cy = 4;
        if (k == 1) {
            sh = vec4<f32>(-0.5, 0.87, 2.7, 0.62);
            tall = 0.34;
            cy = 6;
        }
        let kf = f32(k);
        let dir = sh.xy;
        let gain = sh.w;
        let along = p.x * dir.y - p.y * dir.x;
        let s = dot(p, dir) * sh.z + warp.x * 0.95 + fine.x * 0.16 - f32(cy) * t / 36.0;
        let ph = TAU * s;
        let d = fract(-s);
        swell += gain * cos(ph);
        height += tall * (cos(ph) + 0.25 * cos(2.0 * ph));
        slope -= tall * (sin(ph) + 0.5 * sin(2.0 * ph)) * TAU * sh.z * 0.48 * dir;
        let key = f32(((i32(floor(s + 0.5)) % cy) + cy) % cy);
        let life = ns(vec2<f32>(along * 2.6 + key * 7.3 + kf * 40.0, key * 3.1), t / 2.0, 18);
        let alive = smoothstep(0.34, 0.64, life);
        let lip = exp(-min(d, (1.0 - d) * 4.0) / 0.035) * alive;
        let churn = exp(-d / 0.06) * alive * smoothstep(0.35, 0.75, grain);
        let trail = exp(-d / 0.34) * smoothstep(0.0, 0.05, d) * smoothstep(0.24, 0.55, life);
        var net = 0.0;
        if (trail > 0.02) {
            let at = (p + fine * 0.1 + warp * 0.06) * 8.5;
            let puff = 0.65 * ns(at * 1.1 + vec2<f32>(kf * 11.0, 0.0), t, 36) + 0.35 * ns(at * 2.4 + vec2<f32>(0.0, kf * 5.0), t * 2.0, 72);
            let rise = 0.3 + 0.3 * (1.0 - exp(-d / 0.18));
            net = smoothstep(rise, rise + 0.3, puff);
        }
        foam = max(foam, gain * max(lip * (0.65 + 0.45 * grain), max(churn, trail * net * (0.55 + 0.45 * grain) * 1.1)));
    }
    for (var i = 0; i < 2; i++) {
        var sm = vec4<f32>(0.342, 0.94, 0.3, 0.13);
        var ps = 11.0;
        if (i == 1) {
            sm = vec4<f32>(-0.469, 0.883, 0.21, 0.1);
            ps = 15.0;
        }
        let f = f32(i);
        let n = TAU / sm.z;
        let gr = ns(q * (1.4 + 0.5 * f) + vec2<f32>(f * 13.0, f * 7.0), t / 2.0, 18);
        let a = sm.w * (0.2 + 1.6 * smoothstep(0.2, 0.8, gr));
        let ph = dot(q, sm.xy) * n + warp.x * 5.0 + fine.x * 1.5 - TAU * ps * t / 36.0 + f * 1.7;
        height += a * sin(ph);
        slope += a * cos(ph) * n * sm.xy;
    }
    let no = normalize(vec3<f32>(-slope * 0.168, 1.0));
    let li = vec3<f32>(0.13545, -0.76815, 0.62);
    let spec = pow(sat(dot(no, normalize(li + vec3<f32>(0.0, 0.0, 1.0)))), 90.0) * 1.15;
    var tone = sat(sat(dot(no, li)) * (0.7 + 0.3 * sat(height * 0.5 + 0.5)) * 0.78 + spec);
    tone = sat((tone - 0.42) * 1.2 + 0.42);
    let water = 0.04 + 0.11 * smoothstep(0.2, 1.5, swell) * ns(vec2<f32>(p.x * 14.0, p.y * 30.0) + fine * 3.0, t, 36);
    let gg = h3(cell.x, cell.y, 7);
    var glint = 0.0;
    if (gg < 0.11) {
        let wave = max(0.0, sin(TAU * (h3(cell.x, cell.y, 9) + t * floor(18.0 + 30.0 * gg) / 36.0)));
        glint = pow(wave, 14.0) * smoothstep(0.45, 0.8, ns(vec2<f32>(p.x * 5.0, p.y * 7.0) + warp * 2.0, t / 2.0, 18)) * smoothstep(-0.2, 0.9, swell);
    }
    let w = sat(max(foam, max(water, glint)) * 1.2);
    return vec4<f32>(max(pow(tone, 2.2) * 0.36, w), clamp(height * 0.1764, -0.48, 0.48) + 0.5, 0.0, 1.0);
}

fn blob(p: vec2<f32>, c: vec2<f32>, r: f32) -> f32 {
    let d = p - c;
    return exp(-dot(d, d) / (r * r));
}

// ───────────────────────── Fundos gerados ─────────────────────────
// Uma folha de papel curva: até onde ela vai e a inclinação da borda.
fn edge(x: f32, i: f32, t: f32) -> vec2<f32> {
    let a = 1.15 + 0.17 * i;
    let b = 2.3 + 0.31 * i;
    let u1 = x * a + i * 1.9 + 0.25 * sin(t * 0.09 + i);
    let u2 = x * b - i * 2.7 - t * 0.05;
    return vec2<f32>(0.17 * sin(u1) + 0.055 * sin(u2), 0.17 * a * cos(u1) + 0.055 * b * cos(u2));
}

// Folhas sobrepostas, cada uma com a sombra dela na de trás e a luz correndo pela borda.
fn tone(k: f32) -> vec3<f32> {
    var c = array<vec3<f32>, 8>(
        vec3<f32>(0.035, 0.045, 0.16), vec3<f32>(0.06, 0.13, 0.46), vec3<f32>(0.1, 0.3, 0.86), vec3<f32>(0.36, 0.28, 0.92),
        vec3<f32>(0.8, 0.25, 0.7), vec3<f32>(1.0, 0.34, 0.42), vec3<f32>(1.0, 0.58, 0.3), vec3<f32>(1.0, 0.84, 0.56));
    let x = clamp(k, 0.0, 6.999);
    let f = fract(x);
    return mix(c[i32(x)], c[i32(x) + 1], f * f * (3.0 - 2.0 * f));
}

fn sheets(p: vec2<f32>, wide: f32, px: f32, gray: bool) -> vec3<f32> {
    let t = u.a.z;
    let cs = vec2<f32>(0.914, 0.407);
    let m = p - vec2<f32>(wide * 0.5, 0.5);
    let q = vec2<f32>(m.x * cs.x - m.y * cs.y, m.x * cs.y + m.y * cs.x);
    let along = sat(q.x / wide + 0.5);
    var c = mix(vec3<f32>(0.018, 0.022, 0.07), vec3<f32>(0.04, 0.06, 0.2), along);
    for (var i = 0; i < 7; i++) {
        let f = f32(i);
        let e = edge(q.x, f, t);
        let d = (q.y - (-0.56 + 0.175 * f + e.x)) / sqrt(1.0 + e.y * e.y);
        c *= 1.0 - 0.62 * exp(-max(-d, 0.0) / 0.055) * (1.0 - sat(d / px + 0.5));
        let k = f * 0.82 + along * 1.9 - 0.7;
        let near = tone(k);
        let far = mix(near, tone(k - 1.0), 0.75) * 0.5;
        var body = mix(near, far, smoothstep(0.0, 0.34, d + 0.05 * e.y));
        // A folha vira para a luz onde a borda desce.
        body *= 0.86 + 0.3 * sat(0.5 - e.y * 1.2);
        body += (vec3<f32>(1.0) - body) * 0.42 * exp(-max(d, 0.0) / 0.012) * sat(0.55 - e.y);
        c = mix(c, body, sat(d / px + 0.5));
    }
    if (gray) {
        let l = dot(c, vec3<f32>(0.3, 0.5, 0.2));
        c = mix(vec3<f32>(0.05, 0.052, 0.06), vec3<f32>(0.8, 0.81, 0.84), pow(l, 1.25));
    }
    return c;
}

fn glow(p: vec2<f32>, wide: f32) -> vec3<f32> {
    let a = u.a.z * 0.1;
    var c = mix(vec3<f32>(0.05, 0.07, 0.2), vec3<f32>(0.02, 0.02, 0.07), p.y);
    c = mix(c, vec3<f32>(0.08, 0.36, 0.95), blob(p, vec2<f32>(wide * 0.16 + 0.05 * sin(a), 0.3), 0.6));
    c = mix(c, vec3<f32>(0.56, 0.2, 0.92), 0.9 * blob(p, vec2<f32>(wide * 0.5, 0.86 + 0.05 * cos(a * 1.2)), 0.48));
    c = mix(c, vec3<f32>(1.0, 0.36, 0.34), 0.95 * blob(p, vec2<f32>(wide * 0.82 + 0.05 * cos(a), 0.62), 0.44));
    c = mix(c, vec3<f32>(1.0, 0.74, 0.4), 0.9 * blob(p, vec2<f32>(wide * 0.95, 0.9 + 0.04 * sin(a * 0.8)), 0.3));
    return c;
}

// Gotas de vidro: cada uma entorta a luz do fundo e acende na beirada.
fn drops(p: vec2<f32>, wide: f32, px: f32) -> vec3<f32> {
    let a = u.a.z * 0.12;
    var c = glow(p, wide);
    var ball = array<vec3<f32>, 5>(
        vec3<f32>(wide * 0.86, 0.2, 0.17), vec3<f32>(wide * 0.13, 0.86, 0.3), vec3<f32>(wide * 0.63, 0.52, 0.4),
        vec3<f32>(wide * 0.36, 0.3, 0.2), vec3<f32>(wide * 0.9, 0.83, 0.23));
    for (var i = 0; i < 5; i++) {
        let f = f32(i);
        let o = ball[i].xy + 0.018 * vec2<f32>(sin(a + f * 2.1), cos(a * 1.2 + f * 1.3));
        let r = ball[i].z;
        let v = (p - o) / r;
        let l = length(v);
        c *= 1.0 - 0.34 * exp(-max(length(p - o - vec2<f32>(0.0, 0.07 * r)) - r, 0.0) / (0.16 * r)) * step(1.0, l);
        if (l < 1.0 + px / r) {
            let z = sqrt(max(1.0 - l * l, 0.0));
            // Perto da beirada o vidro mostra o lado oposto do fundo.
            let bend = pow(1.0 - z, 1.6);
            var g = glow(o + v * r * (1.0 - 2.3 * bend), wide);
            g = mix(vec3<f32>(dot(g, vec3<f32>(0.3, 0.59, 0.11))), g, 1.25) * (0.74 + 0.42 * z);
            let n = vec3<f32>(v, z);
            let rim = pow(1.0 - z, 3.0);
            let up = sat(dot(n, normalize(vec3<f32>(-0.45, -0.8, 0.4))));
            g += vec3<f32>(0.62, 0.74, 1.0) * rim * (0.14 + 0.75 * up * up);
            g += vec3<f32>(1.0, 0.72, 0.6) * rim * 0.5 * pow(sat(dot(n.xy, vec2<f32>(0.5, 0.86))), 3.0);
            c = mix(c, g, sat((1.0 - l) * r / px + 0.5));
        }
    }
    c = 1.0 - exp(-c * 1.7);
    return mix(vec3<f32>(dot(c, vec3<f32>(0.3, 0.59, 0.11))), c, 1.16);
}

fn fbm(p: vec2<f32>, s: f32) -> f32 {
    return 0.52 * ns(p, s, 4096) + 0.26 * ns(p * 2.03 + 7.1, s, 4096) + 0.13 * ns(p * 4.1 + 3.7, s, 4096) + 0.07 * ns(p * 8.3 + 1.9, s, 4096);
}

// A borda de um planeta no nascer do sol.
fn dawn(p: vec2<f32>, wide: f32, at: vec2<f32>) -> vec3<f32> {
    let t = u.a.z;
    let big = 2.35;
    let o = vec2<f32>(wide * 0.42, 0.67 + big);
    let v = p - o;
    let d = length(v) - big;
    let ang = atan2(v.x, -v.y);
    let sun = 0.24 + 0.05 * sin(t * 0.03);
    let s = (ang - sun) * big;
    let lit = exp(-s * s * 0.75);
    let wideLit = exp(-abs(s) * 0.62);
    var c = mix(vec3<f32>(0.006, 0.01, 0.028), vec3<f32>(0.012, 0.03, 0.08), sat(p.y * 1.3));
    // Estrelas: mais raras perto da luz.
    let cell = floor(at / 9.0);
    let h = h3(i32(cell.x), i32(cell.y), 21);
    if (h > 0.985 && d > 0.0) {
        let c0 = (cell + 0.5 + 0.6 * (vec2<f32>(h3(i32(cell.x), i32(cell.y), 22), h3(i32(cell.x), i32(cell.y), 23)) - 0.5)) * 9.0;
        let mag = h3(i32(cell.x), i32(cell.y), 24);
        let blink = 0.8 + 0.2 * sin(t * (0.5 + mag) + h * 900.0);
        c += vec3<f32>(0.8, 0.88, 1.0) * exp(-dot(at - c0, at - c0) / (0.6 + 2.4 * mag * mag * mag)) * (0.3 + 0.9 * mag * mag) * blink * sat(d * 5.0) * (1.0 - 0.8 * lit);
    }
    if (d > 0.0) {
        c += vec3<f32>(0.1, 0.34, 1.0) * exp(-d / 0.055) * (0.12 + 1.0 * wideLit);
        c += vec3<f32>(0.35, 0.62, 1.0) * exp(-d / 0.016) * (0.1 + 1.3 * wideLit);
        c += vec3<f32>(1.0, 0.62, 0.34) * exp(-d / 0.012) * lit * 1.5;
    } else {
        // O chão: nuvens que pegam luz rasante perto da borda.
        let depth = -d;
        let g = vec2<f32>(s * 2.2, sqrt(depth) * 9.0);
        let cloud = smoothstep(0.42, 0.78, fbm(vec2<f32>(g.x * 1.6 + 0.4 * g.y, g.y * 1.5), t * 0.02));
        let ray = exp(-depth / 0.1) * wideLit;
        c = vec3<f32>(0.004, 0.009, 0.024);
        c += vec3<f32>(0.05, 0.16, 0.42) * exp(-depth / 0.2) * (0.16 + 0.8 * wideLit);
        c += mix(vec3<f32>(0.35, 0.55, 1.0), vec3<f32>(1.0, 0.7, 0.5), lit) * cloud * (ray * 0.75 + 0.022);
        c += vec3<f32>(0.6, 0.8, 1.0) * exp(-depth / 0.006) * (0.1 + 1.1 * wideLit);
    }
    // O sol: miolo, halo e o risco fino na horizontal.
    let at0 = o + vec2<f32>(sin(sun), -cos(sun)) * (big + 0.004);
    let w = p - at0;
    let r = length(w);
    c += vec3<f32>(1.0, 0.92, 0.82) * (0.003 / (r * r + 0.001)) * select(0.35, 1.0, d > -0.004);
    c += vec3<f32>(1.0, 0.6, 0.36) * exp(-r / 0.17) * 0.5;
    c += vec3<f32>(0.5, 0.7, 1.0) * exp(-abs(w.y) / 0.004) * exp(-abs(w.x) / 0.34) * 0.35;
    return 1.0 - exp(-c * 1.25);
}

// Altura da areia: dunas com um lado longo e o outro caindo de uma vez.
fn sand(p: vec2<f32>, fine: f32) -> f32 {
    let w = vec2<f32>(ns(p * 0.32, 3.0, 4096), ns(p * 0.32 + 17.0, 5.0, 4096)) - 0.5;
    let q = p + w * 3.2;
    let a = fract(q.x * 0.21 + q.y * 0.12);
    var h = select(1.0 - (a - 0.72) / 0.28, a / 0.72, a < 0.72);
    h = h * h * (3.0 - 2.0 * h) * (0.35 + 0.75 * ns(p * 0.23 + 4.0, 9.0, 4096));
    let b = fract(q.x * 0.5 - q.y * 0.17 + 0.3);
    var h2 = select(1.0 - (b - 0.7) / 0.3, b / 0.7, b < 0.7);
    h += 0.22 * h2 * h2 * (3.0 - 2.0 * h2) * ns(p * 0.5 + 9.0, 2.0, 4096);
    if (fine > 0.0) { h += 0.0011 * fine * sin(q.x * 62.0 + q.y * 15.0 + 5.0 * ns(p * 2.0, 1.0, 4096)) * smoothstep(0.25, 0.6, ns(p * 0.9 + 2.0, 6.0, 4096)); }
    return h * 1.25;
}

// Dunas no fim da tarde, por ray marching. Cara demais para animar: só parada.
fn dunes(p: vec2<f32>, wide: f32) -> vec3<f32> {
    let sun = normalize(vec3<f32>(-0.82, 0.24, 0.52));
    let eye = vec3<f32>(3.1, 2.35, 0.0);
    let v = vec2<f32>(p.x - wide * 0.5, 0.5 - p.y);
    let ray = normalize(vec3<f32>(v.x, v.y - 0.2, 1.05));
    let up = max(ray.y, 0.0);
    let toSun = sat(dot(ray, sun));
    var sky = mix(vec3<f32>(0.98, 0.62, 0.42), vec3<f32>(0.42, 0.36, 0.6), sat(up * 3.4));
    sky = mix(sky, vec3<f32>(0.1, 0.13, 0.34), sat(up * 2.2 - 0.25));
    sky += vec3<f32>(1.0, 0.55, 0.25) * pow(toSun, 6.0) * 0.4;
    var t = 0.4;
    var hit = false;
    for (var i = 0; i < 150; i++) {
        let q = eye + ray * t;
        let g = q.y - sand(q.xz, 0.0);
        if (g < 0.0015 * t) { hit = true; break; }
        if (t > 60.0 || q.y > 3.4) { break; }
        t += g * 0.38 + 0.0015 * t;
    }
    if (!hit) { return sky; }
    let q = eye + ray * t;
    let e = 0.004 + 0.0016 * t;
    let near = exp(-t * 0.32);
    let h = sand(q.xz, near);
    let n = normalize(vec3<f32>(h - sand(q.xz + vec2<f32>(e, 0.0), near), e, h - sand(q.xz + vec2<f32>(0.0, e), near)));
    var shade = 1.0;
    var k = 0.03;
    for (var i = 0; i < 40; i++) {
        let s = q + sun * k + vec3<f32>(0.0, 0.004, 0.0);
        shade = min(shade, 9.0 * (s.y - sand(s.xz, 0.0)) / k);
        if (shade < 0.0) { break; }
        k *= 1.16;
    }
    let l = sat(dot(n, sun)) * sat(shade);
    let base = vec3<f32>(0.84, 0.42, 0.25);
    var c = base * (vec3<f32>(1.9, 1.32, 0.86) * l + vec3<f32>(0.17, 0.17, 0.44) * (0.55 + 0.45 * n.y));
    c += vec3<f32>(1.0, 0.7, 0.45) * pow(1.0 - sat(-dot(ray, n)), 4.0) * 0.16 * sat(shade);
    c = c / (1.0 + 0.42 * c);
    return mix(sky, c, exp(-t * 0.05));
}

// Serra escura embaixo da aurora.
fn ridge(c: vec3<f32>, p: vec2<f32>, wide: f32, px: f32) -> vec3<f32> {
    var o = c;
    for (var i = 0; i < 2; i++) {
        let f = f32(i);
        let x = p.x * (1.5 + 0.9 * f) + f * 9.0;
        let h = 0.8 + 0.09 * f - 0.13 * (1.0 - f * 0.4) * fbm(vec2<f32>(x, f * 5.0), 0.0) - 0.05 * abs(ns(vec2<f32>(x * 3.0, 3.0), 0.0, 4096) - 0.5) - 0.012 * ns(vec2<f32>(x * 17.0, 1.0), 0.0, 4096);
        let d = p.y - h;
        let rock = mix(vec3<f32>(0.03, 0.09, 0.11), vec3<f32>(0.008, 0.02, 0.032), sat(f * 0.75 + d * 4.0));
        o = mix(o, rock, sat(d / px + 0.5));
    }
    return o;
}

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let res = u.a.xy;
    let t = u.a.z;
    let kind = i32(u.a.w);
    let low = u.b.x > 0.5;
    if (kind == 8) {
        // Foto cobrindo a tela; `b.zw` = a fração dela que aparece em cada eixo.
        // Na base do vidro cada ponto cobre muitos da foto: a média de 16 evita pontos soltos.
        let n = select(1, 4, low);
        var s = vec3<f32>(0.0);
        for (var i = 0; i < n * n; i++) {
            let o = (vec2<f32>(f32(i % n), f32(i / n)) + 0.5) / f32(n) - 0.5;
            s += textureSampleLevel(tex, smp, 0.5 + ((pos.xy + o) / res - 0.5) * u.b.zw, 0.0).rgb;
        }
        return vec4<f32>(s / f32(n * n), u.b.y);
    }
    // `b.zw` = canto da miniatura dentro da folha delas.
    let at0 = pos.xy - u.b.zw;
    let p = at0 / res.y;
    var c = vec3<f32>(0.0);
    let wide = res.x / res.y;
    // Um pixel, para as bordas saírem lisas.
    let px = 1.0 / res.y;
    if (kind == 0) {
        c = sheets(p, wide, px, false);
    } else if (kind == 1) {
        c = drops(p, wide, px);
    } else if (kind == 2) {
        c = dawn(p, wide, at0 * 1080.0 / res.y);
    } else if (kind == 3) {
        c = dunes(p, wide);
    } else if (kind == 4) {
        c = mix(vec3<f32>(0.012, 0.03, 0.075), vec3<f32>(0.02, 0.085, 0.13), p.y);
        for (var i = 0; i < 3; i++) {
            let z = f32(i);
            let e = p.x * 1.15 + z * 1.7;
            let b = 0.6 - 0.11 * z + 0.13 * sin(e * 1.6 + t * 0.12 + z) + 0.055 * sin(e * 3.7 - t * 0.17 + z * 2.0);
            let d = b - p.y;
            let ray = 0.45 + 0.75 * ns(vec2<f32>(e * 7.0 + 0.5 * sin(t * 0.1 + p.y * 2.0), z * 9.0), t * 0.22, 4096) + 0.35 * (ns(vec2<f32>(e * 24.0, z * 5.0), t * 0.4, 4096) - 0.5);
            var up = exp(d * d * -1100.0);
            if (d > 0.0) { up = exp(-d / (0.2 + 0.12 * ns(vec2<f32>(e * 2.3, z), t * 0.15, 4096))); }
            let k = sat(d / 0.42);
            let col = mix(vec3<f32>(0.18, 0.86, 0.6), mix(vec3<f32>(0.16, 0.5, 0.86), vec3<f32>(0.55, 0.26, 0.8), sat(k * 1.4 - 0.3)), sat(k * 1.7));
            c += col * up * ray * (0.62 - 0.14 * z) * smoothstep(-0.05, 0.35, ns(vec2<f32>(e * 1.1 + z * 4.0, 2.0), t * 0.08, 4096));
        }
        c = ridge(1.0 - exp(-c * 1.3), p, wide, px);
    } else if (kind == 5) {
        let q = (at0 - res * 0.5) / min(res.x, res.y);
        for (var i = 0; i < 9; i++) {
            let o = q - u.place[i].xy;
            let cs = u.turn[i].xy;
            let l = length(vec2<f32>(dot(o, cs), dot(o, vec2<f32>(-cs.y, cs.x))) / u.place[i].zw);
            c += u.color[i].rgb * u.color[i].w * exp(-0.5 * l * l) * sat((3.0 - l) / 0.45);
        }
    } else if (kind == 6) {
        let at = p * 1080.0;
        let wide = vec2<f32>(1080.0 * res.x / res.y, 1080.0);
        let b = vec2<i32>(floor(at / 15.0));
        var w = 0.0;
        if (low) {
            let v = textureLoad(tex, b + vec2<i32>(0, 1), 0).xy;
            let r = 0.45 * max(sqrt(v.x), 0.14);
            w = 3.14 * r * r * (0.22 + 0.78 * v.x) * 1.5;
        } else {
            for (var j = -1; j < 2; j++) {
                let cell = b + vec2<i32>(0, j);
                let v = textureLoad(tex, cell + vec2<i32>(0, 1), 0).xy;
                var ce = (vec2<f32>(cell) + 0.5) * 15.0;
                let fade = 1.0 - smoothstep(0.8, 1.45, length(ce / wide * 2.0 - 1.0));
                ce.y += (v.y - 0.5) * 15.0;
                w = max(w, sat(6.75 * max(sqrt(v.x), 0.14) - length(at - ce) + 0.5) * fade * (0.22 + 0.78 * v.x));
            }
        }
        c = vec3<f32>(w) * 0.6 + vec3<f32>(0.018, 0.019, 0.024);
    } else {
        c = sheets(p, wide, px, true);
    }
    // Pontilhado de meio nível: sem ele os degradês escuros aparecem em faixas.
    c += (fract(52.9829189 * fract(dot(pos.xy, vec2<f32>(0.06711056, 0.00583715)))) - 0.5) / 200.0;
    return vec4<f32>(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), u.b.y);
}

// Gaussiana numa direção (`b.zw` = o passo dela). A última passada (`b.x` = 1) dá mais cor e segura
// os claros, para o texto branco continuar legível sobre o vidro.
@fragment
fn fs_blur(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let at = pos.xy / u.a.xy;
    var w = array<f32, 7>(0.0957, 0.0849, 0.0695, 0.0525, 0.0366, 0.0236, 0.014);
    var s = textureSampleLevel(tex, smp, at, 0.0).rgb * 0.0996;
    for (var k = 1; k < 8; k++) {
        let d = u.b.zw * (f32(k) * 2.0 - 0.5);
        s += (textureSampleLevel(tex, smp, at + d, 0.0).rgb + textureSampleLevel(tex, smp, at - d, 0.0).rgb) * w[k - 1] * 1.19;
    }
    if (u.b.x > 0.5) {
        let y = dot(s, vec3<f32>(0.299, 0.587, 0.114));
        s = clamp(mix(vec3<f32>(y), s, 1.6), vec3<f32>(0.0), vec3<f32>(1.0));
        s = s * (0.96 - 0.3 * smoothstep(0.3, 0.8, y)) + 0.02;
        // Meio nível de pontilhado, só para o degradê não sair em faixas.
        s += (fract(52.9829189 * fract(dot(pos.xy, vec2<f32>(0.06711056, 0.00583715)))) - 0.5) / 255.0;
    }
    return vec4<f32>(s, 1.0);
}
