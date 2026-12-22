//! Desenho imediato para as telas novas (menu de adicionar, busca, sobreposição).
//!
//! `Painter` empresta o canvas, o compositor e o texto do `App` só durante o quadro. Cores em
//! RGBA com alpha **direto** (o shader é quem multiplica; use [`rgba`], [`white`], [`gray`]). Tamanhos já em px
//! físicos: quem chama multiplica pela escala (`p.s`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use prism_engine::compositor::{BlendKind, Canvas, Compositor2D, GradientKind, QuadInstance, QuadKind, TextureId};
use prism_engine::glass::{GlassBackdrop, GlassDraw, GlassLayer, GlassMode, GlassParams};
use prism_engine::gpu::GpuContext;
use prism_engine::images::ImageCache;
use prism_engine::text::{TextAlignment, TextSpec, TextSystem};
pub use prism_ui::Rect;

const IDENTITY: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
pub const FONT: &str = "Inter";

/// Textura de cada slot de texto (por nome do slot).
pub type TextTex = HashMap<String, (TextureId, u64)>;

pub fn rgba(r: f32, g: f32, b: f32, a: f32) -> [f32; 4] {
    [r, g, b, a]
}
pub fn white(a: f32) -> [f32; 4] {
    [1.0, 1.0, 1.0, a]
}
pub fn gray(v: f32, a: f32) -> [f32; 4] {
    [v, v, v, a]
}
/// Cinzas do canvas: texto secundário (#b4b4bc), terciário (#8e8e96).
pub const TEXT: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
pub const TEXT2: [f32; 4] = [0.706, 0.706, 0.737, 1.0];
pub const TEXT3: [f32; 4] = [0.557, 0.557, 0.588, 1.0];
pub const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// Fonte de ícones do Windows 11 (cai para a do Windows 10).
pub fn icon_font() -> &'static str {
    static F: OnceLock<&'static str> = OnceLock::new();
    F.get_or_init(|| {
        if prism_engine::platform::windows::resolve_font_files("Segoe Fluent Icons").is_empty() {
            "Segoe MDL2 Assets"
        } else {
            "Segoe Fluent Icons"
        }
    })
}

/// Códigos dos ícones (mesmos nas duas fontes).
pub mod ic {
    pub const PLAY: char = '\u{E768}';
    pub const POWER: char = '\u{E7E8}';
    pub const CAMERA: char = '\u{E722}';
    pub const CLIP: char = '\u{E714}';
    pub const RECORD: char = '\u{E7C8}';
    pub const GAME: char = '\u{E7FC}';
    pub const SPEED: char = '\u{EC4A}';
    pub const PAD: char = '\u{E967}';
    pub const SETTINGS: char = '\u{E713}';
    pub const VOLUME: char = '\u{E767}';
    pub const BRIGHT: char = '\u{E706}';
    pub const SEARCH: char = '\u{E721}';
    pub const ADD: char = '\u{E710}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const STORE: char = '\u{E719}';
    pub const LIGHTBULB: char = '\u{EA80}';
    pub const LINK: char = '\u{E71B}';
    pub const APP: char = '\u{ECAA}';
    pub const DISC: char = '\u{E958}';
    pub const CHECK_OFF: char = '\u{E739}';
    pub const CHECK_ON: char = '\u{E73A}';
    pub const ACCEPT: char = '\u{E73E}';
    pub const SAVE: char = '\u{E74E}';
    pub const FAST: char = '\u{EB9D}';
    pub const GLOBE: char = '\u{E774}';
    pub const CLOCK: char = '\u{E823}';
    pub const HOME: char = '\u{E80F}';
    pub const BACK: char = '\u{E72B}';
    pub const CLOSE: char = '\u{E711}';
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
}

/// Estilo de um texto. `max_w` > 0 quebra linhas nessa largura.
#[derive(Clone, Copy, Debug)]
pub struct Txt {
    pub size: f32,
    pub weight: u16,
    pub color: [f32; 4],
    pub max_w: f32,
    pub align: Align,
    pub icon: bool,
}

