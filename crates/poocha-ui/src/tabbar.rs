//! The tab bar: one egui panel at the top of the window.
//!
//! The geometry is a pure function (`layout` and `hit`), so the
//! tests run without an egui context. `show` draws the rectangles
//! from `layout` and maps clicks with `hit`, so the tested geometry
//! is the production geometry.

use egui::{Context, Rect};

use crate::text::{TextKey, text};

/// The height of the tab bar in points. The app reserves the same
/// height in physical pixels (points times the scale factor).
pub const BAR_HEIGHT: f32 = 28.0;
/// The maximum width of one tab in points.
const TAB_MAX_WIDTH: f32 = 180.0;
/// The minimum width of one tab in points.
const TAB_MIN_WIDTH: f32 = 56.0;
/// The width of the close button strip at the right of a tab.
const CLOSE_WIDTH: f32 = 20.0;
/// The width of the new-tab button.
const NEW_BUTTON_WIDTH: f32 = 28.0;

/// One tab in the bar. The binary builds these from its tab strip;
/// the UI crate does not depend on the binary.
pub struct TabBarItem {
    /// The tab id.
    pub id: u64,
    /// The tab title.
    pub title: String,
    /// True when this tab is active.
    pub active: bool,
    /// True when the tab has unseen output.
    pub activity: bool,
}

/// The user action that a click in the tab bar triggered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabBarAction {
    /// Selects the tab with this id.
    Select(u64),
    /// Closes the tab with this id.
    Close(u64),
    /// Opens a new tab.
    New,
}

/// The rectangles of one tab: the whole tab and its close button.
pub struct TabLayout {
    /// The tab id.
    pub id: u64,
    /// The rect of the whole tab.
    pub rect: Rect,
    /// The rect of the close button inside the tab.
    pub close: Rect,
}

/// One row of tab rectangles, left to right, plus the rectangle of
/// the trailing new-tab button. All coordinates are in points, with
/// the origin at the left top of the bar.
pub struct TabBarLayout {
    /// One entry per tab, in bar order.
    pub tabs: Vec<TabLayout>,
    /// The rect of the new-tab button.
    pub new_button: Rect,
}

/// Computes the bar geometry. Each tab is as wide as its title
/// needs, clamped between `TAB_MIN_WIDTH` and `TAB_MAX_WIDTH`.
pub fn layout(items: &[TabBarItem], width: f32) -> TabBarLayout {
    let mut tabs = Vec::with_capacity(items.len());
    let mut x = 0.0;
    for item in items {
        // A rough title width: 8 points per character plus padding.
        let tab_width = (item.title.chars().count() as f32 * 8.0 + 48.0)
            .clamp(TAB_MIN_WIDTH, TAB_MAX_WIDTH)
            .min(width - x)
            .max(0.0);
        let rect = Rect::from_min_size(egui::pos2(x, 0.0), egui::vec2(tab_width, BAR_HEIGHT));
        let close = Rect::from_min_size(
            egui::pos2(rect.right() - CLOSE_WIDTH, 0.0),
            egui::vec2(CLOSE_WIDTH, BAR_HEIGHT),
        );
        tabs.push(TabLayout {
            id: item.id,
            rect,
            close,
        });
        x = rect.right();
    }
    let new_button = Rect::from_min_size(
        egui::pos2(x, 0.0),
        egui::vec2(NEW_BUTTON_WIDTH.min(width - x).max(0.0), BAR_HEIGHT),
    );
    TabBarLayout { tabs, new_button }
}

/// Maps a point in the bar to an action. Returns `None` when the
/// point is outside the bar height or between the targets.
pub fn hit(layout: &TabBarLayout, x: f32, y: f32) -> Option<TabBarAction> {
    if !(0.0..BAR_HEIGHT).contains(&y) {
        return None;
    }
    let point = egui::pos2(x, y);
    for tab in &layout.tabs {
        if tab.close.contains(point) {
            return Some(TabBarAction::Close(tab.id));
        }
        if tab.rect.contains(point) {
            return Some(TabBarAction::Select(tab.id));
        }
    }
    if layout.new_button.contains(point) {
        return Some(TabBarAction::New);
    }
    None
}

