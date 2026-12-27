//! O desenho do tutorial: a tela escurece em volta do que está sendo ensinado, o foco desliza de
//! um elemento ao outro com mola, e o cartão do gato se acomoda onde não cobre o destaque.

use prism_cat::tutorial::{Device, Glyphs, Step, Tutorial};
use prism_cat::{Cat, CatPlacement};
use prism_ui::motion::Spring;
use prism_ui::tokens::SpringSpec;

use super::{CAT_Z, TITLE_FONT};
use crate::screens::tv::paint::{Anchor, Painter, R};

const CARD: (f32, f32) = (800.0, 264.0);
/// Coluna do gato, à esquerda do cartão.
const CAT_COL: f32 = 190.0;
const CAT_H: f32 = 116.0;
/// Margem da janela e distância entre o destaque e o cartão.
const EDGE: f32 = 24.0;
const GAP: f32 = 32.0;
/// Quase sem passar do ponto: o destaque chega e para.
const GLIDE: SpringSpec = SpringSpec { stiffness: 190.0, damping: 26.0, mass: 1.0 };
const DONE: [f32; 3] = [0.45, 0.91, 0.62];

#[derive(Clone, Copy)]
pub enum Press {
    Next,
    Back,
    Skip,
}

pub struct Coach {
    /// Foco: x, y, largura, altura.
    hole: [Spring; 4],
    card: [Spring; 2],
    fade: Spring,
    /// Já há uma posição de partida (a primeira não anima).
    placed: bool,
    t: f32,
    buttons: [Option<R>; 3],
}

impl Coach {
    pub fn new() -> Self {
        let s = || Spring::new(GLIDE, 0.0);
        let mut fade = s();
        fade.set_target(1.0);
        Self { hole: [s(), s(), s(), s()], card: [s(), s()], fade, placed: false, t: 0.0, buttons: [None; 3] }
    }

    pub fn opacity(&self) -> f32 {
        self.fade.value.clamp(0.0, 1.0)
    }

    pub fn step(&mut self, dt: f32, cat: &mut Cat) {
        self.t += dt;
        self.fade.step(dt);
        for s in self.hole.iter_mut().chain(self.card.iter_mut()) {
            s.step(dt);
        }
        // O gato olha para o que está destacado.
        let [x, y, w, h] = [0, 1, 2, 3].map(|i| self.hole[i].value);
        if w > 1.0 {
            let p = self.cat_place(1.0).to_units([x + w * 0.5, y + h * 0.5]);
            let eyes = prism_cat::shape::ORIGIN_EYES;
            cat.look_toward(p[0] - eyes[0], p[1] - eyes[1]);
        } else {
            cat.look_forward();
        }
    }

    pub fn cat_place(&self, k: f32) -> CatPlacement {
        let c = [self.card[0].value + CAT_COL * 0.5 + 8.0, self.card[1].value + CARD.1 * 0.5];
        CatPlacement::centered([c[0] * k, c[1] * k], CAT_H * k)
    }

    pub fn button_at(&self, x: f32, y: f32) -> Option<Press> {
        [Press::Next, Press::Back, Press::Skip].into_iter().zip(self.buttons).find(|(_, r)| r.is_some_and(|r| r.contains(x, y))).map(|(p, _)| p)
    }

