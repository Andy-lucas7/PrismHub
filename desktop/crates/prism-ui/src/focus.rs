//! Spatial focus graph for controller/keyboard navigation.
//!
//! Rules (console-style, like the Android hub):
//! * Moving inside a group (a row, the tab bar) goes to the nearest item in
//!   that direction, optionally wrapping.
//! * Leaving a group goes to the nearest group in that direction and lands on
//!   the item that group last had focused (or the nearest one).
//! * A modal scope (Home panel, dialog) traps focus to its groups until popped.

use crate::layout::UiId;
use crate::{Direction, Rect};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Focusable {
    pub id: UiId,
    pub group: u32,
    pub rect: Rect,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroupConfig {
    /// Wrap from the last item to the first along the group's main axis.
    pub wrap: bool,
    /// When entering the group, restore its last focused item.
    pub remember: bool,
}

/// Result of a navigation request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// Focus moved from `from` to `to`.
    Moved { from: Option<UiId>, to: UiId },
    /// Nothing in that direction: the UI may play an edge "bump".
    Blocked,
}

#[derive(Default)]
pub struct FocusGraph {
    items: Vec<Focusable>,
    groups: HashMap<u32, GroupConfig>,
    last_in_group: HashMap<u32, UiId>,
    focused: Option<UiId>,
    /// Stack of modal scopes; each is the set of groups allowed while it is on top.
    scopes: Vec<Vec<u32>>,
    /// Focus to restore when a scope is popped.
    scope_return: Vec<Option<UiId>>,
}