/// Draws the tab bar into `ctx` (one egui `Panel` at the top) and
/// returns the action the user triggered, if any.
pub fn show(ctx: &Context, items: &[TabBarItem]) -> Option<TabBarAction> {
    ctx.root_ui(|ui| {
        egui::Panel::top("tab_bar")
            .exact_size(BAR_HEIGHT)
            // No inner margins: the content gets the full bar height.
            .frame(egui::Frame::NONE.fill(ui.visuals().panel_fill))
            .show(ui, |ui| {
                let content = ui.available_rect_before_wrap();
                let origin = content.min;
                let bar = layout(items, content.width());
                // One interaction region for the whole bar. `hit`
                // maps the click position to the action.
                let response = ui.allocate_rect(content, egui::Sense::click());
                let mut action = None;
                if response.clicked()
                    && let Some(pos) = response.interact_pointer_pos()
                {
                    let local = pos - origin;
                    action = hit(&bar, local.x, local.y);
                }
                let hovered = response.hover_pos().and_then(|pos| {
                    let local = pos - origin;
                    hit(&bar, local.x, local.y)
                });

                let painter = ui.painter().clone();
                let font = egui::FontId::proportional(ui.text_style_height(&egui::TextStyle::Body));
                for (item, tab) in items.iter().zip(&bar.tabs) {
                    // A tab width of zero means the tab does not fit
                    // in the bar. Skip it.
                    if tab.rect.width() <= 0.0 {
                        continue;
                    }
                    let rect = tab.rect.translate(origin.to_vec2());
                    if item.active {
                        painter.rect_filled(rect, 3.0, ui.visuals().selection.bg_fill);
                    } else if matches!(hovered, Some(TabBarAction::Select(id)) if id == item.id) {
                        painter.rect_filled(rect, 3.0, ui.visuals().widgets.hovered.bg_fill);
                    }
                    // The activity dot shows only on an inactive tab
                    // with unseen output. It is a painted circle, not
                    // text.
                    let mut text_left = rect.left() + 6.0;
                    if item.activity && !item.active {
                        painter.circle_filled(
                            egui::pos2(rect.left() + 9.0, rect.center().y),
                            3.0,
                            egui::Color32::YELLOW,
                        );
                        text_left += 12.0;
                    }
                    // The title is clipped to the tab rect minus the
                    // close strip. A long title stays inside the tab.
                    let close = tab.close.translate(origin.to_vec2());
                    let text_rect = egui::Rect::from_min_max(
                        egui::pos2(text_left, rect.top()),
                        egui::pos2(close.left(), rect.bottom()),
                    );
                    painter.with_clip_rect(text_rect).text(
                        egui::pos2(text_left, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        &item.title,
                        font.clone(),
                        ui.visuals().text_color(),
                    );
                    if matches!(hovered, Some(TabBarAction::Close(id)) if id == item.id) {
                        painter.rect_filled(close, 3.0, ui.visuals().widgets.hovered.bg_fill);
                    }
                    painter.text(
                        close.center(),
                        egui::Align2::CENTER_CENTER,
                        text(TextKey::TabBarClose),
                        font.clone(),
                        ui.visuals().text_color(),
                    );
                }
                if bar.new_button.width() > 0.0 {
                    let rect = bar.new_button.translate(origin.to_vec2());
                    if matches!(hovered, Some(TabBarAction::New)) {
                        painter.rect_filled(rect, 3.0, ui.visuals().widgets.hovered.bg_fill);
                    }
                    painter.text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        text(TextKey::TabBarNew),
                        font,
                        ui.visuals().text_color(),
                    );
                }
                action
            })
            .inner
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u64, title: &str, active: bool) -> TabBarItem {
        TabBarItem {
            id,
            title: title.to_string(),
            active,
            activity: false,
        }
    }

    #[test]
    fn two_items_fill_the_left_of_the_bar() {
        let items = [item(1, "one", true), item(2, "two", false)];
        let layout = layout(&items, 800.0);
        assert_eq!(layout.tabs.len(), 2);
        assert_eq!(layout.tabs[0].rect.left(), 0.0);
        assert_eq!(layout.tabs[1].rect.left(), layout.tabs[0].rect.right());
        assert!(layout.new_button.left() >= layout.tabs[1].rect.right());
        assert!(layout.new_button.right() <= 800.0);
    }

    #[test]
    fn a_click_on_the_second_tab_selects_it() {
        let items = [item(1, "one", true), item(2, "two", false)];
        let layout = layout(&items, 800.0);
        let rect = layout.tabs[1].rect;
        // Click the left part of the tab, away from the close button.
        let x = rect.left() + 5.0;
        assert_eq!(
            hit(&layout, x, BAR_HEIGHT / 2.0),
            Some(TabBarAction::Select(2))
        );
    }

    #[test]
    fn a_click_on_the_new_button_returns_new() {
        let items = [item(1, "one", true)];
        let layout = layout(&items, 800.0);
        let center = layout.new_button.center();
        assert_eq!(hit(&layout, center.x, center.y), Some(TabBarAction::New));
    }

    #[test]
    fn a_click_on_a_close_button_closes_the_tab() {
        let items = [item(1, "one", true), item(2, "two", false)];
        let layout = layout(&items, 800.0);
        let center = layout.tabs[0].close.center();
        assert_eq!(
            hit(&layout, center.x, center.y),
            Some(TabBarAction::Close(1))
        );
    }

    #[test]
    fn a_click_below_the_bar_hits_nothing() {
        let items = [item(1, "one", true)];
        let layout = layout(&items, 800.0);
        assert_eq!(hit(&layout, 5.0, BAR_HEIGHT + 1.0), None);
        assert_eq!(hit(&layout, 5.0, -1.0), None);
    }
}