impl Txt {
    pub fn new(size: f32, weight: u16, color: [f32; 4]) -> Self {
        Self { size, weight, color, max_w: 0.0, align: Align::Start, icon: false }
    }
    pub fn icon(size: f32, color: [f32; 4]) -> Self {
        Self { size, weight: 400, color, max_w: 0.0, align: Align::Start, icon: true }
    }
    pub fn wrap(mut self, w: f32) -> Self {
        self.max_w = w;
        self
    }
    pub fn align(mut self, a: Align) -> Self {
        self.align = a;
        self
    }
}

pub struct Painter<'a> {
    pub canvas: &'a mut Canvas,
    pub compositor: &'a mut Compositor2D,
    pub text: &'a mut TextSystem,
    pub text_tex: &'a mut TextTex,
    pub images: &'a mut ImageCache,
    pub gpu: &'a GpuContext,
    pub viewport: (u32, u32),
    /// Escala de DPI (1 = 96 DPI).
    pub s: f32,
    /// Vidro com blur real (Dual Kawase na GPU) sobre o que está atrás do painel. `None` onde o
    /// fundo já é borrado (sobreposição) ou sem tela aberta.
    pub glass: Option<(&'a mut GlassLayer, GlassBackdrop)>,
    /// Áreas clicáveis do quadro: (z, retângulo, id). Vale a de maior z sob o ponteiro.
    pub hot: Vec<(u32, Rect, u32)>,
    /// Retângulo do último botão, interruptor ou slider desenhado (a sobreposição o liga ao clique).
    pub last: Option<Rect>,
    /// Sem vidro (fundo preto): opacidade fixa dos cartões, para aparecerem.
    pub flat_tint: Option<f32>,
}

/// Id de "voltar / fechar" comum a todas as telas.
pub const HOT_BACK: u32 = 1;
/// Anel de foco do botão de fechar (as telas cheias ligam antes de desenhar).
pub static CLOSE_FOCUS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Opacidade global do conteúdo de uma página (1 = normal): as telas baixam e sobem ao trocar de página.
static FADE_BITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000);
pub fn set_fade(f: f32) {
    FADE_BITS.store(f.clamp(0.0, 1.0).to_bits(), std::sync::atomic::Ordering::Relaxed);
}
fn fade() -> f32 {
    f32::from_bits(FADE_BITS.load(std::sync::atomic::Ordering::Relaxed))
}
fn fa(mut c: [f32; 4]) -> [f32; 4] {
    c[3] *= fade();
    c
}

/// Alguma página ainda está entrando neste quadro. O fade começa durante o desenho, depois do passo
/// das animações; `ring_end` lê isto e pede o próximo quadro, senão ele só andaria com o mouse.
static PAGE_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Entrada suave de página: ao mudar a chave, o conteúdo sobe de 0 a 1 em 0,22 s.
#[derive(Default)]
pub struct PageFade {
    key: Option<u32>,
    start: Option<std::time::Instant>,
}

impl PageFade {
    pub fn level(&mut self, key: u32) -> f32 {
        if self.key != Some(key) {
            if self.key.is_some() {
                super::fx::reset();
                self.start = Some(std::time::Instant::now());
            }
            self.key = Some(key);
        }
        match self.start {
            Some(t) => {
                let e = (t.elapsed().as_secs_f32() / 0.22).clamp(0.0, 1.0);
                if e >= 1.0 {
                    self.start = None;
                } else {
                    PAGE_BUSY.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                e * e * (3.0 - 2.0 * e)
            }
            None => 1.0,
        }
    }
}

/// Saída suave de uma tela: ao fechar, o conteúdo some em 0,16 s antes de a tela parar de desenhar.
#[derive(Default)]
pub struct FadeOut {
    left: f32,
}

impl FadeOut {
    const SECS: f32 = 0.16;

    pub fn start(&mut self) {
        if self.left <= 0.0 {
            self.left = Self::SECS;
        }
    }

