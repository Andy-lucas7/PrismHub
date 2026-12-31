//! PrismHub UI foundation.
//!
//! Window- and GPU-free building blocks that the app wires to `nivra`:
//!
//! * [`layout`]: a thin wrapper over taffy. Build a tree of [`layout::Node`]s,
//!   compute it for a viewport, read absolute [`Rect`]s back.
//! * [`focus`]: spatial focus graph for controller/keyboard navigation, with
//!   groups (rows, tabs, panels), per-group memory and modal scopes.
//! * [`input`]: neutral input vocabulary ([`input::NavAction`]), keyboard and
//!   gamepad mapping, key-repeat and stick-to-direction handling.
//! * [`motion`]: damped springs and eased tweens driven by
//!   [`tokens::MotionTokens`] (the shared `motion.tokens.json`).
//! * `sdl` (feature `sdl3`): reads gamepads through SDL3 into [`input::NavAction`]s.
//!
//! Integration contract (per frame, no allocation in steady state):
//! 1. Feed platform events to [`input::InputRouter`] (keys, gamepad buttons,
//!    stick axes) and call [`input::InputRouter::poll`] with the frame time.
//! 2. On viewport/content change only, rebuild or update the [`layout::UiTree`],
//!    call [`layout::UiTree::compute`] and re-register focusables with
//!    [`focus::FocusGraph::sync_rects`].
//! 3. Apply each action to [`focus::FocusGraph::navigate`] / app handlers.
//! 4. Step springs with [`motion::Spring::step`]; while any is not settled,
//!    ask the engine for another frame, otherwise let it sleep.

pub mod focus;
pub mod input;
pub mod layout;
pub mod motion;
pub mod pointer;
pub mod tokens;

#[cfg(feature = "sdl3")]
pub mod sdl;

/// Axis-aligned rectangle in physical pixels, origin at the top-left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }
}

/// Four-way direction used by navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}
