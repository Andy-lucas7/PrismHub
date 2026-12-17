//! Estado e pose do gato: as três animações do canvas de design (Mascote) traduzidas keyframe a
//! keyframe.
//!
//! * [`CatMode::Intro`]: entrada de 9 s. Fragmentos de luz se juntam, o gato os absorve (onda de
//!   luz + halo), quica e pousa sobre "PrismHub".
//! * [`CatMode::Loading`]: flutua, respira, olha em volta e pisca só o olho direito a cada 2 s.
//! * [`CatMode::Guide`]: guia do tutorial. Respira, pisca e olha para o que está sendo explicado,
//!   com um pulinho a cada toque ou troca de passo.
//!
//! Tudo em unidades do desenho (o corpo tem ~100 de altura). [`crate::CatPlacement`] leva à tela.

use crate::motion::{cycle, cycle_alternate, k, ke, sample, Affine, Bez, Key, Xf};
use crate::shape::{EYE_L, EYE_R, ORIGIN_EYES, ORIGIN_FEET, ORIGIN_MOVE};

/// Qual animação o gato está fazendo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatMode {
    Intro,
    Loading,
    Guide,
}

/// Duração da entrada (s).
pub const INTRO_SECS: f32 = 9.0;
/// Duração do pulinho do guia (s).
pub const HOP_SECS: f32 = 0.62;
/// Duração da transição do olhar do guia (s).
pub const LOOK_SECS: f32 = 0.56;

const EASE_SINE: Bez = Bez(0.45, 0.0, 0.55, 1.0);
const EASE_OUT: Bez = Bez(0.2, 0.0, 0.0, 1.0);
const EASE_INTRO: Bez = Bez(0.45, 0.0, 0.2, 1.0);
const EASE_LOOK: Bez = Bez(0.34, 1.3, 0.64, 1.0);
const EASE_SPRING: Bez = Bez(0.34, 1.56, 0.64, 1.0);
const EASE_PARTICLE: Bez = Bez(0.34, 1.4, 0.64, 1.0);
const SETTLE: Bez = Bez(0.2, 0.7, 0.3, 1.0);
const FALL: Bez = Bez(0.5, 0.0, 0.9, 0.4);
const GLIDE: Bez = Bez(0.6, 0.0, 0.4, 1.0);

// ───────────────────────── Trilhas comuns (carregamento e guia) ─────────────────────────

/// Respiração (`ml-br`).
const BREATHE: [Key<Xf>; 4] = [
    k(0.0, Xf::I),
    k(0.45, Xf::s(1.035, 0.965)),
    k(0.75, Xf::s(0.985, 1.015)),
    k(1.0, Xf::I),
];
/// Olhar em volta do carregamento (`ml-lk`), com o pseudo-3D (achata e inclina ao virar).
const LOOK_AROUND: [Key<Xf>; 8] = [
    k(0.0, Xf::I),
    k(0.18, Xf::I),
    k(0.28, Xf::tr(4.0, -2.5).scale(0.93, 1.0).skew_y(-3.0)),
    k(0.44, Xf::tr(4.0, -2.5).scale(0.93, 1.0).skew_y(-3.0)),
    k(0.56, Xf::tr(-4.0, 1.0).scale(0.93, 1.0).skew_y(3.0)),
    k(0.72, Xf::tr(-4.0, 1.0).scale(0.93, 1.0).skew_y(3.0)),
    k(0.86, Xf::I),
    k(1.0, Xf::I),
];
/// Brilho pulsando (`ml-gl`).
const GLOW_PULSE: [Key<f32>; 3] = [k(0.0, 0.3), k(0.5, 0.6), k(1.0, 0.3)];
/// Piscadela do olho direito no carregamento (`wk`: fecha e some, `wc`: o "^" aparece).
const WINK_EYE: [Key<f32>; 6] = [
    k(0.0, 1.0),
    k(0.78, 1.0),
    k(0.83, 0.1),
    k(0.9, 0.1),
    k(0.96, 1.0),
    k(1.0, 1.0),
];
const WINK_EYE_OP: [Key<f32>; 6] = [
    k(0.0, 1.0),
    k(0.78, 1.0),
    k(0.83, 0.0),
    k(0.9, 0.0),
    k(0.96, 1.0),
    k(1.0, 1.0),
];
const WINK_MARK: [Key<f32>; 6] = [
    k(0.0, 0.0),
    k(0.8, 0.0),
    k(0.83, 1.0),
    k(0.9, 1.0),
    k(0.94, 0.0),
    k(1.0, 0.0),
];