    pub fn cancel(&mut self) {
        self.left = 0.0;
    }

    pub fn active(&self) -> bool {
        self.left > 0.0
    }

    /// Anda o tempo. `true` = ainda sumindo (pede outro quadro).
    pub fn step(&mut self, dt: f32) -> bool {
        if self.left <= 0.0 {
            return false;
        }
        self.left = (self.left - dt).max(0.0);
        true
    }

    /// 1 → 0 com curva suave.
    pub fn level(&self) -> f32 {
        let e = (self.left / Self::SECS).clamp(0.0, 1.0);
        e * e * (3.0 - 2.0 * e)
    }
}

pub fn set_close_focus(on: bool) {
    CLOSE_FOCUS.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Anel de foco/hover que nunca desliza: o do botão atual apaga e o do próximo acende, na mesma
/// velocidade. Cada janela (canal) guarda os seus anéis; quem desenha chama `ring_begin` antes e
/// `Painter::ring_end` depois do quadro.
struct Ring {
    r: Rect,
    radius: f32,
    bw: f32,
    fill: f32,
    z: u32,
    fade: f32,
    a: f32,
    want: bool,
}

#[derive(Default)]
struct RingSet {
    rings: Vec<Ring>,
    last: Option<std::time::Instant>,
    busy: bool,
}

thread_local! {
    static RINGS: std::cell::RefCell<[RingSet; 2]> = std::cell::RefCell::new(Default::default());
    static RING_CH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Duração do fade de um anel (apagar ou acender).
const RING_SECS: f32 = 0.16;

/// Começa um quadro do canal `ch` (0 = janela principal, 1 = sobreposição).
pub fn ring_begin(ch: usize) {
    let ch = ch.min(1);
    RING_CH.with(|c| c.set(ch));
    RINGS.with(|r| {
        for g in &mut r.borrow_mut()[ch].rings {
            g.want = false;
        }
    });
}

/// Esquece os anéis do canal (a janela não está mostrando telas).
pub fn ring_clear(ch: usize) {
    RINGS.with(|r| r.borrow_mut()[ch.min(1)] = RingSet::default());
}

fn overlap(a: Rect, b: Rect) -> f32 {
    let w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    if w <= 0.0 || h <= 0.0 {
        return 0.0;
    }
    w * h / (a.w * a.h).min(b.w * b.h).max(1.0)
}

/// Blur dos painéis (px lógicos), como o `backdrop-filter: blur(28px)` do canvas.
pub const PANEL_BLUR: f32 = 28.0;

impl Painter<'_> {
    pub fn w(&self) -> f32 {
        self.viewport.0 as f32
    }
    pub fn h(&self) -> f32 {
        self.viewport.1 as f32
    }

    fn quad(r: Rect) -> QuadInstance {
        QuadInstance::new([r.x + r.w * 0.5, r.y + r.h * 0.5], [r.w * 0.5, r.h * 0.5], IDENTITY, 1.0)
    }

    /// Marca `r` como clicável com o id da tela.
    pub fn hot(&mut self, z: u32, r: Rect, id: u32) {
        self.hot.push((z, r, id));
    }

    /// Linha com o foco do teclado/controle sem anel (o branco cheio é o foco).
    pub fn mark(&mut self, r: Rect) {
        super::fx::mark_focus(r);
    }

    /// Desfoque de verdade sobre toda a tela, sem clarear nem escurecer (troca de estilo).
    pub fn blur_wash(&mut self, z: u32, k: f32) {
        let (w, h) = (self.w(), self.h());
        let s = self.s;
        if let Some((layer, backdrop)) = self.glass.as_mut() {
            let params = GlassParams {
                blur_px: 40.0 * s * k.clamp(0.0, 1.0),
                refraction_px: 0.0,
                bevel_px: 0.0,
                radius_px: 0.0,
                chroma_px: 0.0,
                frost: 0.0,
                noise: 0.0,
                specular: 0.0,
                border: 0.0,
                saturation: 1.0,
                brightness: 1.0,
                ..GlassParams::default()
            };
            let id = layer.push(GlassDraw {
                mode: GlassMode::Plate,
                backdrop: *backdrop,
                params,
                center: [w * 0.5, h * 0.5],
                half: [w * 0.5, h * 0.5],
                basis: IDENTITY,
                glyph: None,
            });
            self.canvas.push_marker(z, id);
        }
    }

    /// Cortina atrás de uma tela: o hub desfocado de verdade (Kawase) e escurecido, em vez de um
    /// preto chapado. Sem vidro disponível (sobreposição), cai para o preto translúcido.
    pub fn scrim(&mut self, z: u32, k: f32, dark: f32) {
        let (w, h) = (self.w(), self.h());
        let full = Rect::new(0.0, 0.0, w, h);
        if self.glass.is_some() {
            let s = self.s;
            if let Some((layer, backdrop)) = self.glass.as_mut() {
                let params = GlassParams {
                    blur_px: 22.0 * s * k.clamp(0.0, 1.0),
                    refraction_px: 0.0,
                    bevel_px: 0.0,
                    radius_px: 0.0,
                    chroma_px: 0.0,
                    frost: 0.0,
                    noise: 0.0,
                    specular: 0.0,
                    border: 0.0,
                    saturation: 1.25,
                    // O fundo do hub é escurecido pela vinheta: levanta o brilho para o blur aparecer.
                    brightness: 1.8,
                    ..GlassParams::default()
                };
                let id = layer.push(GlassDraw {
                    mode: GlassMode::Plate,
                    backdrop: *backdrop,
                    params,
                    center: [w * 0.5, h * 0.5],
                    half: [w * 0.5, h * 0.5],
                    basis: IDENTITY,
                    glyph: None,
                });
                self.canvas.push_marker(z, id);
            }
            self.rect(z, full, 0.0, [0.0, 0.0, 0.0, dark * 0.62 * k]);
        } else {
            self.rect(z, full, 0.0, [0.0, 0.0, 0.0, dark * k]);
        }
    }

    /// Botão redondo "fechar" (X) no canto, clicável como Voltar.
    pub fn close_button(&mut self, z: u32, r: Rect, glyph: char) {
        let s = self.s;
        self.glass(z, r, r.h * 0.5);
        if CLOSE_FOCUS.load(std::sync::atomic::Ordering::Relaxed) {
            let o = 3.0 * s;
            self.fade_ring(z + 4, Rect::new(r.x - o, r.y - o, r.w + 2.0 * o, r.h + 2.0 * o), r.h * 0.5 + o, 2.5 * s, 0.0);
        }
        self.icon(z + 2, "ui.close", glyph, 20.0 * s, TEXT, r.x + r.w * 0.5, r.y + r.h * 0.5);
        self.hot(z + 3, r, HOT_BACK);
    }

    pub fn rect(&mut self, z: u32, r: Rect, radius: f32, color: [f32; 4]) {
        let q = Self::quad(r).radius(radius).color(fa(color));
        self.canvas.push(z, BlendKind::Normal, TextureId::WHITE, q);
    }

    pub fn rect_border(&mut self, z: u32, r: Rect, radius: f32, color: [f32; 4], bw: f32, bcolor: [f32; 4]) {
        let q = Self::quad(r).radius(radius).color(fa(color)).border(bw, fa(bcolor));
        self.canvas.push(z, BlendKind::Normal, TextureId::WHITE, q);
    }

    pub fn gradient(&mut self, z: u32, r: Rect, radius: f32, from: [f32; 4], to: [f32; 4], dir: [f32; 2]) {
        let q = Self::quad(r).radius(radius).color(fa(from)).gradient(GradientKind::Linear, fa(to), dir);
        self.canvas.push(z, BlendKind::Normal, TextureId::WHITE, q);
    }

    /// Brilho que some do centro (`from`) para as pontas de `r` (`to`).
    pub fn radial(&mut self, z: u32, r: Rect, from: [f32; 4], to: [f32; 4]) {
        let q = Self::quad(r).color(fa(from)).gradient(GradientKind::Radial, fa(to), [1.0, 0.0]);
        self.canvas.push(z, BlendKind::Normal, TextureId::WHITE, q);
    }

    #[allow(dead_code)]
    pub fn shadow(&mut self, z: u32, r: Rect, radius: f32, alpha: f32, blur: f32) {
        let q = Self::quad(r).radius(radius).color([0.0, 0.0, 0.0, alpha * fade()]).shadow(blur);
        self.canvas.push(z, BlendKind::Normal, TextureId::WHITE, q);
    }

    /// Painel de vidro do canvas: rgba(28,28,34,.42) com borda branca a 14%. Sobre o fundo
    /// desfocado da sobreposição ele lê como vidro; no hub, como cartão escuro.
    pub fn glass(&mut self, z: u32, r: Rect, radius: f32) {
        let a = self.flat_tint.unwrap_or(0.66);
        self.glass_alpha(z, r, radius, a);
    }

    pub fn glass_alpha(&mut self, z: u32, r: Rect, radius: f32, alpha: f32) {
        let s = self.s;
        if fade() < 0.02 {
            return;
        }
        if let Some((layer, backdrop)) = self.glass.as_mut() {
            // Só blur, saturação 1,5 e o recorte arredondado: sem refração, brilho ou borda
            // especular (nada de "luz de canto" imitando vidro).
            let params = GlassParams {
                blur_px: PANEL_BLUR * s * fade(),
                refraction_px: 0.0,
                bevel_px: 0.0,
                radius_px: radius,
                chroma_px: 0.0,
                frost: 0.0,
                noise: 0.0,
                specular: 0.0,
                border: 0.0,
                saturation: 1.5,
                ..GlassParams::default()
            };
            let id = layer.push(GlassDraw {
                mode: GlassMode::Plate,
                backdrop: *backdrop,
                params,
                center: [r.x + r.w * 0.5, r.y + r.h * 0.5],
                half: [r.w * 0.5, r.h * 0.5],
                basis: IDENTITY,
                glyph: None,
            });
            self.canvas.push_marker(z, id);
        }
        let fill = rgba(14.0 / 255.0, 14.0 / 255.0, 18.0 / 255.0, alpha);
        self.rect_border(z, r, radius, fill, 1.0 * self.s, white(0.14));
    }

    /// Textura inteira em `r` com tinta `tint`.
    pub fn texture(&mut self, z: u32, id: TextureId, r: Rect, uv: [f32; 4], tint: [f32; 4], radius: f32) {
        let q = Self::quad(r).kind(QuadKind::Texture).uv(uv).color(fa(tint)).radius(radius);
        self.canvas.push(z, BlendKind::Normal, id, q);
    }

    /// Imagem do disco cortada ao centro para cobrir `r`. `false` enquanto decodifica ou se falhou.
    pub fn image_cover(&mut self, z: u32, path: &Path, r: Rect, radius: f32, dim: f32) -> bool {
        let Some(img) = self.images.get(path, self.viewport, self.compositor, self.gpu.device(), self.gpu.queue()) else {
            return false;
        };
        let (iw, ih) = (img.w as f32, img.h.max(1) as f32);
        let ra = r.w / r.h.max(1.0);
        let ia = iw / ih;
        let uv = if ia > ra {
            let u = ra / ia;
            [(1.0 - u) * 0.5, 0.0, (1.0 + u) * 0.5, 1.0]
        } else {
            let v = ia / ra;
            [0.0, (1.0 - v) * 0.5, 1.0, (1.0 + v) * 0.5]
        };
        self.texture(z, img.id, r, uv, [dim, dim, dim, 1.0], radius);
        true
    }

    /// Imagem inteira dentro de `r`, sem cortar nem esticar (logos).
    pub fn image_contain(&mut self, z: u32, path: &Path, r: Rect, dim: f32) -> bool {
        let Some(img) = self.images.get(path, self.viewport, self.compositor, self.gpu.device(), self.gpu.queue()) else {
            return false;
        };
        let (iw, ih) = (img.w as f32, img.h.max(1) as f32);
        let k = (r.w / iw).min(r.h / ih);
        let (w, h) = (iw * k, ih * k);
        self.texture(z, img.id, Rect::new(r.x + (r.w - w) * 0.5, r.y + (r.h - h) * 0.5, w, h), [0.0, 0.0, 1.0, 1.0], [dim, dim, dim, 1.0], 0.0);
        true
    }

    /// Rasteriza (se mudou) e devolve a textura e o layout do slot.
    fn prepare(&mut self, slot: &str, text: &str, st: Txt, spacing_em: f32) -> Option<(TextureId, prism_engine::text::TextLayout)> {
        let device = self.gpu.device();
        let queue = self.gpu.queue();
        let layout = self.text.update(
            device,
            slot,
            &TextSpec {
                text,
                font_id: if st.icon { icon_font() } else { FONT },
                size_px: st.size,
                weight: st.weight,
                line_spacing: 0.0,
                letter_spacing_em: spacing_em,
                align: TextAlignment::Start,
                max_width_px: st.max_w,
                stretch: 1.0,
                stem_compensation: 0.0,
            },
        );
        self.text.flush(device, queue);
        if layout.empty {
            return None;
        }
        let view = self.text.texture_view(slot)?;
        let id = match self.text_tex.get(slot).copied() {
            Some((id, gen)) if gen == layout.tex_gen => id,
            existing => {
                let id = self.compositor.bind_view(device, existing.map(|(id, _)| id), view);
                self.text_tex.insert(slot.to_string(), (id, layout.tex_gen));
                id
            }
        };
        Some((id, layout))
    }

    /// Tamanho (largura, altura) que o texto terá, sem desenhar.
    pub fn measure(&mut self, slot: &str, text: &str, st: Txt) -> (f32, f32) {
        self.prepare(slot, text, st, 0.0).map_or((0.0, 0.0), |(_, l)| (l.width, l.height))
    }

    /// Texto com o canto superior esquerdo (ou direito / centro, conforme `align`) em `(x, y)`.
    /// Devolve (largura, altura) da caixa do texto.
    pub fn text(&mut self, z: u32, slot: &str, text: &str, st: Txt, x: f32, y: f32) -> (f32, f32) {
        self.text_spaced(z, slot, text, st, 0.0, x, y)
    }

    /// Como `text`, com espaçamento entre letras (em).
    #[allow(clippy::too_many_arguments)]
    pub fn text_spaced(&mut self, z: u32, slot: &str, text: &str, st: Txt, spacing_em: f32, x: f32, y: f32) -> (f32, f32) {
        let Some((id, layout)) = self.prepare(slot, text, st, spacing_em) else { return (0.0, 0.0) };
        let x0 = match st.align {
            Align::Start => x,
            Align::Center => x - layout.width * 0.5,
            Align::End => x - layout.width,
        };
        let half = [layout.quad_width * 0.5, layout.quad_height * 0.5];
        let q = QuadInstance::new([x0 + half[0], y + half[1]], half, IDENTITY, 1.0)
            .kind(QuadKind::Mask)
            .color(fa(st.color))
            .uv([0.0, 0.0, layout.uv_max[0], layout.uv_max[1]]);
        self.canvas.push(z, BlendKind::Normal, id, q);
        (layout.width, layout.height)
    }

    /// Ícone (um caractere da fonte de ícones) centrado em `(cx, cy)`.
    pub fn icon(&mut self, z: u32, slot: &str, glyph: char, size: f32, color: [f32; 4], cx: f32, cy: f32) {
        let mut buf = [0u8; 4];
        let s = glyph.encode_utf8(&mut buf);
        let st = Txt::icon(size, color).align(Align::Center);
        // A caixa da fonte de ícones é quadrada: centraliza na vertical pelo tamanho.
        self.text(z, slot, s, st, cx, cy - size * 0.5);
    }

    /// Rótulo de seção do canvas ("cap"): 12px, 600, maiúsculas, espaçado, cinza.
    pub fn cap(&mut self, z: u32, slot: &str, text: &str, x: f32, y: f32) -> f32 {
        let st = Txt::new(12.0 * self.s, 600, TEXT2);
        self.text_spaced(z, slot, &text.to_uppercase(), st, 0.14, x, y).0
    }

    /// Botão-pílula: fundo branco quando `on` (texto preto), vidro quando não.
    #[allow(clippy::too_many_arguments)]
    pub fn pill(&mut self, z: u32, slot: &str, label: &str, glyph: Option<char>, r: Rect, on: bool, focus: bool, size: f32) {
        let s = self.s;
        self.last = Some(r);
        let radius = r.h.min(56.0 * s) * 0.5;
        let t = super::fx::on(("pill", slot), on);
        if t < 1.0 {
            self.glass(z, r, radius);
        }
        if t > 0.0 {
            self.rect(z, r, radius, white(t));
        }
        if focus {
            self.focus_ring(z + 1, r, radius);
        }
        let fg = super::fx::mix(TEXT, BLACK, t);
        let st = Txt::new(size, 600, fg);
        // Mede para centralizar ícone + texto juntos.
        let icon_w = if glyph.is_some() { size * 1.1 + 8.0 * s } else { 0.0 };
        let (tw, th) = self.measure(slot, label, st);
        let x0 = r.x + (r.w - tw - icon_w) * 0.5;
        let ty = r.y + (r.h - th) * 0.5;
        if let Some(g) = glyph {
            let islot = format!("{slot}.i");
            self.icon(z + 2, &islot, g, size * 1.1, fg, x0 + size * 0.55, r.y + r.h * 0.5);
        }
        self.text(z + 2, slot, label, st, x0 + icon_w, ty);
    }

    /// Anel de foco branco (3px) em volta de `r`, com fade ao trocar de botão.
    pub fn focus_ring(&mut self, z: u32, r: Rect, radius: f32) {
        let s = self.s;
        let g = 4.0 * s;
        self.fade_ring(z, Rect::new(r.x - g, r.y - g, r.w + 2.0 * g, r.h + 2.0 * g), radius + g, 3.0 * s, 0.0);
    }

    /// Como `focus_ring`, com um enchimento branco leve (`fill` = opacidade) que acende junto.
    pub fn focus_ring_fill(&mut self, z: u32, r: Rect, radius: f32, fill: f32) {
        let s = self.s;
        let g = 4.0 * s;
        self.fade_ring(z, Rect::new(r.x - g, r.y - g, r.w + 2.0 * g, r.h + 2.0 * g), radius + g, 3.0 * s, fill);
    }

    /// Registra um anel `rr` (já com a folga) pedido neste quadro; o desenho sai em `ring_end`.
    pub fn fade_ring(&mut self, z: u32, rr: Rect, radius: f32, bw: f32, fill: f32) {
        super::fx::mark_focus(rr);
        let fade = fade();
        let ch = RING_CH.with(|c| c.get());
        RINGS.with(|c| {
            let set = &mut c.borrow_mut()[ch];
            let mut best: Option<usize> = None;
            let mut bo = 0.5;
            for (i, g) in set.rings.iter().enumerate() {
                if g.want {
                    continue;
                }
                let o = overlap(g.r, rr);
                if o > bo {
                    bo = o;
                    best = Some(i);
                }
            }
            let ring = Ring { r: rr, radius, bw, fill, z, fade, a: 0.0, want: true };
            match best {
                Some(i) => {
                    let a = set.rings[i].a;
                    set.rings[i] = Ring { a, ..ring };
                }
                None => set.rings.push(ring),
            }
        });
    }

    /// Anda o fade dos anéis do canal atual e os desenha. `true` = ainda animando (pede outro quadro).
    pub fn ring_end(&mut self) -> bool {
        let ch = RING_CH.with(|c| c.get());
        let (list, busy) = RINGS.with(|c| {
            let set = &mut c.borrow_mut()[ch];
            let now = std::time::Instant::now();
            let dt = match set.last {
                Some(t) if set.busy => now.duration_since(t).as_secs_f32().clamp(0.001, 0.05),
                _ => 1.0 / 60.0,
            };
            set.last = Some(now);
            let step = dt / RING_SECS;
            let mut busy = false;
            for g in &mut set.rings {
                if g.want {
                    if g.a < 1.0 {
                        g.a = (g.a + step).min(1.0);
                        busy |= g.a < 1.0;
                    }
                } else {
                    g.a = (g.a - step).max(0.0);
                    busy |= g.a > 0.0;
                }
            }
            set.rings.retain(|g| g.want || g.a > 0.0);
            set.busy = busy;
            let list: Vec<(u32, Rect, f32, f32, f32, f32)> =
                set.rings.iter().map(|g| (g.z, g.r, g.radius, g.bw, g.fill, g.fade * g.a * g.a * (3.0 - 2.0 * g.a))).collect();
            (list, busy)
        });
        for (z, rr, radius, bw, fill, a) in list {
            if a <= 0.002 {
                continue;
            }
            let c = if fill > 0.0 { white(fill * a) } else { [0.0; 4] };
            let q = Self::quad(rr).radius(radius).color(c).border(bw, white(a));
            self.canvas.push(z, BlendKind::Normal, TextureId::WHITE, q);
        }
        busy | PAGE_BUSY.swap(false, std::sync::atomic::Ordering::Relaxed) | super::fx::busy(ch)
    }

    /// Interruptor do canvas: trilho 60×32, bolinha 24.
    #[track_caller]
    pub fn switch(&mut self, z: u32, x: f32, y: f32, on: bool, focus: bool) -> Rect {
        let s = self.s;
        let r = Rect::new(x, y, 60.0 * s, 32.0 * s);
        self.last = Some(Rect::new(x - 12.0 * s, y - 8.0 * s, 84.0 * s, 48.0 * s));
        let t = super::fx::on(("switch", std::panic::Location::caller().line(), x as i32, y as i32), on);
        self.rect(z, r, 16.0 * s, super::fx::mix(white(0.18), white(1.0), t));
        let k = Rect::new(x + 4.0 * s + 28.0 * s * t, y + 4.0 * s, 24.0 * s, 24.0 * s);
        self.rect(z + 1, k, 12.0 * s, super::fx::mix(white(1.0), BLACK, t));
        if focus {
            self.focus_ring(z + 2, r, 16.0 * s);
        }
        r
    }

    /// Barra de volume/brilho: trilho fino com preenchimento branco e bolinha.
    pub fn slider(&mut self, z: u32, r: Rect, value: f32, focus: bool) {
        let s = self.s;
        let v = value.clamp(0.0, 1.0);
        self.last = Some(r);
        let track = Rect::new(r.x, r.y + r.h * 0.5 - 3.0 * s, r.w, 6.0 * s);
        self.rect(z, track, 3.0 * s, white(0.18));
        self.rect(z + 1, Rect::new(track.x, track.y, track.w * v, track.h), 3.0 * s, white(1.0));
        let kr = if focus { 11.0 } else { 9.0 } * s;
        let k = Rect::new(r.x + r.w * v - kr, r.y + r.h * 0.5 - kr, kr * 2.0, kr * 2.0);
        self.rect(z + 2, k, kr, white(1.0));
        if focus {
            self.focus_ring(z + 3, Rect::new(r.x - 8.0 * s, r.y - 4.0 * s, r.w + 16.0 * s, r.h + 8.0 * s), 12.0 * s);
        }
    }
}

/// Encurta `s` para no máximo `n` caracteres (com reticências).
pub fn ellipsize(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(n.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}
