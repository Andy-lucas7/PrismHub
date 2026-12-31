// Fundos da Home PC, feitos na GPU. Parado, cada um é desenhado uma vez.
// Luzes é a dança de luzes da entrada (prism_cat::ambient_lights); Mar é o de cover.hlsl.
struct U {
    // largura, altura, tempo, fundo
    a: vec4<f32>,
    // baixa resolução (1 = a base do vidro), opacidade, e o par de cada passada: direção do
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

fn r3(t: f32, a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, m: f32) -> vec3<f32> {
    if (t < m) { return mix(a, b, t / m); }
    return mix(b, c, (t - m) / (1.0 - m));
}

struct Silk { s: vec3<f32>, cs: vec2<f32>, f: f32, un: vec2<f32>, mx: f32, a0: vec3<f32>, a1: vec3<f32>, a2: vec3<f32>, b0: vec3<f32>, b1: vec3<f32>, b2: vec3<f32> }

fn silk(p: vec2<f32>, k: Silk) -> vec3<f32> {
    let t = u.a.z;
    let x = p.x * k.cs.x + p.y * k.cs.y;
    var y = -p.x * k.cs.y + p.y * k.cs.x;
    y += 0.16 * sin(1.7 * x + k.s.x + t * 0.17) + 0.07 * sin(3.1 * x + 1.3 * y + k.s.y - t * 0.13);
    let q = k.f * y + 0.55 * sin(1.2 * x + 2.0 * y + k.s.z + t * 0.11) + 0.05 * sin(t * 0.21);
    var f = fract(q);
    if (f < 0.8) { f = pow(f / 0.8, 1.7); } else { f = 1.0 - pow((f - 0.8) / 0.2, 0.8); }
    f = sat(f);
    f = f * f * (3.0 - 2.0 * f);
    var w = pow(sat((x - k.un.x) / k.un.y + 0.12 * sin(2.0 * y)), k.mx);
    w = w * w * (3.0 - 2.0 * w);
    return mix(r3(f, k.a0, k.a1, k.a2, 0.5), r3(f, k.b0, k.b1, k.b2, 0.5), w) / 255.0;
}

fn blob(p: vec2<f32>, c: vec2<f32>, r: f32) -> f32 {
    let d = p - c;
    return exp(-dot(d, d) / (r * r));
}

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let res = u.a.xy;
    let t = u.a.z;
    let kind = i32(u.a.w);
    let low = u.b.x > 0.5;
    if (kind == 8) {
        // Foto cobrindo a tela; `b.zw` = a fração dela que aparece em cada eixo.
        return vec4<f32>(textureSampleLevel(tex, smp, 0.5 + (pos.xy / res - 0.5) * u.b.zw, 0.0).rgb, u.b.y);
    }
    // `b.zw` = canto da miniatura dentro da folha delas.
    let at0 = pos.xy - u.b.zw;
    let p = at0 / res.y;
    var c = vec3<f32>(0.0);
    if (kind == 0) {
        c = silk(p, Silk(vec3<f32>(0.292, 1.735, 4.326), vec2<f32>(0.8139, -0.581), 1.25, vec2<f32>(-0.581, 2.028), 1.5,
            vec3<f32>(58.0, 74.0, 108.0), vec3<f32>(108.0, 128.0, 170.0), vec3<f32>(178.0, 192.0, 220.0),
            vec3<f32>(104.0, 70.0, 84.0), vec3<f32>(196.0, 132.0, 112.0), vec3<f32>(226.0, 184.0, 162.0)));
    } else if (kind == 1) {
        c = silk(p, Silk(vec3<f32>(5.802, 3.283, 5.836), vec2<f32>(0.8525, 0.5227), 1.5, vec2<f32>(0.0, 2.038), 1.1,
            vec3<f32>(9.0, 22.0, 30.0), vec3<f32>(20.0, 66.0, 80.0), vec3<f32>(96.0, 160.0, 166.0),
            vec3<f32>(48.0, 14.0, 14.0), vec3<f32>(176.0, 66.0, 36.0), vec3<f32>(250.0, 186.0, 132.0)));
    } else if (kind == 2) {
        c = silk(p, Silk(vec3<f32>(0.925, 4.44, 1.58), vec2<f32>(0.9394, 0.3429), 1.6, vec2<f32>(0.0, 2.013), 1.0,
            vec3<f32>(10.0, 10.0, 12.0), vec3<f32>(44.0, 45.0, 50.0), vec3<f32>(150.0, 152.0, 160.0),
            vec3<f32>(16.0, 16.0, 18.0), vec3<f32>(70.0, 71.0, 76.0), vec3<f32>(206.0, 206.0, 212.0)));
    } else if (kind == 3) {
        let n = 15.0;
        let k = p.x * n;
        let f = fract(k) - 0.5;
        let q = vec2<f32>((floor(k) + 0.5 + f * -2.6) / n, p.y + 0.05 * f);
        let a = t * 0.16;
        c = vec3<f32>(0.055, 0.05, 0.12);
        c = mix(c, vec3<f32>(0.14, 0.2, 0.62), blob(q, vec2<f32>(0.28 + 0.12 * sin(a), 0.25 + 0.1 * cos(a * 1.3)), 0.62));
        c = mix(c, vec3<f32>(0.93, 0.36, 0.24), 0.92 * blob(q, vec2<f32>(1.12 + 0.16 * cos(a * 0.9), 0.86 + 0.1 * sin(a)), 0.5));
        c = mix(c, vec3<f32>(0.97, 0.66, 0.5), 0.75 * blob(q, vec2<f32>(1.36 + 0.12 * sin(a * 1.1), 0.98), 0.27));
        c = mix(c, vec3<f32>(0.5, 0.22, 0.62), 0.8 * blob(q, vec2<f32>(0.76 + 0.14 * sin(a * 0.7 + 1.0), 0.6 + 0.12 * cos(a)), 0.36));
        c *= 0.8 + 0.26 * smoothstep(-0.5, 0.5, f);
        c += 0.05 * smoothstep(0.36, 0.5, f);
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
        c = 1.0 - exp(-c * 1.15);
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
        let q = p * 1.05 + vec2<f32>(3.0, 1.0);
        let a = t * 0.07;
        let h = ns(q * 1.25 + 0.35 * vec2<f32>(sin(a), cos(a)), a, 4096) * 0.68 + ns(q * 2.7 + 7.0, a * 1.3, 4096) * 0.24 + ns(q * 5.6 + 3.0, a * 1.6, 4096) * 0.05;
        let v = h * 20.0;
        let w = max(fwidth(v), 1e-4);
        let l = abs(fract(v) - 0.5);
        var ln = 1.0 - smoothstep(0.55, 1.55, (0.5 - l) / w);
        if (low) { ln = 0.09; }
        let big = abs(floor(v + 0.5) % 5.0) < 0.5;
        c = mix(vec3<f32>(0.05, 0.054, 0.066), vec3<f32>(0.19, 0.2, 0.235), smoothstep(0.25, 0.8, h));
        c += ln * select(0.15, 0.4, big);
    }
    // Pontilhado de meio nível: sem ele os degradês escuros aparecem em faixas.
    c += (fract(52.9829189 * fract(dot(pos.xy, vec2<f32>(0.06711056, 0.00583715)))) - 0.5) / 200.0;
    return vec4<f32>(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), u.b.y);
}

