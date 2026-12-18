//! Assa (uma vez, na CPU) as texturas do gato: corpo com o degradê da pele, orelha de vidro com
//! contorno, elipse dos olhos, halo e o brilho desfocado com passes de Kawase.
//!
//! Saída sempre RGBA8 com alpha pré-multiplicado (o formato do `Compositor2D`).

/// Imagem RGBA em f32 pré-multiplicado, origem no canto superior esquerdo.
#[derive(Clone, Debug)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub px: Vec<[f32; 4]>,
}

impl Image {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            px: vec![[0.0; 4]; (width as usize) * (height as usize)],
        }
    }

    pub fn to_rgba8(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.px.len() * 4);
        for p in &self.px {
            for c in p {
                out.push((c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            }
        }
        out
    }

    fn at(&self, x: i64, y: i64) -> [f32; 4] {
        let x = x.clamp(0, i64::from(self.width) - 1) as usize;
        let y = y.clamp(0, i64::from(self.height) - 1) as usize;
        self.px[y * self.width as usize + x]
    }
}

/// Janela de unidades do desenho mapeada para uma textura (`res` px por unidade).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// Caixa em unidades (x0, y0, x1, y1).
    pub box_units: [f32; 4],
    pub res: f32,
}

impl Frame {
    pub fn new(box_units: [f32; 4], pad: f32, res: f32) -> Self {
        Self {
            box_units: [
                box_units[0] - pad,
                box_units[1] - pad,
                box_units[2] + pad,
                box_units[3] + pad,
            ],
            res,
        }
    }
    pub fn size(&self) -> (u32, u32) {
        let w = ((self.box_units[2] - self.box_units[0]) * self.res)
            .ceil()
            .max(1.0) as u32;
        let h = ((self.box_units[3] - self.box_units[1]) * self.res)
            .ceil()
            .max(1.0) as u32;
        (w, h)
    }
    /// Caixa realmente coberta pela textura (o tamanho em px é arredondado para cima).
    pub fn covered(&self) -> [f32; 4] {
        let (w, h) = self.size();
        [
            self.box_units[0],
            self.box_units[1],
            self.box_units[0] + w as f32 / self.res,
            self.box_units[1] + h as f32 / self.res,
        ]
    }
    fn to_px(&self, p: [f32; 2]) -> [f32; 2] {
        [
            (p[0] - self.box_units[0]) * self.res,
            (p[1] - self.box_units[1]) * self.res,
        ]
    }
    fn to_units(&self, x: f32, y: f32) -> [f32; 2] {
        [
            self.box_units[0] + x / self.res,
            self.box_units[1] + y / self.res,
        ]
    }
}

/// Suaviza um polígono amostrado de uma curva: Catmull-Rom centrípeto entre os pontos, mantendo
/// as quinas verdadeiras (viradas acima de ~38°) como quinas. Tira as facetas das curvas grandes.
pub fn smooth_polygon(poly: &[[f32; 2]], steps: usize) -> Vec<[f32; 2]> {
    let n = poly.len();
    if n < 4 || steps < 2 {
        return poly.to_vec();
    }
    let at = |i: isize| poly[i.rem_euclid(n as isize) as usize];
    let sub = |a: [f32; 2], b: [f32; 2]| [a[0] - b[0], a[1] - b[1]];
    let corner = |i: isize| {
        let (a, b, c) = (sub(at(i), at(i - 1)), sub(at(i + 1), at(i)), 0.0);
        let _ = c;
        let (la, lb) = ((a[0] * a[0] + a[1] * a[1]).sqrt(), (b[0] * b[0] + b[1] * b[1]).sqrt());
        if la < 1e-6 || lb < 1e-6 {
            return true;
        }
        (a[0] * b[0] + a[1] * b[1]) / (la * lb) < 0.79 // cos(38°)
    };
    let mut out = Vec::with_capacity(n * steps);
    for i in 0..n as isize {
        let (p1, p2) = (at(i), at(i + 1));
        // Tangentes de Catmull-Rom; numa quina a tangente é zerada (a curva chega reta).
        let m = |j: isize, other: [f32; 2]| -> [f32; 2] {
            if corner(j) {
                [0.0, 0.0]
            } else {
                let d = sub(at(j + 1), at(j - 1));
                let _ = other;
                [d[0] * 0.5, d[1] * 0.5]
            }
        };
        let (m1, m2) = (m(i, p2), m(i + 1, p1));
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            let (t2, t3) = (t * t, t * t * t);
            let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
            let h10 = t3 - 2.0 * t2 + t;
            let h01 = -2.0 * t3 + 3.0 * t2;
            let h11 = t3 - t2;
            out.push([
                h00 * p1[0] + h10 * m1[0] + h01 * p2[0] + h11 * m2[0],
                h00 * p1[1] + h10 * m1[1] + h01 * p2[1] + h11 * m2[1],
            ]);
        }
    }
    out
}