// Guia: piscada dos dois olhos em 40% e piscadela do direito em 85–91% (`mg-*`, 4,4 s).
const GUIDE_BLINK: [Key<f32>; 5] = [
    k(0.0, 1.0),
    k(0.38, 1.0),
    k(0.4, 0.1),
    k(0.42, 1.0),
    k(1.0, 1.0),
];
const GUIDE_R: [Key<f32>; 9] = [
    k(0.0, 1.0),
    k(0.38, 1.0),
    k(0.4, 0.1),
    k(0.42, 1.0),
    k(0.82, 1.0),
    k(0.85, 0.1),
    k(0.91, 0.1),
    k(0.94, 1.0),
    k(1.0, 1.0),
];
const GUIDE_R_OP: [Key<f32>; 6] = [
    k(0.0, 1.0),
    k(0.82, 1.0),
    k(0.85, 0.0),
    k(0.91, 0.0),
    k(0.94, 1.0),
    k(1.0, 1.0),
];
const GUIDE_MARK: [Key<f32>; 6] = [
    k(0.0, 0.0),
    k(0.84, 0.0),
    k(0.855, 1.0),
    k(0.905, 1.0),
    k(0.92, 0.0),
    k(1.0, 0.0),
];
/// Pulinho (`mg-hop`): agacha, sobe esticado, aterrissa amassado.
const HOP: [Key<Xf>; 6] = [
    k(0.0, Xf::I),
    k(0.18, Xf::s(1.12, 0.88)),
    k(0.42, Xf::tr(0.0, -16.0).scale(0.9, 1.12)),
    k(0.7, Xf::s(1.1, 0.9)),
    k(0.85, Xf::s(0.98, 1.02)),
    k(1.0, Xf::I),
];

// ───────────────────────── Entrada (9 s) ─────────────────────────

