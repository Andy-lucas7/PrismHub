//! O easter egg das cartas: o analógico esquerdo inclina a carta em foco e, num toque seco para
//! cima ou para baixo, vira para um verso holográfico de carta colecionável. O verso (textura, logo
//! e gato) só é pedido quando a carta começa a virar.

use std::f32::consts::PI;

use nivra::compositor::{GradientKind, QuadInstance, QuadKind};
use nivra::Need;
use prism_library::Game;
use prism_ui::motion::Spring;

use super::paint::{Painter, IDENTITY};
use super::{cover_art, is_image};

/// Inclinação máxima (rad) com o analógico no fim do curso.
const TILT: f32 = 0.22;
const BLINK_SECS: f32 = 0.28;

/// Giro e inclinação da carta em foco.
pub(super) struct CardMotion {
    /// Em meias-voltas: par = frente, ímpar = verso. Negativo = virou para cima.
    turn: Spring,
    /// Jogo (posição na fileira) que está girando.
    k: usize,
    dir: f32,
    tilt: [Spring; 2],
    /// O gato ainda não piscou nesta virada.
    wink: bool,
    blink: Option<f32>,
}

impl Default for CardMotion {
    fn default() -> Self {
        Self {
            turn: Spring::expand(0.0),
            k: 0,
            dir: 1.0,
            tilt: [Spring::tactile(0.0), Spring::tactile(0.0)],
            wink: false,
            blink: None,
        }
    }
}

fn odd(v: f32) -> bool {
    (v.round() as i32).rem_euclid(2) == 1
}

impl CardMotion {
    /// Vira a carta `k` meia-volta: `dir` -1 = para cima, 1 = para baixo.
    pub fn flick(&mut self, dir: f32, k: usize) {
        if k != self.k {
            self.turn.snap(0.0);
            self.k = k;
        }
        self.dir = dir;
        self.turn.set_target(self.turn.target + dir);
        self.wink = odd(self.turn.target);
        self.blink = None;
    }

    /// Há uma carta virada (ou indo virar)?
    pub fn turned(&self) -> bool {
        odd(self.turn.target)
    }

    /// Volta a frente, pelo mesmo caminho.
    pub fn unturn(&mut self) {
        if self.turned() {
            self.turn.set_target(self.turn.target - self.dir);
            self.wink = false;
        }
    }

    pub fn reset(&mut self) {
        self.turn.snap(0.0);
        self.wink = false;
        self.blink = None;
    }

    /// Analógico em -1..1 (y para baixo).
    pub fn lean(&mut self, x: f32, y: f32) {
        self.tilt[0].set_target(x.clamp(-1.0, 1.0));
        self.tilt[1].set_target(y.clamp(-1.0, 1.0));
    }

    /// O jogo em foco é `focus`: a carta que ficou para trás desvira. `true` = ainda animando.
    pub fn step(&mut self, dt: f32, reduced: bool, focus: usize) -> bool {
        if self.k != focus {
            self.unturn();
        }
        let mut moving = false;
        for s in std::iter::once(&mut self.turn).chain(&mut self.tilt) {
            if reduced {
                s.snap(s.target);
            } else {
                moving |= s.step(dt);
            }
        }
        if self.wink && (self.turn.target - self.turn.value).abs() < 0.03 {
            self.wink = false;
            self.blink = (!reduced).then_some(0.0);
        }
        if let Some(t) = &mut self.blink {
            *t += dt.min(0.05);
            if *t >= BLINK_SECS {
                self.blink = None;
            }
            moving = true;
        }
        if !moving && !self.turned() && self.turn.value != 0.0 {
            self.turn.snap(0.0);
        }
        moving
    }

    /// (guinada, arfagem) a somar na carta em foco, com peso `w` (0..1).
    pub fn tilt(&self, w: f32) -> [f32; 2] {
        [self.tilt[0].value * TILT * w, self.tilt[1].value * TILT * w]
    }

    /// Ângulo do giro (rad) da carta `k`.
    pub fn angle(&self, k: usize) -> f32 {
        if k == self.k {
            self.turn.value * PI
        } else {
            0.0
        }
    }

    /// A carta `k` está girando para mostrar o verso, ou já mostra.
    pub fn wants_back(&self, k: usize) -> bool {
        k == self.k && (self.turned() || self.turn.value.abs() > 0.01)
    }

    /// Olhos do gato: 1 abertos, perto de 0 fechados.
    fn eyes(&self) -> f32 {
        self.blink.map_or(1.0, |t| 1.0 - (PI * t / BLINK_SECS).sin() * 0.95)
    }
}