    pub fn draw(&mut self, p: &mut Painter, tut: &Tutorial, anchor: Option<R>, device: Device, glyphs: Glyphs) {
        let a = self.opacity();
        // Sem alvo (boas-vindas) o foco fecha no meio da tela.
        let target = match anchor.filter(|_| tut.step() != Step::Welcome) {
            Some(r) => [r.x - 10.0, r.y - 10.0, r.w + 20.0, r.h + 20.0],
            None => [p.w * 0.5, p.h * 0.5, 0.0, 0.0],
        };
        let hole_now = (target[2] > 0.0).then(|| R::new(target[0], target[1], target[2], target[3]));
        let pos = place(hole_now, p.w, p.h);
        for (s, v) in self.hole.iter_mut().chain(self.card.iter_mut()).zip(target.into_iter().chain(pos)) {
            if self.placed {
                s.set_target(v);
            } else {
                s.snap(v);
            }
        }
        self.placed = true;

        let [x, y, w, h] = [0, 1, 2, 3].map(|i| self.hole[i].value);
        let dim = [0.0, 0.0, 0.0, 0.68 * a];
        if w > 1.0 && h > 1.0 {
            // Contorno grosso por fora do foco: escurece o resto com o canto redondo, num quad só.
            let far = p.w + p.h;
            let radius = (w.min(h) * 0.5).min(30.0);
            p.stroke(CAT_Z, R::new(x - far, y - far, w + far * 2.0, h + far * 2.0), radius + far, far, dim);
            let ring = if tut.completed() { [DONE[0], DONE[1], DONE[2], a] } else { [1.0, 1.0, 1.0, 0.95 * a] };
            p.stroke(CAT_Z + 1, R::new(x, y, w, h), radius, 3.0, ring);
            // Onda que sai do foco, chamando o olhar.
            let wave = (self.t / 1.6).fract();
            let o = 4.0 + 18.0 * wave;
            p.stroke(CAT_Z + 1, R::new(x - o, y - o, w + o * 2.0, h + o * 2.0), radius + o, 2.0, [ring[0], ring[1], ring[2], 0.5 * (1.0 - wave) * a]);
        } else {
            let full = R::new(0.0, 0.0, p.w, p.h);
            p.rect(CAT_Z, full, 0.0, dim);
        }

        let card = R::new(self.card[0].value, self.card[1].value, CARD.0, CARD.1);
        p.rect(CAT_Z + 2, card, 28.0, [0.07, 0.07, 0.086, 0.96 * a]);
        p.stroke(CAT_Z + 3, card, 28.0, 1.0, [1.0, 1.0, 1.0, 0.14 * a]);
        let tx = card.x + CAT_COL;
        let tw = card.w - CAT_COL - 36.0;

        // Passos: um traço por passo, o atual mais comprido.
        let (at, total) = tut.progress();
        if at > 0 {
            let mut px = tx;
            for i in 1..=total {
                let len = if i == at { 30.0 } else { 10.0 };
                p.rect(CAT_Z + 3, R::new(px, card.y + 30.0, len, 5.0), 2.5, [1.0, 1.0, 1.0, if i <= at { 0.95 } else { 0.25 } * a]);
                px += len + 6.0;
            }
        }
        if tut.completed() {
            p.text(CAT_Z + 3, "cat.tut.done", "Feito!", TITLE_FONT, 18.0, 700, card.x + card.w - 36.0, card.y + 20.0, Anchor::End, [DONE[0], DONE[1], DONE[2], a], 0.0);
        }
        p.text(CAT_Z + 3, "cat.tut.title", tut.title(), TITLE_FONT, 30.0, 700, tx, card.y + 48.0, Anchor::Start, [1.0, 1.0, 1.0, a], tw);
        p.text(CAT_Z + 3, "cat.tut.text", &tut.text(device, glyphs), "Inter", 19.0, 400, tx, card.y + 94.0, Anchor::Start, [1.0, 1.0, 1.0, 0.8 * a], tw);

        let by = card.y + card.h - 24.0 - 48.0;
        let next = R::new(card.x + card.w - 28.0 - 160.0, by, 160.0, 48.0);
        p.rect(CAT_Z + 3, next, 24.0, [1.0, 1.0, 1.0, a]);
        p.text(CAT_Z + 4, "cat.tut.next", tut.next_label(), TITLE_FONT, 19.0, 700, next.x + next.w * 0.5, by + 12.0, Anchor::Center, [0.0, 0.0, 0.0, a], 0.0);
        let back = tut.back_label().map(|label| {
            let r = R::new(next.x - 12.0 - 130.0, by, 130.0, 48.0);
            p.stroke(CAT_Z + 3, r, 24.0, 1.0, [1.0, 1.0, 1.0, 0.4 * a]);
            p.text(CAT_Z + 4, "cat.tut.back", label, TITLE_FONT, 19.0, 600, r.x + r.w * 0.5, by + 12.0, Anchor::Center, [1.0, 1.0, 1.0, a], 0.0);
            r
        });
        let skip = R::new(tx, by, 190.0, 48.0);
        let skip_text = match device {
            Device::Gamepad => "Pular (Start)",
            _ => "Pular tutorial",
        };
        p.text(CAT_Z + 4, "cat.tut.skip", skip_text, "Inter", 16.0, 500, tx, by + 14.0, Anchor::Start, [1.0, 1.0, 1.0, 0.55 * a], 0.0);
        self.buttons = [Some(next), back, Some(skip)];
    }
}

/// Canto do cartão: embaixo do destaque, em cima, à direita ou à esquerda, o primeiro que couber.
fn place(hole: Option<R>, w: f32, h: f32) -> [f32; 2] {
    let (cw, ch) = CARD;
    let mid = |v: f32, max: f32| v.clamp(EDGE, (max - EDGE).max(EDGE));
    let Some(t) = hole else { return [(w - cw) * 0.5, (h - ch) * 0.5] };
    let cx = mid(t.x + t.w * 0.5 - cw * 0.5, w - cw);
    let cy = mid(t.y + t.h * 0.5 - ch * 0.5, h - ch);
    let below = t.y + t.h + GAP;
    let above = t.y - GAP - ch;
    let right = t.x + t.w + GAP;
    let left = t.x - GAP - cw;
    if below + ch <= h - EDGE {
        [cx, below]
    } else if above >= EDGE {
        [cx, above]
    } else if right + cw <= w - EDGE {
        [right, cy]
    } else if left >= EDGE {
        [left, cy]
    } else {
        // Destaque enorme: o cartão vai para a metade oposta.
        [cx, if t.y + t.h * 0.5 > h * 0.5 { EDGE } else { h - EDGE - ch }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_never_covers_the_target_and_stays_on_screen() {
        let targets = [
            R::new(56.0, 44.0, 500.0, 52.0),      // abas
            R::new(565.0, 455.0, 790.0, 600.0),   // capa do carrossel
            R::new(1690.0, 960.0, 180.0, 70.0),   // ★ e ⋯
            R::new(63.0, 390.0, 520.0, 76.0),     // adicionar, no painel
            R::new(84.0, 848.0, 360.0, 66.0),     // Jogar ★ ⋯ do Destaque
        ];
        for t in targets {
            let [x, y] = place(Some(t), 1920.0, 1080.0);
            assert!(x >= 0.0 && y >= 0.0 && x + CARD.0 <= 1920.0 && y + CARD.1 <= 1080.0);
            let apart = x >= t.x + t.w || x + CARD.0 <= t.x || y >= t.y + t.h || y + CARD.1 <= t.y;
            assert!(apart, "cartão em {x},{y} cobre o alvo em {},{}", t.x, t.y);
        }
    }
}