/// Cobertura (0..1) de um polígono simples, por scanline: 5 sub-linhas por pixel e cobertura
/// horizontal exata nas pontas dos trechos.
pub fn coverage(poly: &[[f32; 2]], frame: Frame) -> (u32, u32, Vec<f32>) {
    const SUB: usize = 5;
    let (w, h) = frame.size();
    let mut cov = vec![0.0f32; (w as usize) * (h as usize)];
    let pts: Vec<[f32; 2]> = poly.iter().map(|p| frame.to_px(*p)).collect();
    let mut xs: Vec<f32> = Vec::with_capacity(pts.len());
    let weight = 1.0 / SUB as f32;
    for row in 0..h as usize {
        let line = &mut cov[row * w as usize..(row + 1) * w as usize];
        for s in 0..SUB {
            let y = row as f32 + (s as f32 + 0.5) / SUB as f32;
            xs.clear();
            for i in 0..pts.len() {
                let a = pts[i];
                let b = pts[(i + 1) % pts.len()];
                if (a[1] <= y && b[1] > y) || (b[1] <= y && a[1] > y) {
                    xs.push(a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
                }
            }
            xs.sort_by(f32::total_cmp);
            for pair in xs.chunks_exact(2) {
                add_span(line, pair[0], pair[1], weight);
            }
        }
    }
    (w, h, cov)
}

fn add_span(line: &mut [f32], x0: f32, x1: f32, weight: f32) {
    let w = line.len() as f32;
    let (x0, x1) = (x0.clamp(0.0, w), x1.clamp(0.0, w));
    if x1 <= x0 {
        return;
    }
    let (i0, i1) = (x0.floor() as usize, x1.floor() as usize);
    if i0 == i1 {
        if let Some(c) = line.get_mut(i0) {
            *c += (x1 - x0) * weight;
        }
        return;
    }
    if let Some(c) = line.get_mut(i0) {
        *c += (i0 as f32 + 1.0 - x0) * weight;
    }
    for c in line.iter_mut().take(i1).skip(i0 + 1) {
        *c += weight;
    }
    if let Some(c) = line.get_mut(i1) {
        *c += (x1 - i1 as f32) * weight;
    }
}

/// Distância (unidades) de `p` até o contorno do polígono.
fn edge_distance(poly: &[[f32; 2]], p: [f32; 2]) -> f32 {
    let mut best = f32::MAX;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let (abx, aby) = (b[0] - a[0], b[1] - a[1]);
        let (apx, apy) = (p[0] - a[0], p[1] - a[1]);
        let len2 = abx * abx + aby * aby;
        let t = if len2 > 0.0 {
            ((apx * abx + apy * aby) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (dx, dy) = (apx - abx * t, apy - aby * t);
        best = best.min(dx * dx + dy * dy);
    }
    best.sqrt()
}

/// Corpo: branco com o degradê radial da pele (`#fff` até 62%, `#d9d9e0` na borda; centro em
/// 40% × 32% da caixa, raio 90%).
pub fn bake_body(poly: &[[f32; 2]], body_box: [f32; 4], frame: Frame) -> Image {
    let (w, h, cov) = coverage(poly, frame);
    let mut img = Image::new(w, h);
    let (bw, bh) = (body_box[2] - body_box[0], body_box[3] - body_box[1]);
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let a = cov[i].min(1.0);
            if a <= 0.0 {
                continue;
            }
            let u = frame.to_units(x as f32 + 0.5, y as f32 + 0.5);
            let nx = ((u[0] - body_box[0]) / bw - 0.4) / 0.9;
            let ny = ((u[1] - body_box[1]) / bh - 0.32) / 0.9;
            let t = ((nx * nx + ny * ny).sqrt() - 0.62) / 0.38;
            let t = t.clamp(0.0, 1.0);
            let rgb = [
                1.0 - t * (38.0 / 255.0),
                1.0 - t * (38.0 / 255.0),
                1.0 - t * (31.0 / 255.0),
            ];
            img.px[i] = [rgb[0] * a, rgb[1] * a, rgb[2] * a, a];
        }
    }
    img
}