impl FocusGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn configure_group(&mut self, group: u32, cfg: GroupConfig) {
        self.groups.insert(group, cfg);
    }

    /// Replaces the focusable set after a layout pass. Keeps the current focus if it still exists,
    /// otherwise falls back to the nearest item to where it was.
    pub fn sync_rects(&mut self, items: impl IntoIterator<Item = (UiId, u32, Rect)>) {
        let old = self.focused.and_then(|id| self.get(id)).map(|f| f.rect);
        self.items.clear();
        self.items.extend(items.into_iter().map(|(id, group, rect)| Focusable { id, group, rect }));
        if let Some(id) = self.focused {
            if self.get(id).is_none() {
                self.focused = old.and_then(|r| self.nearest_to(r.center()));
            }
        }
        if self.focused.is_none() {
            self.focused = self.items.iter().find(|f| self.allowed(f.group)).map(|f| f.id);
        }
    }

    pub fn focused(&self) -> Option<UiId> {
        self.focused
    }

    pub fn focused_rect(&self) -> Option<Rect> {
        self.focused.and_then(|id| self.get(id)).map(|f| f.rect)
    }

    pub fn get(&self, id: UiId) -> Option<&Focusable> {
        self.items.iter().find(|f| f.id == id)
    }

    /// Focuses `id` directly (mouse hover, touch, search result). Returns false if unknown or out of scope.
    pub fn focus(&mut self, id: UiId) -> bool {
        match self.get(id).copied() {
            Some(f) if self.allowed(f.group) => {
                self.set_focus(f);
                true
            }
            _ => false,
        }
    }

    /// Opens a modal scope limited to `groups`, focusing its first item.
    pub fn push_scope(&mut self, groups: &[u32]) {
        self.scope_return.push(self.focused);
        self.scopes.push(groups.to_vec());
        let first = groups
            .iter()
            .find_map(|g| self.last_in_group.get(g).copied().filter(|id| self.get(*id).is_some()))
            .or_else(|| self.items.iter().find(|f| groups.contains(&f.group)).map(|f| f.id));
        self.focused = first;
    }

    /// Closes the top scope and restores the focus that was active before it.
    pub fn pop_scope(&mut self) {
        if self.scopes.pop().is_some() {
            let back = self.scope_return.pop().flatten();
            self.focused = back.filter(|id| self.get(*id).is_some());
        }
    }

    pub fn in_scope(&self) -> bool {
        !self.scopes.is_empty()
    }

    fn allowed(&self, group: u32) -> bool {
        self.scopes.last().map_or(true, |s| s.contains(&group))
    }

    fn set_focus(&mut self, f: Focusable) {
        self.focused = Some(f.id);
        self.last_in_group.insert(f.group, f.id);
    }

    fn nearest_to(&self, (cx, cy): (f32, f32)) -> Option<UiId> {
        self.items
            .iter()
            .filter(|f| self.allowed(f.group))
            .min_by(|a, b| {
                let da = dist2(a.rect.center(), (cx, cy));
                let db = dist2(b.rect.center(), (cx, cy));
                da.total_cmp(&db)
            })
            .map(|f| f.id)
    }

    /// Moves focus one step in `dir`.
    pub fn navigate(&mut self, dir: Direction) -> Move {
        let Some(cur) = self.focused.and_then(|id| self.get(id)).copied() else {
            return match self.items.iter().find(|f| self.allowed(f.group)).copied() {
                Some(f) => {
                    self.set_focus(f);
                    Move::Moved { from: None, to: f.id }
                }
                None => Move::Blocked,
            };
        };

        // 1) Same group, in direction.
        if let Some(t) = self.best(cur, dir, |f| f.group == cur.group && cur.group != 0) {
            self.set_focus(t);
            return Move::Moved { from: Some(cur.id), to: t.id };
        }
        // 2) Wrap inside the group.
        let cfg = self.groups.get(&cur.group).copied().unwrap_or_default();
        if cfg.wrap && cur.group != 0 {
            if let Some(t) = self.wrap_target(cur, dir) {
                self.set_focus(t);
                return Move::Moved { from: Some(cur.id), to: t.id };
            }
        }
        // 3) Another group (or ungrouped item) in that direction.
        if let Some(t) = self.best(cur, dir, |f| f.group != cur.group || f.group == 0) {
            let target_cfg = self.groups.get(&t.group).copied().unwrap_or_default();
            let target = if target_cfg.remember && t.group != 0 {
                self.last_in_group
                    .get(&t.group)
                    .and_then(|id| self.get(*id))
                    .copied()
                    .filter(|f| self.allowed(f.group))
                    .unwrap_or(t)
            } else {
                t
            };
            self.set_focus(target);
            return Move::Moved { from: Some(cur.id), to: target.id };
        }
        Move::Blocked
    }

    /// Best candidate in `dir` from `cur`: must lie in the half-plane, scored by
    /// distance along the axis plus a weighted cross-axis offset, with a bonus for overlap.
    fn best(&self, cur: Focusable, dir: Direction, pred: impl Fn(&Focusable) -> bool) -> Option<Focusable> {
        let a = cur.rect;
        self.items
            .iter()
            .filter(|f| f.id != cur.id && self.allowed(f.group) && pred(f))
            .filter_map(|f| score(a, f.rect, dir).map(|s| (s, *f)))
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .map(|(_, f)| f)
    }

    fn wrap_target(&self, cur: Focusable, dir: Direction) -> Option<Focusable> {
        let (cx, cy) = cur.rect.center();
        let same = self.items.iter().filter(|f| f.group == cur.group && f.id != cur.id);
        // Farthest item on the opposite side, closest on the cross axis.
        let key = |f: &&Focusable| {
            let (x, y) = f.rect.center();
            match dir {
                Direction::Right => (x, (y - cy).abs()),
                Direction::Left => (-x, (y - cy).abs()),
                Direction::Down => (y, (x - cx).abs()),
                Direction::Up => (-y, (x - cx).abs()),
            }
        };
        let opposite = match dir {
            Direction::Right => |f: &Focusable, c: &Focusable| f.rect.center().0 < c.rect.center().0,
            Direction::Left => |f: &Focusable, c: &Focusable| f.rect.center().0 > c.rect.center().0,
            Direction::Down => |f: &Focusable, c: &Focusable| f.rect.center().1 < c.rect.center().1,
            Direction::Up => |f: &Focusable, c: &Focusable| f.rect.center().1 > c.rect.center().1,
        };
        same.filter(|f| opposite(f, &cur))
            .min_by(|a, b| {
                let (ka, kb) = (key(a), key(b));
                ka.0.total_cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
            })
            .copied()
    }
}

fn dist2(a: (f32, f32), b: (f32, f32)) -> f32 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    dx * dx + dy * dy
}

