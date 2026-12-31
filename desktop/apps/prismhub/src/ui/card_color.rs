//! As duas cores do verso de uma carta: a principal, que domina, e a do detalhe (a borda). Saem da
//! logo e da capa do jogo, numa thread à parte.

use std::path::{Path, PathBuf};

use image::RgbaImage;

/// Cores em 0..1: (principal, detalhe).
pub type Colors = [[f32; 3]; 2];

/// Faixas de matiz (10° cada).
const BINS: usize = 36;
/// A logo diz mais sobre a identidade do jogo que a arte.
const LOGO_WEIGHT: f32 = 0.65;
const GOLD: [f32; 3] = [1.0, 0.76, 0.28];
const SILVER: [f32; 3] = [0.84, 0.89, 0.98];

/// As cores do jogo, ou `None` enquanto são calculadas (a tela é redesenhada quando ficam prontas).
pub fn of(cover: Option<&Path>, logo: &Path) -> Option<Colors> {
    static CACHE: super::later::Later<(Option<PathBuf>, PathBuf), Colors> = super::later::Later::new();
    let key = (cover.map(Path::to_path_buf), logo.to_path_buf());
    CACHE.get(&key, |(cover, logo)| {
        let open = |p: &Path, side| image::open(p).ok().map(|i| i.thumbnail(side, side).to_rgba8());
        let logo = open(logo, 96);
        let cover = cover.as_deref().and_then(|c| open(c, 96));
        Some(pick(logo.as_ref(), cover.as_ref()))
    })
}

/// (faixa, peso, cor) dos pixels que têm cor; os pesos da imagem somam `share`.
fn colored(img: &RgbaImage, share: f32) -> Vec<(usize, f32, [f32; 3])> {
    let mut out = Vec::new();
    let mut opaque = 0.0_f32;
    for px in img.pixels() {
        let [r, g, b, a] = px.0.map(|v| f32::from(v) / 255.0);
        if a < 0.5 {
            continue;
        }
        opaque += 1.0;
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let chroma = max - min;
        if max < 0.12 || chroma < 0.22 * max {
            continue;
        }
        let hue = if max == r {
            ((g - b) / chroma).rem_euclid(6.0)
        } else if max == g {
            (b - r) / chroma + 2.0
        } else {
            (r - g) / chroma + 4.0
        };
        out.push(((hue / 6.0 * BINS as f32) as usize % BINS, chroma, [r, g, b]));
    }
    // Uma imagem quase toda cinza pesa pouco: o peso é pela área, não só pelo que tem cor.
    for p in &mut out {
        p.1 *= share / opaque.max(1.0);
    }
    out
}

/// Distância entre faixas na roda (0..=18).
fn apart(a: usize, b: usize) -> usize {
    let d = a.abs_diff(b);
    d.min(BINS - d)
}

/// Escolhe as cores a partir das miniaturas da logo e da capa.
pub fn pick(logo: Option<&RgbaImage>, cover: Option<&RgbaImage>) -> Colors {
    let pixels: Vec<_> = logo.map(|i| colored(i, LOGO_WEIGHT)).into_iter().chain(cover.map(|i| colored(i, 1.0 - LOGO_WEIGHT))).flatten().collect();
    let total: f32 = pixels.iter().map(|p| p.1).sum();
    // Jogo em preto e branco: prata com detalhe dourado.
    if total < 0.02 {
        return [[0.55, 0.62, 0.78], GOLD];
    }
    let mut hist = [0.0_f32; BINS];
    for &(bin, w, _) in &pixels {
        for (off, k) in [(BINS - 2, 0.25), (BINS - 1, 0.6), (0, 1.0), (1, 0.6), (2, 0.25)] {
            hist[(bin + off) % BINS] += w * k;
        }
    }
    let peak = |score: &dyn Fn(usize) -> f32| (0..BINS).max_by(|&a, &b| score(a).total_cmp(&score(b))).unwrap_or(0);
    let mean = |at: usize| {
        let mut sum = [0.0_f32; 3];
        let mut n = 0.0;
        for &(_, w, c) in pixels.iter().filter(|p| apart(p.0, at) <= 3) {
            for i in 0..3 {
                sum[i] += c[i] * w;
            }
            n += w;
        }
        let top = sum.iter().fold(1e-6_f32, |m, &v| m.max(v / n.max(1e-6)));
        sum.map(|v| v / n.max(1e-6) / top)
    };
    let main = peak(&|b| hist[b]);
    // O detalhe é outra cor de verdade (60° ou mais), com as opostas na roda em vantagem.
    let contrast = |b: usize| if apart(b, main) >= 6 { hist[b] * (apart(b, main) as f32 / BINS as f32 * 4.0).powi(2) } else { 0.0 };
    let second = peak(&contrast);
    let strong = contrast(second) > 0.0 && hist[second] > hist[main] * 0.08;
    // Sem segunda cor: dourado, ou prata quando a principal já é dourada.
    // Laranja, bronze e amarelo viram ouro de verdade: chapados, na borda, ficariam cor de cobre.
    let accent = if strong && (1..=6).contains(&second) {
        GOLD
    } else if strong {
        mean(second)
    } else if apart(main, 4) <= 3 {
        SILVER
    } else {
        GOLD
    };
    [mean(main), accent]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bands(list: &[([u8; 3], u32)]) -> RgbaImage {
        let w: u32 = list.iter().map(|b| b.1).sum();
        RgbaImage::from_fn(w, 8, |x, _| {
            let mut end = 0;
            let c = list.iter().find(|b| {
                end += b.1;
                x < end
            });
            let [r, g, b] = c.map_or([0; 3], |c| c.0);
            image::Rgba([r, g, b, 255])
        })
    }

    #[test]
    fn logo_azul_manda_e_o_amarelo_da_capa_vira_detalhe() {
        let logo = bands(&[([40, 90, 190], 70), ([255, 255, 255], 30)]);
        // Capa com muito marrom avermelhado, céu azul e um pouco de amarelo.
        let cover = bands(&[([150, 80, 60], 35), ([90, 150, 230], 45), ([240, 200, 60], 20)]);
        let [main, accent] = pick(Some(&logo), Some(&cover));
        assert!(main[2] > 0.9 && main[0] < 0.6, "principal azul: {main:?}");
        assert!(accent[0] > 0.9 && accent[1] > 0.5 && accent[2] < 0.5, "detalhe quente: {accent:?}");
    }

    #[test]
    fn uma_cor_so_ganha_borda_dourada_e_sem_cor_fica_prata() {
        let blue = bands(&[([30, 60, 200], 100)]);
        assert_eq!(pick(Some(&blue), None)[1], GOLD);
        let grey = bands(&[([120, 120, 120], 100)]);
        assert_eq!(pick(Some(&grey), Some(&grey))[1], GOLD);
        let gold = bands(&[([230, 180, 40], 100)]);
        assert_eq!(pick(Some(&gold), None)[1], SILVER);
    }
}
