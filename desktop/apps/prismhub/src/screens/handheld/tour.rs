//! O que o tutorial precisa saber do modo portátil: onde está cada coisa (pelos clicáveis do
//! último quadro, então vale para qualquer estilo e tamanho) e o que mudou desde o passo começar.

use prism_cat::tutorial::Step;

use super::paint::Rect;
use super::{Handheld, Hit, QuickItem};

impl Handheld {
    /// Jogo em foco e aba atual.
    pub fn tour_focus(&self) -> (u64, u64) {
        (self.list.get(self.index).map_or(u64::MAX, |&i| i as u64), self.tab as u64)
    }

    /// `(há jogos na tela, há mais de uma aba)`.
    pub fn tour_has(&self) -> (bool, bool) {
        (!self.list.is_empty(), self.tabs.len() > 1)
    }

    /// Volta à biblioteca limpa (sem painel, folha nem foco no cabeçalho ou na barra).
    pub fn tour_reset(&mut self) {
        if self.quick {
            self.set_quick(false);
        }
        if self.sheet {
            self.close_sheet();
        }
        self.set_header_focus(None);
        self.bar = None;
    }

    fn tour_hit(&self, step: Step, h: Hit) -> bool {
        match step {
            Step::Welcome => false,
            Step::Games => h == Hit::Card(self.index),
            Step::Tabs => matches!(h, Hit::Tab(_)),
            Step::Style => h == Hit::StyleCycle,
            Step::Favorite => matches!(h, Hit::Fav | Hit::More),
            Step::Menu => h == Hit::Menu,
            Step::Add => h == Hit::Quick(QuickItem::Add),
        }
    }

    /// Retângulo (px) do que o passo destaca, se estiver na tela.
    pub fn tour_rect(&self, step: Step, hits: &[(u32, Rect, Hit)]) -> Option<Rect> {
        hits.iter().filter(|(_, _, h)| self.tour_hit(step, *h)).map(|(_, r, _)| *r).reduce(|a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            Rect::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
        })
    }

    /// O clique em `(x, y)` é a ação que o passo ensina? No passo dos jogos vale outra capa (um
    /// clique na capa em destaque abriria o jogo).
    pub fn tour_click(&self, step: Step, hits: &[(u32, Rect, Hit)], x: f32, y: f32) -> bool {
        let Some(top) = Self::topmost(hits, x, y) else { return false };
        match step {
            Step::Games => matches!(top, Hit::Card(k) if k != self.index),
            Step::Tabs | Step::Style | Step::Menu => self.tour_hit(step, top),
            Step::Favorite => top == Hit::Fav,
            Step::Welcome | Step::Add => false,
        }
    }
}
