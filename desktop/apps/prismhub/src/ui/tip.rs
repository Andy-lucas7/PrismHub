//! Nome de botão que só tem ícone: com o foco (controle, setas ou mouse) parado nele por 2 s, o
//! nome entra em fade embaixo dele (ou em cima, na metade de baixo da tela) e sai 3 s depois.

use std::cell::{Cell, RefCell};
use std::hash::Hash;
use std::time::{Duration, Instant};

use super::fx;
use super::paint::{white, Painter, Rect, Txt};

const WAIT: f32 = 2.0;
const HOLD: f32 = 3.0;
const FADE_IN: f32 = 0.18;
const FADE_OUT: f32 = 0.25;

#[derive(Clone, Copy)]
struct Offer {
    id: u64,
    /// O botão, em px da janela.
    r: Rect,
    label: &'static str,
}

thread_local! {
    static OFFER: Cell<Option<Offer>> = const { Cell::new(None) };
    /// Uma por janela, como os canais de `fx`: 0 = principal, 1 = sobreposição.
    static STATE: RefCell<[State; 2]> = RefCell::default();
}

#[derive(Default)]
struct State {
    at: Option<(Offer, Instant)>,
    /// O nome que estava à vista quando o foco saiu: termina de sumir.
    leaving: Option<(Offer, f32, Instant)>,
}

/// Quem desenha um botão só com ícone avisa aqui; `hot` = o foco está nele.
pub fn offer(id: impl Hash, hot: bool, r: [f32; 4], label: &'static str) {
    if hot {
        OFFER.set(Some(Offer { id: fx::key(id), r: Rect::new(r[0], r[1], r[2], r[3]), label }));
    }
}

/// Opacidade aos `t` segundos de foco.
fn level(t: f32) -> f32 {
    ((t - WAIT) / FADE_IN).min(1.0 - (t - WAIT - HOLD) / FADE_OUT).clamp(0.0, 1.0)
}

impl State {
    /// Anda com o que foi oferecido neste quadro e devolve o que desenhar.
    fn step(&mut self, offered: Option<Offer>, now: Instant) -> [Option<(Offer, f32)>; 2] {
        let age = |since: Instant| now.saturating_duration_since(since).as_secs_f32();
        if self.at.map(|a| a.0.id) != offered.map(|o| o.id) {
            if let Some((o, since)) = self.at.take() {
                let a = level(age(since));
                self.leaving = (a > 0.0).then_some((o, a, now));
            }
            self.at = offered.map(|o| (o, now));
        } else if let (Some(a), Some(o)) = (&mut self.at, offered) {
            a.0 = o;
        }
        let leaving = self.leaving.and_then(|(o, a, since)| {
            let a = a * (1.0 - age(since) / FADE_OUT);
            (a > 0.0).then_some((o, a))
        });
        if leaving.is_none() {
            self.leaving = None;
        }
        [leaving, self.at.map(|(o, since)| (o, level(age(since))))]
    }

    /// Pede os quadros: seguidos enquanto esmaece, e um só na hora de entrar ou de sair.
    fn wake(&self, now: Instant) {
        if self.leaving.is_some() {
            fx::mark_busy();
        }
        let Some((_, since)) = self.at else { return };
        let t = now.saturating_duration_since(since).as_secs_f32();
        if t < WAIT {
            fx::frame_at(since + Duration::from_secs_f32(WAIT));
        } else if t < WAIT + FADE_IN || (WAIT + HOLD..WAIT + HOLD + FADE_OUT).contains(&t) {
            fx::mark_busy();
        } else if t < WAIT + HOLD {
            fx::frame_at(since + Duration::from_secs_f32(WAIT + HOLD));
        }
    }
}

/// Depois de todas as telas. `covered` = há algo por cima dos botões.
pub fn draw(p: &mut Painter<'_>, ch: usize, z: u32, covered: bool) {
    let offered = OFFER.take().filter(|_| !covered);
    let now = Instant::now();
    let shown = STATE.with(|s| {
        let s = &mut s.borrow_mut()[ch];
        let shown = s.step(offered, now);
        s.wake(now);
        shown
    });
    let (w, h) = p.size();
    // Pela altura também: numa TV 4K a 100% o nome não pode ficar miúdo.
    let k = p.s.max(h / 1080.0);
    for (o, a) in shown.into_iter().flatten() {
        if a <= 0.0 {
            continue;
        }
        let slot = format!("tip.{}", o.label);
        let st = Txt::new(17.0 * k, 600, white(a));
        let (tw, th) = p.measure(&slot, o.label, st);
        let (bw, bh) = (tw + 26.0 * k, th + 14.0 * k);
        let below = o.r.y + o.r.h * 0.5 < h * 0.5;
        // Entra vindo do botão.
        let slide = (1.0 - a) * 6.0 * k * if below { -1.0 } else { 1.0 };
        let x = (o.r.x + o.r.w * 0.5 - bw * 0.5).clamp(8.0 * k, (w - bw - 8.0 * k).max(8.0 * k));
        let y = if below { o.r.y + o.r.h + 10.0 * k } else { o.r.y - bh - 10.0 * k } + slide;
        let r = Rect::new(x, y, bw, bh);
        p.rect(z, r, bh * 0.5, [0.06, 0.06, 0.08, 0.94 * a]);
        p.stroke(z, r, bh * 0.5, 1.0, white(0.16 * a));
        p.mid(z + 1, &slot, o.label, st, x + 13.0 * k, y + bh * 0.5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entra_aos_2_s_e_sai_3_s_depois() {
        let mut s = State::default();
        let t0 = Instant::now();
        let o = Offer { id: 1, r: Rect::new(0.0, 0.0, 10.0, 10.0), label: "Home PC" };
        let mut at = |secs: f32| s.step(Some(o), t0 + Duration::from_secs_f32(secs))[1].map_or(0.0, |v| v.1);
        assert_eq!(at(0.0), 0.0);
        assert_eq!(at(1.9), 0.0);
        assert_eq!(at(2.5), 1.0);
        assert_eq!(at(4.9), 1.0);
        assert_eq!(at(5.4), 0.0);
        assert_eq!(at(30.0), 0.0, "não volta sem o foco sair");
    }

    #[test]
    fn ao_sair_do_botao_o_nome_esmaece() {
        let mut s = State::default();
        let t0 = Instant::now();
        let o = Offer { id: 1, r: Rect::new(0.0, 0.0, 10.0, 10.0), label: "Home PC" };
        s.step(Some(o), t0);
        s.step(Some(o), t0 + Duration::from_secs(3));
        let [leaving, now] = s.step(None, t0 + Duration::from_secs(3));
        assert!(now.is_none() && leaving.is_some_and(|l| l.1 > 0.9));
        assert!(s.step(None, t0 + Duration::from_secs(4))[0].is_none());
    }
}
