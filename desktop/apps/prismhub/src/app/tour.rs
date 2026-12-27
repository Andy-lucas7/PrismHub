//! Liga o tutorial ao hub: o que cada botão faz nele, o que mudou na tela, onde fica o destaque
//! e o que precisa voltar ao lugar quando o passo termina.

use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};

use prism_cat::tutorial::{Available, Button, Device, Glyphs, Response, Step, World};
use prism_ui::input::{InputSource, NavAction};
use prism_ui::Direction;

use super::App;
use crate::screens::handheld::paint::Rect;
use crate::screens::handheld::prefs::LibraryStyle;

/// O passo em andamento e as preferências como estavam quando ele começou.
pub(super) struct TourMemo {
    step: Step,
    style: Option<LibraryStyle>,
    favorites: BTreeSet<String>,
}

fn button(a: NavAction) -> Button {
    match a {
        NavAction::Confirm => Button::Confirm,
        NavAction::Back => Button::Back,
        NavAction::Start => Button::Skip,
        NavAction::Move(Direction::Left) => Button::Left,
        NavAction::Move(Direction::Right) => Button::Right,
        NavAction::Move(Direction::Up) => Button::Up,
        NavAction::Move(Direction::Down) => Button::Down,
        NavAction::TabPrev => Button::TabPrev,
        NavAction::TabNext => Button::TabNext,
        NavAction::PagePrev => Button::PagePrev,
        NavAction::PageNext => Button::PageNext,
        NavAction::Favorite => Button::Favorite,
        NavAction::Home => Button::Home,
        _ => Button::Other,
    }
}

impl App {
    pub(super) fn tour_have(&self) -> Available {
        let (games, tabs) = if self.handheld.is_active() { self.handheld.tour_has() } else { self.tv.tour_has() };
        Available { games, tabs }
    }

    /// Ação do controle ou teclado com o tutorial aberto. `true` = a ação não segue para o hub.
    pub(super) fn tour_action(&mut self, a: NavAction) -> bool {
        if self.cat.intro_active() || !self.cat.tutorial_active() {
            return false;
        }
        let vertical = matches!(self.handheld.style(), LibraryStyle::Grid | LibraryStyle::Gallery);
        match self.cat.tutorial_button(button(a), vertical) {
            Response::Used => true,
            Response::Pass => false,
            Response::CycleStyle => {
                self.handheld.cycle_style();
                true
            }
        }
    }

    /// O clique em `(x, y)` (px) é a ação que o passo ensina e deve chegar ao hub.
    pub(super) fn tour_passes(&self, x: f32, y: f32) -> bool {
        let Some(step) = self.cat.tutorial_step() else { return false };
        if self.handheld_pointer() {
            self.handheld.tour_click(step, &self.hits, x, y)
        } else {
            let k = self.tv_k();
            self.tv.tour_click(step, x / k, y / k)
        }
    }

    /// Um quadro do tutorial: arruma a tela na troca de passo e observa a ação.
    pub(super) fn tour_tick(&mut self, dt: f32) {
        let step = self.cat.tutorial_step();
        if self.tour.as_ref().map(|m| m.step) != step {
            if let Some(memo) = self.tour.take() {
                self.tour_restore(memo);
            }
            // Cada passo começa da biblioteca limpa; o último mora dentro do painel.
            if step != Some(Step::Add) {
                self.handheld.tour_reset();
                self.tv.tour_reset();
            }
            match step {
                Some(Step::Add) => self.handheld.open_quick(),
                Some(_) => {}
                None => return,
            }
            self.tour = step.map(|step| TourMemo { step, style: self.handheld.prefs.style, favorites: self.handheld.prefs.favorites.clone() });
        }
        if step.is_some() {
            let world = self.tour_world();
            self.cat.tutorial_observe(world, dt);
        }
    }

    /// O que foi mexido só para experimentar volta como estava.
    fn tour_restore(&mut self, memo: TourMemo) {
        let prefs = &mut self.handheld.prefs;
        let changed = match memo.step {
            Step::Style if prefs.style != memo.style => {
                prefs.style = memo.style;
                true
            }
            Step::Favorite if prefs.favorites != memo.favorites => {
                prefs.favorites = memo.favorites;
                true
            }
            _ => false,
        };
        if changed {
            prefs.save();
        }
    }

    fn tour_world(&self) -> World {
        let (focus, tab) = if self.handheld.is_active() { self.handheld.tour_focus() } else { self.tv.tour_focus() };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.handheld.prefs.favorites.hash(&mut h);
        World { focus, tab, style: self.handheld.style() as u64, favorites: h.finish(), menu_open: self.handheld.quick_open() }
    }

    /// Onde está, em px, o que o passo destaca no quadro que acabou de ser desenhado.
    pub(super) fn tour_anchor(&self) -> Option<Rect> {
        let step = self.cat.tutorial_step()?;
        if let Some(r) = self.handheld.tour_rect(step, &self.hits) {
            return Some(r);
        }
        if self.handheld.is_active() {
            return None;
        }
        let k = self.tv_k();
        self.tv.tour_rect(step).map(|r| Rect::new(r.x * k, r.y * k, r.w * k, r.h * k))
    }

    pub(super) fn tour_hints(&self) -> (Device, Glyphs) {
        let device = match self.input.last_source() {
            InputSource::Keyboard => Device::Keyboard,
            InputSource::Gamepad => Device::Gamepad,
            InputSource::Pointer => Device::Pointer,
        };
        let g = |a| self.input.glyph(a);
        let glyphs = Glyphs {
            confirm: g(NavAction::Confirm),
            back: g(NavAction::Back),
            tab_prev: g(NavAction::TabPrev),
            tab_next: g(NavAction::TabNext),
            favorite: g(NavAction::Favorite),
        };
        (device, glyphs)
    }
}
