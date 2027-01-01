//! Texto e ícones no lugar certo: o meio da tinta no meio da caixa.
//!
//! O texto da Nivra sai deslocado para baixo e para a direita: a textura tem uma folga em volta das
//! letras que ela não desconta. Além disso, a caixa é a da linha, e o meio dela raramente é o meio do
//! que se vê (o espaço das descendentes da Outfit, a margem de cada ícone). Aqui sai um desvio só,
//! medido no contorno da própria fonte, e os três pincéis passam por ele.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;

use nivra::text::{TextAlignment, TextLayout};
use nivra::{Font, Painter};
use ttf_parser::Face;

use crate::screens::tv::paint::SYMBOL_FONT;

/// Outfit (títulos) e Inter (corpo) por peso, como no canvas. Instâncias estáticas: o motor de
/// texto não aplica o eixo `wght` de fontes variáveis.
pub const FONTS: [(&str, u16, &[u8]); 10] = [
    ("Outfit", 300, include_bytes!("../../assets/fonts/outfit-300.ttf")),
    ("Outfit", 400, include_bytes!("../../assets/fonts/outfit-400.ttf")),
    ("Outfit", 500, include_bytes!("../../assets/fonts/outfit-500.ttf")),
    ("Outfit", 600, include_bytes!("../../assets/fonts/outfit-600.ttf")),
    ("Outfit", 700, include_bytes!("../../assets/fonts/outfit-700.ttf")),
    ("Outfit", 800, include_bytes!("../../assets/fonts/outfit-800.ttf")),
    ("Inter", 400, include_bytes!("../../assets/fonts/inter-400.ttf")),
    ("Inter", 500, include_bytes!("../../assets/fonts/inter-500.ttf")),
    ("Inter", 600, include_bytes!("../../assets/fonts/inter-600.ttf")),
    ("Inter", 700, include_bytes!("../../assets/fonts/inter-700.ttf")),
];

/// Todas as fontes do app, já lidas. Custa dezenas de milissegundos: rode fora da thread da janela.
/// As setas não existem nas fontes do app; escrevê-las aqui deixa pronta a fonte do Windows que as tem.
pub fn font_book() -> nivra::text::FontBook {
    let mut book = nivra::text::FontBook::new();
    for data in FONTS.iter().map(|f| f.2).chain(crate::screens::pc::FONT_FILES) {
        book.register_font_static(data);
    }
    let faces: Vec<(&str, u16)> = FONTS.iter().map(|f| (f.0, f.1)).chain([("Space Grotesk", 600), ("JetBrains Mono", 600)]).collect();
    book.warm(&faces, "Aç0·•…←↑→↓");
    let icons = super::paint::icon_font();
    book.warm(&[(icons, 400)], "\u{E713}");
    book.warm(&[(SYMBOL_FONT, 400), (SYMBOL_FONT, 600)], "★");
    // Um caractere que nenhuma delas tem (um nome de jogo em japonês) faz
    // procurar em todas, uma por uma. Este não existe em nenhuma: depois dele todas já foram lidas.
    book.warm(&[("Outfit", 600), ("Inter", 600)], "○□\u{F8FF}");
    for family in [icons, SYMBOL_FONT] {
        file(family);
    }
    book
}

/// Arquivo de uma fonte do Windows: lido uma vez e guardado pela vida do app, como as embutidas.
fn file(family: &str) -> Option<&'static [u8]> {
    static READ: Mutex<Vec<(String, Option<&'static [u8]>)>> = Mutex::new(Vec::new());
    let mut read = READ.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, data)) = read.iter().find(|f| f.0 == family) {
        return *data;
    }
    let path = nivra::system_fonts::resolve_font_files(family).into_iter().next();
    let data = path.and_then(|p| std::fs::read(p).ok()).map(|d| &*Box::leak(d.into_boxed_slice()));
    read.push((family.to_owned(), data));
    data
}

/// Altura da linha da Nivra, em tamanhos de fonte.
const LINE: f32 = 1.06;

/// Margens de um caractere, em tamanhos de fonte.
#[derive(Clone, Copy)]
struct Glyph {
    left: f32,
    right: f32,
    /// Meio do desenho, acima da linha de base.
    mid: f32,
}