/// Lower is better; `None` if `b` is not in direction `dir` from `a`.
fn score(a: Rect, b: Rect, dir: Direction) -> Option<f32> {
    let (acx, acy) = a.center();
    let (bcx, bcy) = b.center();
    let eps = 0.5;
    let (main, cross, overlap) = match dir {
        Direction::Right => (b.x - a.right(), (bcy - acy).abs(), overlap(a.y, a.bottom(), b.y, b.bottom())),
        Direction::Left => (a.x - b.right(), (bcy - acy).abs(), overlap(a.y, a.bottom(), b.y, b.bottom())),
        Direction::Down => (b.y - a.bottom(), (bcx - acx).abs(), overlap(a.x, a.right(), b.x, b.right())),
        Direction::Up => (a.y - b.bottom(), (bcx - acx).abs(), overlap(a.x, a.right(), b.x, b.right())),
    };
    // Must be ahead: either fully past the edge, or (for overlapping/scaled cards) center ahead.
    let center_ahead = match dir {
        Direction::Right => bcx > acx + eps,
        Direction::Left => bcx < acx - eps,
        Direction::Down => bcy > acy + eps,
        Direction::Up => bcy < acy - eps,
    };
    if !center_ahead {
        return None;
    }
    // Items overlapping on the cross axis (same row/column) weigh the offset less.
    let cross_weight = if overlap > 0.0 { 2.0 } else { 3.0 };
    Some(main.max(0.0) + cross * cross_weight)
}

fn overlap(a0: f32, a1: f32, b0: f32, b1: f32) -> f32 {
    (a1.min(b1) - a0.max(b0)).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tab bar (group 1) on top, two rows of cards (groups 2 and 3).
    fn screen() -> FocusGraph {
        let mut g = FocusGraph::new();
        g.configure_group(2, GroupConfig { wrap: false, remember: true });
        g.configure_group(3, GroupConfig { wrap: true, remember: true });
        let mut items = vec![];
        for i in 0..3 {
            items.push((100 + i, 1, Rect::new(40.0 + i as f32 * 160.0, 20.0, 140.0, 40.0)));
        }
        for i in 0..5 {
            items.push((200 + i, 2, Rect::new(40.0 + i as f32 * 220.0, 120.0, 200.0, 260.0)));
            items.push((300 + i, 3, Rect::new(40.0 + i as f32 * 220.0, 420.0, 200.0, 260.0)));
        }
        g.sync_rects(items);
        g
    }

    #[test]
    fn moves_inside_a_row_and_blocks_at_edge() {
        let mut g = screen();
        g.focus(200);
        assert_eq!(g.navigate(Direction::Right), Move::Moved { from: Some(200), to: 201 });
        g.focus(204);
        assert_eq!(g.navigate(Direction::Right), Move::Blocked);
    }

    #[test]
    fn wrapping_row_wraps() {
        let mut g = screen();
        g.focus(304);
        assert_eq!(g.navigate(Direction::Right), Move::Moved { from: Some(304), to: 300 });
    }

    #[test]
    fn leaving_and_returning_to_a_row_restores_its_item() {
        let mut g = screen();
        g.focus(203);
        g.navigate(Direction::Down); // to row 3, nearest = 303
        assert_eq!(g.focused(), Some(303));
        g.navigate(Direction::Left); // 302
        g.navigate(Direction::Up); // back to row 2 -> remembered 203
        assert_eq!(g.focused(), Some(203));
    }

    #[test]
    fn up_from_row_reaches_tab_bar() {
        let mut g = screen();
        g.focus(200);
        g.navigate(Direction::Up);
        assert_eq!(g.focused(), Some(100));
    }

    #[test]
    fn modal_scope_traps_and_restores() {
        let mut g = screen();
        g.focus(202);
        g.push_scope(&[1]);
        assert_eq!(g.focused(), Some(100));
        assert_eq!(g.navigate(Direction::Down), Move::Blocked);
        assert!(!g.focus(300));
        g.pop_scope();
        assert_eq!(g.focused(), Some(202));
    }

    #[test]
    fn sync_keeps_or_relocates_focus() {
        let mut g = screen();
        g.focus(204);
        // Row shrinks: 204 disappears, focus goes to nearest.
        g.sync_rects((0..4).map(|i| (200 + i, 2, Rect::new(40.0 + i as f32 * 220.0, 120.0, 200.0, 260.0))));
        assert_eq!(g.focused(), Some(203));
    }
}