/// O plano de uma carta girada: a base e a perspectiva com que desenhar o lado que está à vista.
pub(super) struct Plane {
    pub xf: [f32; 4],
    persp: Option<([f32; 2], [f32; 2])>,
    pub back: bool,
}

impl Plane {
    /// `yaw` (positivo afasta a borda direita) e `pitch` (negativo afasta o topo), escala `sc`,
    /// câmera a `cam` px. `None` = de perfil, nada a desenhar.
    pub fn new(center: [f32; 2], sc: f32, yaw: f32, pitch: f32, cam: f32) -> Option<Self> {
        let turns = (pitch / PI).round();
        // O verso é o mesmo plano meia-volta antes: assim o conteúdo dele sai em pé.
        let a = pitch - turns * PI;
        let ((sy, cy), (sa, ca)) = (yaw.sin_cos(), a.sin_cos());
        let b = [cy * sc, 0.0, -sa * sy * sc, ca * sc];
        let k = [sy * sc / cam, sa * cy * sc / cam];
        let det = b[0] * b[3] - b[2] * b[1];
        if det < 0.02 * sc * sc {
            return None;
        }
        let flat = k[0].abs() < 1e-7 && k[1].abs() < 1e-7;
        let kv = [(b[3] * k[0] - b[1] * k[1]) / det, (b[0] * k[1] - b[2] * k[0]) / det];
        Some(Self { xf: b, persp: (!flat).then_some((kv, center)), back: odd(turns) })
    }

    /// Tudo o que for desenhado até `end_card` cai neste plano.
    pub fn begin(&self, p: &mut Painter<'_>) {
        p.persp = self.persp;
    }
}

/// Cores do verso sem logo (o padrão do PrismHub): violeta com borda azul-clara.
const OWN: crate::ui::card_color::Colors = [[0.55, 0.42, 1.0], [0.45, 0.85, 1.0]];

/// Texturas do verso para um jogo: (fundo, brilho) quando as cores já foram calculadas, e a logo.
struct BackArt<'g> {
    sheets: Option<[std::path::PathBuf; 2]>,
    logo: Option<&'g std::path::Path>,
}

