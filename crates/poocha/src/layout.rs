//! The split-tree layout model for panes.
//!
//! The tree holds panes in a binary tree. A leaf is one pane. A split
//! node holds two children on one axis. The model is pure: it has no
//! winit types and no GPU types.

/// The id of one pane.
pub type PaneId = u64;

/// The axis of a split.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SplitAxis {
    /// Vertical: the panes are side by side ("split right").
    Vertical,
    /// Horizontal: the panes are stacked ("split down").
    Horizontal,
}

/// A direction on the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    /// To the left.
    Left,
    /// To the right.
    Right,
    /// Up.
    Up,
    /// Down.
    Down,
}

/// The cells of one pane in the grid.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CellRect {
    /// The first column.
    pub x: usize,
    /// The first row.
    pub y: usize,
    /// The number of columns.
    pub cols: usize,
    /// The number of rows.
    pub rows: usize,
}

/// One node of the split tree.
enum Node {
    Leaf(PaneId),
    Split {
        axis: SplitAxis,
        first: Box<Node>,
        second: Box<Node>,
    },
}

impl Node {
    /// Collects the pane ids in tree order.
    fn collect_panes(&self, out: &mut Vec<PaneId>) {
        match self {
            Node::Leaf(pane) => out.push(*pane),
            Node::Split { first, second, .. } => {
                first.collect_panes(out);
                second.collect_panes(out);
            }
        }
    }

    /// Returns true when the pane is in this subtree.
    fn contains(&self, pane: PaneId) -> bool {
        match self {
            Node::Leaf(leaf) => *leaf == pane,
            Node::Split { first, second, .. } => first.contains(pane) || second.contains(pane),
        }
    }

    /// Splits the leaf with the given pane id. Returns false when the
    /// pane is not in this subtree.
    fn split(&mut self, pane: PaneId, axis: SplitAxis, new_pane: PaneId) -> bool {
        match self {
            Node::Leaf(leaf) => {
                if *leaf == pane {
                    *self = Node::Split {
                        axis,
                        first: Box::new(Node::Leaf(pane)),
                        second: Box::new(Node::Leaf(new_pane)),
                    };
                    true
                } else {
                    false
                }
            }
            Node::Split { first, second, .. } => {
                first.split(pane, axis, new_pane) || second.split(pane, axis, new_pane)
            }
        }
    }

    /// Removes the leaf with the given pane id from a split child.
    /// The sibling subtree takes the place of the split node.
    /// Returns the first pane of the sibling subtree in tree order.
    fn close_child(&mut self, pane: PaneId) -> Option<PaneId> {
        let Node::Split { first, second, .. } = self else {
            return None;
        };
        if matches!(first.as_ref(), Node::Leaf(leaf) if *leaf == pane) {
            let Node::Split { second, .. } = std::mem::replace(self, Node::Leaf(0)) else {
                unreachable!()
            };
            let mut panes = Vec::new();
            second.collect_panes(&mut panes);
            *self = *second;
            return panes.first().copied();
        }
        if matches!(second.as_ref(), Node::Leaf(leaf) if *leaf == pane) {
            let Node::Split { first, .. } = std::mem::replace(self, Node::Leaf(0)) else {
                unreachable!()
            };
            let mut panes = Vec::new();
            first.collect_panes(&mut panes);
            *self = *first;
            return panes.first().copied();
        }
        first.close_child(pane).or_else(|| second.close_child(pane))
    }

    /// Fills the layout list. The first child gets half the extent on
    /// the split axis. The second child gets the rest.
    fn layout(&self, rect: CellRect, out: &mut Vec<(PaneId, CellRect)>) {
        match self {
            Node::Leaf(pane) => out.push((*pane, rect)),
            Node::Split {
                axis,
                first,
                second,
            } => match axis {
                SplitAxis::Vertical => {
                    let first_cols = rect.cols / 2;
                    first.layout(
                        CellRect {
                            x: rect.x,
                            y: rect.y,
                            cols: first_cols,
                            rows: rect.rows,
                        },
                        out,
                    );
                    second.layout(
                        CellRect {
                            x: rect.x + first_cols,
                            y: rect.y,
                            cols: rect.cols - first_cols,
                            rows: rect.rows,
                        },
                        out,
                    );
                }
                SplitAxis::Horizontal => {
                    let first_rows = rect.rows / 2;
                    first.layout(
                        CellRect {
                            x: rect.x,
                            y: rect.y,
                            cols: rect.cols,
                            rows: first_rows,
                        },
                        out,
                    );
                    second.layout(
                        CellRect {
                            x: rect.x,
                            y: rect.y + first_rows,
                            cols: rect.cols,
                            rows: rect.rows - first_rows,
                        },
                        out,
                    );
                }
            },
        }
    }
}

/// The split tree. It holds the panes and the focus.
///
/// Pane ids come from the caller. The caller keeps them unique
/// across all tabs of a window, because the app keys its pane map
/// by pane id.
pub struct SplitTree {
    root: Option<Node>,
    focused: PaneId,
}

