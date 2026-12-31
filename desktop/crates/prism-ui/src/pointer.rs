//! Analógicos como mouse: só a conta, sem Windows nem SDL.

/// Folga do centro. É radial: por eixo, o cursor grudava na horizontal e na vertical.
const DEAD: f32 = 0.12;
/// Velocidade no fim do curso, em pixels por segundo numa tela de 1080 linhas.
const SPEED: f32 = 1600.0;
const SCROLL_DEAD: f32 = 0.35;
/// Dentes da roda por segundo, do começo ao fim do curso.
const SCROLL: (f32, f32) = (4.0, 14.0);

/// Velocidade do cursor (px/s) numa tela de `lines` linhas. Perto do centro é preciso, no fim
/// atravessa a tela no mesmo tempo em qualquer resolução.
pub fn velocity((x, y): (f32, f32), lines: f32) -> (f32, f32) {
    let mag = x.hypot(y);
    if mag <= DEAD {
        return (0.0, 0.0);
    }
    let t = ((mag.min(1.0) - DEAD) / (1.0 - DEAD)).powf(1.7);
    let k = t * SPEED * (lines / 1080.0).max(0.5) / mag;
    (x * k, y * k)
}

/// Um botão do controle como botão do mouse. O A que escolheu "Modo mouse" ainda está apertado
/// quando ele começa: só vale depois de solto.
#[derive(Default)]
pub struct Click {
    armed: bool,
    down: bool,
}

impl Click {
    /// `Some(apertado)` quando muda.
    pub fn set(&mut self, held: bool) -> Option<bool> {
        self.armed |= !held;
        let now = held && self.armed;
        (now != std::mem::replace(&mut self.down, now)).then_some(now)
    }
}

/// Analógico direito como roda, com a sobra de cada passo.
#[derive(Default)]
pub struct Wheel {
    left: f32,
    turning: bool,
}

impl Wheel {
    /// Quanto girar agora, em múltiplos de `step` (1 = um dente); positivo = para cima. `y` cresce para baixo.
    pub fn turn(&mut self, y: f32, dt: f32, step: f32) -> f32 {
        if y.abs() < SCROLL_DEAD {
            *self = Self::default();
            return 0.0;
        }
        // Um toque curto já anda um dente.
        if !std::mem::replace(&mut self.turning, true) {
            self.left = 1.0;
        }
        let t = ((y.abs().min(1.0) - SCROLL_DEAD) / (1.0 - SCROLL_DEAD)).powi(2);
        self.left += (SCROLL.0 + (SCROLL.1 - SCROLL.0) * t) * dt;
        let n = (self.left / step).floor() * step;
        self.left -= n;
        -n * y.signum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn velocidade_e_radial_e_segue_a_tela() {
        assert_eq!(velocity((0.08, 0.08), 1080.0), (0.0, 0.0));
        let (x, y) = velocity((0.7, 0.1), 1080.0);
        assert!(y > 0.0 && (x / y - 7.0).abs() < 0.01, "a direção não gruda no eixo");
        assert!((velocity((1.0, 0.0), 1080.0).0 - 1600.0).abs() < 1.0);
        assert!((velocity((1.0, 0.0), 2160.0).0 - 3200.0).abs() < 1.0);
        assert!(velocity((0.2, 0.0), 1080.0).0 < 60.0);
        // Na diagonal o analógico passa de 1: a velocidade não.
        let d = velocity((0.9, 0.9), 1080.0);
        assert!((d.0.hypot(d.1) - 1600.0).abs() < 1.0);
    }

    #[test]
    fn botao_que_ja_vinha_apertado_nao_clica() {
        let mut c = Click::default();
        assert_eq!([true, true, false, true, true, false].map(|h| c.set(h)), [None, None, None, Some(true), None, Some(false)]);
    }

    #[test]
    fn roda_anda_um_dente_e_segue() {
        let mut w = Wheel::default();
        assert_eq!(w.turn(0.4, 0.004, 1.0), -1.0);
        assert_eq!(w.turn(0.4, 0.004, 1.0), 0.0);
        let total: f32 = (0..250).map(|_| w.turn(-1.0, 0.004, 0.25)).sum();
        assert!((total - 14.0).abs() < 0.5, "{total}");
        assert_eq!(w.turn(0.0, 0.004, 1.0), 0.0);
    }
}
