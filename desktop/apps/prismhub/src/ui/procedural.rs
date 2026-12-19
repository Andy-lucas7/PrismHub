//! Arte procedural para jogo de console sem capa, como o `ProceduralConsoleBackdrop` do Android:
//! base carbono, duas luzes nas cores do console, faceta e anel claros, logo do console bem
//! apagado no canto e escurecido embaixo (onde entra o nome do jogo).
//!
//! As imagens saem em PNG na pasta de cache (uma vertical e uma larga por console) e passam
//! pelo mesmo caminho de qualquer arte: nada muda no desenho dos estilos.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use image::{Rgba, RgbaImage};
use prism_library::Game;

/// Versão do desenho: muda o nome do arquivo quando a arte mudar.
const VERSION: u32 = 1;
const CARBON: [f32; 3] = [0x0d as f32 / 255.0, 0x0d as f32 / 255.0, 0x0f as f32 / 255.0];

/// Cores de identidade de cada console (as mesmas do Android; Xbox ganhou o verde da marca).
fn accents(key: &str) -> (u32, u32) {
    match key {
        "switch" => (0xE60012, 0x00B4D8),
        "ps4" => (0x3B82F6, 0x6366F1),
        "ps3" => (0x2563EB, 0x1E40AF),
        "ps2" => (0x1D4ED8, 0x0EA5E9),
        "ps1" => (0x6B7280, 0x2563EB),
        "vita" => (0x1E3A8A, 0x0EA5E9),
        "psp" => (0x111827, 0x3B82F6),
        "wiiu" => (0x009AC7, 0x2B2B2B),
        "wii" => (0x8FA3B8, 0x38BDF8),
        "gc" => (0x6A5ACD, 0x4338CA),
        "n64" => (0x16A34A, 0xDC2626),
        "snes" => (0x7C3AED, 0x9CA3AF),
        "nes" => (0xDC2626, 0x6B7280),
        "3ds" => (0xE11D48, 0x0EA5E9),
        "nds" => (0x64748B, 0x94A3B8),
        "gba" => (0x4F46E5, 0x7C3AED),
        "gbc" => (0xF59E0B, 0x10B981),
        "gb" => (0x65A30D, 0x4D7C0F),
        "dreamcast" => (0xEA580C, 0x2563EB),
        "saturn" => (0x1F2937, 0x6366F1),
        "genesis" => (0x111111, 0xDC2626),
        "sms" => (0x991B1B, 0x1F2937),
        "arcade" => (0xDB2777, 0x7C3AED),
        "xbox" | "x360" => (0x107C10, 0x5DC21E),
        _ => (0xA855F7, 0xEC4899),
    }
}

/// O jogo pede arte procedural? Só console (emulado ou port), e só sem nenhuma imagem própria.
pub fn applies(g: &Game) -> bool {
    if g.platform.key() == "pc" {
        return false;
    }
    let a = &g.art;
    ![&a.cover, &a.wide, &a.hero, &a.icon].into_iter().flatten().any(|p| prism_library::art::is_image(p))
}

/// Arte vertical (2:3) do console do jogo, quando ele não tem nenhuma.
pub fn cover(g: &Game) -> Option<PathBuf> {
    applies(g).then(|| get(g.platform.key(), false)).flatten()
}

/// Arte larga (16:9) do console do jogo, quando ele não tem nenhuma.
pub fn wide(g: &Game) -> Option<PathBuf> {
    applies(g).then(|| get(g.platform.key(), true)).flatten()
}

static MADE: Mutex<Option<HashMap<(String, bool), Option<PathBuf>>>> = Mutex::new(None);

fn dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("PrismHub").join("procedural")
}

fn get(key: &str, wide: bool) -> Option<PathBuf> {
    let mut m = MADE.lock().ok()?;
    let map = m.get_or_insert_with(HashMap::new);
    if let Some(p) = map.get(&(key.to_string(), wide)) {
        return p.clone();
    }
    let name: String = key.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let path = dir().join(format!("{name}-{}-v{VERSION}.png", if wide { "wide" } else { "cover" }));
    let out = if path.is_file() {
        Some(path)
    } else {
        let (w, h) = if wide { (960, 540) } else { (400, 600) };
        let img = render(key, w, h);
        std::fs::create_dir_all(dir()).ok();
        img.save(&path).ok().map(|_| path)
    };
    map.insert((key.to_string(), wide), out.clone());
    out
}

fn rgb(hex: u32) -> [f32; 3] {
    [((hex >> 16) & 0xff) as f32 / 255.0, ((hex >> 8) & 0xff) as f32 / 255.0, (hex & 0xff) as f32 / 255.0]
}

/// Mistura `c` com opacidade `a` por cima de `dst`.
fn over(dst: &mut [f32; 3], c: [f32; 3], a: f32) {
    let a = a.clamp(0.0, 1.0);
    for i in 0..3 {
        dst[i] = dst[i] * (1.0 - a) + c[i] * a;
    }
}

