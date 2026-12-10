//! The tab strip model.
//!
//! Each tab owns one split tree. The model is pure: it has no winit
//! types and no GPU types.

use crate::layout::{PaneId, SplitTree};

/// The id of one tab.
pub type TabId = u64;

/// One tab. A tab holds one split tree.
pub struct Tab {
    /// The id of the tab.
    pub id: TabId,
    /// The title in the tab strip.
    pub title: String,
    /// True when the tab has output that the user did not see yet.
    pub activity: bool,
    /// The split tree of the tab.
    pub tree: SplitTree,
}

impl Tab {
    /// Creates a tab with the given id. The title is "poocha". The
    /// tab has one pane with the given pane id.
    fn new(id: TabId, first_pane: PaneId) -> Tab {
        Tab {
            id,
            title: "poocha".to_string(),
            activity: false,
            tree: SplitTree::with_pane(first_pane),
        }
    }
}

/// The tab strip. It holds the tabs and the active tab index. It
/// also allocates the pane ids, so pane ids are unique across all
/// tabs of the window.
pub struct TabStrip {
    tabs: Vec<Tab>,
    active: usize,
    next_id: TabId,
    next_pane_id: PaneId,
}

impl Default for TabStrip {
    fn default() -> Self {
        Self::new()
    }
}

impl TabStrip {
    /// Creates a strip with one tab. The tab has id 0, the title
    /// "poocha", and is active. Its pane has id 0.
    pub fn new() -> TabStrip {
        TabStrip {
            tabs: vec![Tab::new(0, 0)],
            active: 0,
            next_id: 1,
            next_pane_id: 1,
        }
    }

    /// Returns the tabs in strip order.
    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    /// Returns the index of the active tab.
    pub fn active_index(&self) -> usize {
        self.active
    }

    /// Returns the active tab.
    ///
    /// # Panics
    ///
    /// Panics when the strip is empty. The app closes the window
    /// before the last tab closes, so it never calls this on an
    /// empty strip.
    pub fn active(&self) -> &Tab {
        &self.tabs[self.active]
    }

