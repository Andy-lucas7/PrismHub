//! Decide se a capa traz o nome do jogo impresso, lendo a imagem com o OCR do Windows.
//!
//! A origem da capa (Steam, SteamGridDB "sem logo") não é confiável: há capas marcadas como
//! limpas com o logo impresso (LEGO Batman) e capas "com logo" que na verdade são só arte
//! (GTA 6, Genshin Impact). O que decide é o que está na imagem.

use std::path::Path;

/// Texto reconhecido na capa; `None` se o OCR do Windows não está disponível.
#[cfg(windows)]
fn ocr_image(img: &image::DynamicImage) -> Option<String> {
    use windows::{
        Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::OcrEngine,
        Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
        Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
    };
    let mut png = Vec::new();
    img.to_rgb8().write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    // SAFETY: inicialização de COM da thread; erro "já inicializado" é inofensivo.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().ok()?;
    let stream = InMemoryRandomAccessStream::new().ok()?;
    let writer = DataWriter::CreateDataWriter(&stream).ok()?;
    writer.WriteBytes(&png).ok()?;
    writer.StoreAsync().ok()?.get().ok()?;
    writer.DetachStream().ok()?;
    stream.Seek(0).ok()?;
    let decoder = BitmapDecoder::CreateAsync(&stream).ok()?.get().ok()?;
    let bmp = decoder.GetSoftwareBitmapAsync().ok()?.get().ok()?;
    let bmp = SoftwareBitmap::ConvertWithAlpha(&bmp, BitmapPixelFormat::Bgra8, BitmapAlphaMode::Ignore).ok()?;
    let text = engine.RecognizeAsync(&bmp).ok()?.get().ok()?.Text().ok()?;
    Some(text.to_string_lossy())
}

#[cfg(not(windows))]
fn ocr_image(_: &image::DynamicImage) -> Option<String> {
    None
}

/// Várias leituras da mesma capa: o OCR do Windows falha em logos estilizados, então lê a imagem
/// inteira e também faixas ampliadas, em tons de cinza com contraste e invertidas.
fn read_text(path: &Path) -> Option<String> {
    use image::{imageops, DynamicImage};
    let img = image::open(path).ok()?;
    let img = if img.width() > 1000 { img.resize(1000, 2000, imageops::FilterType::Triangle) } else { img };
    let (w, h) = (img.width(), img.height());
    let mut out = ocr_image(&img)?;
    let enhance = |i: &DynamicImage| DynamicImage::ImageLuma8(imageops::contrast(&i.to_luma8(), 45.0));
    let contrast = enhance(&img);
    let mut inv = contrast.clone();
    inv.invert();
    let mut variants: Vec<DynamicImage> = vec![contrast, inv];
    // Faixas (topo, meio, base) ampliadas: o logo costuma ser pequeno em relação à capa.
    for (a, b) in [(0.0, 0.4), (0.3, 0.7), (0.6, 1.0)] {
        let (y0, y1) = ((h as f32 * a) as u32, (h as f32 * b) as u32);
        let band = img.crop_imm(0, y0, w, y1 - y0);
        let big = band.resize(w * 2, (y1 - y0) * 2, imageops::FilterType::Lanczos3);
        let g = enhance(&big);
        let mut gi = g.clone();
        gi.invert();
        variants.push(big);
        variants.push(g);
        variants.push(gi);
    }
    for v in &variants {
        if let Some(t) = ocr_image(v) {
            out.push('\n');
            out.push_str(&t);
        }
    }
    Some(out)
}

fn fold_alnum(t: &str) -> String {
    crate::text::fold(t).chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

/// Palavras do título que identificam o jogo (sem artigos nem palavras de edição).
fn key_words(title: &str) -> Vec<String> {
    const STOP: &[&str] = &["the", "of", "and", "for", "edition", "game", "pc", "windows", "version", "hd", "remastered", "launcher"];
    crate::text::fold(title)
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| w.len() >= 2 && !STOP.contains(w))
        .map(str::to_string)
        .collect()
}

/// Distância de edição curta (o OCR troca ou perde uma letra em fontes estilizadas).
fn near(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    if a.len().abs_diff(b.len()) > 1 || a.len().min(b.len()) < 5 {
        return false;
    }
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (mut i, mut j, mut diff) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            i += 1;
            j += 1;
            continue;
        }
        diff += 1;
        if diff > 1 {
            return false;
        }
        match a.len().cmp(&b.len()) {
            std::cmp::Ordering::Greater => i += 1,
            std::cmp::Ordering::Less => j += 1,
            std::cmp::Ordering::Equal => {
                i += 1;
                j += 1;
            }
        }
    }
    diff + (a.len() - i) + (b.len() - j) <= 1
}

/// O texto lido contém o título (mais da metade das letras das palavras-chave)?
fn mentions_title(text: &str, title: &str) -> bool {
    let words = key_words(title);
    if words.is_empty() {
        return false;
    }
    let joined = fold_alnum(text);
    let read: Vec<String> = crate::text::fold(text).split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect();
    let total: usize = words.iter().map(String::len).sum();
    let hit: usize = words.iter().filter(|w| (w.len() >= 3 && joined.contains(w.as_str())) || read.iter().any(|r| near(r, w))).map(String::len).sum();
    // 40%: o OCR perde palavras em fontes estilizadas ("THERE VET?" para "RV There Yet").
    hit * 5 >= total * 2
}

/// O OCR achou o nome do jogo impresso na capa? `Some(true)` é prova. `Some(false)` só diz que o OCR
/// não leu o nome (logos estilizados passam batido), então quem chama deve manter o palpite da origem.
/// `None` quando o OCR não pôde ler.
pub fn title_printed(cover: &Path, title: &str) -> Option<bool> {
    let text = read_text(cover)?;
    Some(mentions_title(&text, title))
}

#[cfg(test)]
mod tests {
    use super::mentions_title;

    #[test]
    fn finds_spaced_and_noisy_titles() {
        assert!(mentions_title("C R I M S O N\nD E S E R T", "Crimson Desert"));
        assert!(mentions_title("LEGO BATMAN LEGACY OF THE DARK KNIGHT", "LEGO Batman: Legacy of the Dark Knight"));
        assert!(mentions_title("KERBAL SPACE PR0GRAM", "Kerbal Space Program"));
        assert!(!mentions_title("", "Genshin Impact"));
        assert!(!mentions_title("PlayStation 5 ESRB", "Grand Theft Auto VI"));
    }
}