struct Metrics {
    face: Face<'static>,
    ascent: f32,
    descent: f32,
    cap: Option<f32>,
    glyphs: HashMap<char, Option<Glyph>>,
}

impl Metrics {
    fn load(family: &str, weight: u16) -> Option<Self> {
        let ours = FONTS.iter().filter(|f| f.0 == family).min_by_key(|f| f.1.abs_diff(weight));
        let data = match ours {
            Some(f) => f.2,
            None => file(family)?,
        };
        let face = Face::parse(data, 0).ok()?;
        let em = f32::from(face.units_per_em());
        Some(Self {
            ascent: f32::from(face.ascender()) / em,
            descent: -f32::from(face.descender()) / em,
            cap: face.capital_height().filter(|h| *h > 0).map(|h| f32::from(h) / em),
            glyphs: HashMap::new(),
            face,
        })
    }

    fn glyph(&mut self, c: char) -> Option<Glyph> {
        // O alto-falante não anda quando as ondas do volume aparecem.
        let c = if matches!(c, '\u{E992}'..='\u{E994}') { '\u{E995}' } else { c };
        let face = &self.face;
        *self.glyphs.entry(c).or_insert_with(|| {
            let id = face.glyph_index(c)?;
            let b = face.glyph_bounding_box(id)?;
            let em = f32::from(face.units_per_em());
            let wide = f32::from(face.glyph_hor_advance(id)?);
            Some(Glyph {
                left: f32::from(b.x_min) / em,
                right: (wide - f32::from(b.x_max)) / em,
                mid: (f32::from(b.y_min) + f32::from(b.y_max)) * 0.5 / em,
            })
        })
    }
}