/// Gato: nasce, espera os fragmentos, quica sobre o nome e some no fim (`mi-mv`).
const IN_MOVE: [Key<Xf>; 12] = [
    k(0.0, Xf::tr(0.0, 14.0).scale(0.0, 0.0)),
    k(0.03, Xf::tr(0.0, 14.0).scale(0.0, 0.0)),
    k(0.07, Xf::tr(0.0, 14.0).scale(1.06, 1.06)),
    ke(0.10, Xf::tr(0.0, 14.0), SETTLE),
    ke(0.59, Xf::tr(0.0, 14.0), SETTLE),
    ke(0.625, Xf::tr(0.0, -50.0), FALL),
    ke(0.67, Xf::tr(0.0, -8.0), SETTLE),
    ke(0.70, Xf::tr(0.0, -22.0), FALL),
    ke(0.73, Xf::tr(0.0, -8.0), GLIDE),
    ke(0.90, Xf::tr(0.0, -8.0), GLIDE),
    k(0.96, Xf::tr(0.0, -8.0).scale(0.0, 0.0)),
    k(1.0, Xf::tr(0.0, -8.0).scale(0.0, 0.0)),
];
/// Squash & stretch do corpo (`mi-bd`).
const IN_BODY: [Key<Xf>; 24] = [
    k(0.0, Xf::I),
    k(0.04, Xf::I),
    k(0.06, Xf::s(1.18, 0.78)),
    k(0.085, Xf::s(0.9, 1.12)),
    k(0.11, Xf::s(1.03, 0.97)),
    k(0.13, Xf::I),
    k(0.28, Xf::I),
    k(0.34, Xf::s(1.08, 0.95).skew_x(-9.0)),
    k(0.37, Xf::s(1.08, 0.95).skew_x(-9.0)),
    k(0.40, Xf::s(1.16, 0.84)),
    k(0.43, Xf::s(0.9, 1.12)),
    k(0.46, Xf::s(1.07, 0.94)),
    k(0.49, Xf::s(0.97, 1.03)),
    k(0.52, Xf::I),
    k(0.57, Xf::I),
    k(0.60, Xf::s(1.14, 0.86)),
    k(0.625, Xf::s(0.86, 1.16)),
    k(0.65, Xf::s(0.94, 1.06)),
    k(0.67, Xf::s(1.22, 0.8)),
    k(0.69, Xf::s(0.94, 1.07)),
    k(0.715, Xf::I),
    k(0.73, Xf::s(1.08, 0.93)),
    k(0.755, Xf::I),
    k(1.0, Xf::I),
];
/// Olhar: segue os fragmentos e acompanha o quique (`mi-ey`).
const IN_EYES: [Key<Xf>; 14] = [
    k(0.0, Xf::I),
    k(0.13, Xf::I),
    k(0.16, Xf::tr(6.0, -6.0).scale(0.9, 1.0).skew_y(-4.0)),
    k(0.24, Xf::tr(6.0, -6.0).scale(0.9, 1.0).skew_y(-4.0)),
    k(0.28, Xf::tr(9.0, -2.0).scale(0.84, 1.0).skew_y(-3.0)),
    k(0.36, Xf::tr(9.0, -2.0).scale(0.84, 1.0).skew_y(-3.0)),
    k(0.40, Xf::tr(0.0, 1.0)),
    k(0.44, Xf::I),
    k(0.58, Xf::I),
    k(0.62, Xf::tr(0.0, -3.0)),
    k(0.67, Xf::tr(0.0, 3.0).scale(1.0, 0.92)),
    k(0.72, Xf::tr(0.0, 3.0).scale(1.0, 0.92)),
    k(0.76, Xf::I),
    k(1.0, Xf::I),
];
const IN_BLINK: [Key<f32>; 8] = [
    k(0.0, 1.0),
    k(0.11, 1.0),
    k(0.12, 0.1),
    k(0.135, 1.0),
    k(0.40, 1.0),
    k(0.415, 0.1),
    k(0.43, 1.0),
    k(1.0, 1.0),
];
const IN_R: [Key<f32>; 12] = [
    k(0.0, 1.0),
    k(0.11, 1.0),
    k(0.12, 0.1),
    k(0.135, 1.0),
    k(0.40, 1.0),
    k(0.415, 0.1),
    k(0.43, 1.0),
    k(0.79, 1.0),
    k(0.81, 0.1),
    k(0.85, 0.1),
    k(0.87, 1.0),
    k(1.0, 1.0),
];
const IN_R_OP: [Key<f32>; 6] = [
    k(0.0, 1.0),
    k(0.79, 1.0),
    k(0.81, 0.0),
    k(0.85, 0.0),
    k(0.87, 1.0),
    k(1.0, 1.0),
];
const IN_MARK: [Key<f32>; 6] = [
    k(0.0, 0.0),
    k(0.80, 0.0),
    k(0.815, 1.0),
    k(0.845, 1.0),
    k(0.86, 0.0),
    k(1.0, 0.0),
];
const IN_GLOW: [Key<f32>; 8] = [
    k(0.0, 0.0),
    k(0.03, 0.0),
    k(0.08, 0.35),
    k(0.36, 0.35),
    k(0.42, 1.0),
    k(0.56, 0.5),
    k(0.90, 0.5),
    k(0.96, 0.0),
];
/// Halo atrás do gato depois da absorção (`mi-ha`): (opacidade, escala).
const IN_HALO_OP: [Key<f32>; 7] = [
    k(0.0, 0.0),
    k(0.38, 0.0),
    k(0.44, 0.4),
    k(0.62, 0.14),
    k(0.90, 0.14),
    k(0.96, 0.0),
    k(1.0, 0.0),
];
const IN_HALO_S: [Key<f32>; 7] = [
    k(0.0, 0.6),
    k(0.38, 0.6),
    k(0.44, 1.25),
    k(0.62, 1.0),
    k(0.90, 1.0),
    k(0.96, 0.4),
    k(1.0, 0.4),
];
/// Onda de luz da absorção (`mi-wv`).
const IN_WAVE_OP: [Key<f32>; 5] = [
    k(0.0, 0.0),
    k(0.395, 0.0),
    k(0.40, 0.85),
    k(0.57, 0.0),
    k(1.0, 0.0),
];
const IN_WAVE_S: [Key<f32>; 5] = [
    k(0.0, 0.3),
    k(0.395, 0.3),
    k(0.40, 0.35),
    k(0.57, 7.0),
    k(1.0, 7.0),
];
/// Fragmento de luz (`mi-p`): 0 = posição espalhada, 1 = posição juntinha.
const IN_FRAG_T: [Key<f32>; 5] = [
    k(0.0, 0.0),
    k(0.15, 0.0),
    k(0.19, 0.2),
    k(0.30, 1.0),
    k(1.0, 1.0),
];
const IN_FRAG_S: [Key<f32>; 5] = [
    k(0.0, 0.3),
    k(0.15, 0.3),
    k(0.19, 1.0),
    k(0.30, 1.0),
    k(1.0, 1.0),
];
const IN_FRAG_OP: [Key<f32>; 4] = [k(0.0, 0.0), k(0.15, 0.0), k(0.19, 1.0), k(1.0, 1.0)];
/// Grupo dos fragmentos voando para dentro do gato (`mi-pg`).
const IN_GROUP: [Key<Xf>; 7] = [
    k(0.0, Xf::I),
    k(0.30, Xf::I),
    k(0.33, Xf::u(1.18)),
    k(0.36, Xf::tr(-40.0, 24.0).scale(0.8, 0.8)),
    k(0.395, Xf::tr(-88.0, 56.0).scale(0.25, 0.25)),
    k(0.40, Xf::tr(-88.0, 56.0).scale(0.0, 0.0)),
    k(1.0, Xf::tr(-88.0, 56.0).scale(0.0, 0.0)),
];
const IN_GROUP_OP: [Key<f32>; 5] = [
    k(0.0, 1.0),
    k(0.30, 1.0),
    k(0.395, 1.0),
    k(0.40, 0.0),
    k(1.0, 0.0),
];
/// Brilhos pequenos (`mi-sp`).
const IN_SPARK_OP: [Key<f32>; 8] = [
    k(0.0, 0.0),
    k(0.14, 0.0),
    k(0.20, 1.0),
    k(0.25, 0.25),
    k(0.30, 1.0),
    k(0.35, 0.25),
    k(0.40, 0.0),
    k(1.0, 0.0),
];
const IN_SPARK_S: [Key<f32>; 6] = [
    k(0.0, 0.3),
    k(0.14, 0.3),
    k(0.20, 1.0),
    k(0.30, 1.0),
    k(0.40, 0.3),
    k(1.0, 0.3),
];
/// Sombra no chão durante o quique (`mi-sh`).
const IN_SHADOW_OP: [Key<f32>; 9] = [
    k(0.0, 0.0),
    k(0.59, 0.0),
    k(0.60, 0.22),
    k(0.625, 0.08),
    k(0.67, 0.3),
    k(0.70, 0.16),
    k(0.73, 0.22),
    k(0.90, 0.22),
    k(0.96, 0.0),
];
const IN_SHADOW_SX: [Key<f32>; 8] = [
    k(0.0, 1.0),
    k(0.59, 1.0),
    k(0.625, 0.5),
    k(0.67, 1.12),
    k(0.70, 0.8),
    k(0.73, 1.0),
    k(0.90, 1.0),
    k(0.96, 0.2),
];
/// Nome "PrismHub" subindo (`mi-tx`).
const IN_TEXT_OP: [Key<f32>; 6] = [
    k(0.0, 0.0),
    k(0.63, 0.0),
    k(0.71, 1.0),
    k(0.90, 1.0),
    k(0.96, 0.0),
    k(1.0, 0.0),
];
const IN_TEXT_DY: [Key<f32>; 4] = [k(0.0, 12.0), k(0.63, 12.0), k(0.71, 0.0), k(1.0, 0.0)];

