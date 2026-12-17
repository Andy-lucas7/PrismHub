//! Layout over taffy (flexbox + grid). The tree is built once per screen and
//! only recomputed when the viewport, DPI or content changes.

use crate::Rect;
use std::collections::HashMap;
use taffy::prelude::*;

pub use taffy::prelude as style;
pub use taffy::Style;

/// Stable id the app gives to a node (e.g. a hash of "row:recent/card:42").
pub type UiId = u64;

/// Per-node data kept beside the taffy node.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NodeInfo {
    pub id: UiId,
    /// Takes part in focus navigation.
    pub focusable: bool,
    /// Focus group (row, tab bar, panel...). `0` = no group.
    pub group: u32,
}

/// Builder description of one node.
#[derive(Clone, Debug, Default)]
pub struct Node {
    pub info: NodeInfo,
    pub style: Style,
    pub children: Vec<Node>,
}

impl Node {
    pub fn new(id: UiId, style: Style) -> Self {
        Self { info: NodeInfo { id, ..Default::default() }, style, children: Vec::new() }
    }
    pub fn focusable(mut self, group: u32) -> Self {
        self.info.focusable = true;
        self.info.group = group;
        self
    }
    pub fn child(mut self, c: Node) -> Self {
        self.children.push(c);
        self
    }
    pub fn children(mut self, cs: impl IntoIterator<Item = Node>) -> Self {
        self.children.extend(cs);
        self
    }
}

#[derive(Debug)]
pub enum LayoutError {
    Taffy(taffy::TaffyError),
    DuplicateId(UiId),
    UnknownId(UiId),
    NoRoot,
}

impl From<taffy::TaffyError> for LayoutError {
    fn from(e: taffy::TaffyError) -> Self {
        LayoutError::Taffy(e)
    }
}

impl std::fmt::Display for LayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LayoutError::Taffy(e) => write!(f, "taffy: {e}"),
            LayoutError::DuplicateId(id) => write!(f, "duplicate ui id {id}"),
            LayoutError::UnknownId(id) => write!(f, "unknown ui id {id}"),
            LayoutError::NoRoot => write!(f, "layout tree has no root"),
        }
    }
}

impl std::error::Error for LayoutError {}

/// Computed absolute placement of one node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub info: NodeInfo,
    pub rect: Rect,
    /// Depth in the tree (root = 0); also a stable paint order key.
    pub depth: u16,
}

/// Layout tree for one screen.
pub struct UiTree {
    taffy: TaffyTree<NodeInfo>,
    root: Option<NodeId>,
    ids: HashMap<UiId, NodeId>,
    placed: Vec<Placed>,
    index: HashMap<UiId, usize>,
    stack: Vec<(NodeId, f32, f32, u16)>,
}

impl Default for UiTree {
    fn default() -> Self {
        Self::new()
    }
}

impl UiTree {
    pub fn new() -> Self {
        Self {
            taffy: TaffyTree::new(),
            root: None,
            ids: HashMap::new(),
            placed: Vec::new(),
            index: HashMap::new(),
            stack: Vec::new(),
        }
    }

    /// Replaces the whole tree.
    pub fn build(&mut self, root: Node) -> Result<(), LayoutError> {
        self.taffy.clear();
        self.ids.clear();
        self.placed.clear();
        self.index.clear();
        let r = self.insert(root)?;
        self.root = Some(r);
        Ok(())
    }

    fn insert(&mut self, node: Node) -> Result<NodeId, LayoutError> {
        let mut kids = Vec::with_capacity(node.children.len());
        for c in node.children {
            kids.push(self.insert(c)?);
        }
        let id = self.taffy.new_with_children(node.style, &kids)?;
        self.taffy.set_node_context(id, Some(node.info))?;
        if self.ids.insert(node.info.id, id).is_some() {
            return Err(LayoutError::DuplicateId(node.info.id));
        }
        Ok(id)
    }

    /// Changes one node's style (e.g. an expanded card). Call [`compute`](Self::compute) after.
    pub fn set_style(&mut self, id: UiId, style: Style) -> Result<(), LayoutError> {
        let n = *self.ids.get(&id).ok_or(LayoutError::UnknownId(id))?;
        self.taffy.set_style(n, style)?;
        Ok(())
    }

