//! Desenho das telas novas (menu de adicionar, busca, edição, sobreposição): o pincel da Nivra em
//! px mais os controles da interface (botões, interruptores, anéis de foco).
//!
//! Cores em RGBA com alpha **direto** (use [`rgba`], [`white`], [`gray`]). Tamanhos já em px
//! físicos: quem chama multiplica pela escala (`p.s`).

use std::ops::{Deref, DerefMut};
use std::path::Path;
use std::sync::OnceLock;

use nivra::text::{TextAlignment, TextLayout};
use nivra::compositor::{GradientKind, TextureId};
use nivra::{Font, GlassLook};
pub use nivra::Rect;

pub const FONT: &str = "Inter";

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
/// Aviso de que algo não deu certo, no escuro e sobre o branco.
pub const WARN: [f32; 4] = [1.0, 0.72, 0.30, 1.0];
pub const WARN_ON_WHITE: [f32; 4] = [0.55, 0.30, 0.0, 1.0];

/// Fonte de ícones do Windows 11 (cai para a do Windows 10).
pub fn icon_font() -> &'static str {
    static F: OnceLock<&'static str> = OnceLock::new();
    F.get_or_init(|| {
        if nivra::system_fonts::resolve_font_files("Segoe Fluent Icons").is_empty() {
            "Segoe MDL2 Assets"
        } else {
            "Segoe Fluent Icons"
        }
    })
}

/// Códigos dos ícones (mesmos nas duas fontes).
pub mod ic {
    pub const PLAY: char = '\u{E768}';
    pub const CAMERA: char = '\u{E722}';
    pub const CLIP: char = '\u{E714}';
    pub const RECORD: char = '\u{E7C8}';
    pub const GAME: char = '\u{E7FC}';
    pub const SPEED: char = '\u{EC4A}';
    pub const PAD: char = '\u{E967}';
    pub const SETTINGS: char = '\u{E713}';
    pub const VOLUME: char = '\u{E767}';
    pub const SEARCH: char = '\u{E721}';
    pub const KEYBOARD: char = '\u{E765}';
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
    /// Transmitir para outro aparelho.
    pub const CAST: char = '\u{EC15}';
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
    fn font(&self, spacing_em: f32) -> Font {
        Font::new(if self.icon { icon_font() } else { FONT }, self.size, self.weight).caps(spacing_em)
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

/// O `arrow_shade` para quem desenha direto com o pincel da Nivra.
pub fn arrow_shade(p: &mut nivra::Painter<'_>, z: u32, button: Rect, radius: f32, zone: Rect, k: f32) {
    if k <= 0.0 {
        return;
    }
    let s = p.k;
    let q = p
        .shape(zone)
        .color([0.0; 4])
        .gradient(GradientKind::Linear, [0.0, 0.0, 0.0, ARROW_SHADE * k], [1.0, 0.0])
        .clip([(button.x + button.w * 0.5) * s, (button.y + button.h * 0.5) * s], [button.w * 0.5 * s, button.h * 0.5 * s], radius * s);
    p.push(z, TextureId::WHITE, q);
}

/// Opacidade do escurecido na borda.
pub const ARROW_SHADE: f32 = 0.5;

pub struct Painter<'a> {
    pen: nivra::Painter<'a>,
    /// Escala de DPI (1 = 96 DPI).
    pub s: f32,
    /// Áreas clicáveis do quadro: (z, retângulo, id). Vale a de maior z sob o ponteiro.
    pub hot: Vec<(u32, Rect, u32)>,
    /// Retângulo do último botão, interruptor ou slider desenhado (a sobreposição o liga ao clique).
    pub last: Option<Rect>,
    /// Sem vidro (fundo preto): opacidade fixa dos cartões, para aparecerem.
    pub flat_tint: Option<f32>,
    /// Desenhando dentro de um cartão que já é vidro claro: os botões só clareiam, sem outro vidro.
    pub on_glass: bool,
    /// Fundo desfocado do tamanho do alvo: os painéis recortam dele (sobreposição e teclado).
    pub frost: Option<nivra::compositor::TextureId>,
}

impl<'a> Deref for Painter<'a> {
    type Target = nivra::Painter<'a>;
    fn deref(&self) -> &Self::Target {
        &self.pen
    }
}

impl DerefMut for Painter<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.pen
    }
}