/// Fragmentos de luz: raio, posição espalhada, posição final (no grupo em (150, 8)) e atraso (s).
pub const FRAGMENTS: [(f32, [f32; 2], [f32; 2], f32); 5] = [
    (10.0, [80.0, -90.0], [5.0, -4.0], 0.0),
    (8.0, [82.0, 52.0], [6.0, 6.0], 0.06),
    (9.0, [-20.0, -98.0], [-6.0, -3.0], 0.03),
    (7.0, [60.0, 150.0], [0.0, 8.0], 0.09),
    (8.0, [-100.0, -88.0], [-7.0, 4.0], 0.12),
];
/// Onde o grupo de fragmentos fica (unidades do desenho).
pub const FRAGMENT_GROUP: [f32; 2] = [150.0, 8.0];
/// Brilhos pequenos: posição e atraso (s, negativo adianta).
pub const SPARKS: [([f32; 2], f32); 7] = [
    ([205.0, -60.0], 0.0),
    ([180.0, 120.0], -0.13),
    ([110.0, -80.0], -0.26),
    ([-95.0, -70.0], -0.39),
    ([225.0, 30.0], -0.52),
    ([-110.0, 110.0], -0.65),
    ([20.0, -90.0], -0.78),
];
pub const SPARK_RADIUS: f32 = 1.6;
/// Centro do halo e das ondas.
pub const HALO_CENTER: [f32; 2] = [50.0, 70.0];
pub const HALO_RADIUS: f32 = 95.0;
pub const WAVE_RADIUS: f32 = 14.0;
/// Sombra no chão: centro e meio tamanho.
pub const SHADOW_CENTER: [f32; 2] = [50.0, 96.0];
pub const SHADOW_HALF: [f32; 2] = [36.0, 4.5];
/// Nome sob o gato: âncora (meio da linha de base) e corpo da fonte (Outfit 700).
pub const TITLE_ANCHOR: [f32; 2] = [50.0, 146.0];
pub const TITLE_SIZE: f32 = 36.0;

// ───────────────────────── Pose ─────────────────────────

/// Um fragmento de luz da entrada, já posicionado (unidades do desenho).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fragment {
    pub center: [f32; 2],
    pub radius: f32,
    pub opacity: f32,
}