impl Default for SplitTree {
    fn default() -> Self {
        Self::new()
    }
}

impl SplitTree {
    /// Creates a tree with one pane. The pane has id 0 and has focus.
    pub fn new() -> SplitTree {
        SplitTree::with_pane(0)
    }

    /// Creates a tree with one pane with the given id. The pane has
    /// focus.
    pub fn with_pane(id: PaneId) -> SplitTree {
        SplitTree {
            root: Some(Node::Leaf(id)),
            focused: id,
        }
    }

    /// Returns the focused pane.
    ///
    /// # Panics
    ///
    /// Panics when the tree is empty. The app closes the window
    /// before the last pane closes, so it never calls this on an
    /// empty tree.
    pub fn focus(&self) -> PaneId {
        assert!(self.root.is_some(), "focus on an empty split tree");
        self.focused
    }

    /// Returns the pane ids in tree order.
    pub fn panes(&self) -> Vec<PaneId> {
        let mut out = Vec::new();
        if let Some(root) = &self.root {
            root.collect_panes(&mut out);
        }
        out
    }

    /// Returns true when the pane is in the tree.
    pub fn contains(&self, pane: PaneId) -> bool {
        self.root.as_ref().is_some_and(|root| root.contains(pane))
    }

    /// Splits the pane on the axis. The new pane gets the id
    /// `new_pane`, takes the second half, and does not get focus.
    /// Returns false when the pane is not in the tree; the tree then
    /// stays unchanged and the new id is not used.
    pub fn split(&mut self, pane: PaneId, axis: SplitAxis, new_pane: PaneId) -> bool {
        match &mut self.root {
            Some(root) => root.split(pane, axis, new_pane),
            None => false,
        }
    }

    /// Removes the pane. Returns the pane that gets focus, or `None`
    /// when the tree is now empty. When the closed pane had focus,
    /// the focus goes to the first pane of the sibling subtree. When
    /// the closed pane did not have focus, the focus stays. When the
    /// pane is not in the tree, the tree stays unchanged.
    pub fn close(&mut self, pane: PaneId) -> Option<PaneId> {
        let root = self.root.as_mut()?;
        if matches!(root, Node::Leaf(leaf) if *leaf == pane) {
            self.root = None;
            return None;
        }
        if let Some(sibling_focus) = root.close_child(pane)
            && self.focused == pane
        {
            self.focused = sibling_focus;
        }
        Some(self.focused)
    }

    /// Moves the focus to the pane. Returns false when the pane is
    /// not in the tree.
    pub fn set_focus(&mut self, pane: PaneId) -> bool {
        if self.contains(pane) {
            self.focused = pane;
            true
        } else {
            false
        }
    }

    /// Moves the focus to the geometric neighbor in the direction.
    /// The layout uses `cols` and `rows` cells. Returns false when
    /// there is no neighbor; the focus then stays.
    pub fn focus_direction(&mut self, dir: Direction, cols: usize, rows: usize) -> bool {
        let layout = self.layout(cols, rows);
        let Some((_, focus_rect)) = layout.iter().find(|(pane, _)| *pane == self.focused) else {
            return false;
        };
        let focus_center = center(focus_rect);
        let mut best: Option<(PaneId, u64, u64)> = None;
        for (pane, rect) in &layout {
            if *pane == self.focused {
                continue;
            }
            let cand_center = center(rect);
            let (along, perp) = axis_offsets(dir, focus_center, cand_center);
            if along <= 0 {
                continue;
            }
            let distance = (along * along + perp * perp) as u64;
            let perp = perp.unsigned_abs();
            let is_better = match &best {
                None => true,
                Some((_, best_perp, best_distance)) => {
                    (perp, distance) < (*best_perp, *best_distance)
                }
            };
            if is_better {
                best = Some((*pane, perp, distance));
            }
        }
        match best {
            Some((pane, _, _)) => {
                self.focused = pane;
                true
            }
            None => false,
        }
    }

    /// Returns the cells of each pane in tree order. Each split
    /// divides the extent on its axis in two equal parts. The
    /// remainder cells go to the second child.
    pub fn layout(&self, cols: usize, rows: usize) -> Vec<(PaneId, CellRect)> {
        let mut out = Vec::new();
        if let Some(root) = &self.root {
            root.layout(
                CellRect {
                    x: 0,
                    y: 0,
                    cols,
                    rows,
                },
                &mut out,
            );
        }
        out
    }
}

/// Returns the center of a rect in half-cell units. This keeps the
/// values as integers.
fn center(rect: &CellRect) -> (i64, i64) {
    (
        2 * rect.x as i64 + rect.cols as i64,
        2 * rect.y as i64 + rect.rows as i64,
    )
}