thread_local! {
    static SEEN: RefCell<HashMap<(&'static str, u16), Option<Metrics>>> = RefCell::new(HashMap::new());
}

/// Quanto somar ao canto da textura (px) para o texto cair na caixa dele: letras com o meio das
/// maiúsculas no meio da linha, e um símbolo sozinho com o meio do desenho. `center` acerta também a
/// horizontal pela tinta, para o que fica no meio de um botão.
pub fn shift(font: Font, text: &str, layout: &TextLayout, k: f32, center: bool) -> [f32; 2] {
    let pad = ((layout.quad_height - layout.height.ceil()) * 0.5).max(0.0);
    let size = font.size * k;
    let [dx, dy] = SEEN.with(|s| {
        let mut seen = s.borrow_mut();
        let Some(m) = seen.entry((font.family, font.weight)).or_insert_with(|| Metrics::load(font.family, font.weight)) else {
            return [0.0; 2];
        };
        let mut chars = text.chars();
        let (first, last) = (chars.next(), chars.next_back());
        let symbol = first.filter(|c| last.is_none() && !c.is_alphanumeric()).and_then(|c| m.glyph(c));
        let dy = symbol.map(|g| g.mid).or(m.cap.map(|c| c * 0.5)).map_or(0.0, |mid| {
            // A Nivra põe a linha de base num pixel inteiro.
            let line = size * LINE;
            let base = ((line - (m.ascent + m.descent) * size) * 0.5 + m.ascent * size).round();
            line * 0.5 - (base - mid * size)
        });
        let edge = |c: Option<char>, m: &mut Metrics| c.and_then(|c| m.glyph(c));
        let dx = match (edge(first, m), edge(last.or(first), m)) {
            (Some(a), Some(b)) if center => (b.right - a.left) * 0.5 * size,
            _ => 0.0,
        };
        [dx, dy]
    });
    [dx - pad, dy - pad]
}

fn put(p: &mut Painter<'_>, z: u32, slot: &str, text: &str, font: Font, max_w: f32, at: impl Fn(f32, f32) -> [f32; 2], center: bool, color: [f32; 4]) -> (f32, f32) {
    if color[3] <= 0.001 {
        return raw(p, z, slot, text, font, max_w, &at, center, color);
    }
    let m = super::fx::morph(super::fx::key(("ink", slot)), text, true);
    let faded = |a: f32| [color[0], color[1], color[2], color[3] * a];
    if let Some((old, a)) = m.old {
        raw(p, z, &format!("{slot}~"), &old, font, max_w, &at, center, faded(a));
    }
    raw(p, z, slot, text, font, max_w, &at, center, faded(m.a))
}

#[allow(clippy::too_many_arguments)]
fn raw(p: &mut Painter<'_>, z: u32, slot: &str, text: &str, font: Font, max_w: f32, at: &dyn Fn(f32, f32) -> [f32; 2], center: bool, color: [f32; 4]) -> (f32, f32) {
    let l = crate::prof::span(format_args!("texto {text:?}"), || p.layout(slot, text, font, max_w, TextAlignment::Start));
    let k = p.k;
    let (w, h) = (l.width / k, l.height / k);
    if !l.empty && color[3] > 0.001 {
        let [x, y] = at(w, h);
        let [dx, dy] = shift(font, text, &l, k, center);
        p.text_quad(z, slot, &l, [x * k + dx + l.quad_width * 0.5, y * k + dy + l.quad_height * 0.5], nivra::geom::IDENTITY, color);
    }
    (w, h)
}

/// Texto com o canto superior esquerdo da caixa em `pos`, quebrado em `max_w` (0 = uma linha).
#[allow(clippy::too_many_arguments)]
pub fn text(p: &mut Painter<'_>, z: u32, slot: &str, text: &str, font: Font, max_w: f32, pos: [f32; 2], color: [f32; 4]) -> (f32, f32) {
    put(p, z, slot, text, font, max_w, |_, _| pos, false, color)
}

/// Texto ou ícone numa linha, com o meio do que se vê em `c`.
pub fn centered(p: &mut Painter<'_>, z: u32, slot: &str, text: &str, font: Font, c: [f32; 2], color: [f32; 4]) -> (f32, f32) {
    put(p, z, slot, text, font, 0.0, |w, h| [c[0] - w * 0.5, c[1] - h * 0.5], true, color)
}

/// Texto numa linha, cortado com reticências para caber em `max_w`.
#[allow(clippy::too_many_arguments)]
pub fn ellipsis(p: &mut Painter<'_>, z: u32, slot: &str, s: &str, font: Font, max_w: f32, pos: [f32; 2], color: [f32; 4]) -> (f32, f32) {
    let w = crate::prof::span(format_args!("texto {s:?}"), || p.layout(slot, s, font, 0.0, TextAlignment::Start)).width / p.k;
    let count = s.chars().count();
    if w <= max_w || count < 4 {
        return text(p, z, slot, s, font, 0.0, pos, color);
    }
    // Corta por proporção de uma vez (evita medir dezenas de vezes por quadro).
    let keep = (count as f32 * (max_w / w.max(1.0)) * 0.95) as usize;
    let short = s.chars().take(keep.saturating_sub(1).max(1)).collect::<String>().trim_end().to_string() + "…";
    text(p, z, slot, &short, font, 0.0, pos, color)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use nivra::gpu::{ExternalPresenter, FrameStatus, GpuContext, EXTERNAL_SURFACE_FORMAT};
    use nivra::Renderer;

    use super::*;
    use crate::ui::paint::{icon_font, Align, Painter as UiPainter, Txt};

    const W: u32 = 1920;
    const H: u32 = 1088;
    const CELL: u32 = 64;

    /// O quadro sai numa textura e volta para a CPU.
    struct Capture(Arc<Mutex<Vec<u8>>>);

    impl ExternalPresenter for Capture {
        fn present(&mut self, gpu: &GpuContext, texture: &wgpu::Texture) -> FrameStatus {
            let buffer = gpu.device().create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(W * H * 4),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut encoder = gpu.device().create_command_encoder(&Default::default());
            encoder.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(W * 4), rows_per_image: None },
                },
                wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
            );
            gpu.queue().submit([encoder.finish()]);
            buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
            let _ = gpu.device().poll(wgpu::Maintain::Wait);
            *self.0.lock().unwrap() = buffer.slice(..).get_mapped_range().to_vec();
            FrameStatus::Presented
        }

        fn resize(&mut self, _gpu: &GpuContext, _width: u32, _height: u32) -> bool {
            true
        }
    }

    /// Centro do que foi pintado na caixa (x, y, w, h), com as bordas suaves contando em parte.
    fn center(px: &[u8], [x0, y0, w, h]: [u32; 4]) -> Option<[f32; 2]> {
        let at = |x: u32, y: u32| f32::from(px[((y * W + x) * 4 + 1) as usize]) / 255.0;
        let axis = |n: u32, m: u32, get: &dyn Fn(u32, u32) -> f32| {
            let line: Vec<f32> = (0..n).map(|i| (0..m).map(|j| get(i, j)).fold(0.0, f32::max)).collect();
            let a = line.iter().position(|v| *v > 0.08)?;
            let b = line.iter().rposition(|v| *v > 0.08)?;
            Some((a as f32 + 1.0 - line[a] + b as f32 + line[b]) * 0.5)
        };
        Some([axis(w, h, &|i, j| at(x0 + i, y0 + j))?, axis(h, w, &|j, i| at(x0 + i, y0 + j))?])
    }

    /// `cargo test --release fontes_no_primeiro_uso -- --ignored --nocapture`: medição, sem janela. Quanto
    /// o primeiro uso de cada fonte custa a quem desenha, com as fontes frias e com `font_book`.
    #[test]
    #[ignore]
    fn fontes_no_primeiro_uso() {
        for warm in [false, true] {
            let mut gfx = Renderer::new(GpuContext::new_headless().expect("GPU"), EXTERNAL_SURFACE_FORMAT);
            if warm {
                let t = std::time::Instant::now();
                gfx.text.set_fonts(std::thread::spawn(font_book).join().unwrap());
                println!("preparar (outra thread) {:.1} ms", t.elapsed().as_secs_f32() * 1000.0);
            } else {
                for data in FONTS.iter().map(|f| f.2).chain(crate::screens::pc::FONT_FILES) {
                    gfx.text.register_font_static(data);
                }
            }
            for (what, family, weight, text) in [
                ("primeiro texto", "Outfit", 600, "Tudo"),
                ("ícone", icon_font(), 400, "\u{E713}"),
                ("corpo", "Inter", 500, "Ligado"),
                ("setas", "Inter", 600, "←"),
                ("aba Controles", "Inter", 500, "B no Xbox, ○ no PlayStation, X é □"),
                ("japonês", "Outfit", 600, "ゼルダの伝説"),
                ("relógio da Home PC", "Space Grotesk", 600, "16:41"),
            ] {
                let spec = nivra::text::TextSpec {
                    text,
                    font_id: family,
                    size_px: 22.0,
                    weight,
                    line_spacing: 0.0,
                    letter_spacing_em: 0.0,
                    align: TextAlignment::Start,
                    max_width_px: 0.0,
                    stretch: 1.0,
                    stem_compensation: 1.0,
                };
                let device = gfx.gpu.device().clone();
                let t = std::time::Instant::now();
                gfx.text.update(&device, what, &spec);
                println!("{} | {what}: {:.2} ms", if warm { "prontas" } else { "frias" }, t.elapsed().as_secs_f32() * 1000.0);
            }
        }
    }

    /// `cargo test -- --ignored --nocapture`: precisa de GPU e das fontes do Windows. Desenha cada
    /// ícone e vários rótulos e mede, no quadro pronto, a distância do meio da tinta ao meio da caixa.
    #[test]
    #[ignore]
    fn ink_lands_in_the_middle() {
        let gpu = GpuContext::new_headless().expect("GPU");
        let out = Arc::new(Mutex::new(Vec::new()));
        let mut surface = gpu.create_external_surface(Box::new(Capture(out.clone())), W, H);
        let mut gfx = Renderer::new(gpu, EXTERNAL_SURFACE_FORMAT);
        gfx.text.set_fonts(font_book());
        let mut symbols = Metrics::load(icon_font(), 400);
        let icons: Vec<char> = "\u{E701}\u{E702}\u{E710}\u{E711}\u{E713}\u{E714}\u{E719}\u{E71B}\u{E720}\u{E721}\u{E722}\u{E72B}\u{E72C}\u{E739}\u{E73A}\u{E73E}\u{E74D}\u{E74E}\u{E74F}\u{E765}\u{E767}\u{E768}\u{E76B}\u{E76C}\u{E770}\u{E774}\u{E790}\u{E7B3}\u{E7C8}\u{E7F4}\u{E7F6}\u{E7F8}\u{E7FC}\u{E80F}\u{E823}\u{E872}\u{E873}\u{E874}\u{E892}\u{E893}\u{E8B7}\u{E8EA}\u{E8F1}\u{E945}\u{E958}\u{E962}\u{E967}\u{E995}\u{EA80}\u{EB9D}\u{EC15}\u{EC4A}\u{EC54}\u{ECAA}\u{ED1A}"
            .chars()
            .filter(|c| symbols.as_mut().is_some_and(|m| m.glyph(*c).is_some()))
            .collect();
        let labels = ["HEX", "Desconectar", "Esquecer", "Procurar", "Jogar", "A", "LB"];
        let white = [1.0; 4];
        let mut worst = [0.0f32; 2];
        for size in [13.0, 16.0, 19.0, 22.5, 28.0] {
            // (o que é, caixa, vale a vertical?)
            let mut cells: Vec<(String, [u32; 4], bool)> = Vec::new();
            gfx.begin((W, H));
            {
                let mut p = UiPainter::new(gfx.front(1.0), 1.0);
                p.rect(0, nivra::Rect::new(0.0, 0.0, W as f32, H as f32), 0.0, [0.0, 0.0, 0.0, 1.0]);
                for (i, c) in icons.iter().enumerate() {
                    let (x, y) = (i as u32 % 30 * CELL, i as u32 / 30 * CELL);
                    p.icon(5, &format!("i{i}"), *c, size, white, x as f32 + 32.0, y as f32 + 32.0);
                    cells.push((format!("{:04X}", *c as u32), [x, y, CELL, CELL], true));
                }
                for (i, c) in ["▶", "⋯", "↗", "★"].into_iter().enumerate().filter(|_| !icons.is_empty()) {
                    let (x, y) = (i as u32 * CELL, 7 * CELL);
                    centered(&mut p, 5, &format!("s{i}"), c, Font::new(SYMBOL_FONT, size, 600), [x as f32 + 32.0, y as f32 + 32.0], white);
                    cells.push((c.into(), [x, y, CELL, CELL], true));
                }
                for (i, text) in labels.iter().enumerate() {
                    for (row, family) in ["Outfit", "Inter"].into_iter().enumerate() {
                        let (x, y) = (i as u32 * 240, (4 + row as u32) * CELL);
                        let c = [x as f32 + 120.0, y as f32 + 32.0];
                        centered(&mut p, 5, &format!("l{row}.{i}"), text, Font::new(family, size, 600), c, white);
                        // Maiúsculas sem redondo: o meio delas é o meio da linha.
                        cells.push((format!("{family} {text}"), [x, y, 240, CELL], matches!(*text, "HEX" | "A")));
                    }
                    let (x, y) = (i as u32 * 240, 6 * CELL);
                    p.mid(5, &format!("m{i}"), text, Txt::new(size, 600, white).align(Align::Center), x as f32 + 120.0, y as f32 + 32.0);
                    cells.push((format!("mid {text}"), [x, y, 240, CELL], matches!(*text, "HEX" | "A")));
                }
            }
            gfx.finish();
            gfx.present(&mut surface, [0.0, 0.0, 0.0, 1.0]);
            let px = out.lock().unwrap();
            for (what, [x, y, w, h], tall) in &cells {
                let c = center(&px, [*x, *y, *w, *h]).unwrap_or_else(|| panic!("{what} não apareceu"));
                let d = [c[0] - *w as f32 * 0.5, if *tall { c[1] - *h as f32 * 0.5 } else { 0.0 }];
                if d[0].abs() > 0.4 || d[1].abs() > 0.4 {
                    println!("{size} {what}: {:+.2} {:+.2}", d[0], d[1]);
                }
                worst = [worst[0].max(d[0].abs()), worst[1].max(d[1].abs())];
            }
        }
        println!("{} ícones de {}; pior desvio {:.2} x {:.2} px", icons.len(), icon_font(), worst[0], worst[1]);
        assert!(worst[0] <= 0.6 && worst[1] <= 0.6);
    }
}