/// Id de "voltar / fechar" comum a todas as telas.
pub const HOT_BACK: u32 = 1;
/// Anel de foco do botão de fechar (as telas cheias ligam antes de desenhar).
pub static CLOSE_FOCUS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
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

impl<'a> Painter<'a> {
    /// `s` = escala da interface (1 = 96 DPI). Sem `backdrop` no pincel, os painéis saem sem vidro.
    pub fn new(pen: nivra::Painter<'a>, s: f32) -> Self {
        Self { pen, s, hot: Vec::new(), last: None, flat_tint: None, on_glass: false, frost: None }
    }
}

impl Painter<'_> {
    pub fn w(&self) -> f32 {
        self.viewport.0 as f32
    }
    pub fn h(&self) -> f32 {
        self.viewport.1 as f32
    }

    /// Marca `r` como clicável com o id da tela.
    pub fn hot(&mut self, z: u32, r: Rect, id: u32) {
        self.hot.push((z, r, id));
    }

    /// Linha com o foco do teclado/controle sem anel (o branco cheio é o foco).
    pub fn mark(&mut self, r: Rect) {
        super::fx::mark_focus(r);
    }

    fn full(&self) -> Rect {
        Rect::new(0.0, 0.0, self.w(), self.h())
    }

    /// Desfoque de verdade sobre toda a tela, sem clarear nem escurecer (troca de estilo).
    pub fn blur_wash(&mut self, z: u32, k: f32) {
        let look = GlassLook { blur: 40.0 * self.s * k.clamp(0.0, 1.0), ..GlassLook::default() };
        let full = self.full();
        self.glass_plate(z, full, 0.0, look);
    }

    /// Cortina atrás de uma tela: o hub desfocado de verdade (Kawase) e escurecido, em vez de um
    /// preto chapado. Sem vidro disponível (sobreposição), cai para o preto translúcido.
    pub fn scrim(&mut self, z: u32, k: f32, dark: f32) {
        // O fundo do hub é escurecido pela vinheta: levanta o brilho para o blur aparecer.
        let look = GlassLook { blur: 22.0 * self.s * k.clamp(0.0, 1.0), saturation: 1.25, brightness: 1.8, ..GlassLook::default() };
        let full = self.full();
        let dark = if self.glass_plate(z, full, 0.0, look) { dark * 0.62 } else { dark };
        self.rect(z, full, 0.0, [0.0, 0.0, 0.0, dark * k]);
    }

    /// Vidro da Home PC: o que está atrás bem desfocado, com um véu leve. `k` = quanto já entrou.
    pub fn frosted(&mut self, z: u32, r: Rect, radius: f32, blur: f32, dark: f32, k: f32) {
        let look = GlassLook { blur: blur * k, saturation: 1.0 + 0.5 * k, opacity: (k * 4.0).min(1.0), ..GlassLook::default() };
        let dark = if self.glass_plate(z, r, radius, look) { dark } else { 0.9 };
        self.rect(z, r, radius, [0.02, 0.02, 0.035, dark]);
    }

    /// Botão redondo "fechar" (X) no canto, clicável como Voltar.
    pub fn close_button(&mut self, z: u32, r: Rect, glyph: char) {
        let s = self.s;
        self.glass(z, r, r.h * 0.5);
        let focus = CLOSE_FOCUS.load(std::sync::atomic::Ordering::Relaxed);
        if focus {
            super::fx::mark_focus(r);
        }
        let t = super::fx::on("ui.close.f", focus);
        if t > 0.0 {
            self.rect(z + 1, r, r.h * 0.5, white(t));
        }
        self.icon(z + 2, "ui.close", glyph, 20.0 * s, super::fx::mix(TEXT, BLACK, t), r.x + r.w * 0.5, r.y + r.h * 0.5);
        self.hot(z + 3, r, HOT_BACK);
    }

    /// Painel de vidro do canvas: rgba(28,28,34,.42) com borda branca a 14%. Sobre o fundo
    /// desfocado da sobreposição ele lê como vidro; no hub, como cartão escuro.
    pub fn glass(&mut self, z: u32, r: Rect, radius: f32) {
        if self.on_glass {
            let line = self.s;
            return self.panel(z, r, radius, white(0.1), line, white(0.14));
        }
        let a = self.flat_tint.unwrap_or(0.66);
        self.glass_alpha(z, r, radius, a);
    }

    pub fn glass_alpha(&mut self, z: u32, r: Rect, radius: f32, alpha: f32) {
        if self.opacity < 0.02 {
            return;
        }
        // Só blur, saturação 1,5 e o recorte arredondado: sem refração, brilho ou borda especular
        // (nada de "luz de canto" imitando vidro).
        let look = GlassLook { blur: PANEL_BLUR * self.s * self.opacity, saturation: 1.5, opacity: self.opacity, ..GlassLook::default() };
        self.glass_plate(z, r, radius, look);
        // Sobreposição: o recorte do fundo ao vivo, desfocado forte, faz o vidro; o véu escurece de leve.
        let alpha = match self.frost {
            Some(id) => {
                let (w, h) = (self.w().max(1.0), self.h().max(1.0));
                let uv = [r.x / w, r.y / h, (r.x + r.w) / w, (r.y + r.h) / h];
                self.texture(z, id, r, uv, radius, [1.0; 4]);
                alpha * 0.55
            }
            None => alpha,
        };
        let fill = rgba(14.0 / 255.0, 14.0 / 255.0, 18.0 / 255.0, alpha);
        let line = self.s;
        self.panel(z, r, radius, fill, line, white(0.14));
    }

    /// Imagem do disco cortada ao centro para cobrir `r`. `false` enquanto decodifica ou se falhou.
    pub fn image_cover(&mut self, z: u32, path: &Path, r: Rect, radius: f32, dim: f32) -> bool {
        self.pen.image_cover(z, path, r, radius, [dim, dim, dim, 1.0])
    }

    /// Imagem inteira dentro de `r`, sem cortar nem esticar (logos).
    pub fn image_contain(&mut self, z: u32, path: &Path, r: Rect, dim: f32) -> bool {
        self.pen.image_contain(z, path, r, [0.5, 0.5], [dim, dim, dim, 1.0]).is_some()
    }

    fn layout_txt(&mut self, slot: &str, text: &str, st: Txt, spacing_em: f32) -> TextLayout {
        self.pen.layout(slot, text, st.font(spacing_em), st.max_w, TextAlignment::Start)
    }

    /// Tamanho (largura, altura) que o texto terá, sem desenhar.
    pub fn measure(&mut self, slot: &str, text: &str, st: Txt) -> (f32, f32) {
        let l = self.layout_txt(slot, text, st, 0.0);
        (l.width, l.height)
    }

    /// Texto com o canto superior esquerdo (ou direito / centro, conforme `align`) em `(x, y)`.
    /// Devolve (largura, altura) da caixa do texto.
    pub fn text(&mut self, z: u32, slot: &str, text: &str, st: Txt, x: f32, y: f32) -> (f32, f32) {
        self.text_spaced(z, slot, text, st, 0.0, x, y)
    }

    /// Como `text`, com espaçamento entre letras (em).
    pub fn text_spaced(&mut self, z: u32, slot: &str, text: &str, st: Txt, spacing_em: f32, x: f32, y: f32) -> (f32, f32) {
        let layout = self.layout_txt(slot, text, st, spacing_em);
        if layout.empty {
            return (layout.width, layout.height);
        }
        let x0 = match st.align {
            Align::Start => x,
            Align::Center => x - layout.width * 0.5,
            Align::End => x - layout.width,
        };
        let [dx, dy] = super::ink::shift(st.font(spacing_em), text, &layout, 1.0, matches!(st.align, Align::Center));
        let center = [x0 + dx + layout.quad_width * 0.5, y + dy + layout.quad_height * 0.5];
        self.text_quad(z, slot, &layout, center, nivra::geom::IDENTITY, st.color);
        (layout.width, layout.height)
    }

    /// Texto numa linha com o meio da altura em `cy`: rótulo de botão, campo ou selo.
    pub fn mid(&mut self, z: u32, slot: &str, text: &str, st: Txt, x: f32, cy: f32) -> (f32, f32) {
        let h = self.measure(slot, text, st).1;
        self.text(z, slot, text, st, x, cy - h * 0.5)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text_ellipsis(&mut self, z: u32, slot: &str, text: &str, font: Font, max_w: f32, pos: [f32; 2], color: [f32; 4]) -> (f32, f32) {
        super::ink::ellipsis(&mut self.pen, z, slot, text, font, max_w, pos, color)
    }

    /// Ícone (um caractere da fonte de ícones) centrado em `(cx, cy)`.
    pub fn icon(&mut self, z: u32, slot: &str, glyph: char, size: f32, color: [f32; 4], cx: f32, cy: f32) {
        let mut buf = [0u8; 4];
        let s = glyph.encode_utf8(&mut buf);
        self.mid(z, slot, s, Txt::icon(size, color).align(Align::Center), cx, cy);
    }

    /// Rótulo de seção do canvas ("cap"): 12px, 600, maiúsculas, espaçado, cinza.
    pub fn cap(&mut self, z: u32, slot: &str, text: &str, x: f32, y: f32) -> f32 {
        let st = Txt::new(12.0 * self.s, 600, TEXT2);
        self.text_spaced(z, slot, &text.to_uppercase(), st, 0.14, x, y).0
    }

    /// Botão de apertar: fica branco (texto preto) com o foco. Um que já é branco (`on`)
    /// cresce um pouco, como o `pressAndFocusScale` do Android.
    pub fn pill(&mut self, z: u32, slot: &str, label: &str, glyph: Option<char>, r: Rect, on: bool, focus: bool, size: f32) {
        self.pill_focus(z, slot, label, glyph, r, on, focus, size, false);
    }

    /// `pill` cujo rótulo muda (o estado de um rádio): o texto novo entra e o antigo sai. Devolve o
    /// retângulo desenhado, já crescido pelo foco.
    #[allow(clippy::too_many_arguments)]
    pub fn pill_live(&mut self, z: u32, slot: &str, label: &str, glyph: Option<char>, r: Rect, on: bool, focus: bool, size: f32) -> Rect {
        self.pill_focus(z, slot, label, glyph, r, on, focus, size, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn pill_focus(&mut self, z: u32, slot: &str, label: &str, glyph: Option<char>, r: Rect, on: bool, focus: bool, size: f32, live: bool) -> Rect {
        self.last = Some(r);
        if focus {
            super::fx::mark_focus(r);
        }
        let g = super::fx::on(("pill.g", slot), on && focus);
        let grown = Rect::new(r.x - r.w * 0.025 * g, r.y - r.h * 0.025 * g, r.w * (1.0 + 0.05 * g), r.h * (1.0 + 0.05 * g));
        self.pill_body(z, slot, label, glyph, grown, on || focus, size, live);
        grown
    }

    /// Escurecido da seta de um botão dividido: forte na borda direita de `button`, sumindo até o
    /// começo de `zone`, recortado nos cantos do botão. `k` = quanto a seta está acesa.
    pub fn arrow_shade(&mut self, z: u32, button: Rect, radius: f32, zone: Rect, k: f32) {
        arrow_shade(self, z, button, radius, zone, k);
    }

    /// Opção de um grupo (seletor): branca quando escolhida, anel no foco.
    pub fn choice(&mut self, z: u32, slot: &str, label: &str, glyph: Option<char>, r: Rect, on: bool, focus: bool, size: f32) {
        self.last = Some(r);
        self.pill_body(z, slot, label, glyph, r, on, size, false);
        if focus {
            self.focus_ring(z + 1, r, r.h.min(56.0 * self.s) * 0.5);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pill_body(&mut self, z: u32, slot: &str, label: &str, glyph: Option<char>, r: Rect, on: bool, size: f32, live: bool) {
        let s = self.s;
        let radius = r.h.min(56.0 * s) * 0.5;
        let t = super::fx::on(("pill", slot), on);
        if t < 1.0 {
            self.glass(z, r, radius);
        }
        if t > 0.0 {
            self.rect(z, r, radius, white(t));
        }
        let fg = super::fx::mix(TEXT, BLACK, t);
        let st = Txt::new(size, 600, fg);
        // Mede para centralizar ícone + texto juntos.
        // Só o ícone: sem o respiro do texto, para ficar no centro.
        let pad = if label.is_empty() { 0.0 } else { 8.0 * s };
        let icon_w = if glyph.is_some() { size * 1.1 + pad } else { 0.0 };
        let parts = if live { super::fx::text(("pill.t", slot), label) } else { Vec::new() };
        let (tw, th) = self.measure(slot, label, st);
        let x0 = r.x + (r.w - tw - icon_w) * 0.5;
        let ty = r.y + (r.h - th) * 0.5;
        if let Some(g) = glyph {
            let islot = format!("{slot}.i");
            self.icon(z + 2, &islot, g, size * 1.1, fg, x0 + size * 0.55, r.y + r.h * 0.5);
        }
        if !live {
            self.text(z + 2, slot, label, st, x0 + icon_w, ty);
            return;
        }
        for part in parts {
            let side = format!("{slot}.{}", part.side);
            let st = Txt::new(size, 600, [fg[0], fg[1], fg[2], fg[3] * part.a]);
            let w = self.measure(&side, &part.id, st).0;
            self.text(z + 2, &side, &part.id, st, r.x + (r.w - w - icon_w) * 0.5 + icon_w, ty);
        }
    }

    /// Anel de foco branco (3px) em volta de `r`, com fade ao trocar de botão.
    pub fn focus_ring(&mut self, z: u32, r: Rect, radius: f32) {
        let s = self.s;
        let g = 4.0 * s;
        self.fade_ring(z, Rect::new(r.x - g, r.y - g, r.w + 2.0 * g, r.h + 2.0 * g), radius + g, 3.0 * s, 0.0);
    }

    /// Registra um anel `rr` (já com a folga) pedido neste quadro; o desenho sai em `ring_end`.
    pub fn fade_ring(&mut self, z: u32, rr: Rect, radius: f32, bw: f32, fill: f32) {
        super::fx::mark_focus(rr);
        let fade = self.opacity;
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
        // Cada anel já guardou a opacidade da tela em que foi pedido.
        let opacity = std::mem::replace(&mut self.opacity, 1.0);
        for (z, rr, radius, bw, fill, a) in list {
            if a <= 0.002 {
                continue;
            }
            let c = if fill > 0.0 { white(fill * a) } else { [0.0; 4] };
            self.panel(z, rr, radius, c, bw, white(a));
        }
        self.opacity = opacity;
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
        // O `ValueSlider` do Android, como no painel rápido: barra grossa que enche até o dedo.
        let s = self.s;
        self.last = Some(r);
        let end = r.h + (r.w - r.h) * value.clamp(0.0, 1.0);
        self.rect(z, r, r.h * 0.5, white(0.12));
        self.rect(z + 1, Rect::new(r.x, r.y, end, r.h), r.h * 0.5, white(1.0));
        let (gw, gh) = (3.0 * s, r.h * 0.36);
        self.rect(z + 2, Rect::new(r.x + end - r.h * 0.5 - gw * 0.5, r.y + (r.h - gh) * 0.5, gw, gh), gw * 0.5, [0.0, 0.0, 0.0, 0.55]);
        if focus {
            self.focus_ring(z + 3, r, r.h * 0.5);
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