/// Elementos que só a entrada desenha.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IntroLayer {
    pub halo_opacity: f32,
    pub halo_scale: f32,
    /// (opacidade, escala) das duas ondas.
    pub waves: [(f32, f32); 2],
    pub fragments: [Fragment; 5],
    pub sparks: [Fragment; 7],
    pub shadow_opacity: f32,
    pub shadow_scale_x: f32,
    /// Nome "PrismHub": opacidade e deslocamento vertical (unidades) a somar em `TITLE_ANCHOR`.
    pub title_opacity: f32,
    pub title_dy: f32,
}

/// Pose de um instante, pronta para desenhar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CatPose {
    /// Corpo inteiro (movimento · pulo · squash & stretch): leva o corpo, a orelha e o brilho.
    pub body: Affine,
    pub eye_left: Affine,
    pub eye_right: Affine,
    /// Grupo dos olhos sem a piscada (o "^" da piscadela usa este).
    pub eyes: Affine,
    pub eye_right_opacity: f32,
    pub wink_opacity: f32,
    pub glow_opacity: f32,
    pub intro: Option<IntroLayer>,
}

/// Estado vivo do gato. Avance com [`Cat::update`] e desenhe com [`crate::CatAssets::draw`].
#[derive(Clone, Debug)]
pub struct Cat {
    mode: CatMode,
    t: f32,
    looping: bool,
    reduced_motion: bool,
    hop_t: Option<f32>,
    look_from: Xf,
    look_to: Xf,
    look_t: f32,
}

impl Cat {
    pub fn new(mode: CatMode) -> Self {
        Self {
            mode,
            t: 0.0,
            looping: false,
            reduced_motion: false,
            hop_t: None,
            look_from: Xf::I,
            look_to: Xf::I,
            look_t: LOOK_SECS,
        }
    }

    pub fn mode(&self) -> CatMode {
        self.mode
    }

    /// Troca de animação e recomeça o relógio.
    pub fn set_mode(&mut self, mode: CatMode) {
        if self.mode != mode {
            self.mode = mode;
            self.t = 0.0;
            self.hop_t = None;
        }
    }

    /// A entrada repete (como no canvas) em vez de parar no fim.
    pub fn set_looping(&mut self, looping: bool) {
        self.looping = looping;
    }