/// Orelha de vidro: preenchimento branco translúcido em degradê linear (alpha 0,62 → 0,3 em 55%
/// → 0,2; de (20%, 0) a (55%, 100%) da caixa) e contorno branco a 60% com 1,3 de espessura.
pub fn bake_ear(poly: &[[f32; 2]], ear_box: [f32; 4], frame: Frame, stroke: f32) -> Image {
    let (w, h, cov) = coverage(poly, frame);
    let mut img = Image::new(w, h);
    let (bw, bh) = (ear_box[2] - ear_box[0], ear_box[3] - ear_box[1]);
    let (vx, vy) = (0.35f32, 1.0f32);
    let vlen2 = vx * vx + vy * vy;
    let half = stroke * 0.5;
    let px = 1.0 / frame.res;
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let u = frame.to_units(x as f32 + 0.5, y as f32 + 0.5);
            let fill_cov = cov[i].min(1.0);
            let d = edge_distance(poly, u);
            let stroke_cov = ((half - d) / px + 0.5).clamp(0.0, 1.0);
            if fill_cov <= 0.0 && stroke_cov <= 0.0 {
                continue;
            }
            let nx = (u[0] - ear_box[0]) / bw - 0.2;
            let ny = (u[1] - ear_box[1]) / bh;
            let t = ((nx * vx + ny * vy) / vlen2).clamp(0.0, 1.0);
            let fill_a = if t < 0.55 {
                0.62 + (0.3 - 0.62) * t / 0.55
            } else {
                0.3 + (0.2 - 0.3) * (t - 0.55) / 0.45
            };
            // Como no app Android (PrismCat.kt: drawPath(ear, Color.White)): orelha branca sólida.
            let _ = fill_a;
            let fa = fill_cov;
            let sa = stroke_cov;
            // Contorno por cima do preenchimento (src-over, tudo branco).
            let a = sa + fa * (1.0 - sa);
            img.px[i] = [a, a, a, a];
        }
    }
    img
}

/// Silhueta branca do corpo + orelha a 40% (o que o filtro de brilho do canvas desfoca).
pub fn bake_silhouette(body: &[[f32; 2]], ear: &[[f32; 2]], frame: Frame) -> Image {
    let (w, h, cb) = coverage(body, frame);
    let (_, _, ce) = coverage(ear, frame);
    let mut img = Image::new(w, h);
    for (i, p) in img.px.iter_mut().enumerate() {
        let b = cb[i].min(1.0);
        let e = ce[i].min(1.0) * 0.4;
        let a = b + e * (1.0 - b);
        *p = [a, a, a, a];
    }
    img
}

/// Elipse branca que preenche a textura inteira (olhos e sombra no chão).
pub fn bake_ellipse(size: u32) -> Image {
    let mut img = Image::new(size, size);
    let r = size as f32 * 0.5;
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - r;
            let dy = y as f32 + 0.5 - r;
            let a = (r - 0.5 - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            img.px[(y * size + x) as usize] = [a, a, a, a];
        }
    }
    img
}

/// Halo radial: alpha 0,5 no centro, 0,12 em 45% do raio, 0 na borda.
pub fn bake_halo(size: u32) -> Image {
    let mut img = Image::new(size, size);
    let r = size as f32 * 0.5;
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - r;
            let dy = y as f32 + 0.5 - r;
            let t = ((dx * dx + dy * dy).sqrt() / r).min(1.0);
            let a = if t < 0.45 {
                0.5 + (0.12 - 0.5) * t / 0.45
            } else {
                0.12 * (1.0 - (t - 0.45) / 0.55)
            };
            img.px[(y * size + x) as usize] = [a, a, a, a];
        }
    }
    img
}

