//! Estado e pose do gato: as animações do canvas de design (Mascote) traduzidas keyframe a
//! keyframe, mais o modo da entrada.
//!
//! * [`CatMode::Hero`]: o gato da entrada ([`crate::HeroIntro`]), que comanda acender, abrir os
//!   olhos, piscar e o squash & stretch do deslize por [`HeroDrive`]; depois fica vivo sozinho.
//! * [`CatMode::Loading`]: flutua, respira, olha em volta e pisca só o olho direito a cada 2 s.
//! * [`CatMode::Guide`]: guia do tutorial. Respira, pisca e olha para o que está sendo explicado,
//!   com um pulinho a cada toque ou troca de passo.
//!
//! Tudo em unidades do desenho (o corpo tem ~100 de altura). [`crate::CatPlacement`] leva à tela.

use crate::motion::{cycle, cycle_alternate, k, sample, Affine, Bez, Key, Xf};
use crate::shape::{EYE_L, EYE_R, ORIGIN_EYES, ORIGIN_FEET, ORIGIN_MOVE};

/// Qual animação o gato está fazendo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatMode {
    Hero,
    Loading,
    Guide,
}

/// Duração do pulinho do guia (s).
pub const HOP_SECS: f32 = 0.62;
/// Duração da transição do olhar do guia (s).
pub const LOOK_SECS: f32 = 0.56;

const EASE_SINE: Bez = Bez(0.45, 0.0, 0.55, 1.0);
const EASE_OUT: Bez = Bez(0.2, 0.0, 0.0, 1.0);
const EASE_LOOK: Bez = Bez(0.34, 1.3, 0.64, 1.0);
const EASE_SPRING: Bez = Bez(0.34, 1.56, 0.64, 1.0);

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

// ───────────────────────── Pose ─────────────────────────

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
    /// Halo branco atrás da cabeça (só a entrada usa).
    pub halo_opacity: f32,
    /// Opacidade do gato inteiro.
    pub opacity: f32,
}

/// O que a entrada comanda no gato a cada quadro (modo [`CatMode::Hero`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeroDrive {
    /// Squash & stretch extra, em torno dos pés.
    pub squash: Xf,
    /// Deslocamento extra (unidades): o arco do pulinho ao deslizar.
    pub offset: [f32; 2],
    /// 0 = olhos fechados (linha), 1 = abertos.
    pub eyes_open: f32,
    /// 0..1: o olho direito vira "^" (piscadela).
    pub wink: f32,
    /// 0..1: quanto da vida própria (flutuar, respirar, piscar) já entrou.
    pub idle: f32,
    pub glow: f32,
    pub halo: f32,
    pub opacity: f32,
}

impl Default for HeroDrive {
    fn default() -> Self {
        Self {
            squash: Xf::I,
            offset: [0.0; 2],
            eyes_open: 1.0,
            wink: 0.0,
            idle: 1.0,
            glow: 0.4,
            halo: 0.0,
            opacity: 1.0,
        }
    }
}

/// Estado vivo do gato. Avance com [`Cat::update`] e desenhe com [`crate::CatAssets::draw`].
#[derive(Clone, Debug)]
pub struct Cat {
    mode: CatMode,
    t: f32,
    reduced_motion: bool,
    drive: HeroDrive,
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
            reduced_motion: false,
            drive: HeroDrive::default(),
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

    /// Comando da entrada para este quadro (só vale no modo [`CatMode::Hero`]).
    pub fn set_hero_drive(&mut self, drive: HeroDrive) {
        self.drive = drive;
    }