/// Desenha a arte de um console em `w`×`h`.
pub fn render(key: &str, w: u32, h: u32) -> RgbaImage {
    let (c1, c2) = accents(key);
    let (c1, c2) = (rgb(c1), rgb(c2));
    let (fw, fh) = (w as f32, h as f32);
    let (big, small) = (fw.max(fh), fw.min(fh));
    let white = [1.0f32; 3];
    // Faceta: (0.56w, 0) → (w, 0) → (w, 0.72h) → (0.72w, h).
    let facet = [(0.56 * fw, 0.0), (fw, 0.0), (fw, 0.72 * fh), (0.72 * fw, fh)];
    let ring_c = (0.76 * fw, 0.38 * fh);
    let ring_r = small * 0.42;
    let line = 1.5 * (small / 400.0).max(1.0);
    let mut img = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let mut c = CARBON;
            // Duas luzes radiais nas cores do console.
            let d1 = ((px - fw * 0.78).hypot(py - fh * 0.25) / (big * 0.8)).min(1.0);
            over(&mut c, c1, 0.42 * (1.0 - d1));
            let d2 = ((px - fw * 0.20).hypot(py - fh * 0.78) / (big * 0.7)).min(1.0);
            over(&mut c, c2, 0.24 * (1.0 - d2));
            // Faceta clara com borda.
            let (inside, edge) = polygon(&facet, px, py);
            if inside {
                over(&mut c, white, 0.03);
            }
            if edge < line * 0.5 + 0.5 {
                over(&mut c, white, 0.07 * (line * 0.5 + 0.5 - edge).clamp(0.0, 1.0));
            }
            // Anel.
            let rd = ((px - ring_c.0).hypot(py - ring_c.1) - ring_r).abs();
            if rd < line * 0.5 + 0.5 {
                over(&mut c, white, 0.06 * (line * 0.5 + 0.5 - rd).clamp(0.0, 1.0));
            }
            // Escurecido de baixo: transparente → 33% em 45% → 91% embaixo.
            let t = py / fh;
            let dark = if t < 0.45 { 0.333 * t / 0.45 } else { 0.333 + (0.91 - 0.333) * (t - 0.45) / 0.55 };
            over(&mut c, [0.0; 3], dark);
            img.put_pixel(x, y, Rgba([to8(c[0]), to8(c[1]), to8(c[2]), 255]));
        }
    }
    stamp_logo(&mut img, key);
    img
}

fn to8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Dentro do polígono convexo e distância até a borda mais próxima.
fn polygon(pts: &[(f32, f32)], x: f32, y: f32) -> (bool, f32) {
    let mut inside = false;
    let mut best = f32::MAX;
    let n = pts.len();
    for i in 0..n {
        let (ax, ay) = pts[i];
        let (bx, by) = pts[(i + 1) % n];
        if (ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax {
            inside = !inside;
        }
        let (dx, dy) = (bx - ax, by - ay);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 { (((x - ax) * dx + (y - ay) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
        best = best.min((x - (ax + t * dx)).hypot(y - (ay + t * dy)));
    }
    (inside, best)
}

/// Logo do console bem apagado no canto de cima, como o código curto do Android.
fn stamp_logo(img: &mut RgbaImage, key: &str) {
    let Some(path) = crate::ui::consoles::logo(key) else { return };
    let Some(logo) = load(&path) else { return };
    let (w, h) = (img.width() as f32, img.height() as f32);
    let (lw, lh) = (logo.width() as f32, logo.height() as f32);
    if lw < 1.0 || lh < 1.0 {
        return;
    }
    let s = (w * 0.36 / lw).min(h * 0.09 / lh);
    let (tw, th) = ((lw * s).max(1.0) as u32, (lh * s).max(1.0) as u32);
    let small = image::imageops::resize(&logo, tw, th, image::imageops::FilterType::Triangle);
    let pad = (w.min(h) * 0.06) as u32;
    let x0 = img.width().saturating_sub(tw + pad);
    for (x, y, p) in small.enumerate_pixels() {
        let (ix, iy) = (x0 + x, pad + y);
        if ix >= img.width() || iy >= img.height() {
            continue;
        }
        let a = p.0[3] as f32 / 255.0 * 0.10;
        let d = img.get_pixel_mut(ix, iy);
        for i in 0..3 {
            d.0[i] = to8(d.0[i] as f32 / 255.0 * (1.0 - a) + a);
        }
    }
}

fn load(path: &Path) -> Option<RgbaImage> {
    image::open(path).ok().map(|i| i.to_rgba8())
}

#[cfg(test)]
mod tests {
    #[test]
    fn draws_every_size() {
        for key in ["switch", "ps2", "unknown"] {
            let img = super::render(key, 40, 60);
            assert_eq!((img.width(), img.height()), (40, 60));
            // Embaixo é mais escuro que em cima (o nome entra ali).
            let top = img.get_pixel(30, 5).0;
            let bottom = img.get_pixel(30, 58).0;
            assert!(top[0] as u32 + top[1] as u32 + top[2] as u32 >= bottom[0] as u32 + bottom[1] as u32 + bottom[2] as u32);
        }
    }

    /// Amostras para olhar: `PRISM_PROC_OUT=pasta cargo test -- --ignored samples`.
    #[test]
    #[ignore]
    fn samples() {
        let Some(dir) = std::env::var_os("PRISM_PROC_OUT") else { return };
        for key in ["switch", "ps2", "gba", "n64"] {
            super::render(key, 400, 600).save(std::path::Path::new(&dir).join(format!("{key}.png"))).unwrap();
        }
        super::render("switch", 960, 540).save(std::path::Path::new(&dir).join("switch-wide.png")).unwrap();
    }
}