    /// Computes layout for a viewport in physical pixels.
    pub fn compute(&mut self, width: f32, height: f32) -> Result<(), LayoutError> {
        let root = self.root.ok_or(LayoutError::NoRoot)?;
        self.taffy.compute_layout(
            root,
            Size { width: AvailableSpace::Definite(width), height: AvailableSpace::Definite(height) },
        )?;
        self.placed.clear();
        self.index.clear();
        self.stack.clear();
        self.stack.push((root, 0.0, 0.0, 0));
        // Pre-order walk so parents come before children (paint order).
        while let Some((n, ox, oy, depth)) = self.stack.pop() {
            let l = self.taffy.layout(n)?;
            let rect = Rect::new(ox + l.location.x, oy + l.location.y, l.size.width, l.size.height);
            let info = self.taffy.get_node_context(n).copied().unwrap_or_default();
            self.index.insert(info.id, self.placed.len());
            self.placed.push(Placed { info, rect, depth });
            let kids = self.taffy.children(n)?;
            for k in kids.into_iter().rev() {
                self.stack.push((k, rect.x, rect.y, depth.saturating_add(1)));
            }
        }
        Ok(())
    }

    /// All nodes in paint order, after [`compute`](Self::compute).
    pub fn placed(&self) -> &[Placed] {
        &self.placed
    }

    pub fn rect(&self, id: UiId) -> Option<Rect> {
        self.index.get(&id).map(|&i| self.placed[i].rect)
    }

    /// Focusable nodes with their rects, for [`crate::focus::FocusGraph::sync_rects`].
    pub fn focusables(&self) -> impl Iterator<Item = (UiId, u32, Rect)> + '_ {
        self.placed.iter().filter(|p| p.info.focusable).map(|p| (p.info.id, p.info.group, p.rect))
    }

    /// Top-most node under a point (for mouse/touch hit testing).
    pub fn hit(&self, x: f32, y: f32) -> Option<&Placed> {
        self.placed.iter().rev().find(|p| p.rect.contains(x, y))
    }
}

/// Small helpers so screens read like the design: `px(12.0)`, `row()`, `column()`.
pub mod helpers {
    use taffy::prelude::*;

    pub fn px(v: f32) -> LengthPercentage {
        length(v)
    }

    pub fn size(w: f32, h: f32) -> Size<Dimension> {
        Size { width: length(w), height: length(h) }
    }

    pub fn fill() -> Size<Dimension> {
        Size { width: percent(1.0), height: percent(1.0) }
    }

    pub fn pad(all: f32) -> Rect<LengthPercentage> {
        Rect { left: length(all), right: length(all), top: length(all), bottom: length(all) }
    }

    pub fn pad_xy(x: f32, y: f32) -> Rect<LengthPercentage> {
        Rect { left: length(x), right: length(x), top: length(y), bottom: length(y) }
    }

    pub fn row(gap: f32) -> Style {
        Style { flex_direction: FlexDirection::Row, gap: Size { width: length(gap), height: length(gap) }, ..Default::default() }
    }

    pub fn column(gap: f32) -> Style {
        Style {
            flex_direction: FlexDirection::Column,
            gap: Size { width: length(gap), height: length(gap) },
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::helpers::*;
    use super::*;

    fn card(id: UiId) -> Node {
        Node::new(id, Style { size: size(200.0, 300.0), flex_shrink: 0.0, ..Default::default() }).focusable(1)
    }

    #[test]
    fn row_of_cards_is_laid_out_left_to_right() {
        let mut t = UiTree::new();
        let root = Node::new(1, Style { size: fill(), padding: pad(40.0), ..column(0.0) })
            .child(Node::new(2, row(24.0)).children((10..14).map(card)));
        t.build(root).unwrap();
        t.compute(1920.0, 1080.0).unwrap();
        let r0 = t.rect(10).unwrap();
        let r1 = t.rect(11).unwrap();
        assert_eq!((r0.x, r0.y, r0.w, r0.h), (40.0, 40.0, 200.0, 300.0));
        assert_eq!(r1.x, 40.0 + 200.0 + 24.0);
        assert_eq!(t.focusables().count(), 4);
        assert_eq!(t.hit(50.0, 50.0).unwrap().info.id, 10);
        assert_eq!(t.placed()[0].info.id, 1);
    }

    #[test]
    fn duplicate_ids_are_rejected() {
        let mut t = UiTree::new();
        let root = Node::new(1, Style::default()).child(card(5)).child(card(5));
        assert!(matches!(t.build(root), Err(LayoutError::DuplicateId(5))));
    }

    #[test]
    fn set_style_relayouts() {
        let mut t = UiTree::new();
        t.build(Node::new(1, Style { size: fill(), ..row(0.0) }).child(card(2))).unwrap();
        t.compute(800.0, 600.0).unwrap();
        t.set_style(2, Style { size: size(400.0, 300.0), ..Default::default() }).unwrap();
        t.compute(800.0, 600.0).unwrap();
        assert_eq!(t.rect(2).unwrap().w, 400.0);
    }
}