    /// "Reduzir movimento" do sistema: pose parada, sem fragmentos.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
    }

    /// Avança `dt` segundos.
    pub fn update(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.25);
        self.t += dt;
        if self.mode == CatMode::Intro && !self.looping {
            self.t = self.t.min(INTRO_SECS);
        } else if self.t > 3600.0 {
            // Todos os ciclos dividem 3600 s com folga suficiente para não pular visivelmente.
            self.t -= 3600.0;
        }
        if let Some(h) = self.hop_t.as_mut() {
            *h += dt;
            if *h >= HOP_SECS {
                self.hop_t = None;
            }
        }
        self.look_t = (self.look_t + dt).min(LOOK_SECS);
    }

    /// A entrada (sem repetição) chegou ao fim: hora de mostrar a biblioteca.
    pub fn intro_finished(&self) -> bool {
        self.mode == CatMode::Intro && !self.looping && self.t >= INTRO_SECS
    }

    /// Se precisa de outro frame (falso com "reduzir movimento" ou com a entrada terminada).
    pub fn is_animating(&self) -> bool {
        !self.reduced_motion && !self.intro_finished()
    }

    /// Toque no gato ou troca de passo do tutorial: um pulinho (recomeça se já estava pulando).
    pub fn poke(&mut self) {
        if !self.reduced_motion {
            self.hop_t = Some(0.0);
        }
    }

    /// Olha para um ponto, dado em unidades do desenho a partir do centro dos olhos (mesma
    /// fórmula do tutorial do canvas: arco + achatamento perto da borda = pseudo-3D).
    pub fn look_toward(&mut self, dx: f32, dy: f32) {
        let ex = (dx / 68.0).clamp(-8.5, 8.5);
        let ey = (dy / 24.0).clamp(-7.0, 6.0);
        let to = Xf::tr(ex, ey)
            .scale(1.0 - ex.abs() * 0.018, 1.0)
            .skew_y(-0.45 * ex);
        self.set_look(to);
    }

    /// Volta a olhar para frente.
    pub fn look_forward(&mut self) {
        self.set_look(Xf::I);
    }

    fn set_look(&mut self, to: Xf) {
        if to == self.look_to {
            return;
        }
        self.look_from = self.current_look();
        self.look_to = to;
        self.look_t = if self.reduced_motion { LOOK_SECS } else { 0.0 };
    }

    fn current_look(&self) -> Xf {
        let p = (self.look_t / LOOK_SECS).clamp(0.0, 1.0);
        Xf::lerp(self.look_from, self.look_to, EASE_SPRING.y(p))
    }

    /// Pose deste instante.
    pub fn pose(&self) -> CatPose {
        if self.reduced_motion {
            return self.still_pose();
        }
        match self.mode {
            CatMode::Intro => self.intro_pose(),
            CatMode::Loading => self.loading_pose(),
            CatMode::Guide => self.guide_pose(),
        }
    }

    fn still_pose(&self) -> CatPose {
        let eyes = if self.mode == CatMode::Guide {
            self.look_to.about(ORIGIN_EYES)
        } else {
            Affine::IDENTITY
        };
        let intro = (self.mode == CatMode::Intro).then(|| IntroLayer {
            halo_scale: 1.0,
            shadow_scale_x: 1.0,
            title_opacity: 1.0,
            ..IntroLayer::default()
        });
        let lift = if self.mode == CatMode::Intro {
            Affine::translate(0.0, -8.0)
        } else {
            Affine::IDENTITY
        };
        CatPose {
            body: lift,
            eye_left: lift.then_local(eyes),
            eye_right: lift.then_local(eyes),
            eyes: lift.then_local(eyes),
            eye_right_opacity: 1.0,
            wink_opacity: 0.0,
            glow_opacity: 0.4,
            intro,
        }
    }

    fn assemble(
        body: Affine,
        eyes_xf: Xf,
        left_sy: f32,
        right_sy: f32,
    ) -> (Affine, Affine, Affine) {
        let eyes = body.then_local(eyes_xf.about(ORIGIN_EYES));
        let left = eyes.then_local(Xf::s(1.0, left_sy).about(EYE_L));
        let right = eyes.then_local(Xf::s(1.0, right_sy).about(EYE_R));
        (eyes, left, right)
    }

    fn loading_pose(&self) -> CatPose {
        let t = self.t;
        let float = -2.5 + 5.0 * EASE_SINE.y(cycle_alternate(t, 1.5));
        let breathe =
            sample(&BREATHE, EASE_SINE, cycle(t, 2.0, 0.0).unwrap_or(0.0)).unwrap_or(Xf::I);
        let look =
            sample(&LOOK_AROUND, EASE_LOOK, cycle(t, 6.0, 0.0).unwrap_or(0.0)).unwrap_or(Xf::I);
        let p2 = cycle(t, 2.0, 0.0).unwrap_or(0.0);
        let body = Xf::tr(0.0, float)
            .about(ORIGIN_MOVE)
            .then_local(breathe.about(ORIGIN_FEET));
        let right_sy = sample(&WINK_EYE, EASE_OUT, p2).unwrap_or(1.0);
        let (eyes, eye_left, eye_right) = Self::assemble(body, look, 1.0, right_sy);
        CatPose {
            body,
            eye_left,
            eye_right,
            eyes,
            eye_right_opacity: sample(&WINK_EYE_OP, EASE_OUT, p2).unwrap_or(1.0),
            wink_opacity: sample(&WINK_MARK, EASE_OUT, p2).unwrap_or(0.0),
            glow_opacity: sample(&GLOW_PULSE, Bez::EASE_IN_OUT, p2).unwrap_or(0.4),
            intro: None,
        }
    }

    fn guide_pose(&self) -> CatPose {
        let t = self.t;
        let float = -2.5 + 5.0 * EASE_SINE.y(cycle_alternate(t, 1.6));
        let breathe =
            sample(&BREATHE, EASE_SINE, cycle(t, 2.4, 0.0).unwrap_or(0.0)).unwrap_or(Xf::I);
        let hop = self
            .hop_t
            .and_then(|h| sample(&HOP, EASE_OUT, h / HOP_SECS))
            .unwrap_or(Xf::I);
        let pb = cycle(t, 4.4, 0.0).unwrap_or(0.0);
        let body = Xf::tr(0.0, float)
            .about(ORIGIN_MOVE)
            .then_local(hop.about(ORIGIN_FEET))
            .then_local(breathe.about(ORIGIN_FEET));
        let left_sy = sample(&GUIDE_BLINK, EASE_OUT, pb).unwrap_or(1.0);
        let right_sy = sample(&GUIDE_R, EASE_OUT, pb).unwrap_or(1.0);
        let (eyes, eye_left, eye_right) =
            Self::assemble(body, self.current_look(), left_sy, right_sy);
        CatPose {
            body,
            eye_left,
            eye_right,
            eyes,
            eye_right_opacity: sample(&GUIDE_R_OP, EASE_OUT, pb).unwrap_or(1.0),
            wink_opacity: sample(&GUIDE_MARK, EASE_OUT, pb).unwrap_or(0.0),
            glow_opacity: sample(
                &GLOW_PULSE,
                Bez::EASE_IN_OUT,
                cycle(t, 2.4, 0.0).unwrap_or(0.0),
            )
            .unwrap_or(0.4),
            intro: None,
        }
    }

    fn intro_pose(&self) -> CatPose {
        let t = if self.looping {
            self.t % INTRO_SECS
        } else {
            self.t.min(INTRO_SECS)
        };
        // Sem repetir, o último quadro fica em 100% (gato já recolhido).
        let p = if !self.looping && t >= INTRO_SECS {
            1.0
        } else {
            t / INTRO_SECS
        };
        let at = |keys: &[Key<f32>], default: f32| sample(keys, EASE_INTRO, p).unwrap_or(default);

        let mv = sample(&IN_MOVE, EASE_INTRO, p).unwrap_or(Xf::I);
        let bd = sample(&IN_BODY, EASE_INTRO, p).unwrap_or(Xf::I);
        let ey = sample(&IN_EYES, EASE_INTRO, p).unwrap_or(Xf::I);
        let body = mv.about(ORIGIN_MOVE).then_local(bd.about(ORIGIN_FEET));
        let (eyes, eye_left, eye_right) =
            Self::assemble(body, ey, at(&IN_BLINK, 1.0), at(&IN_R, 1.0));

        // Fragmentos: cada um com seu atraso e, nos pares, uma curva com mola.
        let group = sample(&IN_GROUP, EASE_INTRO, p)
            .unwrap_or(Xf::I)
            .about([0.0, 0.0]);
        let group = Affine::translate(FRAGMENT_GROUP[0], FRAGMENT_GROUP[1]).then_local(group);
        let group_scale = group.mean_scale();
        let group_op = at(&IN_GROUP_OP, 0.0);
        let mut fragments = [Fragment::default(); 5];
        for (i, (r, from, to, delay)) in FRAGMENTS.iter().enumerate() {
            let Some(pp) = cycle_or_clamp(t, *delay, self.looping) else {
                continue;
            };
            let ease = if i % 2 == 1 {
                EASE_PARTICLE
            } else {
                EASE_INTRO
            };
            let mix = sample(&IN_FRAG_T, ease, pp).unwrap_or(0.0);
            let s = sample(&IN_FRAG_S, ease, pp).unwrap_or(1.0);
            // translate(var(--x)) → translate(0.8·x) em 19% → translate(--fx) em 30%.
            let tx = lerp3(from[0], to[0], mix);
            let ty = lerp3(from[1], to[1], mix);
            // Origem do transform no canto da caixa do círculo (fill-box, 0 0).
            let local = [tx - (1.0 - s) * r, ty - (1.0 - s) * r];
            fragments[i] = Fragment {
                center: group.apply(local),
                radius: r * s * group_scale,
                opacity: sample(&IN_FRAG_OP, ease, pp).unwrap_or(0.0) * group_op,
            };
        }
        let mut sparks = [Fragment::default(); 7];
        for (i, (pos, delay)) in SPARKS.iter().enumerate() {
            let Some(pp) = cycle_or_clamp(t, *delay, true) else {
                continue;
            };
            sparks[i] = Fragment {
                center: *pos,
                radius: SPARK_RADIUS * sample(&IN_SPARK_S, EASE_INTRO, pp).unwrap_or(0.3),
                opacity: sample(&IN_SPARK_OP, EASE_INTRO, pp).unwrap_or(0.0),
            };
        }
        let wave = |delay: f32| {
            let pp = ((t - delay) / INTRO_SECS).clamp(0.0, 1.0);
            (
                sample(&IN_WAVE_OP, EASE_INTRO, pp).unwrap_or(0.0),
                sample(&IN_WAVE_S, EASE_INTRO, pp).unwrap_or(0.3),
            )
        };
        CatPose {
            body,
            eye_left,
            eye_right,
            eyes,
            eye_right_opacity: at(&IN_R_OP, 1.0),
            wink_opacity: at(&IN_MARK, 0.0),
            glow_opacity: at(&IN_GLOW, 0.0),
            intro: Some(IntroLayer {
                halo_opacity: at(&IN_HALO_OP, 0.0),
                halo_scale: at(&IN_HALO_S, 1.0),
                waves: [wave(0.0), wave(0.18)],
                fragments,
                sparks,
                shadow_opacity: at(&IN_SHADOW_OP, 0.0),
                shadow_scale_x: at(&IN_SHADOW_SX, 1.0),
                title_opacity: at(&IN_TEXT_OP, 0.0),
                title_dy: at(&IN_TEXT_DY, 0.0),
            }),
        }
    }
}