/// Returns the offset from `from` to `to` along the direction axis
/// and the perpendicular axis. A positive `along` value means that
/// `to` is strictly past `from` in the direction.
fn axis_offsets(dir: Direction, from: (i64, i64), to: (i64, i64)) -> (i64, i64) {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    match dir {
        Direction::Right => (dx, dy),
        Direction::Left => (-dx, dy),
        Direction::Down => (dy, dx),
        Direction::Up => (-dy, dx),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_tree_has_one_focused_pane() {
        let tree = SplitTree::new();
        assert_eq!(tree.panes(), vec![0]);
        assert_eq!(tree.focus(), 0);
    }

    #[test]
    fn split_right_shares_columns() {
        let mut tree = SplitTree::new();
        let b = 1;
        assert!(tree.split(0, SplitAxis::Vertical, b));
        let layout = tree.layout(81, 24);
        assert_eq!(
            layout,
            vec![
                (
                    0,
                    CellRect {
                        x: 0,
                        y: 0,
                        cols: 40,
                        rows: 24
                    }
                ),
                (
                    b,
                    CellRect {
                        x: 40,
                        y: 0,
                        cols: 41,
                        rows: 24
                    }
                ),
            ]
        );
        assert_eq!(tree.focus(), 0); // the new pane is not focused
    }

    #[test]
    fn split_down_shares_rows() {
        let mut tree = SplitTree::new();
        let b = 1;
        assert!(tree.split(0, SplitAxis::Horizontal, b));
        let layout = tree.layout(80, 25);
        assert_eq!(
            layout,
            vec![
                (
                    0,
                    CellRect {
                        x: 0,
                        y: 0,
                        cols: 80,
                        rows: 12
                    }
                ),
                (
                    b,
                    CellRect {
                        x: 0,
                        y: 12,
                        cols: 80,
                        rows: 13
                    }
                ),
            ]
        );
    }

    #[test]
    fn nested_split_only_splits_one_pane() {
        let mut tree = SplitTree::new();
        let b = 1;
        let c = 2;
        assert!(tree.split(0, SplitAxis::Vertical, b));
        assert!(tree.split(b, SplitAxis::Horizontal, c));
        let layout = tree.layout(80, 24);
        assert_eq!(
            layout,
            vec![
                (
                    0,
                    CellRect {
                        x: 0,
                        y: 0,
                        cols: 40,
                        rows: 24
                    }
                ),
                (
                    b,
                    CellRect {
                        x: 40,
                        y: 0,
                        cols: 40,
                        rows: 12
                    }
                ),
                (
                    c,
                    CellRect {
                        x: 40,
                        y: 12,
                        cols: 40,
                        rows: 12
                    }
                ),
            ]
        );
    }

    #[test]
    fn close_returns_focus_to_sibling() {
        let mut tree = SplitTree::new();
        let b = 1;
        assert!(tree.split(0, SplitAxis::Vertical, b));
        tree.set_focus(b);
        let focus = tree.close(b);
        assert_eq!(focus, Some(0));
        assert_eq!(tree.focus(), 0);
        assert_eq!(tree.panes(), vec![0]);
        // Layout is whole again.
        assert_eq!(
            tree.layout(80, 24),
            vec![(
                0,
                CellRect {
                    x: 0,
                    y: 0,
                    cols: 80,
                    rows: 24
                }
            )]
        );
    }

    #[test]
    fn close_last_pane_empties_the_tree() {
        let mut tree = SplitTree::new();
        assert_eq!(tree.close(0), None);
        assert!(tree.panes().is_empty());
    }

    #[test]
    fn close_unfocused_pane_keeps_focus() {
        let mut tree = SplitTree::new();
        let b = 1;
        assert!(tree.split(0, SplitAxis::Vertical, b));
        assert_eq!(tree.close(b), Some(0));
        assert_eq!(tree.focus(), 0);
    }

    #[test]
    fn split_of_a_missing_pane_returns_false() {
        let mut tree = SplitTree::new();
        assert!(!tree.split(9, SplitAxis::Vertical, 1));
        assert_eq!(tree.panes(), vec![0]);
    }

    #[test]
    fn focus_direction_finds_geometric_neighbor() {
        let mut tree = SplitTree::new();
        let b = 1;
        assert!(tree.split(0, SplitAxis::Vertical, b));
        assert!(tree.focus_direction(Direction::Right, 80, 24));
        assert_eq!(tree.focus(), b);
        assert!(!tree.focus_direction(Direction::Right, 80, 24)); // no further neighbor
        assert!(tree.focus_direction(Direction::Left, 80, 24));
        assert_eq!(tree.focus(), 0);
    }

    #[test]
    fn focus_direction_stacks_vertically() {
        let mut tree = SplitTree::new();
        let b = 1;
        assert!(tree.split(0, SplitAxis::Horizontal, b));
        assert!(tree.focus_direction(Direction::Down, 80, 24));
        assert_eq!(tree.focus(), b);
        assert!(tree.focus_direction(Direction::Up, 80, 24));
        assert_eq!(tree.focus(), 0);
    }
}
