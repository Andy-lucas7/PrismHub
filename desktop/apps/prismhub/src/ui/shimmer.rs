//! Carregando, como no Android (`PrismShimmer.kt`): o reflexo de vidro que atravessa o que ainda não
//! chegou, os blocos vazios com ele por cima e os brilhos do PrismHub que respiram enquanto trabalha.
//! Só pede quadros enquanto algo está mesmo carregando na tela.

use std::cell::RefCell;
use std::sync::OnceLock;
use std::time::Instant;

use nivra::compositor::{QuadInstance, QuadKind, TextureId};
use nivra::geom::basis;
use nivra::text::TextAlignment;
use nivra::{Font, Painter, Rect};

use super::fx;

/// Uma passada: 250 ms parado à esquerda e 1400 ms atravessando.
const WAIT: f32 = 0.25;
const SWEEP: f32 = 1.4;
const SPARKLE: f32 = 1.3;

thread_local! {
    /// Jogos com a capa sendo baixada agora.
    static FETCHING: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub fn set_fetching(ids: Vec<String>) {
    FETCHING.set(ids);
}

pub fn is_fetching(id: &str) -> bool {
    FETCHING.with_borrow(|f| f.iter().any(|x| x == id))
}

/// Relógio comum: tudo o que carrega na tela brilha junto.
fn clock() -> f32 {
    static T0: OnceLock<Instant> = OnceLock::new();
    // Volta a zero a cada 11 min para o `f32` não perder a fração do segundo.
    (T0.get_or_init(Instant::now).elapsed().as_secs_f64() % ((WAIT + SWEEP) as f64 * 400.0)) as f32
}

/// Onde está o reflexo (0 a 1), pedindo o próximo quadro. Com "reduzir movimento", parado no meio.
fn sweep() -> f32 {
    if fx::still() {
        return 0.5;
    }
    fx::mark_busy();
    ((clock() % (WAIT + SWEEP) - WAIT) / SWEEP).max(0.0)
}

fn white(a: f32) -> [f32; 4] {
    [1.0, 1.0, 1.0, a]
}

/// O reflexo por cima de `r`.
pub fn over(p: &mut Painter<'_>, z: u32, r: Rect, radius: f32, highlight: f32) {
    p.sheen(z, r, radius, sweep(), white(highlight));
}

/// Bloco vazio de algo que ainda não chegou.
pub fn skeleton(p: &mut Painter<'_>, z: u32, r: Rect, radius: f32) {
    p.rect(z, r, radius, white(0x14 as f32 / 255.0));
    over(p, z, r, radius, 0x24 as f32 / 255.0);
}

/// Os brilhos, de lado `size` px, com o centro em `c` na base `xf`: a estrela respira e gira um pouco
/// e duas centelhas piscam em volta, fora de fase.
pub fn sparkles_xf(p: &mut Painter<'_>, z: u32, c: [f32; 2], xf: [f32; 4], size: f32, tint: [f32; 4]) {
    let Some(&(icon, glint)) = super::star::SPARKLES.get() else { return };
    let quad = |c: [f32; 2], half: f32, m: [f32; 4], color: [f32; 4]| QuadInstance::new(c, [half, half], m, 1.0).kind(QuadKind::Texture).color(color);
    if fx::still() {
        p.push(z, icon, quad(c, size * 0.5, xf, tint));
        return;
    }
    fx::mark_busy();
    let phase = clock() / SPARKLE;
    let wave = (phase.fract() * std::f32::consts::TAU).sin();
    let turn = basis(1.0 + 0.12 * wave, 1.0 + 0.12 * wave, (10.0 * wave).to_radians());
    let m = [
        xf[0] * turn[0] + xf[2] * turn[1],
        xf[1] * turn[0] + xf[3] * turn[1],
        xf[0] * turn[2] + xf[2] * turn[3],
        xf[1] * turn[2] + xf[3] * turn[3],
    ];
    p.push(z, icon, quad(c, size * 0.5, m, tint));
    let side = size * 1.5;
    for (x, y, late) in [(0.86, 0.16, 0.0), (0.12, 0.84, 0.5)] {
        let k = ((phase + late).fract() * std::f32::consts::PI).sin();
        let r = side * 0.11 * k * k;
        if r >= 0.5 {
            let d = [(x - 0.5) * side, (y - 0.5) * side];
            let at = [c[0] + xf[0] * d[0] + xf[2] * d[1], c[1] + xf[1] * d[0] + xf[3] * d[1]];
            p.push(z, glint, quad(at, r * 2.0, xf, [tint[0], tint[1], tint[2], tint[3] * (0.35 + 0.65 * k)]));
        }
    }
}

pub fn sparkles(p: &mut Painter<'_>, z: u32, c: [f32; 2], size: f32, tint: [f32; 4]) {
    sparkles_xf(p, z, c, basis(1.0, 1.0, 0.0), size, tint);
}

/// Um card da biblioteca no plano em que ele está desenhado.
pub struct Card {
    pub center: [f32; 2],
    pub half: [f32; 2],
    pub xf: [f32; 4],
    pub radius: f32,
    pub opacity: f32,
    /// Px por unidade do canvas.
    pub u: f32,
    /// Card pequeno: só os brilhos, sem o texto.
    pub compact: bool,
}

/// "Buscando capa" sobre o card: a arte escurece, o reflexo passa e a etiqueta mostra os brilhos.
pub fn cover(p: &mut Painter<'_>, z: u32, slot: &str, card: &Card) {
    let Card { center, half, xf, radius, opacity: op, u, compact } = *card;
    p.rect_xf(z, center, half, xf, radius, [0.0, 0.0, 0.0, 0x59 as f32 / 255.0 * op]);
    p.sheen_xf(z, center, half, xf, radius, sweep(), white(0x3d as f32 / 255.0 * op));
    // Medidas da etiqueta do Android (dp), na proporção dos cards daqui.
    let k = u * if compact { 1.0 } else { 1.4 };
    let icon = k * if compact { 12.0 } else { 14.0 } * 1.5;
    let font = Font::new("Inter", 10.0 * k, 500);
    let text = (!compact).then(|| p.layout(slot, "Buscando capa", font, 0.0, TextAlignment::Start));
    let w = icon + 20.0 * k + text.as_ref().map_or(0.0, |t| 6.0 * k + t.width);
    let h = icon + 10.0 * k;
    let at = |x: f32, y: f32| [center[0] + xf[0] * x + xf[2] * y, center[1] + xf[1] * x + xf[3] * y];
    let y = -half[1] + k * if compact { 8.0 } else { 12.0 } + h * 0.5;
    let pill = QuadInstance::new(at(0.0, y), [w * 0.5, h * 0.5], xf, 1.0).radius(h * 0.5).color([0.0, 0.0, 0.0, 0.7 * op]).border(k, white(0.35 * op));
    p.push(z, TextureId::WHITE, pill);
    let left = -w * 0.5 + 10.0 * k;
    sparkles_xf(p, z, at(left + icon * 0.5, y), xf, icon / 1.5, white(op));
    if let Some(t) = text {
        let x = left + icon + 6.0 * k + t.quad_width * 0.5;
        p.text_xf(z, slot, "Buscando capa", font, 0.0, at(x, y + (t.quad_height - t.height) * 0.5), xf, [op; 4]);
    }
}