/// Progresso de uma trilha de 9 s com atraso: repete em loop ou para no fim.
fn cycle_or_clamp(t: f32, delay: f32, looping: bool) -> Option<f32> {
    if looping {
        return cycle(t, INTRO_SECS, delay);
    }
    let local = t - delay;
    (local >= 0.0).then(|| (local / INTRO_SECS).min(1.0))
}

/// O fragmento passa por 80% do caminho espalhado em 19% (mix 0,2) e chega ao fim em 30% (mix 1).
fn lerp3(from: f32, to: f32, mix: f32) -> f32 {
    if mix <= 0.2 {
        from + (0.8 * from - from) * (mix / 0.2)
    } else {
        0.8 * from + (to - 0.8 * from) * ((mix - 0.2) / 0.8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(cat: &mut Cat, secs: f32) {
        let mut left = secs;
        while left > 0.0 {
            let dt = left.min(1.0 / 120.0);
            cat.update(dt);
            left -= dt;
        }
    }

    #[test]
    fn loading_winks_only_right_eye_every_two_seconds() {
        let mut cat = Cat::new(CatMode::Loading);
        let mut wink_starts = Vec::new();
        let mut was_closed = false;
        for i in 0..(6 * 120) {
            cat.update(1.0 / 120.0);
            let pose = cat.pose();
            // O olho esquerdo nunca fecha no carregamento.
            assert!((pose.eye_left.mean_scale() / pose.eyes.mean_scale() - 1.0).abs() < 1e-3);
            let closed = pose.wink_opacity > 0.5;
            if closed && !was_closed {
                wink_starts.push(i as f32 / 120.0);
            }
            was_closed = closed;
        }
        assert_eq!(wink_starts.len(), 3, "{wink_starts:?}");
        for w in wink_starts.windows(2) {
            assert!((w[1] - w[0] - 2.0).abs() < 0.02);
        }
    }

    #[test]
    fn intro_lands_on_title_then_hides() {
        let mut cat = Cat::new(CatMode::Intro);
        let p0 = cat.pose();
        assert!(p0.body.mean_scale() < 1e-3, "nasce invisível");
        run(&mut cat, 2.0);
        let frag = cat
            .pose()
            .intro
            .map(|l| l.fragments[0].opacity)
            .unwrap_or(0.0);
        assert!(frag > 0.9, "fragmentos visíveis antes da absorção");
        run(&mut cat, 5.0);
        let at7 = cat.pose();
        let layer = at7.intro.unwrap_or_default();
        assert!(layer.title_opacity > 0.99 && at7.body.mean_scale() > 0.99);
        assert!(
            layer.fragments.iter().all(|f| f.opacity == 0.0),
            "absorvidos"
        );
        assert!(!cat.intro_finished());
        run(&mut cat, 2.5);
        assert!(cat.intro_finished() && !cat.is_animating());
        assert!(cat.pose().body.mean_scale() < 1e-3);
    }

    #[test]
    fn fragments_are_absorbed_into_the_cat() {
        let mut cat = Cat::new(CatMode::Intro);
        run(&mut cat, 0.394 * INTRO_SECS);
        let f = cat.pose().intro.unwrap_or_default().fragments[0];
        // Termina perto dos olhos (≈ 62, 64).
        assert!(
            (f.center[0] - 62.0).abs() < 8.0 && (f.center[1] - 64.0).abs() < 8.0,
            "{f:?}"
        );
    }

    #[test]
    fn guide_hops_and_looks() {
        let mut cat = Cat::new(CatMode::Guide);
        cat.poke();
        run(&mut cat, 0.42 * HOP_SECS);
        let top = cat.pose().body.apply(ORIGIN_FEET)[1];
        assert!(top < ORIGIN_FEET[1] - 10.0, "pulou: {top}");
        run(&mut cat, HOP_SECS);
        cat.look_toward(-600.0, 0.0);
        run(&mut cat, 1.0);
        let eyes_center = cat.pose().eyes.apply(ORIGIN_EYES);
        assert!(
            eyes_center[0] < ORIGIN_EYES[0] - 6.0,
            "olhou para a esquerda: {eyes_center:?}"
        );
    }

    #[test]
    fn reduced_motion_is_still() {
        let mut cat = Cat::new(CatMode::Intro);
        cat.set_reduced_motion(true);
        assert!(!cat.is_animating());
        let p = cat.pose();
        assert_eq!(p.intro.map(|l| l.title_opacity), Some(1.0));
        assert_eq!(p.wink_opacity, 0.0);
    }
}