/// Número fixo do jogo (FNV-1a), que escolhe o padrão do verso dele.
fn seed(id: &str) -> u32 {
    id.bytes().fold(0x811c_9dc5, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

fn art(g: &Game, size: (f32, f32)) -> BackArt<'_> {
    let logo = g.art.logo.as_deref().filter(|l| is_image(l));
    let colors = match logo {
        Some(l) => crate::ui::card_color::of(cover_art(g).as_deref(), l),
        None => Some(OWN),
    };
    let sheets = colors.map(|colors| {
        // Sem logo, um padrão só (cristais); com logo, o do jogo.
        let seed = logo.map_or(0, |_| seed(g.id.as_str()));
        let look = crate::ui::baked::CardLook { colors, seed, size: ((size.0 * 1.4) as u32, (size.1 * 1.4) as u32) };
        [crate::ui::baked::card_back_path(look), crate::ui::baked::foil_path(look)]
    });
    BackArt { sheets, logo }
}

/// Pede o verso enquanto a frente ainda está à vista, para ele chegar pronto na metade do giro.
pub(super) fn prefetch(p: &mut Painter<'_>, g: &Game, size: (f32, f32), half: [f32; 2]) {
    let a = art(g, size);
    for sheet in a.sheets.iter().flatten() {
        p.image_for(sheet, Need::Full);
    }
    if let Some(l) = a.logo {
        p.image_for(l, Need::Contain(half[0] * 1.5, half[1] * 0.6));
    }
}

/// O verso, no plano já aberto. `size` é o tamanho da carta no canvas; `lean` é quanto ela está
/// inclinada (rad), que arrasta o brilho.
#[allow(clippy::too_many_arguments)]
pub(super) fn back(p: &mut Painter<'_>, z: u32, g: &Game, size: (f32, f32), center: [f32; 2], half: [f32; 2], xf: [f32; 4], radius: f32, op: f32, lean: [f32; 2], motion: &CardMotion) {
    let a = art(g, size);
    let tint = [op, op, op, 1.0];
    p.rect_xf(z, center, half, xf, radius, [0.035 * op, 0.037 * op, 0.055 * op, 1.0]);
    if let Some([base, _]) = &a.sheets {
        p.image_cover_xf(z, base, center, half, xf, radius, tint);
    }
    // Brilho: uma folha maior que a carta, de que se vê uma janela que anda com a inclinação.
    if let Some(img) = a.sheets.as_ref().and_then(|[_, foil]| p.image_for(foil, Need::Full)) {
        let slide = |v: f32| (0.5 + v / TILT * 0.5).clamp(0.0, 1.0) / 3.0;
        let (u, v) = (slide(lean[0]), slide(lean[1]));
        let q = QuadInstance::new(center, half, xf, 1.0).kind(QuadKind::Texture).uv([u, v, u + 2.0 / 3.0, v + 2.0 / 3.0]).radius(radius).color(tint);
        p.push(z, img.id, q);
    }
    // Reflexo de luz que atravessa a carta ao inclinar.
    let glare = [-half[0] * lean[0] / TILT, -half[1] * lean[1] / TILT];
    p.sheen_xf(z, center, half, xf, radius, (0.5 + (glare[0] + glare[1]) / (half[0] + half[1]) * 0.5).clamp(0.0, 1.0), [1.0, 1.0, 1.0, 0.10 * op]);
    match a.logo {
        Some(l) => {
            // A logo com a própria sombra, para se soltar do fundo da mesma cor.
            let size = [half[0] * 0.78, half[1] * 0.3];
            let drop = half[1] * 0.018;
            let below = [center[0] + xf[2] * drop, center[1] + xf[3] * drop];
            p.image_contain_xf(z + 1, l, below, size, xf, [0.0, 0.0, 0.0, 0.6 * op]);
            p.image_contain_xf(z + 1, l, center, size, xf, [op, op, op, op]);
        }
        None => cat(p, z + 1, center, half, xf, op, motion.eyes()),
    }
    p.gradient_xf(z, center, half, xf, radius, GradientKind::Linear, [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.22 * op], [0.0, 1.0]);
}

/// O gato branco do PrismHub deitado no plano da carta.
fn cat(p: &mut Painter<'_>, z: u32, center: [f32; 2], half: [f32; 2], xf: [f32; 4], op: f32, eyes: f32) {
    let Some(assets) = crate::screens::tv::MARK.get() else { return };
    let mut pose = prism_cat::Cat::new(prism_cat::CatMode::Guide).mark_pose(eyes);
    pose.opacity = op;
    let place = prism_cat::CatPlacement::centered([0.0, 0.0], half[0].min(half[1]) * 0.72);
    let [a, b, c, d] = xf;
    assets.draw_to(
        &mut |z, tex, mut q| {
            let [x, y, w, h] = q.center_half;
            q.center_half = [center[0] + a * x + c * y, center[1] + b * x + d * y, w, h];
            let m = if q.basis == [0.0; 4] { IDENTITY } else { q.basis };
            q.basis = [a * m[0] + c * m[1], b * m[0] + d * m[1], a * m[2] + c * m[3], b * m[2] + d * m[3]];
            p.push(z, tex, q);
        },
        // `draw_to` usa z+2 no corpo e z+3 nos olhos.
        z - 1,
        place,
        &pose,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meia_volta_mostra_o_verso_e_a_volta_inteira_a_frente() {
        let at = |pitch| Plane::new([0.0, 0.0], 1.0, 0.0, pitch, 1200.0);
        assert!(!at(0.0).unwrap().back);
        assert!(at(PI / 2.0 - 0.001).is_none(), "de perfil");
        assert!(at(-PI).unwrap().back);
        assert!(at(PI).unwrap().back);
        assert!(!at(2.0 * PI).unwrap().back);
        assert_eq!(at(PI).unwrap().xf, [1.0, 0.0, -0.0, 1.0]);
    }

    #[test]
    fn a_carta_que_perde_o_foco_desvira() {
        let mut m = CardMotion::default();
        m.flick(-1.0, 3);
        assert!(m.turned() && m.wants_back(3) && !m.wants_back(4));
        for _ in 0..200 {
            m.step(0.016, false, 3);
        }
        assert!((m.angle(3) + PI).abs() < 0.01);
        for _ in 0..200 {
            m.step(0.016, false, 4);
        }
        assert!(!m.turned() && m.angle(3).abs() < 0.01);
    }

    #[test]
    fn o_giro_anda_quadro_a_quadro_e_o_gato_pisca_no_fim() {
        let mut m = CardMotion::default();
        m.flick(1.0, 0);
        let (mut last, mut arrived, mut blink) = (0.0_f32, None, None);
        for frame in 0..180 {
            m.step(1.0 / 60.0, false, 0);
            let a = m.angle(0);
            assert!((a - last).abs() < 0.45, "salto no quadro {frame}: {last} → {a}");
            last = a;
            if arrived.is_none() && (a - PI).abs() < 0.1 {
                arrived = Some(frame);
            }
            if blink.is_none() && m.eyes() < 0.3 {
                blink = Some(frame);
            }
        }
        let (arrived, blink) = (arrived.expect("chega ao verso"), blink.expect("pisca"));
        println!("giro: {arrived} quadros; piscada no quadro {blink}");
        assert!(blink > arrived && m.eyes() > 0.99);
    }
}