    /// "Reduzir movimento" do sistema: pose parada, sem fragmentos.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
    }

    /// Avança `dt` segundos.
    pub fn update(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.25);
        self.t += dt;
        if self.t > 3600.0 {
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

    /// Se precisa de outro frame (falso com "reduzir movimento").
    pub fn is_animating(&self) -> bool {
        !self.reduced_motion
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

    /// O olhar ainda está a caminho.
    pub fn looking(&self) -> bool {
        self.look_t < LOOK_SECS
    }

    /// Pose parada do gato de marca (corpo fixo, sem brilho): só o olhar atual e a piscada
    /// (`blink` 1 = olhos abertos, perto de 0 = fechados).
    pub fn mark_pose(&self, blink: f32) -> CatPose {
        let eyes = Affine::IDENTITY.then_local(self.current_look().about(ORIGIN_EYES));
        let b = blink.clamp(0.05, 1.0);
        CatPose {
            body: Affine::IDENTITY,
            eye_left: eyes.then_local(Xf::s(1.0, b).about(EYE_L)),
            eye_right: eyes.then_local(Xf::s(1.0, b).about(EYE_R)),
            eyes,
            eye_right_opacity: 1.0,
            wink_opacity: 0.0,
            glow_opacity: 0.0,
            halo_opacity: 0.0,
            opacity: 1.0,
        }
    }

    /// Pose deste instante.
    pub fn pose(&self) -> CatPose {
        if self.reduced_motion {
            return self.still_pose();
        }
        match self.mode {
            CatMode::Hero => self.hero_pose(),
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
        CatPose {
            body: Affine::IDENTITY,
            eye_left: eyes,
            eye_right: eyes,
            eyes,
            eye_right_opacity: 1.0,
            wink_opacity: 0.0,
            glow_opacity: 0.4,
            halo_opacity: if self.mode == CatMode::Hero {
                self.drive.halo
            } else {
                0.0
            },
            opacity: 1.0,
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
            halo_opacity: 0.0,
            opacity: 1.0,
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
            halo_opacity: 0.0,
            opacity: 1.0,
        }
    }

    fn hero_pose(&self) -> CatPose {
        let t = self.t;
        let d = self.drive;
        let idle = d.idle.clamp(0.0, 1.0);
        let float = (-2.5 + 5.0 * EASE_SINE.y(cycle_alternate(t, 1.6))) * idle;
        let breathe =
            sample(&BREATHE, EASE_SINE, cycle(t, 2.4, 0.0).unwrap_or(0.0)).unwrap_or(Xf::I);
        let breathe = Xf::lerp(Xf::I, breathe, idle);
        let hop = self
            .hop_t
            .and_then(|h| sample(&HOP, EASE_OUT, h / HOP_SECS))
            .unwrap_or(Xf::I);
        let body = Xf::tr(d.offset[0], d.offset[1] + float)
            .about(ORIGIN_MOVE)
            .then_local(d.squash.about(ORIGIN_FEET))
            .then_local(hop.about(ORIGIN_FEET))
            .then_local(breathe.about(ORIGIN_FEET));

        // Piscadas da vida própria (as do guia), entrando junto com `idle`.
        // Só pisca de verdade quando a vida própria já entrou toda (idle²).
        let bw = idle * idle;
        let pb = cycle(t, 4.4, 0.0).unwrap_or(0.0);
        let blink_l = 1.0 + (sample(&GUIDE_BLINK, EASE_OUT, pb).unwrap_or(1.0) - 1.0) * bw;
        let blink_r = 1.0 + (sample(&GUIDE_R, EASE_OUT, pb).unwrap_or(1.0) - 1.0) * bw;
        let idle_r_op = 1.0 + (sample(&GUIDE_R_OP, EASE_OUT, pb).unwrap_or(1.0) - 1.0) * bw;
        let idle_mark = sample(&GUIDE_MARK, EASE_OUT, pb).unwrap_or(0.0) * bw;

        // Abrir: a linha cresce até o olho inteiro, com um leve passo além (vida).
        let open = 0.1 + 0.9 * d.eyes_open.clamp(0.0, 1.2);
        // Piscadela comandada: o olho direito achata, some e o "^" aparece no lugar.
        let w = d.wink.clamp(0.0, 1.0);
        let squash_r = 1.0 - 0.9 * smooth01(w / 0.55);
        let wink_r_op = 1.0 - smooth01((w - 0.35) / 0.35);
        let wink_mark = smooth01((w - 0.4) / 0.4);

        let (eyes, eye_left, eye_right) = Self::assemble(
            body,
            self.current_look(),
            open * blink_l,
            open * blink_r * squash_r,
        );
        CatPose {
            body,
            eye_left,
            eye_right,
            eyes,
            eye_right_opacity: idle_r_op.min(wink_r_op),
            wink_opacity: idle_mark.max(wink_mark),
            glow_opacity: d.glow,
            halo_opacity: d.halo,
            opacity: d.opacity,
        }
    }
}

fn smooth01(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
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
    fn hero_wink_turns_right_eye_into_mark() {
        let mut cat = Cat::new(CatMode::Hero);
        cat.set_hero_drive(HeroDrive {
            wink: 1.0,
            idle: 0.0,
            ..HeroDrive::default()
        });
        let p = cat.pose();
        assert!(p.wink_opacity > 0.99 && p.eye_right_opacity < 0.01);
        cat.set_hero_drive(HeroDrive {
            eyes_open: 0.0,
            idle: 0.0,
            ..HeroDrive::default()
        });
        let p = cat.pose();
        let ratio = p.eye_left.mean_scale() / p.eyes.mean_scale();
        assert!(ratio < 0.35, "fechado vira linha: {ratio}");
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
        let mut cat = Cat::new(CatMode::Loading);
        cat.set_reduced_motion(true);
        assert!(!cat.is_animating());
        let p = cat.pose();
        assert_eq!(p.wink_opacity, 0.0);
        assert_eq!(p.body, Affine::IDENTITY);
    }
}