// Gaussiana em duas passadas (`b.zw` = um texel na direção dela). A segunda dá um pouco mais de cor
// e segura os claros, para o texto branco continuar legível sobre o vidro.
@fragment
fn fs_blur(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let at = pos.xy / u.a.xy;
    var w = array<f32, 7>(0.0957, 0.0849, 0.0695, 0.0525, 0.0366, 0.0236, 0.014);
    var s = textureSampleLevel(tex, smp, at, 0.0).rgb * 0.0996;
    for (var k = 1; k < 8; k++) {
        let d = u.b.zw * (f32(k) * 2.0 - 0.5);
        s += (textureSampleLevel(tex, smp, at + d, 0.0).rgb + textureSampleLevel(tex, smp, at - d, 0.0).rgb) * w[k - 1] * 1.19;
    }
    if (u.b.z == 0.0) {
        let y = dot(s, vec3<f32>(0.299, 0.587, 0.114));
        s = clamp(mix(vec3<f32>(y), s, 1.45), vec3<f32>(0.0), vec3<f32>(1.0));
        s *= 0.92 - 0.24 * smoothstep(0.35, 0.8, y);
        // Grão fino do vidro fosco.
        s += (h3(i32(pos.x), i32(pos.y), 3) - 0.5) * 0.026;
    }
    return vec4<f32>(s, 1.0);
}