    /// Returns the active tab as mutable.
    ///
    /// # Panics
    ///
    /// Panics when the strip is empty.
    pub fn active_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    /// Returns the tab with the given id as mutable, or `None` when
    /// the tab is not in the strip.
    pub fn get_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|tab| tab.id == id)
    }

    /// Adds a tab with the title "poocha". The new tab has one pane
    /// with a fresh pane id. The new tab becomes active. Returns the
    /// id of the new tab. Ids increase.
    pub fn new_tab(&mut self) -> TabId {
        let id = self.next_id;
        self.next_id += 1;
        let pane = self.alloc_pane();
        self.tabs.push(Tab::new(id, pane));
        self.active = self.tabs.len() - 1;
        id
    }

    /// Returns a fresh pane id. Pane ids are unique across all tabs
    /// of the strip. The app uses this for split panes.
    pub fn alloc_pane(&mut self) -> PaneId {
        let pane = self.next_pane_id;
        self.next_pane_id += 1;
        pane
    }

    /// Removes the tab. Returns the id of the tab that is active
    /// after the close: the neighbor on the left, else the neighbor
    /// on the right. Returns `None` when the strip is now empty.
    /// When the closed tab was not active, the active tab stays.
    /// When the tab is not in the strip, the strip stays unchanged.
    pub fn close(&mut self, id: TabId) -> Option<TabId> {
        let index = self.tabs.iter().position(|tab| tab.id == id)?;
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.active = 0;
            return None;
        }
        if index < self.active {
            self.active -= 1;
        } else if index == self.active {
            if index > 0 {
                // The left neighbor becomes active.
                self.active = index - 1;
            } else {
                // No left neighbor: the tab now at `index` (the
                // former right neighbor) becomes active.
                self.active = 0;
            }
        }
        Some(self.tabs[self.active].id)
    }

    /// Makes the tab active. Clears the activity flag of the tab.
    /// Returns false when the tab is not in the strip.
    pub fn select(&mut self, id: TabId) -> bool {
        let Some(index) = self.tabs.iter().position(|tab| tab.id == id) else {
            return false;
        };
        self.select_index(index)
    }

    /// Makes the tab at the index active. Clears the activity flag
    /// of the tab. Returns false when the index is out of range.
    pub fn select_index(&mut self, index: usize) -> bool {
        if index >= self.tabs.len() {
            return false;
        }
        self.active = index;
        self.tabs[index].activity = false;
        true
    }

    /// Makes the next tab active. Wraps around at the end.
    pub fn next(&mut self) {
        if !self.tabs.is_empty() {
            let next = (self.active + 1) % self.tabs.len();
            self.select_index(next);
        }
    }

    /// Makes the previous tab active. Wraps around at the start.
    pub fn prev(&mut self) {
        if !self.tabs.is_empty() {
            let prev = (self.active + self.tabs.len() - 1) % self.tabs.len();
            self.select_index(prev);
        }
    }

    /// Moves the active tab by `delta` positions in the strip. A
    /// negative delta moves to the left. The move is clamped at both
    /// ends. The tab stays active.
    pub fn move_active(&mut self, delta: i32) {
        if self.tabs.is_empty() {
            return;
        }
        let len = self.tabs.len() as i32;
        let new_index = (self.active as i32 + delta).clamp(0, len - 1) as usize;
        if new_index != self.active {
            let tab = self.tabs.remove(self.active);
            self.tabs.insert(new_index, tab);
            self.active = new_index;
        }
    }

    /// Sets the title of the tab. Does nothing when the tab is not
    /// in the strip.
    pub fn set_title(&mut self, id: TabId, title: String) {
        if let Some(tab) = self.get_mut(id) {
            tab.title = title;
        }
    }

    /// Sets the activity flag of the tab. Does nothing when the tab
    /// is active or not in the strip.
    pub fn mark_activity(&mut self, id: TabId) {
        if self.tabs.is_empty() {
            return;
        }
        let active_id = self.tabs[self.active].id;
        if id != active_id
            && let Some(tab) = self.get_mut(id)
        {
            tab.activity = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_strip_has_one_active_tab() {
        let strip = TabStrip::new();
        assert_eq!(strip.tabs().len(), 1);
        assert_eq!(strip.active_index(), 0);
        assert_eq!(strip.active().title, "poocha");
    }

    #[test]
    fn new_tab_becomes_active() {
        let mut strip = TabStrip::new();
        let id = strip.new_tab();
        assert_eq!(strip.tabs().len(), 2);
        assert_eq!(strip.active().id, id);
    }

    #[test]
    fn pane_ids_are_unique_across_tabs() {
        let mut strip = TabStrip::new();
        strip.new_tab();
        let third = strip.alloc_pane();
        let mut panes: Vec<u64> = strip
            .tabs()
            .iter()
            .flat_map(|tab| tab.tree.panes())
            .collect();
        panes.push(third);
        let mut unique = panes.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(panes.len(), unique.len());
    }

    #[test]
    fn close_active_tab_activates_left_neighbor() {
        let mut strip = TabStrip::new();
        let b = strip.new_tab();
        let _c = strip.new_tab();
        let active = strip.close(_c);
        assert_eq!(active, Some(b));
        assert_eq!(strip.active().id, b);
    }

    #[test]
    fn close_middle_active_tab_activates_left_neighbor() {
        let mut strip = TabStrip::new();
        let a = strip.active().id;
        let b = strip.new_tab();
        let _c = strip.new_tab();
        strip.select(b);
        let active = strip.close(b);
        assert_eq!(active, Some(a));
        assert_eq!(strip.active().id, a);
        assert_eq!(strip.tabs().len(), 2);
    }

    #[test]
    fn close_last_tab_empties_the_strip() {
        let mut strip = TabStrip::new();
        let only = strip.active().id;
        assert_eq!(strip.close(only), None);
        assert!(strip.tabs().is_empty());
    }

    #[test]
    fn next_and_prev_wrap_around() {
        let mut strip = TabStrip::new();
        let a = strip.active().id;
        let b = strip.new_tab();
        strip.prev();
        assert_eq!(strip.active().id, a);
        strip.prev();
        assert_eq!(strip.active().id, b);
        strip.next();
        assert_eq!(strip.active().id, a);
    }

    #[test]
    fn move_active_reorders_and_clamps() {
        let mut strip = TabStrip::new();
        let a = strip.active().id;
        let b = strip.new_tab();
        strip.move_active(-1);
        assert_eq!(strip.tabs()[0].id, b);
        strip.move_active(-1); // clamped, no change
        assert_eq!(strip.tabs()[0].id, b);
        strip.move_active(1);
        assert_eq!(strip.tabs()[0].id, a);
        assert_eq!(strip.tabs()[1].id, b);
    }

    #[test]
    fn activity_marks_inactive_tabs_only() {
        let mut strip = TabStrip::new();
        let a = strip.active().id;
        let b = strip.new_tab();
        strip.mark_activity(b); // active: no-op
        assert!(!strip.active().activity);
        strip.mark_activity(a);
        assert!(strip.tabs()[0].activity);
        strip.select(a); // selecting clears the flag
        assert!(!strip.tabs()[0].activity);
    }

    #[test]
    fn set_title_updates_the_tab() {
        let mut strip = TabStrip::new();
        let id = strip.active().id;
        strip.set_title(id, "vim".to_string());
        assert_eq!(strip.active().title, "vim");
    }
}