/// Gaussiana branca (σ = 1/6 da textura, cortada em ±3σ): luzes da entrada.
pub fn bake_gaussian(size: u32) -> Image {
    let mut img = Image::new(size, size);
    let r = size as f32 * 0.5;
    let sigma = r / 3.0;
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - r;
            let dy = y as f32 + 0.5 - r;
            let g = (-(dx * dx + dy * dy) / (2.0 * sigma * sigma)).exp();
            // Some suave na borda para não marcar o quadrado.
            let edge = ((r - (dx * dx + dy * dy).sqrt()) / (0.15 * r)).clamp(0.0, 1.0);
            let a = g * edge;
            img.px[(y * size + x) as usize] = [a, a, a, a];
        }
    }
    img
}

/// Passes de Kawase cuja variância somada chega mais perto de `sigma_px²`. Cada passe `k` amostra
/// 4 pontos bilineares em (±(k+½), ±(k+½)): variância por eixo = (k² + (k+1)²) / 2.
pub fn kawase_passes(sigma_px: f32) -> Vec<u32> {
    let target = sigma_px * sigma_px;
    let var = |k: u32| ((k * k + (k + 1) * (k + 1)) as f32) * 0.5;
    let mut passes = Vec::new();
    let mut total = 0.0;
    // Sobe 0, 1, 2… (como o Kawase clássico) enquanto couber…
    let mut k = 0;
    while total + var(k) <= target {
        passes.push(k);
        total += var(k);
        k += 1;
    }
    // …e completa o que falta com o maior passe que ainda cabe.
    while passes.len() < 32 && target - total >= 0.25 {
        let rem = target - total;
        let Some(j) = (0..=k).rev().find(|&j| var(j) <= rem + 0.25) else {
            break;
        };
        passes.push(j);
        total += var(j);
    }
    passes
}

/// Blur de Kawase (pré-multiplicado), passe a passe.
pub fn kawase_blur(img: &Image, passes: &[u32]) -> Image {
    let mut src = img.clone();
    let mut dst = Image::new(img.width, img.height);
    let (w, h) = (i64::from(img.width), i64::from(img.height));
    for &k in passes {
        let k = i64::from(k);
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0.0f32; 4];
                // Cada amostra bilinear em ±(k+½) = média dos texels ±k e ±(k+1) nos dois eixos.
                for (sx, sy) in [(1i64, 1i64), (-1, 1), (1, -1), (-1, -1)] {
                    for (ox, oy) in [(k, k), (k + 1, k), (k, k + 1), (k + 1, k + 1)] {
                        let p = src.at(x + sx * ox, y + sy * oy);
                        for c in 0..4 {
                            acc[c] += p[c];
                        }
                    }
                }
                dst.px[(y * w + x) as usize] = acc.map(|v| v / 16.0);
            }
        }
        std::mem::swap(&mut src, &mut dst);
    }
    src
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_of_a_square_is_its_area() {
        let sq = [[1.0, 1.0], [3.0, 1.0], [3.0, 3.0], [1.0, 3.0]];
        let (_, _, cov) = coverage(&sq, Frame::new([0.0, 0.0, 4.0, 4.0], 0.0, 4.0));
        let area: f32 = cov.iter().sum::<f32>() / 16.0;
        assert!((area - 4.0).abs() < 0.05, "{area}");
    }

    #[test]
    fn kawase_matches_the_requested_sigma() {
        let passes = kawase_passes(14.0);
        let var: f32 = passes
            .iter()
            .map(|&k| ((k * k + (k + 1) * (k + 1)) as f32) * 0.5)
            .sum();
        assert!(
            (var.sqrt() - 14.0).abs() < 1.5,
            "{passes:?} → {}",
            var.sqrt()
        );
    }

    #[test]
    fn kawase_keeps_energy() {
        let mut img = Image::new(64, 64);
        img.px[32 * 64 + 32] = [1.0; 4];
        let out = kawase_blur(&img, &[0, 1, 2]);
        let sum: f32 = out.px.iter().map(|p| p[3]).sum();
        assert!((sum - 1.0).abs() < 1e-3, "{sum}");
    }
}
