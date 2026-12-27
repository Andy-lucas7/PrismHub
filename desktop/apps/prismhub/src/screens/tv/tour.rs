//! O que o tutorial precisa saber do modo tela (ver `handheld::tour`). Tudo em unidades de design.

use prism_cat::tutorial::Step;

use super::paint::R;
use super::{Hit, TvScreen, Zone};

impl TvScreen {
    /// Jogo em foco e aba atual.
    pub fn tour_focus(&self) -> (u64, u64) {
        (self.view.get(self.i).map_or(u64::MAX, |&k| k as u64), self.tab as u64)
    }

    /// `(há jogos na tela, há mais de uma aba)`.
    pub fn tour_has(&self) -> (bool, bool) {
        (!self.view.is_empty(), self.tabs.len() > 1)
    }

    /// Volta à fileira de jogos, com a página do jogo recolhida.
    pub fn tour_reset(&mut self) {
        if self.expanded() {
            self.collapse();
        }
        self.set_header(None);
        self.zone = Zone::Row;
    }

    fn tour_hit(&self, step: Step, h: Hit) -> bool {
        match step {
            Step::Games => h == Hit::Tile(self.i),
            Step::Tabs => matches!(h, Hit::Tab(_)),
            Step::Style => h == Hit::Style,
            Step::Favorite => matches!(h, Hit::Play | Hit::Fav | Hit::More),
            Step::Menu => h == Hit::HomeLogo,
            Step::Welcome | Step::Add => false,
        }
    }

    pub fn tour_rect(&self, step: Step) -> Option<R> {
        self.hits.iter().filter(|(_, h)| self.tour_hit(step, *h)).map(|(r, _)| *r).reduce(|a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            R::new(x, y, (a.x + a.w).max(b.x + b.w) - x, (a.y + a.h).max(b.y + b.h) - y)
        })
    }

    pub fn tour_click(&self, step: Step, x: f32, y: f32) -> bool {
        let Some(top) = self.hits.iter().rev().find(|(r, _)| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h).map(|h| h.1) else {
            return false;
        };
        match step {
            Step::Games => matches!(top, Hit::Tile(i) if i != self.i),
            Step::Tabs | Step::Style | Step::Menu => self.tour_hit(step, top),
            Step::Favorite => top == Hit::Fav,
            Step::Welcome | Step::Add => false,
        }
    }
}
