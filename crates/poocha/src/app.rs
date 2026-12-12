//! The application state and the winit event handling.
//!
//! The app owns a map of windows. Each window owns a tab strip. Each
//! tab owns a split tree of panes. Each pane owns one terminal, one
//! PTY, and the PTY threads (see `pane.rs`).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use poocha_config::{Config, ConfigError, load};
use poocha_core::terminal::{
    BlockTracker, ClickMode, Mods as CoreMods, MouseButton as CoreMouseButton, MouseEventKind,
    MouseTracking, Row, ScreenKind, Terminal, TerminalEvent,
};
use poocha_render::{CellMetrics, FrameBuilder, Renderer, Theme, backends, rgba, wgpu};
use poocha_ui::blockmenu::{self, BlockMenuAction, BlockMenuData};
use poocha_ui::tabbar::{self, TabBarAction, TabBarItem};
use poocha_ui::{ClipboardConsent, ConsentAnswer, EguiLayer, Overlay, PaintContext};
use poocha_window::winit::application::ApplicationHandler;
use poocha_window::winit::event::{ElementState, Ime, MouseScrollDelta, WindowEvent};
use poocha_window::winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use poocha_window::winit::window::WindowId;
use poocha_window::{Key, KeyEvent, NamedKey};
use poocha_window::{Mods as WinMods, MouseButtonKind, Window, WindowConfig, event_loop};
use poocha_window::{encode_key, mouse_button};

use crate::base64;
use crate::layout::{CellRect, Direction, PaneId, SplitAxis};
use crate::pane::{self, Pane};
use crate::paths;
use crate::shell_integration;
use crate::tabs::TabStrip;

/// Events that other threads send to the main thread.
pub enum PoochaEvent {
    /// The terminal content of the pane changed; redraw the window.
    Redraw { window: WindowId, pane: PaneId },
    /// The program set the window title (OSC 0/2).
    Title {
        window: WindowId,
        pane: PaneId,
        title: String,
    },
    /// OSC 52 set: the program set the clipboard.
    ClipboardSet { data: String },
    /// OSC 52 query: the program asks for the clipboard. Needs user
    /// consent (feature 13).
    ClipboardQuery {
        window: WindowId,
        pane: PaneId,
        target: String,
    },
    /// The child process of the pane ended.
    ChildExited { window: WindowId, pane: PaneId },
    /// The shell reported its working directory (OSC 7).
    WorkingDirectory {
        window: WindowId,
        pane: PaneId,
        path: String,
    },
}

/// An action that a key press triggers in the app. A matched key
/// never reaches the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppAction {
    /// Opens a new tab.
    NewTab,
    /// Closes the focused pane. An empty tab closes; an empty strip
    /// closes the window.
    CloseTabOrPane,
    /// Opens a new window.
    NewWindow,
    /// Activates the next tab.
    NextTab,
    /// Activates the previous tab.
    PrevTab,
    /// Moves the active tab one position forward.
    MoveTabForward,
    /// Moves the active tab one position backward.
    MoveTabBackward,
    /// Splits the focused pane side by side.
    SplitRight,
    /// Splits the focused pane stacked.
    SplitDown,
    /// Focuses the next pane in tree order.
    NextPane,
    /// Focuses the previous pane in tree order.
    PrevPane,
    /// Focuses the geometric neighbor in the direction.
    FocusPane(Direction),
    /// Scrolls the view one page up.
    ScrollPageUp,
    /// Scrolls the view one page down.
    ScrollPageDown,
    /// Scrolls the view to the top of the scrollback.
    ScrollToTop,
    /// Scrolls the view back to the bottom.
    ScrollToBottom,
    /// Scrolls the view so the previous prompt row is the top row.
    JumpToPrevPrompt,
    /// Scrolls the view so the next prompt row is the top row. Past
    /// the last prompt: back to the live view.
    JumpToNextPrompt,
    /// Collapses or expands the command block that owns the cursor
    /// row.
    ToggleCollapse,
    /// Opens the block menu for the command block that owns the
    /// cursor row.
    OpenBlockMenu,
}

/// A scroll target for `App::scroll_focused`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScrollDelta {
    PageUp,
    PageDown,
    Top,
    Bottom,
}

/// Matches a key press to an app action. Returns `None` when the key
/// is not an app action; the key then goes to the terminal.
///
/// The matcher is platform-independent: the logo key or Ctrl+Shift
/// together are the "command" modifiers for tab and window actions.
/// Splits use Ctrl+Shift only. Pane focus uses Alt only. Scrolling
/// uses Shift only (page) or Ctrl+Shift (top and bottom), so shells
/// keep plain PageUp, Home, and End. Prompt jumps use the command
/// modifier with Up and Down, so shells keep the plain cursor keys.
/// Block collapse uses Ctrl+Shift+X only (no logo variant), so macOS
/// keeps Cmd+X for the programs. The block menu uses Ctrl+Shift+M
/// only, so macOS keeps Cmd+M for minimize.
pub fn match_action(key: &KeyEvent, mods: &WinMods) -> Option<AppAction> {
    match_logical_key(&key.logical_key, mods)
}

/// Matches a logical key. This function is separate from
/// `match_action` so tests can build a `Key` without a full
/// `KeyEvent` (winit has no public `KeyEvent` constructor).
fn match_logical_key<S: AsRef<str>>(key: &Key<S>, mods: &WinMods) -> Option<AppAction> {
    let command = mods.logo || (mods.ctrl && mods.shift);
    let ctrl_shift = mods.ctrl && mods.shift;
    match key {
        Key::Character(text) => {
            let text = text.as_ref();
            // Shift changes the logical key: Ctrl+Shift+T is "T".
            if command {
                if text.eq_ignore_ascii_case("t") {
                    return Some(AppAction::NewTab);
                }
                if text.eq_ignore_ascii_case("w") {
                    return Some(AppAction::CloseTabOrPane);
                }
                if text.eq_ignore_ascii_case("n") {
                    return Some(AppAction::NewWindow);
                }
            }
            if ctrl_shift {
                if text.eq_ignore_ascii_case("e") {
                    return Some(AppAction::SplitRight);
                }
                if text.eq_ignore_ascii_case("o") {
                    return Some(AppAction::SplitDown);
                }
                // Shift turns "]" into "}" and "[" into "{".
                if text == "]" || text == "}" {
                    return Some(AppAction::NextPane);
                }
                if text == "[" || text == "{" {
                    return Some(AppAction::PrevPane);
                }
                if text.eq_ignore_ascii_case("x") {
                    return Some(AppAction::ToggleCollapse);
                }
                if text.eq_ignore_ascii_case("m") {
                    return Some(AppAction::OpenBlockMenu);
                }
            }
            None
        }
        Key::Named(named) => match named {
            // The command arms come first: Cmd+Alt+Arrow on macOS
            // switches tabs or jumps between prompts; it does not
            // focus a pane.
            NamedKey::ArrowRight if command => Some(AppAction::NextTab),
            NamedKey::ArrowLeft if command => Some(AppAction::PrevTab),
            NamedKey::ArrowUp if command => Some(AppAction::JumpToPrevPrompt),
            NamedKey::ArrowDown if command => Some(AppAction::JumpToNextPrompt),
            NamedKey::ArrowLeft if mods.alt => Some(AppAction::FocusPane(Direction::Left)),
            NamedKey::ArrowRight if mods.alt => Some(AppAction::FocusPane(Direction::Right)),
            NamedKey::ArrowUp if mods.alt => Some(AppAction::FocusPane(Direction::Up)),
            NamedKey::ArrowDown if mods.alt => Some(AppAction::FocusPane(Direction::Down)),
            NamedKey::PageDown if command => Some(AppAction::MoveTabForward),
            NamedKey::PageUp if command => Some(AppAction::MoveTabBackward),
            // The command arms come first, so these shift arms never
            // see Ctrl+Shift (that combination moves the tab).
            NamedKey::PageUp if mods.shift => Some(AppAction::ScrollPageUp),
            NamedKey::PageDown if mods.shift => Some(AppAction::ScrollPageDown),
            NamedKey::Home if ctrl_shift => Some(AppAction::ScrollToTop),
            NamedKey::End if ctrl_shift => Some(AppAction::ScrollToBottom),
            _ => None,
        },
        _ => None,
    }
}

/// The whole application state.
pub struct App {
    event_loop: Option<EventLoop<PoochaEvent>>,
    proxy: EventLoopProxy<PoochaEvent>,
    config_path: PathBuf,
    config_mtime: Option<SystemTime>,
    start: Instant,
    /// The app start time in milliseconds since the Unix epoch (the
    /// wall-clock partner of `start`). The block menu adds the block
    /// start time (ms since app start) to this value.
    start_wall_ms: u64,
    last_config_check: Instant,
    windows: HashMap<WindowId, WindowEntry>,
    flags: Vec<(String, String)>,
}

/// The state that belongs to one window.
struct WindowEntry {
    // Rust drops the fields in declaration order. The renderer owns
    // the wgpu surface, so it must drop before the window. (The
    // surface and the window share one `Arc`, so the winit window
    // also stays alive while the surface exists.)
    renderer: Renderer,
    window: Window,
    egui: EguiLayer,
    overlay: Overlay,
    /// The window's shared frame builder. Each pane holds a clone
    /// from `share()`. Only this builder feeds `upload_atlas`.
    frame: FrameBuilder,
    theme: Theme,
    clear: wgpu::Color,
    mods: WinMods,
    cursor_pos: (f64, f64),
    pressed: Option<CoreMouseButton>,
    /// The window pixel position of the current press. A release far
    /// from it is a drag, not a click (see `CLICK_DRAG_MAX_PX`).
    press_pos: Option<(f64, f64)>,
    /// Sub-line remainder of touchpad pixel deltas. One whole line
    /// is one cell height of pixels.
    wheel_pixels: f64,
    /// The pane and the OSC 52 target that wait for user consent.
    consent_target: Option<(PaneId, String)>,
    /// The open block menu, or `None`.
    block_menu: Option<BlockMenuState>,
    /// The app start time in milliseconds since the Unix epoch (a
    /// copy of `App::start_wall_ms`).
    start_wall_ms: u64,
    tabs: TabStrip,
    panes: HashMap<PaneId, Pane>,
}

/// The open block menu: the pane, the block, the menu position in
/// egui points, and the start-time text. The text is computed once at
/// open time: the formatting runs the platform `date` command, which
/// must not run on the render path. A block's start time is immutable,
/// so the cached text stays correct while the menu is open.
struct BlockMenuState {
    pane: PaneId,
    block: u64,
    pos: (f32, f32),
    start_time: String,
}

impl WindowEntry {
    /// Returns the focused pane of the active tab, or `None` when the
    /// pane is not in the map.
    fn focused_pane(&self) -> Option<&Pane> {
        let focused = self.tabs.active().tree.focus();
        self.panes.get(&focused)
    }

    /// Sets the OS window title to the title of the active tab.
    fn sync_window_title(&self) {
        self.window.set_title(&self.tabs.active().title);
    }

    /// Changes the font size of the window builder and of every pane
    /// builder. The builders share one atlas; each `set_size` call
    /// resets it, so the last fresh atlas wins.
    fn set_font_size(&mut self, size_px: f32) {
        self.frame.set_size(size_px);
        for pane in self.panes.values_mut() {
            pane.frame.set_size(size_px);
        }
    }

    /// Resizes every pane of every tab to its rect in the layout.
    fn resize_panes(&self, width: u32, height: u32) {
        let metrics = self.frame.metrics();
        let tab_bar = tab_bar_height(self);
        let (rows, cols) = grid_cells(&metrics, width, height, tab_bar);
        for tab in self.tabs.tabs() {
            for (pane_id, rect) in tab.tree.layout(cols, rows) {
                if let Some(pane) = self.panes.get(&pane_id) {
                    resize_pane(pane, &metrics, rect);
                }
            }
        }
    }

    /// Returns the pane of the active tab under the window pixel
    /// position, with its cell rect. The tab bar strip has no pane.
    fn pane_at(&self, x: f64, y: f64) -> Option<(PaneId, CellRect)> {
        let metrics = self.frame.metrics();
        let (width, height) = self.renderer.size();
        let tab_bar = tab_bar_height(self);
        let (rows, cols) = grid_cells(&metrics, width, height, tab_bar);
        self.tabs
            .active()
            .tree
            .layout(cols, rows)
            .into_iter()
            .find(|(_, rect)| {
                let origin_x = rect.x as f32 * metrics.cell_width;
                let origin_y = tab_bar + rect.y as f32 * metrics.cell_height;
                let pixel_x = x as f32;
                let pixel_y = y as f32;
                pixel_x >= origin_x
                    && pixel_x < origin_x + rect.cols as f32 * metrics.cell_width
                    && pixel_y >= origin_y
                    && pixel_y < origin_y + rect.rows as f32 * metrics.cell_height
            })
    }

    /// Sends a mouse event to the pane under the cursor. The
    /// coordinates are pane-local.
    fn send_mouse(&self, kind: MouseEventKind, button: CoreMouseButton, mods: CoreMods) {
        let Some((pane_id, rect)) = self.pane_at(self.cursor_pos.0, self.cursor_pos.1) else {
            return;
        };
        let metrics = self.frame.metrics();
        let tab_bar = tab_bar_height(self);
        let origin_x = rect.x as f32 * metrics.cell_width;
        let origin_y = tab_bar + rect.y as f32 * metrics.cell_height;
        let Some(pane) = self.panes.get(&pane_id) else {
            return;
        };
        let col =
            ((self.cursor_pos.0 as f32 - origin_x).max(0.0) / metrics.cell_width) as usize + 1;
        let row =
            ((self.cursor_pos.1 as f32 - origin_y).max(0.0) / metrics.cell_height) as usize + 1;
        let terminal = pane.terminal.lock().expect("terminal mutex");
        let size = terminal.size();
        let col = col.clamp(1, size.cols);
        let row = row.clamp(1, size.rows);
        if let Some(bytes) = terminal.mouse_event(kind, button, col, row, mods) {
            let _ = pane.writer_tx.send(bytes);
        }
    }

    /// Toggles the collapse of the block under the window pixel
    /// position, when the position is in the stripe zone of a pane
    /// (the first `STRIPE_ZONE_WIDTH` pixels). Returns true when a
    /// block toggled. Primary screen only. Skips the open block while
    /// it has no output rows (see `skip_empty_open_block`).
    fn toggle_block_at(&self, x: f64, y: f64) -> bool {
        let Some((pane_id, rect)) = self.pane_at(x, y) else {
            return false;
        };
        let metrics = self.frame.metrics();
        let tab_bar = tab_bar_height(self);
        let local_x = x as f32 - rect.x as f32 * metrics.cell_width;
        if local_x < 0.0 || local_x >= STRIPE_ZONE_WIDTH {
            return false;
        }
        let origin_y = tab_bar + rect.y as f32 * metrics.cell_height;
        let cell_row = ((y as f32 - origin_y).max(0.0) / metrics.cell_height) as usize;
        let Some(pane) = self.panes.get(&pane_id) else {
            return false;
        };
        let mut terminal = pane.terminal.lock().expect("terminal mutex");
        if terminal.screens().active_kind() != ScreenKind::Primary {
            return false;
        }
        let snapshot = terminal.snapshot();
        let Some(id) = block_id_at(&snapshot.rows, cell_row) else {
            return false;
        };
        if skip_empty_open_block(terminal.blocks(), id, cursor_absolute(&terminal)) {
            return false;
        }
        let collapsed = terminal
            .blocks()
            .get(id)
            .is_some_and(|block| block.collapsed);
        let result = terminal.blocks_mut().collapse(id, !collapsed);
        keep_command_row_visible(&mut terminal, id);
        result
    }

    /// Click to move the readline cursor (OSC 133 `cl=line`): a left
    /// release without a drag inside the input region of the open
    /// block sends the matching arrow keys to the shell. Does nothing
    /// in any other state: the click stays a plain click.
    fn click_move_cursor(&self) {
        let focused = self.tabs.active().tree.focus();
        let Some((pane_id, rect)) = self.pane_at(self.cursor_pos.0, self.cursor_pos.1) else {
            return;
        };
        if pane_id != focused {
            return;
        }
        let metrics = self.frame.metrics();
        let tab_bar = tab_bar_height(self);
        let origin_x = rect.x as f32 * metrics.cell_width;
        let origin_y = tab_bar + rect.y as f32 * metrics.cell_height;
        let col = ((self.cursor_pos.0 as f32 - origin_x).max(0.0) / metrics.cell_width) as usize;
        let row = ((self.cursor_pos.1 as f32 - origin_y).max(0.0) / metrics.cell_height) as usize;
        let Some(pane) = self.panes.get(&pane_id) else {
            return;
        };
        let bytes = {
            let terminal = pane.terminal.lock().expect("terminal mutex");
            click_move_bytes(&terminal, (row, col))
        };
        if let Some(bytes) = bytes {
            let _ = pane.writer_tx.send(bytes);
        }
    }

    /// The block menu target at a window pixel position: the pane and
    /// the block of the row under the cursor. Returns `None` when the
    /// position is outside every pane, when the pane shows the
    /// alternate screen, when the program tracks the mouse (the
    /// program owns the mouse), or when the row has no block.
    fn block_menu_at(&self, x: f64, y: f64) -> Option<(PaneId, u64)> {
        let (pane_id, rect) = self.pane_at(x, y)?;
        let metrics = self.frame.metrics();
        let tab_bar = tab_bar_height(self);
        let origin_y = tab_bar + rect.y as f32 * metrics.cell_height;
        let cell_row = ((y as f32 - origin_y).max(0.0) / metrics.cell_height) as usize;
        let pane = self.panes.get(&pane_id)?;
        let terminal = pane.terminal.lock().expect("terminal mutex");
        if terminal.modes().mouse_tracking != MouseTracking::Off {
            return None;
        }
        if terminal.screens().active_kind() != ScreenKind::Primary {
            return None;
        }
        let snapshot = terminal.snapshot();
        let block_id = block_id_at(&snapshot.rows, cell_row)?;
        Some((pane_id, block_id))
    }

    /// Opens the block menu for the block of the pane at `pos` (egui
    /// points). Computes the start-time text once: the formatting runs
    /// a subprocess, so it must not run per frame.
    fn open_menu(&mut self, pane_id: PaneId, block_id: u64, pos: (f32, f32)) {
        let start_time = self
            .panes
            .get(&pane_id)
            .and_then(|pane| {
                let terminal = pane.terminal.lock().expect("terminal mutex");
                terminal
                    .blocks()
                    .get(block_id)
                    .and_then(|block| block.start_time_ms)
            })
            .map(|start| blockmenu::local_hhmm(self.start_wall_ms.saturating_add(start)))
            .unwrap_or_default();
        self.block_menu = Some(BlockMenuState {
            pane: pane_id,
            block: block_id,
            pos,
            start_time,
        });
        self.window.request_redraw();
    }

    /// Handles one wheel event. `lines` is the mouse-event count for
    /// the program path; `scroll_lines` is the view scroll amount
    /// (3 lines per wheel notch, or the accumulated pixel lines of a
    /// touchpad). Returns true when the wheel scrolled the view: the
    /// pane under the cursor shows the primary screen and the program
    /// does not track the mouse. Otherwise the wheel goes to the
    /// program as mouse events (M3-A behavior).
    fn mouse_wheel(
        &self,
        button: CoreMouseButton,
        lines: usize,
        scroll_lines: usize,
        mods: CoreMods,
    ) -> bool {
        let Some((pane_id, _)) = self.pane_at(self.cursor_pos.0, self.cursor_pos.1) else {
            return false;
        };
        let Some(pane) = self.panes.get(&pane_id) else {
            return false;
        };
        let mut terminal = pane.terminal.lock().expect("terminal mutex");
        let scrollable = wheel_scrolls_view(
            terminal.screens().active_kind(),
            terminal.modes().mouse_tracking,
        );
        if scrollable {
            let amount = scroll_lines as isize;
            let delta = if button == CoreMouseButton::WheelUp {
                -amount
            } else {
                amount
            };
            terminal.scroll_view(delta);
            return true;
        }
        drop(terminal);
        for _ in 0..lines.max(1) {
            self.send_mouse(MouseEventKind::Press, button, mods);
        }
        false
    }

    /// Draws one frame: the panes of the active tab, then the egui
    /// tab bar, the overlay, and the block menu on top. Returns the
    /// tab bar action and the block menu action (pane, block,
    /// action) the user triggered, if any.
    fn render_frame(&mut self) -> (Option<TabBarAction>, Option<(PaneId, u64, BlockMenuAction)>) {
        let metrics = self.frame.metrics();
        let (width, height) = self.renderer.size();
        let tab_bar = tab_bar_height(self);
        let (rows, cols) = grid_cells(&metrics, width, height, tab_bar);
        let tree = &self.tabs.active().tree;
        let focused = tree.focus();
        let layout = tree.layout(cols, rows);

        let mut quads = Vec::new();
        let mut ime_area = None;
        for (pane_id, rect) in &layout {
            let Some(pane) = self.panes.get_mut(pane_id) else {
                continue;
            };
            // One lock for the snapshot, the block states of the
            // visible rows, and the sticky command row.
            let (snapshot, block_status, sticky_row) = {
                let terminal = pane.terminal.lock().expect("terminal mutex");
                let snapshot = terminal.snapshot();
                // The exit status of each block that owns a visible
                // row. A missing block counts as running (gray).
                let mut status = HashMap::new();
                for row in &snapshot.rows {
                    if let Some(id) = row.block_id {
                        status.entry(id).or_insert_with(|| {
                            terminal.blocks().get(id).and_then(|b| b.exit_status)
                        });
                    }
                }
                // The sticky command header (feature 59): the command
                // row of the block that owns the top visible row,
                // when that row scrolled above the view.
                let sticky = sticky_block(
                    &snapshot.rows,
                    terminal.blocks(),
                    terminal.scrollback().total_pushed(),
                    snapshot.view_offset,
                )
                .and_then(|id| terminal.block_command_row(id));
                (snapshot, status, sticky)
            };
            let origin = (
                rect.x as f32 * metrics.cell_width,
                tab_bar + rect.y as f32 * metrics.cell_height,
            );
            if *pane_id == focused && snapshot.cursor_visible {
                // No IME area when the view hides the cursor row (a
                // scrolled-up view, or a collapsed block row).
                ime_area = Some((origin, snapshot.cursor.col, snapshot.cursor.row));
            }
            let mut pane_quads = pane.frame.build(
                &snapshot,
                &self.theme,
                *pane_id == focused && snapshot.cursor_visible,
                origin,
            );
            // Block decorations (features 56/57): a stripe at the
            // pane's left edge for every row a block owns, and a
            // collapse marker on each visible command row. The stripe
            // overlays the left edge of the first cell.
            for (index, row) in snapshot.rows.iter().enumerate() {
                let Some(id) = row.block_id else {
                    continue;
                };
                let Some(status) = block_status.get(&id) else {
                    continue;
                };
                pane_quads.push(pane.frame.solid_quad(
                    origin.0,
                    origin.1 + index as f32 * metrics.cell_height,
                    STRIPE_WIDTH,
                    metrics.cell_height,
                    stripe_color(*status),
                ));
            }
            for &index in &snapshot.command_rows {
                let Some(id) = snapshot.rows[index].block_id else {
                    continue;
                };
                let Some(status) = block_status.get(&id) else {
                    continue;
                };
                pane_quads.push(pane.frame.solid_quad(
                    origin.0 + 1.0,
                    origin.1
                        + index as f32 * metrics.cell_height
                        + (metrics.cell_height - MARKER_SIZE).max(0.0) / 2.0,
                    MARKER_SIZE,
                    MARKER_SIZE,
                    stripe_color(*status),
                ));
            }
            // The sticky command header draws on top of the pane
            // content at the pane origin: a solid background quad
            // first, so the row under it does not show through, then
            // the command row's cells.
            if let Some(row) = &sticky_row {
                pane_quads.push(pane.frame.solid_quad(
                    origin.0,
                    origin.1,
                    rect.cols as f32 * metrics.cell_width,
                    metrics.cell_height,
                    self.theme.background,
                ));
                pane_quads.extend(pane.frame.build_row(row, &self.theme, origin));
            }
            quads.extend(pane_quads);
        }

        // One upload path: only the window's main builder feeds the
        // renderer, once per frame, before the render pass.
        let uploads = self.frame.atlas_mut().take_uploads();
        self.renderer.upload_atlas(&uploads);

        // The IME preedit window follows the cursor (feature 24).
        if let Some((origin, col, row)) = ime_area {
            self.window.set_ime_cursor_area(
                origin.0 + col as f32 * metrics.cell_width,
                origin.1 + row as f32 * metrics.cell_height,
                metrics.cell_width.max(1.0) as u32,
                metrics.cell_height.max(1.0) as u32,
            );
        }

        // The egui pass always runs: the tab bar is always visible.
        let active_index = self.tabs.active_index();
        let items: Vec<TabBarItem> = self
            .tabs
            .tabs()
            .iter()
            .enumerate()
            .map(|(index, tab)| TabBarItem {
                id: tab.id,
                title: tab.title.clone(),
                active: index == active_index,
                activity: tab.activity,
            })
            .collect();
        let (width, height) = self.renderer.size();
        let raw = self.window.raw();
        let (consent, tab_action, menu_action, menu_close) = self.egui.run(
            raw.as_ref(),
            self.renderer.device(),
            self.renderer.queue(),
            width,
            height,
            |ctx| {
                let tab_action = tabbar::show(ctx, &items);
                let consent = self.overlay.show(ctx);
                let mut menu_action = None;
                let mut menu_close = false;
                if let Some(menu) = &self.block_menu {
                    // The menu shows the live block state, so a menu
                    // that opened on a running command updates when
                    // the command ends. The start-time text is the
                    // cached copy from the open (a block's start time
                    // is immutable).
                    let data = self.panes.get(&menu.pane).and_then(|pane| {
                        let terminal = pane.terminal.lock().expect("terminal mutex");
                        terminal
                            .blocks()
                            .get(menu.block)
                            .map(|block| BlockMenuData {
                                command: block.command.clone(),
                                exit_status: block.exit_status,
                                run_time_ms: block.run_time_ms,
                                start_time: menu.start_time.clone(),
                                collapsed: block.collapsed,
                                failed: block.exit_status.is_some_and(|code| code != 0),
                            })
                    });
                    match data {
                        Some(data) => {
                            if let Some(action) = blockmenu::show(ctx, menu.pos, &data) {
                                menu_action = Some((menu.pane, menu.block, action));
                                menu_close = true;
                            } else if blockmenu::should_close(ctx) {
                                menu_close = true;
                            }
                        }
                        // The pane or the block is gone: close.
                        None => menu_close = true,
                    }
                }
                (consent, tab_action, menu_action, menu_close)
            },
        );
        let egui = &mut self.egui;
        let mut paint = |context: &mut poocha_render::OverlayContext<'_>| {
            let mut paint = PaintContext {
                device: context.device,
                queue: context.queue,
                encoder: context.encoder,
                view: context.view,
                width_px: context.width_px,
                height_px: context.height_px,
            };
            egui.paint(&mut paint);
        };
        self.renderer.render(&quads, self.clear, Some(&mut paint));

        if consent != ConsentAnswer::None
            && let Some((pane_id, target)) = self.consent_target.take()
            && let Some(pane) = self.panes.get(&pane_id)
        {
            // The reply goes to the querying pane, not the focused
            // pane.
            let writer = pane.writer_tx.clone();
            let data = match consent {
                ConsentAnswer::Allow => {
                    let text = arboard::Clipboard::new()
                        .ok()
                        .and_then(|mut board| board.get_text().ok())
                        .unwrap_or_default();
                    base64::encode(text.as_bytes())
                }
                // A deny sends an empty reply (feature 13).
                _ => String::new(),
            };
            let _ = writer.send(Terminal::clipboard_reply(&target, &data));
        }
        if menu_close {
            self.block_menu = None;
            // This frame still drew the menu. Draw once more
            // without it.
            self.window.request_redraw();
        }
        (tab_action, menu_action)
    }
}

impl App {
    /// Creates the app. `flags` are `--key=value` config overrides.
    pub fn new(flags: Vec<(String, String)>) -> Result<App, String> {
        let event_loop = event_loop::<PoochaEvent>()?;
        event_loop.set_control_flow(ControlFlow::Wait);
        let proxy = event_loop.create_proxy();
        Ok(App {
            event_loop: Some(event_loop),
            proxy,
            config_path: paths::config_path(),
            config_mtime: None,
            start: Instant::now(),
            start_wall_ms: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|duration| duration.as_millis() as u64)
                .unwrap_or(0),
            last_config_check: Instant::now() - Duration::from_secs(3),
            windows: HashMap::new(),
            flags,
        })
    }

    /// Runs the event loop. Never returns.
    pub fn run(mut self) -> Result<(), String> {
        let event_loop = self.event_loop.take().expect("event loop");
        event_loop
            .run_app(&mut self)
            .map_err(|error| error.to_string())
    }

    /// Loads the config. Returns the config and the error text for
    /// the overlay (feature 28). Command-line flags override the
    /// file. A missing config file is not an error; the defaults
    /// apply.
    ///
    /// This function never touches `config_mtime`. Only the file
    /// watcher (`about_to_wait`) tracks the file time; otherwise a
    /// load from `new_tab` or `split_focused` could mask a pending
    /// reload.
    fn load_config(&self) -> (Config, Option<String>) {
        let (mut config, mut errors) = if self.config_path.exists() {
            load(&self.config_path)
        } else {
            (Config::default(), Vec::new())
        };
        for (key, value) in &self.flags {
            if let Err(error) = config.apply(key, value, 0) {
                errors.push(error);
            }
        }
        let error_text = if errors.is_empty() {
            None
        } else {
            Some(
                errors
                    .iter()
                    .map(|error: &ConfigError| error.to_string())
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        };
        (config, error_text)
    }

    /// Reads the modification time of the config file. A missing
    /// file gives `None`.
    fn read_config_mtime(&self) -> Option<SystemTime> {
        std::fs::metadata(&self.config_path)
            .and_then(|meta| meta.modified())
            .ok()
    }

    /// Creates a window with one tab and one pane, and inserts it
    /// into the window map. Returns the window id.
    fn create_window(&mut self, event_loop: &ActiveEventLoop) -> Result<WindowId, String> {
        let (config, config_error) = self.load_config();
        // The first window sets the baseline for the reload watcher.
        // Later loads (new tab, split) must not touch it: a load
        // between a file edit and the watcher tick would mask the
        // pending reload.
        if self.config_mtime.is_none() {
            self.config_mtime = self.read_config_mtime();
        }
        let fonts = poocha_font::FontLibrary::new(&config.font_family)
            .map_err(|error| format!("font error: {error}"))?;
        let frame = FrameBuilder::new(fonts, config.font_size);
        let metrics = frame.metrics();

        let window = Window::new(
            event_loop,
            &WindowConfig {
                title: "poocha".to_string(),
                width: 80.0 * metrics.cell_width,
                // `grid_cells` subtracts the tab bar strip, so the
                // request adds it back: the first terminal gets 24
                // rows. The size is logical and `BAR_HEIGHT` is in
                // points, so the scale factor applies to both.
                height: 24.0 * metrics.cell_height + tabbar::BAR_HEIGHT,
            },
        )?;
        window.set_ime_allowed(true);
        let window_id = window.id();

        let (width, height) = window.inner_size();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: backends(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance
            .create_surface(window.raw())
            .map_err(|error| format!("surface error: {error}"))?;
        let renderer =
            Renderer::new(&instance, surface, width, height).map_err(|error| error.to_string())?;
        let egui = EguiLayer::new(window.raw().as_ref(), renderer.device(), renderer.format());

        let tab_bar = tabbar::BAR_HEIGHT * window.scale_factor() as f32;
        let (rows, cols) = grid_cells(&metrics, width, height, tab_bar);
        let width_px = (cols as f32 * metrics.cell_width) as usize;
        let height_px = (rows as f32 * metrics.cell_height) as usize;

        let tabs = TabStrip::new();
        let pane_id = tabs.active().tree.focus();
        let pane = pane::spawn(
            window_id,
            pane_id,
            rows,
            cols,
            width_px,
            height_px,
            shell_command(None, &config),
            config.scrollback_limit,
            self.proxy.clone(),
            frame.share(),
            self.start,
        )?;

        let theme = theme(&pane.terminal, &config);
        let clear = wgpu::Color {
            r: theme.background[0] as f64,
            g: theme.background[1] as f64,
            b: theme.background[2] as f64,
            a: 1.0,
        };
        let overlay = Overlay {
            config_error,
            ..Overlay::default()
        };
        let mut panes = HashMap::new();
        panes.insert(pane_id, pane);
        let entry = WindowEntry {
            window,
            renderer,
            egui,
            overlay,
            frame,
            theme,
            clear,
            mods: WinMods::default(),
            cursor_pos: (0.0, 0.0),
            pressed: None,
            press_pos: None,
            wheel_pixels: 0.0,
            consent_target: None,
            block_menu: None,
            start_wall_ms: self.start_wall_ms,
            tabs,
            panes,
        };
        self.windows.insert(window_id, entry);
        Ok(window_id)
    }

    /// Closes one pane. When the tab of the pane becomes empty, the
    /// tab closes. When the strip becomes empty, the window closes.
    /// When the last window closes, the process exits.
    fn close_pane(&mut self, event_loop: &ActiveEventLoop, window_id: WindowId, pane: PaneId) {
        let Some(entry) = self.windows.get_mut(&window_id) else {
            return;
        };
        // Dropping the pane drops the PTY; the PTY drop handles the
        // child process.
        entry.panes.remove(&pane);
        let Some(tab_id) = entry
            .tabs
            .tabs()
            .iter()
            .find(|tab| tab.tree.contains(pane))
            .map(|tab| tab.id)
        else {
            return;
        };
        let Some(tab) = entry.tabs.get_mut(tab_id) else {
            return;
        };
        if tab.tree.close(pane).is_some() {
            // The remaining panes of the tab get the freed cells.
            let (width, height) = entry.renderer.size();
            entry.resize_panes(width, height);
            entry.window.request_redraw();
            return;
        }
        // The tab is empty. Close it.
        if entry.tabs.close(tab_id).is_some() {
            // Another tab is active now.
            entry.sync_window_title();
            entry.window.request_redraw();
            return;
        }
        // The strip is empty. Close the window.
        self.windows.remove(&window_id);
        if self.windows.is_empty() {
            event_loop.exit();
        }
    }

    /// Runs one app action for the window.
    fn run_action(&mut self, event_loop: &ActiveEventLoop, window: WindowId, action: AppAction) {
        match action {
            AppAction::SplitRight => self.split_focused(window, SplitAxis::Vertical),
            AppAction::SplitDown => self.split_focused(window, SplitAxis::Horizontal),
            AppAction::NextPane => self.cycle_pane(window, 1),
            AppAction::PrevPane => self.cycle_pane(window, -1),
            AppAction::FocusPane(direction) => self.focus_direction(window, direction),
            AppAction::CloseTabOrPane => {
                let Some(entry) = self.windows.get(&window) else {
                    return;
                };
                let pane = entry.tabs.active().tree.focus();
                self.close_pane(event_loop, window, pane);
            }
            AppAction::NewTab => self.new_tab(window),
            AppAction::NewWindow => {
                if let Err(error) = self.create_window(event_loop) {
                    eprintln!("poocha: {error}");
                }
            }
            AppAction::NextTab => self.cycle_tab(window, 1),
            AppAction::PrevTab => self.cycle_tab(window, -1),
            AppAction::MoveTabForward => self.move_tab(window, 1),
            AppAction::MoveTabBackward => self.move_tab(window, -1),
            AppAction::ScrollPageUp => self.scroll_focused(window, ScrollDelta::PageUp),
            AppAction::ScrollPageDown => self.scroll_focused(window, ScrollDelta::PageDown),
            AppAction::ScrollToTop => self.scroll_focused(window, ScrollDelta::Top),
            AppAction::ScrollToBottom => self.scroll_focused(window, ScrollDelta::Bottom),
            AppAction::JumpToPrevPrompt => self.jump_prompt(window, false),
            AppAction::JumpToNextPrompt => self.jump_prompt(window, true),
            AppAction::ToggleCollapse => self.toggle_collapse(window),
            AppAction::OpenBlockMenu => self.open_block_menu(window),
        }
    }

    /// Toggles the collapse of the block that owns the cursor row of
    /// the focused pane. No block on the cursor row: no-op. Skips the
    /// open block while it has no output rows (see
    /// `skip_empty_open_block`). Follows the `scroll_focused` pattern:
    /// lock, act, drop the lock, then request a redraw.
    fn toggle_collapse(&mut self, window: WindowId) {
        let Some(entry) = self.windows.get_mut(&window) else {
            return;
        };
        let Some(pane) = entry.focused_pane() else {
            return;
        };
        let toggled = {
            let mut terminal = pane.terminal.lock().expect("terminal mutex");
            let snapshot = terminal.snapshot();
            match cursor_block(&snapshot) {
                Some(id)
                    if !skip_empty_open_block(
                        terminal.blocks(),
                        id,
                        cursor_absolute(&terminal),
                    ) =>
                {
                    let collapsed = terminal
                        .blocks()
                        .get(id)
                        .is_some_and(|block| block.collapsed);
                    let result = terminal.blocks_mut().collapse(id, !collapsed);
                    keep_command_row_visible(&mut terminal, id);
                    result
                }
                _ => false,
            }
        };
        if toggled {
            entry.window.request_redraw();
        }
    }

    /// Jumps the view of the focused pane to the previous (`next` =
    /// false) or next prompt row: the prompt row becomes the top
    /// visible row. A next jump past the last prompt returns to the
    /// live view. No prompt rows: no-op. Locks the terminal, jumps,
    /// drops the lock, then requests a redraw.
    fn jump_prompt(&mut self, window: WindowId, next: bool) {
        let Some(entry) = self.windows.get_mut(&window) else {
            return;
        };
        let Some(pane) = entry.focused_pane() else {
            return;
        };
        {
            let mut terminal = pane.terminal.lock().expect("terminal mutex");
            let prompts = terminal.prompt_rows();
            if prompts.is_empty() {
                return;
            }
            let top = terminal.top_visible_row();
            let target = if next {
                prompts.iter().copied().find(|row| *row > top)
            } else {
                prompts.iter().copied().rev().find(|row| *row < top)
            };
            match target {
                Some(row) => terminal.scroll_to_top_row(row),
                // Next past the last prompt: back to the live view
                // (the clamp in `scroll_view` stops at the bottom).
                // Prev above the first prompt: keep the view.
                None if next => terminal.scroll_view(isize::MAX),
                None => {}
            }
        }
        entry.window.request_redraw();
    }

    /// Opens the block menu for the block that owns the cursor row of
    /// the focused pane (Ctrl+Shift+M). The menu opens at the
    /// terminal cursor position, or at the pane origin when the
    /// cursor is not visible. No block on the cursor row: no-op.
    fn open_block_menu(&mut self, window: WindowId) {
        let Some(entry) = self.windows.get_mut(&window) else {
            return;
        };
        let Some(pane) = entry.focused_pane() else {
            return;
        };
        let metrics = entry.frame.metrics();
        let (width, height) = entry.renderer.size();
        let tab_bar = tab_bar_height(entry);
        let (rows, cols) = grid_cells(&metrics, width, height, tab_bar);
        let pane_id = entry.tabs.active().tree.focus();
        let origin = entry
            .tabs
            .active()
            .tree
            .layout(cols, rows)
            .into_iter()
            .find(|(id, _)| *id == pane_id)
            .map(|(_, rect)| {
                (
                    rect.x as f32 * metrics.cell_width,
                    tab_bar + rect.y as f32 * metrics.cell_height,
                )
            });
        let Some(origin) = origin else {
            return;
        };
        let target = {
            let terminal = pane.terminal.lock().expect("terminal mutex");
            let snapshot = terminal.snapshot();
            cursor_block(&snapshot).map(|block_id| {
                // The menu opens at the terminal cursor. A hidden
                // cursor (a scrolled view or a collapsed block row)
                // puts the menu at the pane origin.
                let (col, row) = if snapshot.cursor_visible {
                    (snapshot.cursor.col, snapshot.cursor.row)
                } else {
                    (0, 0)
                };
                (
                    block_id,
                    (
                        origin.0 + col as f32 * metrics.cell_width,
                        origin.1 + row as f32 * metrics.cell_height,
                    ),
                )
            })
        };
        let Some((block_id, pos)) = target else {
            return;
        };
        // egui works in points; the pixel math above is physical.
        let scale = entry.window.scale_factor() as f32;
        entry.open_menu(pane_id, block_id, (pos.0 / scale, pos.1 / scale));
    }

    /// Runs one block menu action for the window. The menu itself is
    /// already closed (the render pass closes it on any action).
    fn run_block_menu_action(
        &mut self,
        window: WindowId,
        pane_id: PaneId,
        block_id: u64,
        action: BlockMenuAction,
    ) {
        let Some(entry) = self.windows.get_mut(&window) else {
            return;
        };
        let Some(pane) = entry.panes.get(&pane_id) else {
            return;
        };
        match action {
            BlockMenuAction::Collapse(collapsed) => {
                // The Task 5 path, with the same skip rule as the
                // stripe click and the Ctrl+Shift+X key.
                let changed = {
                    let mut terminal = pane.terminal.lock().expect("terminal mutex");
                    if collapsed
                        && skip_empty_open_block(
                            terminal.blocks(),
                            block_id,
                            cursor_absolute(&terminal),
                        )
                    {
                        false
                    } else {
                        let result = terminal.blocks_mut().collapse(block_id, collapsed);
                        keep_command_row_visible(&mut terminal, block_id);
                        result
                    }
                };
                if changed {
                    entry.window.request_redraw();
                }
            }
            BlockMenuAction::CopyCommand
            | BlockMenuAction::CopyOutput
            | BlockMenuAction::CopyBlock
            | BlockMenuAction::CopyError => {
                let part = match action {
                    BlockMenuAction::CopyCommand => BlockPart::Command,
                    BlockMenuAction::CopyOutput => BlockPart::Output,
                    BlockMenuAction::CopyBlock => BlockPart::All,
                    _ => BlockPart::Error,
                };
                let text = {
                    let terminal = pane.terminal.lock().expect("terminal mutex");
                    block_text(&block_rows(&terminal), block_id, part)
                };
                set_clipboard(text);
            }
            BlockMenuAction::Rerun => {
                // The command goes to the pane writer as user input.
                // It is not a reply sequence, so the untrusted-text
                // rule does not apply.
                let command = {
                    let terminal = pane.terminal.lock().expect("terminal mutex");
                    terminal
                        .blocks()
                        .get(block_id)
                        .map(|block| block.command.clone())
                };
                if let Some(command) = command
                    && !command.trim().is_empty()
                {
                    let _ = pane.writer_tx.send(format!("{command}\n").into_bytes());
                }
            }
            BlockMenuAction::SearchWeb => {
                let line = {
                    let terminal = pane.terminal.lock().expect("terminal mutex");
                    block_text(&block_rows(&terminal), block_id, BlockPart::Output)
                };
                if let Some(line) = line.lines().find(|line| !line.trim().is_empty()) {
                    let url = format!(
                        "https://www.google.com/search?q={}",
                        percent_encode(line.trim())
                    );
                    open_url(&url);
                }
            }
        }
    }

    /// Scrolls the view of the focused pane. Locks the terminal,
    /// scrolls, drops the lock, then requests a redraw. New output
    /// resets the view to the bottom (poocha-core behavior).
    fn scroll_focused(&mut self, window: WindowId, delta: ScrollDelta) {
        let Some(entry) = self.windows.get_mut(&window) else {
            return;
        };
        let Some(pane) = entry.focused_pane() else {
            return;
        };
        {
            let mut terminal = pane.terminal.lock().expect("terminal mutex");
            let rows = terminal.size().rows as isize;
            let amount = match delta {
                ScrollDelta::PageUp => -rows,
                ScrollDelta::PageDown => rows,
                // The clamp in `scroll_view` stops at the ends. The +1
                // avoids the overflow of `isize::MIN.unsigned_abs()`.
                ScrollDelta::Top => isize::MIN + 1,
                ScrollDelta::Bottom => isize::MAX,
            };
            terminal.scroll_view(amount);
        }
        entry.window.request_redraw();
    }

    /// Runs one tab bar action for the window.
    fn run_tab_action(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: WindowId,
        action: TabBarAction,
    ) {
        match action {
            TabBarAction::Select(tab) => self.select_tab(window, tab),
            TabBarAction::Close(tab) => self.close_tab(event_loop, window, tab),
            TabBarAction::New => self.new_tab(window),
        }
    }

    /// Opens a new tab with one pane. The pane runs a shell in the
    /// working directory of the previously focused pane.
    fn new_tab(&mut self, window: WindowId) {
        let (config, _) = self.load_config();
        let proxy = self.proxy.clone();
        let start = self.start;
        let Some(entry) = self.windows.get_mut(&window) else {
            return;
        };
        // A new tab becomes the active tab: close the menu.
        entry.block_menu = None;
        let metrics = entry.frame.metrics();
        let (width, height) = entry.renderer.size();
        let tab_bar = tab_bar_height(entry);
        let (rows, cols) = grid_cells(&metrics, width, height, tab_bar);
        let cwd = entry
            .focused_pane()
            .and_then(|pane| pane.cwd.borrow().clone());
        let tab_id = entry.tabs.new_tab();
        // A new tab has one pane that covers the whole grid.
        let pane_id = entry.tabs.active().tree.focus();
        let pane = match pane::spawn(
            window,
            pane_id,
            rows,
            cols,
            (cols as f32 * metrics.cell_width) as usize,
            (rows as f32 * metrics.cell_height) as usize,
            shell_command(cwd, &config),
            config.scrollback_limit,
            proxy,
            entry.frame.share(),
            start,
        ) {
            Ok(pane) => pane,
            Err(error) => {
                // The PTY spawn failed: close the new tab again.
                entry.tabs.close(tab_id);
                eprintln!("poocha: {error}");
                return;
            }
        };
        entry.panes.insert(pane_id, pane);
        entry.sync_window_title();
        entry.window.request_redraw();
    }

    /// Closes the tab: its panes close one by one through the pane
    /// close path, which reaps the PTYs. When the strip becomes
    /// empty, the window closes.
    fn close_tab(&mut self, event_loop: &ActiveEventLoop, window: WindowId, tab: u64) {
        let Some(entry) = self.windows.get_mut(&window) else {
            return;
        };
        // The closing tab can own the menu's pane: close the menu.
        entry.block_menu = None;
        let panes = entry
            .tabs
            .tabs()
            .iter()
            .find(|candidate| candidate.id == tab)
            .map(|candidate| candidate.tree.panes())
            .unwrap_or_default();
        for pane in panes {
            self.close_pane(event_loop, window, pane);
        }
    }

    /// Makes the tab active, updates the OS window title, and
    /// requests a redraw.
    fn select_tab(&mut self, window: WindowId, tab: u64) {
        let Some(entry) = self.windows.get_mut(&window) else {
            return;
        };
        if entry.tabs.select(tab) {
            // A tab switch hides the menu's pane: close the menu.
            entry.block_menu = None;
            entry.sync_window_title();
            entry.window.request_redraw();
        }
    }

    /// Makes the next (`delta` = 1) or previous (`delta` = -1) tab
    /// active. The move wraps around.
    fn cycle_tab(&mut self, window: WindowId, delta: isize) {
        let Some(entry) = self.windows.get_mut(&window) else {
            return;
        };
        if delta > 0 {
            entry.tabs.next();
        } else {
            entry.tabs.prev();
        }
        // A tab switch hides the menu's pane: close the menu.
        entry.block_menu = None;
        entry.sync_window_title();
        entry.window.request_redraw();
    }

    /// Moves the active tab by `delta` positions in the strip.
    fn move_tab(&mut self, window: WindowId, delta: i32) {
        let Some(entry) = self.windows.get_mut(&window) else {
            return;
        };
        entry.tabs.move_active(delta);
        entry.window.request_redraw();
    }

    /// Splits the focused pane of the active tab. The new pane takes
    /// the second half, gets focus, and runs a shell in the working
    /// directory of the previously focused pane.
    fn split_focused(&mut self, window: WindowId, axis: SplitAxis) {
        let (config, _) = self.load_config();
        let proxy = self.proxy.clone();
        let start = self.start;
        let Some(entry) = self.windows.get_mut(&window) else {
            return;
        };
        let metrics = entry.frame.metrics();
        let (width, height) = entry.renderer.size();
        let tab_bar = tab_bar_height(entry);
        let (rows, cols) = grid_cells(&metrics, width, height, tab_bar);
        let (new_id, rect) = {
            let new_id = entry.tabs.alloc_pane();
            let tab = entry.tabs.active_mut();
            if !tab.tree.split(tab.tree.focus(), axis, new_id) {
                return;
            }
            let layout = tab.tree.layout(cols, rows);
            let Some((_, rect)) = layout.iter().find(|(pane, _)| *pane == new_id) else {
                return;
            };
            (new_id, *rect)
        };
        let cwd = entry
            .focused_pane()
            .and_then(|pane| pane.cwd.borrow().clone());
        let pane = match pane::spawn(
            window,
            new_id,
            rect.rows.max(1),
            rect.cols.max(1),
            (rect.cols as f32 * metrics.cell_width) as usize,
            (rect.rows as f32 * metrics.cell_height) as usize,
            shell_command(cwd, &config),
            config.scrollback_limit,
            proxy,
            entry.frame.share(),
            start,
        ) {
            Ok(pane) => pane,
            Err(error) => {
                // The PTY spawn failed: roll the split back.
                entry.tabs.active_mut().tree.close(new_id);
                eprintln!("poocha: {error}");
                return;
            }
        };
        entry.panes.insert(new_id, pane);
        // The model does not move focus on split. The app moves it
        // to the new pane (Ghostty and Kitty behavior).
        entry.tabs.active_mut().tree.set_focus(new_id);
        // The rects of the other panes of the tab changed.
        entry.resize_panes(width, height);
        entry.window.request_redraw();
    }

    /// Moves the focus along the panes of the active tab in tree
    /// order. `delta` is 1 or -1. The move wraps around.
    fn cycle_pane(&mut self, window: WindowId, delta: isize) {
        let Some(entry) = self.windows.get_mut(&window) else {
            return;
        };
        let tree = &mut entry.tabs.active_mut().tree;
        let panes = tree.panes();
        if panes.len() < 2 {
            return;
        }
        let index = panes
            .iter()
            .position(|pane| *pane == tree.focus())
            .unwrap_or(0);
        let next = (index as isize + delta).rem_euclid(panes.len() as isize) as usize;
        let _ = tree.set_focus(panes[next]);
        entry.window.request_redraw();
    }

    /// Moves the focus to the geometric neighbor in the direction.
    fn focus_direction(&mut self, window: WindowId, direction: Direction) {
        let Some(entry) = self.windows.get_mut(&window) else {
            return;
        };
        let metrics = entry.frame.metrics();
        let (width, height) = entry.renderer.size();
        let tab_bar = tab_bar_height(entry);
        let (rows, cols) = grid_cells(&metrics, width, height, tab_bar);
        if entry
            .tabs
            .active_mut()
            .tree
            .focus_direction(direction, cols, rows)
        {
            entry.window.request_redraw();
        }
    }

    /// Applies a config that changed on disk (feature 28).
    fn reload_config(&mut self) {
        let (config, config_error) = self.load_config();
        for entry in self.windows.values_mut() {
            entry.overlay.config_error = config_error.clone();
            let scale = entry.window.scale_factor() as f32;
            entry.set_font_size(config.font_size * scale);
            if let Some(pane) = entry.focused_pane() {
                entry.theme = theme(&pane.terminal, &config);
            }
            entry.clear = wgpu::Color {
                r: entry.theme.background[0] as f64,
                g: entry.theme.background[1] as f64,
                b: entry.theme.background[2] as f64,
                a: 1.0,
            };
            let (width, height) = entry.window.inner_size();
            entry.resize_panes(width, height);
            entry.window.request_redraw();
        }
    }
}

impl ApplicationHandler<PoochaEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if !self.windows.is_empty() {
            return;
        }
        match self.create_window(event_loop) {
            Ok(window_id) => {
                if let Some(entry) = self.windows.get(&window_id) {
                    entry.window.request_redraw();
                }
            }
            Err(error) => {
                eprintln!("poocha: {error}");
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: PoochaEvent) {
        match event {
            PoochaEvent::Redraw { window, pane } => {
                let Some(entry) = self.windows.get_mut(&window) else {
                    return;
                };
                // Mark activity only on the tab that owns the damaged
                // pane. `mark_activity` no-ops on the active tab.
                let tab_id = entry
                    .tabs
                    .tabs()
                    .iter()
                    .find(|tab| tab.tree.contains(pane))
                    .map(|tab| tab.id);
                if let Some(tab_id) = tab_id {
                    entry.tabs.mark_activity(tab_id);
                }
                entry.window.request_redraw();
            }
            PoochaEvent::Title {
                window,
                pane,
                title,
            } => {
                let Some(entry) = self.windows.get_mut(&window) else {
                    return;
                };
                let Some(tab_id) = entry
                    .tabs
                    .tabs()
                    .iter()
                    .find(|tab| tab.tree.panes().contains(&pane))
                    .map(|tab| tab.id)
                else {
                    return;
                };
                entry.tabs.set_title(tab_id, title.clone());
                if entry.tabs.active().id == tab_id {
                    entry.window.set_title(&title);
                }
                // The tab bar shows the title of every tab, so a
                // title change needs a redraw.
                entry.window.request_redraw();
            }
            PoochaEvent::ClipboardSet { data } => {
                // The program sets the clipboard. poocha decodes the
                // base64 data and stores it.
                if let Some(bytes) = base64::decode(&data)
                    && let Ok(text) = String::from_utf8(bytes)
                    && let Ok(mut board) = arboard::Clipboard::new()
                {
                    let _ = board.set_text(text);
                }
            }
            PoochaEvent::ClipboardQuery {
                window,
                pane,
                target,
            } => {
                let Some(entry) = self.windows.get_mut(&window) else {
                    return;
                };
                entry.consent_target = Some((pane, target.clone()));
                entry.overlay.clipboard_consent = Some(ClipboardConsent {
                    target: target.chars().next().unwrap_or('c'),
                });
                entry.window.request_redraw();
            }
            PoochaEvent::ChildExited { window, pane } => {
                self.close_pane(event_loop, window, pane);
            }
            PoochaEvent::WorkingDirectory { window, pane, path } => {
                if let Some(entry) = self.windows.get(&window)
                    && let Some(pane) = entry.panes.get(&pane)
                {
                    *pane.cwd.borrow_mut() = Some(PathBuf::from(path));
                }
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let consumed = match self.windows.get_mut(&window_id) {
            Some(entry) => {
                let raw = entry.window.raw();
                let response = entry.egui.on_window_event(raw.as_ref(), &event);
                // egui-winit does not request the redraw itself.
                if response.repaint {
                    entry.window.request_redraw();
                }
                response.consumed
            }
            None => return,
        };

        // The scale factor change needs the config, which borrows the
        // whole app. Handle it before the entry borrow.
        if let WindowEvent::ScaleFactorChanged { scale_factor, .. } = &event {
            let scale_factor = *scale_factor;
            let (config, config_error) = self.load_config();
            if let Some(entry) = self.windows.get_mut(&window_id) {
                entry.overlay.config_error = config_error;
                entry.set_font_size(config.font_size * scale_factor as f32);
                entry.window.request_redraw();
            }
            return;
        }

        let Some(entry) = self.windows.get_mut(&window_id) else {
            return;
        };
        // A matched app action runs after the entry borrow ends
        // (the action dispatch needs the whole app). The tab bar
        // action from the last drawn frame runs the same way.
        let mut action = None;
        let mut tab_action = None;
        let mut menu_action = None;
        match event {
            WindowEvent::RedrawRequested => {
                let (tab, menu) = entry.render_frame();
                tab_action = tab;
                menu_action = menu;
            }
            WindowEvent::Resized(size) => {
                entry.renderer.resize(size.width, size.height);
                entry.resize_panes(size.width, size.height);
                entry.window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { .. } => unreachable!("handled above"),
            WindowEvent::ModifiersChanged(modifiers) => {
                entry.mods = WinMods::from_winit(modifiers.state());
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if consumed || event.state != ElementState::Pressed {
                    return;
                }
                // Escape closes an open block menu; the terminal does
                // not see the key.
                if entry.block_menu.is_some()
                    && matches!(event.logical_key, Key::Named(NamedKey::Escape))
                {
                    entry.block_menu = None;
                    entry.window.request_redraw();
                    return;
                }
                if let Some(matched) = match_action(&event, &entry.mods) {
                    // The terminal never sees a matched key.
                    action = Some(matched);
                } else {
                    let Some(pane) = entry.focused_pane() else {
                        return;
                    };
                    let application_cursor = pane
                        .terminal
                        .lock()
                        .expect("terminal mutex")
                        .modes()
                        .application_cursor;
                    if let Some(bytes) = encode_key(&event, entry.mods, application_cursor) {
                        let _ = pane.writer_tx.send(bytes);
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                entry.cursor_pos = (position.x, position.y);
                if !consumed {
                    let button = entry.pressed.unwrap_or(CoreMouseButton::None);
                    let mods = core_mods(entry.mods);
                    entry.send_mouse(MouseEventKind::Move, button, mods);
                }
            }
            WindowEvent::MouseInput {
                state: button_state,
                button,
                ..
            } => {
                if consumed {
                    return;
                }
                let Some(core) = core_button(mouse_button(button)) else {
                    return;
                };
                let mods = core_mods(entry.mods);
                match button_state {
                    ElementState::Pressed => {
                        // A right press opens the block menu when the
                        // row under the cursor belongs to a block. The
                        // menu consumes the press: the program does
                        // not see it. With no menu target (the program
                        // tracks the mouse, the alternate screen is
                        // active, or the row has no block) the press
                        // follows the normal path, and an open menu
                        // closes.
                        if core == CoreMouseButton::Right {
                            if let Some((pane_id, block_id)) =
                                entry.block_menu_at(entry.cursor_pos.0, entry.cursor_pos.1)
                            {
                                // egui works in points; `cursor_pos`
                                // is physical pixels.
                                let scale = entry.window.scale_factor() as f32;
                                entry.open_menu(
                                    pane_id,
                                    block_id,
                                    (
                                        entry.cursor_pos.0 as f32 / scale,
                                        entry.cursor_pos.1 as f32 / scale,
                                    ),
                                );
                                return;
                            }
                            if entry.block_menu.take().is_some() {
                                entry.window.request_redraw();
                            }
                        }
                        // A left press focuses the pane under the
                        // cursor.
                        if core == CoreMouseButton::Left
                            && let Some((pane_id, _)) =
                                entry.pane_at(entry.cursor_pos.0, entry.cursor_pos.1)
                            && entry.tabs.active_mut().tree.set_focus(pane_id)
                        {
                            entry.window.request_redraw();
                        }
                        // A left press in the stripe zone toggles the
                        // block; the program does not see the click.
                        if core == CoreMouseButton::Left
                            && entry.toggle_block_at(entry.cursor_pos.0, entry.cursor_pos.1)
                        {
                            // The stripe consumed the press. Do not
                            // set `pressed`: the drag path must not
                            // report motion, and the release must not
                            // go to the program (it never saw the
                            // press).
                            entry.window.request_redraw();
                        } else {
                            entry.pressed = Some(core);
                            entry.press_pos = Some(entry.cursor_pos);
                            entry.send_mouse(MouseEventKind::Press, core, mods);
                        }
                    }
                    ElementState::Released => {
                        // Send the release only when the press went to
                        // the program. A stripe-consumed press left
                        // `pressed` empty, so its release is dropped.
                        let press_pos = entry.press_pos.take();
                        if entry.pressed.take() == Some(core) {
                            entry.send_mouse(MouseEventKind::Release, core, mods);
                            // Click to move the cursor (`cl=line`): a
                            // left release without a drag. The helper
                            // checks the other conditions (primary
                            // screen, focused pane, no mouse tracking).
                            let dragged = press_pos.is_some_and(|pos| {
                                (pos.0 - entry.cursor_pos.0).abs() > CLICK_DRAG_MAX_PX
                                    || (pos.1 - entry.cursor_pos.1).abs() > CLICK_DRAG_MAX_PX
                            });
                            if core == CoreMouseButton::Left && !dragged {
                                entry.click_move_cursor();
                            }
                        }
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if consumed {
                    return;
                }
                let (button, lines) = match delta {
                    MouseScrollDelta::LineDelta(_, y) if y > 0.0 => {
                        // A wheel mouse after a touchpad gesture
                        // starts with a clean accumulator.
                        entry.wheel_pixels = 0.0;
                        (CoreMouseButton::WheelUp, y as usize)
                    }
                    MouseScrollDelta::LineDelta(_, y) if y < 0.0 => {
                        entry.wheel_pixels = 0.0;
                        (CoreMouseButton::WheelDown, (-y) as usize)
                    }
                    MouseScrollDelta::PixelDelta(position) => {
                        // Touchpads send many small pixel deltas.
                        // Accumulate them; one cell height is one
                        // line.
                        let cell_height = entry.frame.metrics().cell_height;
                        let (acc, lines) =
                            accumulate_wheel(entry.wheel_pixels, position.y, cell_height);
                        entry.wheel_pixels = acc;
                        if lines == 0 {
                            return;
                        }
                        if lines > 0 {
                            (CoreMouseButton::WheelUp, lines.unsigned_abs() as usize)
                        } else {
                            (CoreMouseButton::WheelDown, lines.unsigned_abs() as usize)
                        }
                    }
                    _ => return,
                };
                let mods = core_mods(entry.mods);
                // The wheel scrolls the view on the primary screen;
                // otherwise the program gets the mouse events. A
                // wheel notch scrolls 3 lines; accumulated pixel
                // deltas scroll their whole lines (no 3x factor).
                let scroll_lines = match delta {
                    MouseScrollDelta::PixelDelta(_) => lines,
                    _ => 3 * lines.max(1),
                };
                if entry.mouse_wheel(button, lines, scroll_lines, mods) {
                    entry.window.request_redraw();
                }
            }
            WindowEvent::Focused(focused) => {
                let Some(pane) = entry.focused_pane() else {
                    return;
                };
                let focus_events = pane
                    .terminal
                    .lock()
                    .expect("terminal mutex")
                    .modes()
                    .focus_events;
                if focus_events {
                    let bytes = if focused {
                        b"\x1b[I".to_vec()
                    } else {
                        b"\x1b[O".to_vec()
                    };
                    let _ = pane.writer_tx.send(bytes);
                }
            }
            WindowEvent::Ime(ime) => match ime {
                Ime::Preedit(text, _) => {
                    entry.overlay.ime_preedit = text;
                    entry.window.request_redraw();
                }
                Ime::Commit(text) => {
                    entry.overlay.ime_preedit = String::new();
                    if let Some(pane) = entry.focused_pane() {
                        let _ = pane.writer_tx.send(text.into_bytes());
                    }
                    entry.window.request_redraw();
                }
                _ => {}
            },
            WindowEvent::CloseRequested => {
                // Dropping the entry drops the panes, which drops the
                // PTYs. The PTY drop handles the child process.
                self.windows.remove(&window_id);
                if self.windows.is_empty() {
                    event_loop.exit();
                }
            }
            _ => {}
        }
        if let Some(action) = action {
            self.run_action(event_loop, window_id, action);
        }
        if let Some(tab_action) = tab_action {
            self.run_tab_action(event_loop, window_id, tab_action);
        }
        if let Some((pane_id, block_id, menu_pick)) = menu_action {
            self.run_block_menu_action(window_id, pane_id, block_id, menu_pick);
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        // Config reload (feature 28): poll the file time every 2 s.
        if self.last_config_check.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.last_config_check = Instant::now();
        let mtime = self.read_config_mtime();
        if mtime != self.config_mtime {
            self.reload_config();
            self.config_mtime = mtime;
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        // Drop the windows; each PTY drop sends SIGHUP to the child
        // and reaps it.
        self.windows.clear();
    }
}

/// The height of the tab bar strip in pixels. The egui panel is
/// `tabbar::BAR_HEIGHT` points tall, which is this many physical
/// pixels.
fn tab_bar_height(entry: &WindowEntry) -> f32 {
    tabbar::BAR_HEIGHT * entry.window.scale_factor() as f32
}

/// The width of the block stripe in pixels.
const STRIPE_WIDTH: f32 = 3.0;
/// The width of the click zone at the left edge of a pane. A left
/// press in this zone toggles the block of the row. The zone belongs
/// to poocha: it overlays the left edge of the first cell (the text
/// keeps its origin).
const STRIPE_ZONE_WIDTH: f32 = 8.0;
/// The size of the collapse marker square in pixels.
const MARKER_SIZE: f32 = 6.0;
/// The drag threshold in pixels: a release farther than this from the
/// press is a drag, not a click, and does not move the cursor.
const CLICK_DRAG_MAX_PX: f64 = 5.0;

/// The block id of a visible snapshot row, or `None` when the row is
/// out of range or has no block.
fn block_id_at(rows: &[Row], cell_row: usize) -> Option<u64> {
    rows.get(cell_row).and_then(|row| row.block_id)
}

/// The block whose command row sticks to the top of the pane, if any
/// (feature 59): the block that owns the top visible row (`rows[0]`),
/// when its command row scrolled above the view. `rows` are the
/// visible snapshot rows and `view_offset` is the snapshot view
/// offset. `pushed` is the scrollback `total_pushed` count:
/// `pushed - view_offset` is the first visible row in the absolute
/// history space of `CommandBlock::command_row`, so the comparison
/// stays correct after the scrollback drops rows. Returns `None` when
/// the top row has no block, or when the command row is in the view
/// (the live view with a visible command row, or the alternate
/// screen, whose rows have no block ids).
fn sticky_block(
    rows: &[Row],
    blocks: &BlockTracker,
    pushed: usize,
    view_offset: usize,
) -> Option<u64> {
    let id = rows.first()?.block_id?;
    let block = blocks.get(id)?;
    let top = pushed.saturating_sub(view_offset);
    (block.command_row < top).then_some(id)
}

/// The cursor row as an absolute history row (the same space as
/// `CommandBlock::command_row`).
fn cursor_absolute(terminal: &Terminal) -> usize {
    terminal.scrollback().total_pushed() + terminal.screens().active().cursor().row
}

/// True when a collapse toggle must skip the block (feature 57): the
/// block is the open block and it has no output rows yet. The open
/// block without output is the live prompt (empty or with a command
/// still in edit) or a command that did not print. Collapsing it
/// does nothing visible, and the collapsed flag would hide the
/// output that arrives later. `cursor_absolute` is the cursor row in
/// absolute history rows (see `cursor_absolute`).
fn skip_empty_open_block(blocks: &BlockTracker, id: u64, cursor_absolute: usize) -> bool {
    if blocks.open_id() != Some(id) {
        return false;
    }
    let Some(block) = blocks.get(id) else {
        return false;
    };
    // No output start: the command did not run yet (the prompt is
    // empty or in edit). The input can wrap below the command row,
    // so only the missing output start proves "no output" here.
    if block.start_time_ms.is_none() {
        return true;
    }
    // Output started: the rows below the command row are the output.
    // The cursor sits below the command row only when output moved
    // it there.
    cursor_absolute <= block.command_row
}

/// The block under the cursor in a snapshot: the nearest block row at
/// or above the cursor row. The fallback above the cursor covers two
/// cases: the cursor sits on an empty row below the output of a
/// running command (the row has no block id), or the cursor is hidden
/// inside a collapsed block (its command row is the visible row right
/// above the cursor's insertion point). When the view is scrolled up
/// the cursor is off-view; the block of the top visible row is the
/// target, so the key always gives visible feedback. Returns `None`
/// on the alternate screen and when no row with a block is found.
fn cursor_block(snapshot: &poocha_core::terminal::Snapshot) -> Option<u64> {
    if snapshot.screen != ScreenKind::Primary {
        return None;
    }
    if !snapshot.cursor_visible && snapshot.view_offset != 0 {
        return block_id_at(&snapshot.rows, 0);
    }
    let top = if snapshot.cursor_visible {
        snapshot.cursor.row
    } else {
        snapshot.cursor.row.checked_sub(1)?
    };
    (0..=top)
        .rev()
        .find_map(|row| block_id_at(&snapshot.rows, row))
}

/// After a collapse: when the block's command row is outside the
/// view, scroll so it becomes the top row. Keeps the collapsed block
/// reachable for the next click or key press. Does nothing on expand
/// or when the command row is already visible.
fn keep_command_row_visible(terminal: &mut Terminal, id: u64) {
    let Some(block) = terminal.blocks().get(id) else {
        return;
    };
    if !block.collapsed {
        return;
    }
    let dropped = terminal.scrollback().total_pushed() - terminal.scrollback().len();
    let Some(combined) = block.command_row.checked_sub(dropped) else {
        // The command row fell out of the scrollback.
        return;
    };
    let top = terminal.top_visible_row();
    let rows = terminal.size().rows;
    if combined < top || combined >= top + rows {
        terminal.scroll_to_top_row(combined);
    }
}

/// The stripe color of a block: gray while it runs, green on exit
/// status 0, red on any other status.
fn stripe_color(exit_status: Option<i32>) -> [f32; 4] {
    match exit_status {
        None => rgba(128, 128, 128),
        Some(0) => rgba(80, 200, 80),
        Some(_) => rgba(220, 60, 60),
    }
}

/// The arrow keys that move the readline cursor to the clicked cell
/// (click to move the cursor, OSC 133 `cl=line`). `target` is the
/// clicked cell (row, column) in screen coordinates. Returns `None`
/// unless every condition holds: the primary screen is active, the
/// program does not track the mouse, the shell declared `cl=line`,
/// the open block waits for input (no command runs), the shell sent a
/// B mark, and the view is at the bottom with no collapsed rows
/// hidden (only then do the screen coordinates match the snapshot
/// rows). A zero-cell move returns `None`: there is nothing to send.
fn click_move_bytes(terminal: &Terminal, target: (usize, usize)) -> Option<Vec<u8>> {
    if terminal.screens().active_kind() != ScreenKind::Primary {
        return None;
    }
    let modes = terminal.modes();
    if modes.mouse_tracking != MouseTracking::Off {
        return None;
    }
    if terminal.blocks().click_mode() != ClickMode::Line {
        return None;
    }
    // A running command owns the input: the open block only counts
    // before its output starts.
    let open = terminal.blocks().open_id()?;
    if terminal.blocks().get(open)?.start_time_ms.is_some() {
        return None;
    }
    // The block rows are absolute history rows; `total_pushed` turns
    // them into screen rows.
    let input_row = terminal
        .blocks()
        .open_input_row()?
        .checked_sub(terminal.scrollback().total_pushed())?;
    let input_col = terminal.blocks().open_input_col()?;
    let snapshot = terminal.snapshot();
    if snapshot.view_offset != 0
        || !snapshot.cursor_visible
        || snapshot.rows.len() != terminal.size().rows
    {
        return None;
    }
    let cols = terminal.size().cols;
    let input_start = input_row * cols + input_col;
    let cursor = (snapshot.cursor.row, snapshot.cursor.col);
    let (left, count) = click_move_keys(&snapshot.rows, input_start, cursor, target)?;
    if count == 0 {
        return None;
    }
    let keys = match (left, modes.application_cursor) {
        (true, true) => "\x1bOD",
        (true, false) => "\x1b[D",
        (false, true) => "\x1bOC",
        (false, false) => "\x1b[C",
    };
    let mut bytes = Vec::with_capacity(keys.len() * count);
    for _ in 0..count {
        bytes.extend_from_slice(keys.as_bytes());
    }
    Some(bytes)
}

/// The arrow-key count and direction to move the cursor from `cur`
/// (row, column) to `target` (row, column) inside the input region.
/// `rows` are the visible rows of the live view. `input_start` is the
/// linear cell index of the first input cell (`row * cols + col` of
/// the B mark), so the prompt text on the first input row does not
/// count. The input region runs from the input start over the wrapped
/// rows (a row with `wrapped` continues on the next row) and ends one
/// cell past the last non-empty cell of the last input row; a target
/// past the end clamps to the end. Positions count cells, row-major.
/// Returns `(left, count)`, or `None` when the cursor or the target
/// is outside the input region.
fn click_move_keys(
    rows: &[Row],
    input_start: usize,
    cur: (usize, usize),
    target: (usize, usize),
) -> Option<(bool, usize)> {
    let cols = rows.first()?.cells.len();
    if cols == 0 {
        return None;
    }
    let input_row = input_start / cols;
    let input_col = input_start % cols;
    // The last input row: the end of the wrapped chain.
    let mut last_row = input_row;
    while rows.get(last_row).is_some_and(|row| row.wrapped) {
        last_row += 1;
    }
    if last_row >= rows.len() {
        return None;
    }
    // The cursor must be in the region.
    let (cur_row, cur_col) = cur;
    if cur_row < input_row || cur_row > last_row || cur_col >= cols {
        return None;
    }
    if cur_row == input_row && cur_col < input_col {
        return None;
    }
    // The target must be in the region. The prompt text left of the
    // input start on the first row is not input.
    let (target_row, target_col) = (target.0, target.1.min(cols - 1));
    if target_row < input_row || target_row > last_row {
        return None;
    }
    if target_row == input_row && target_col < input_col {
        return None;
    }
    // The input end: one cell past the last non-empty cell of the
    // last input row, never left of the region start on that row.
    let start_col = if last_row == input_row { input_col } else { 0 };
    let last_non_empty = rows[last_row].cells[start_col..]
        .iter()
        .rposition(|cell| !cell.text.trim().is_empty())
        .map(|index| start_col + index);
    let end_col = last_non_empty.map_or(start_col, |index| index + 1);
    let input_end = last_row * cols + end_col;
    let cur_pos = cur_row * cols + cur_col;
    let target_pos = (target_row * cols + target_col).min(input_end);
    Some(if target_pos < cur_pos {
        (true, cur_pos - target_pos)
    } else {
        (false, target_pos - cur_pos)
    })
}

/// Builds the command for a new pane: the user's shell in `cwd`, with
/// the shell integration injected when the resources exist and the
/// config allows it.
fn shell_command(cwd: Option<PathBuf>, config: &Config) -> poocha_pty::Command {
    let mut command = poocha_pty::Command::shell();
    command.cwd = cwd;
    match shell_integration::resources_dir() {
        Some(resources) => shell_integration::inject(command, &resources, config.shell_integration),
        None => command,
    }
}

/// Maps the window modifiers to the core modifiers.
fn core_mods(mods: WinMods) -> CoreMods {
    CoreMods {
        shift: mods.shift,
        alt: mods.alt,
        ctrl: mods.ctrl,
    }
}

/// The wheel rule: the wheel scrolls the view when the pane shows the
/// primary screen and the program does not track the mouse. Otherwise
/// the wheel goes to the program as mouse events.
fn wheel_scrolls_view(screen: ScreenKind, tracking: MouseTracking) -> bool {
    screen == ScreenKind::Primary && tracking == MouseTracking::Off
}

/// Accumulates touchpad pixel deltas into whole scroll lines. One
/// line is `cell_height` pixels. Returns the new accumulator (the
/// sub-line remainder) and the whole lines to scroll. The sign
/// matches the delta sign: positive `delta_px` gives positive lines
/// (scroll up, like `LineDelta` with y > 0).
fn accumulate_wheel(acc: f64, delta_px: f64, cell_height: f32) -> (f64, i32) {
    let total = acc + delta_px;
    let lines = (total / cell_height as f64).trunc() as i32;
    (total - f64::from(lines) * cell_height as f64, lines)
}

/// Computes the grid size of the terminal area. The terminal area is
/// the window minus the tab bar strip.
fn grid_cells(metrics: &CellMetrics, width: u32, height: u32, tab_bar: f32) -> (usize, usize) {
    let cols = ((width as f32 / metrics.cell_width) as usize).max(1);
    let rows = (((height as f32 - tab_bar).max(0.0) / metrics.cell_height) as usize).max(1);
    (rows, cols)
}

/// Resizes one pane: the terminal, then the PTY. Replies go to the
/// writer thread of the pane.
fn resize_pane(pane: &Pane, metrics: &CellMetrics, rect: CellRect) {
    let rows = rect.rows.max(1);
    let cols = rect.cols.max(1);
    let width_px = (cols as f32 * metrics.cell_width) as usize;
    let height_px = (rows as f32 * metrics.cell_height) as usize;
    let events = pane
        .terminal
        .lock()
        .expect("terminal mutex")
        .resize(rows, cols, width_px, height_px);
    for event in events {
        if let TerminalEvent::Reply(bytes) = event {
            let _ = pane.writer_tx.send(bytes);
        }
    }
    let _ = pane.pty.resize(poocha_pty::PtySize {
        rows: rows as u16,
        cols: cols as u16,
        width_px: width_px as u16,
        height_px: height_px as u16,
    });
}

/// Builds the draw theme from the terminal palette and the config.
fn theme(terminal: &Arc<Mutex<Terminal>>, config: &Config) -> Theme {
    let mut theme = Theme {
        foreground: rgba(
            config.foreground.r,
            config.foreground.g,
            config.foreground.b,
        ),
        background: rgba(
            config.background.r,
            config.background.g,
            config.background.b,
        ),
        palette: [[0.0; 4]; 256],
    };
    let mut palette = [[0.0; 4]; 256];
    {
        let terminal = terminal.lock().expect("terminal mutex");
        for (index, slot) in palette.iter_mut().enumerate() {
            let color = terminal.palette_color(index as u8);
            *slot = theme.resolve(color, theme.foreground);
        }
    }
    theme.palette = palette;
    theme
}

/// Maps a winit mouse button to the core button, or `None` for
/// unknown buttons.
fn core_button(kind: MouseButtonKind) -> Option<CoreMouseButton> {
    match kind {
        MouseButtonKind::Left => Some(CoreMouseButton::Left),
        MouseButtonKind::Middle => Some(CoreMouseButton::Middle),
        MouseButtonKind::Right => Some(CoreMouseButton::Right),
        MouseButtonKind::Other => None,
    }
}

/// Which part of a command block `block_text` extracts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlockPart {
    /// The command row (the first row of the block).
    Command,
    /// The rows after the command row.
    Output,
    /// The command row and the output.
    All,
    /// The error text. Release 1 simplification (recorded in the
    /// M3-B plan): the error is the whole output.
    Error,
}

/// Extracts text from the rows of one block. `rows` holds rows of
/// the history (scrollback rows and primary screen rows); only the
/// rows with `block_id` count. The command row is the first row with
/// the block id. Trailing empty cells are trimmed per row; rows join
/// with "\n".
fn block_text(rows: &[Row], block_id: u64, what: BlockPart) -> String {
    let mut lines = rows
        .iter()
        .filter(|row| row.block_id == Some(block_id))
        .map(|row| row.text().trim_end().to_string());
    let command = lines.next().unwrap_or_default();
    let output = lines.collect::<Vec<_>>().join("\n");
    match what {
        BlockPart::Command => command,
        BlockPart::Output | BlockPart::Error => output,
        BlockPart::All => {
            let mut all = command;
            if !output.is_empty() {
                all.push('\n');
                all.push_str(&output);
            }
            all
        }
    }
}

/// All rows of the history that can carry block ids: the scrollback
/// rows and the primary screen rows. `block_text` filters the rows
/// of the block out of this list. Collapsed blocks keep their rows
/// here, so the copy actions work on collapsed blocks too.
fn block_rows(terminal: &Terminal) -> Vec<Row> {
    terminal
        .scrollback()
        .rows()
        .iter()
        .chain(terminal.screens().primary().cells().iter())
        .cloned()
        .collect()
}

/// Stores text on the system clipboard (the M2 ClipboardSet
/// pattern).
fn set_clipboard(text: String) {
    if let Ok(mut board) = arboard::Clipboard::new() {
        let _ = board.set_text(text);
    }
}

/// Opens a URL in the system browser. Errors are ignored: release 1
/// has no place to show them.
fn open_url(url: &str) {
    #[cfg(target_os = "linux")]
    let result = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("cmd")
        .args(["/c", "start", "", url])
        .spawn();
    let _ = result;
}

/// Percent-encodes text for a URL query. Alphanumerics and `-._~`
/// stay; every other byte becomes `%XX` (uppercase hex, UTF-8
/// bytes).
fn percent_encode(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;
    use poocha_window::winit::keyboard::{Key, NamedKey};

    // winit has no public `KeyEvent` constructor, so the tests call
    // `match_logical_key` with a `Key`, like the `encode_logical_key`
    // tests in poocha-window.
    fn character(c: char) -> Key<&'static str> {
        let text: &'static str = Box::leak(c.to_string().into_boxed_str());
        Key::Character(text)
    }

    fn named(named: NamedKey) -> Key<&'static str> {
        Key::Named(named)
    }

    #[test]
    fn ctrl_shift_t_is_new_tab() {
        let mods = WinMods {
            ctrl: true,
            shift: true,
            ..WinMods::default()
        };
        assert_eq!(
            match_logical_key(&character('t'), &mods),
            Some(AppAction::NewTab)
        );
    }

    #[test]
    fn ctrl_shift_n_is_new_window() {
        let mods = WinMods {
            ctrl: true,
            shift: true,
            ..WinMods::default()
        };
        assert_eq!(
            match_logical_key(&character('n'), &mods),
            Some(AppAction::NewWindow)
        );
        // Shift changes the logical key: Ctrl+Shift+N is "N".
        assert_eq!(
            match_logical_key(&character('N'), &mods),
            Some(AppAction::NewWindow)
        );
    }

    #[test]
    fn cmd_n_is_new_window_on_macos() {
        let mods = WinMods {
            logo: true,
            ..WinMods::default()
        };
        assert_eq!(
            match_logical_key(&character('n'), &mods),
            Some(AppAction::NewWindow)
        );
    }

    #[test]
    fn plain_n_is_not_an_action() {
        assert_eq!(
            match_logical_key(&character('n'), &WinMods::default()),
            None
        );
    }

    #[test]
    fn plain_t_is_not_an_action() {
        assert_eq!(
            match_logical_key(&character('t'), &WinMods::default()),
            None
        );
    }

    #[test]
    fn ctrl_shift_e_splits_right() {
        let mods = WinMods {
            ctrl: true,
            shift: true,
            ..WinMods::default()
        };
        assert_eq!(
            match_logical_key(&character('e'), &mods),
            Some(AppAction::SplitRight)
        );
    }

    #[test]
    fn alt_right_focuses_right() {
        let mods = WinMods {
            alt: true,
            ..WinMods::default()
        };
        assert_eq!(
            match_logical_key(&named(NamedKey::ArrowRight), &mods),
            Some(AppAction::FocusPane(Direction::Right))
        );
    }

    #[test]
    fn cmd_alt_arrows_switch_tabs_on_macos() {
        // The command arms win over the alt arms: Cmd+Alt+Arrow
        // switches tabs; it does not focus a pane.
        let mods = WinMods {
            logo: true,
            alt: true,
            ..WinMods::default()
        };
        assert_eq!(
            match_logical_key(&named(NamedKey::ArrowLeft), &mods),
            Some(AppAction::PrevTab)
        );
        assert_eq!(
            match_logical_key(&named(NamedKey::ArrowRight), &mods),
            Some(AppAction::NextTab)
        );
    }

    #[test]
    fn cmd_t_is_new_tab_on_macos() {
        // The matcher is platform-independent: the logo key counts as
        // the command modifier on every platform.
        let mods = WinMods {
            logo: true,
            ..WinMods::default()
        };
        assert_eq!(
            match_logical_key(&character('t'), &mods),
            Some(AppAction::NewTab)
        );
    }

    #[test]
    fn shifted_logical_keys_still_match() {
        // Shift changes the logical key: Ctrl+Shift+E is "E" and
        // Ctrl+Shift+] is "}" on a US layout.
        let mods = WinMods {
            ctrl: true,
            shift: true,
            ..WinMods::default()
        };
        assert_eq!(
            match_logical_key(&character('E'), &mods),
            Some(AppAction::SplitRight)
        );
        assert_eq!(
            match_logical_key(&character('}'), &mods),
            Some(AppAction::NextPane)
        );
        assert_eq!(
            match_logical_key(&character('{'), &mods),
            Some(AppAction::PrevPane)
        );
    }

    #[test]
    fn logo_alone_does_not_split() {
        // Splits use Ctrl+Shift only, not the logo key.
        let mods = WinMods {
            logo: true,
            ..WinMods::default()
        };
        assert_eq!(match_logical_key(&character('e'), &mods), None);
    }

    #[test]
    fn ctrl_without_shift_is_not_an_action() {
        let mods = WinMods {
            ctrl: true,
            ..WinMods::default()
        };
        assert_eq!(match_logical_key(&character('t'), &mods), None);
        assert_eq!(match_logical_key(&character('e'), &mods), None);
    }

    #[test]
    fn plain_arrow_is_not_an_action() {
        assert_eq!(
            match_logical_key(&named(NamedKey::ArrowRight), &WinMods::default()),
            None
        );
    }

    #[test]
    fn shift_pageup_scrolls_a_page() {
        let mods = WinMods {
            shift: true,
            ..WinMods::default()
        };
        assert_eq!(
            match_logical_key(&named(NamedKey::PageUp), &mods),
            Some(AppAction::ScrollPageUp)
        );
        assert_eq!(
            match_logical_key(&named(NamedKey::PageDown), &mods),
            Some(AppAction::ScrollPageDown)
        );
    }

    #[test]
    fn ctrl_shift_home_scrolls_to_top() {
        let mods = WinMods {
            ctrl: true,
            shift: true,
            ..WinMods::default()
        };
        assert_eq!(
            match_logical_key(&named(NamedKey::Home), &mods),
            Some(AppAction::ScrollToTop)
        );
        assert_eq!(
            match_logical_key(&named(NamedKey::End), &mods),
            Some(AppAction::ScrollToBottom)
        );
    }

    #[test]
    fn ctrl_shift_pageup_still_moves_the_tab() {
        // Ctrl+Shift+PageUp is a command key: it moves the tab. Only
        // shift alone scrolls the view.
        let mods = WinMods {
            ctrl: true,
            shift: true,
            ..WinMods::default()
        };
        assert_eq!(
            match_logical_key(&named(NamedKey::PageUp), &mods),
            Some(AppAction::MoveTabBackward)
        );
    }

    #[test]
    fn plain_pageup_and_home_are_not_actions() {
        // The shell keeps plain PageUp and Home.
        assert_eq!(
            match_logical_key(&named(NamedKey::PageUp), &WinMods::default()),
            None
        );
        assert_eq!(
            match_logical_key(&named(NamedKey::Home), &WinMods::default()),
            None
        );
    }

    #[test]
    fn ctrl_shift_up_jumps_between_prompts() {
        let mods = WinMods {
            ctrl: true,
            shift: true,
            ..WinMods::default()
        };
        assert_eq!(
            match_logical_key(&named(NamedKey::ArrowUp), &mods),
            Some(AppAction::JumpToPrevPrompt)
        );
        assert_eq!(
            match_logical_key(&named(NamedKey::ArrowDown), &mods),
            Some(AppAction::JumpToNextPrompt)
        );
    }

    #[test]
    fn cmd_up_jumps_between_prompts_on_macos() {
        // The logo key is the command modifier on macOS.
        let mods = WinMods {
            logo: true,
            ..WinMods::default()
        };
        assert_eq!(
            match_logical_key(&named(NamedKey::ArrowUp), &mods),
            Some(AppAction::JumpToPrevPrompt)
        );
        assert_eq!(
            match_logical_key(&named(NamedKey::ArrowDown), &mods),
            Some(AppAction::JumpToNextPrompt)
        );
    }

    #[test]
    fn plain_up_is_not_an_action() {
        // The shell keeps the plain arrow keys (cursor keys).
        assert_eq!(
            match_logical_key(&named(NamedKey::ArrowUp), &WinMods::default()),
            None
        );
        assert_eq!(
            match_logical_key(&named(NamedKey::ArrowDown), &WinMods::default()),
            None
        );
    }

    #[test]
    fn ctrl_shift_x_toggles_collapse() {
        let mods = WinMods {
            ctrl: true,
            shift: true,
            ..WinMods::default()
        };
        assert_eq!(
            match_logical_key(&character('x'), &mods),
            Some(AppAction::ToggleCollapse)
        );
        // Shift changes the logical key: Ctrl+Shift+X is "X".
        assert_eq!(
            match_logical_key(&character('X'), &mods),
            Some(AppAction::ToggleCollapse)
        );
    }

    #[test]
    fn plain_x_and_ctrl_x_are_not_actions() {
        // The shell keeps plain x and Ctrl+X.
        assert_eq!(
            match_logical_key(&character('x'), &WinMods::default()),
            None
        );
        let mods = WinMods {
            ctrl: true,
            ..WinMods::default()
        };
        assert_eq!(match_logical_key(&character('x'), &mods), None);
    }

    #[test]
    fn block_id_at_returns_the_row_block() {
        let mut rows = vec![Row::new(4), Row::new(4), Row::new(4)];
        rows[1].block_id = Some(7);
        assert_eq!(block_id_at(&rows, 1), Some(7));
        assert_eq!(block_id_at(&rows, 0), None);
    }

    #[test]
    fn block_id_at_out_of_range_is_none() {
        let rows = vec![Row::new(4)];
        assert_eq!(block_id_at(&rows, 1), None);
        assert_eq!(block_id_at(&[], 0), None);
    }

    #[test]
    fn toggle_skips_the_empty_open_block() {
        let mut blocks = BlockTracker::default();
        let id = blocks.prompt_start(3, ClickMode::None);
        // The prompt is empty or in edit: skip, also when the input
        // wrapped and the cursor sits below the command row.
        assert!(skip_empty_open_block(&blocks, id, 3));
        assert!(skip_empty_open_block(&blocks, id, 5));
        // The command runs but printed nothing: the cursor is still
        // on the command row.
        blocks.output_start(3, 10, "make".into());
        assert!(skip_empty_open_block(&blocks, id, 3));
        // Output moved the cursor below the command row: allow.
        assert!(!skip_empty_open_block(&blocks, id, 4));
        // A complete block toggles (open_id is gone).
        blocks.command_end(20, Some(0));
        assert!(!skip_empty_open_block(&blocks, id, 3));
    }

    #[test]
    fn toggle_skips_only_the_open_block() {
        let mut blocks = BlockTracker::default();
        let first = blocks.prompt_start(0, ClickMode::None);
        let second = blocks.prompt_start(3, ClickMode::None);
        // The interrupted first block is not open: allow.
        assert!(!skip_empty_open_block(&blocks, first, 3));
        assert!(skip_empty_open_block(&blocks, second, 3));
    }

    /// A terminal with one complete block ("make") and the cursor on
    /// the given state. With `second_prompt` the shell drew the next
    /// prompt; otherwise the command still runs.
    fn block_terminal(second_prompt: bool) -> Terminal {
        let mut terminal = Terminal::new(6, 30, 20);
        terminal.feed(b"\x1b]133;A\x07$ ", 0);
        terminal.feed(b"\x1b]133;B\x07make", 1);
        terminal.feed(b"\x1b]133;C;cmdline=make\x07\r\nout\r\n", 10);
        if second_prompt {
            terminal.feed(b"\x1b]133;D;0\x07", 30);
            terminal.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07", 40);
        }
        terminal
    }

    #[test]
    fn cursor_block_finds_the_block_of_the_cursor_row() {
        let terminal = block_terminal(true);
        let snapshot = terminal.snapshot();
        // The cursor sits on the command row of the second block
        // (the new prompt).
        let id = cursor_block(&snapshot).expect("cursor block");
        assert_eq!(id, terminal.blocks().blocks()[1].id);
    }

    #[test]
    fn cursor_block_climbs_from_an_empty_row() {
        // The command still runs: the cursor sits on an empty row
        // below the output. The row has no block id; the block above
        // is the target.
        let terminal = block_terminal(false);
        let snapshot = terminal.snapshot();
        assert_eq!(
            snapshot.rows[snapshot.cursor.row].block_id, None,
            "the cursor row is empty"
        );
        assert_eq!(
            cursor_block(&snapshot),
            Some(terminal.blocks().blocks()[0].id)
        );
    }

    #[test]
    fn cursor_block_finds_a_collapsed_block_around_the_cursor() {
        let mut terminal = Terminal::new(6, 30, 20);
        terminal.feed(b"\x1b]133;A\x07$ ", 0);
        terminal.feed(b"\x1b]133;B\x07make", 1);
        // No trailing newline: the cursor stays on the output row,
        // so the collapse hides the cursor row.
        terminal.feed(b"\x1b]133;C;cmdline=make\x07\r\nout", 10);
        let id = terminal.blocks().blocks()[0].id;
        assert!(terminal.blocks_mut().collapse(id, true));
        let snapshot = terminal.snapshot();
        assert!(!snapshot.cursor_visible);
        // The cursor is hidden inside the collapsed block; the block
        // is still the toggle target.
        assert_eq!(cursor_block(&snapshot), Some(id));
    }

    #[test]
    fn cursor_block_uses_the_top_row_on_a_scrolled_view() {
        let mut terminal = block_terminal(true);
        // Fill the scrollback, then scroll the view to the top: the
        // top visible row is the first block's command row.
        for index in 0..10 {
            terminal.feed(format!("line{index}\r\n").as_bytes(), 50);
        }
        terminal.scroll_view(-20);
        let snapshot = terminal.snapshot();
        assert!(snapshot.view_offset > 0);
        assert!(!snapshot.cursor_visible);
        assert_eq!(
            cursor_block(&snapshot),
            Some(terminal.blocks().blocks()[0].id)
        );
    }

    #[test]
    fn cursor_block_is_none_on_the_alternate_screen() {
        let mut terminal = block_terminal(false);
        terminal.screens_mut().enter_alternate(true);
        let snapshot = terminal.snapshot();
        assert_eq!(cursor_block(&snapshot), None);
    }

    #[test]
    fn cursor_block_is_none_without_blocks() {
        let mut terminal = Terminal::new(6, 30, 20);
        terminal.feed(b"plain\r\n", 0);
        let snapshot = terminal.snapshot();
        assert_eq!(cursor_block(&snapshot), None);
    }

    #[test]
    fn wheel_scrolls_only_on_primary_without_mouse_tracking() {
        assert!(wheel_scrolls_view(ScreenKind::Primary, MouseTracking::Off));
        assert!(!wheel_scrolls_view(
            ScreenKind::Alternate,
            MouseTracking::Off
        ));
        assert!(!wheel_scrolls_view(
            ScreenKind::Primary,
            MouseTracking::Normal
        ));
        assert!(!wheel_scrolls_view(
            ScreenKind::Primary,
            MouseTracking::AnyEvent
        ));
    }

    #[test]
    fn wheel_pixels_accumulate_to_whole_lines() {
        // Below the threshold: no line, the accumulator keeps the
        // rest.
        let (acc, lines) = accumulate_wheel(0.0, 5.0, 20.0);
        assert_eq!((acc, lines), (5.0, 0));
        // The next delta crosses the threshold; the remainder stays.
        let (acc, lines) = accumulate_wheel(acc, 18.0, 20.0);
        assert_eq!((acc, lines), (3.0, 1));
    }

    #[test]
    fn wheel_pixels_exact_threshold() {
        let (acc, lines) = accumulate_wheel(0.0, 40.0, 20.0);
        assert_eq!((acc, lines), (0.0, 2));
    }

    #[test]
    fn wheel_pixels_negative_direction() {
        let (acc, lines) = accumulate_wheel(0.0, -25.0, 20.0);
        assert_eq!((acc, lines), (-5.0, -1));
    }

    #[test]
    fn ctrl_shift_m_opens_the_block_menu() {
        let mods = WinMods {
            ctrl: true,
            shift: true,
            ..WinMods::default()
        };
        assert_eq!(
            match_logical_key(&character('m'), &mods),
            Some(AppAction::OpenBlockMenu)
        );
        // Shift changes the logical key: Ctrl+Shift+M is "M".
        assert_eq!(
            match_logical_key(&character('M'), &mods),
            Some(AppAction::OpenBlockMenu)
        );
    }

    #[test]
    fn plain_m_and_cmd_m_are_not_actions() {
        // The shell keeps plain m; macOS keeps Cmd+M (minimize).
        assert_eq!(
            match_logical_key(&character('m'), &WinMods::default()),
            None
        );
        let mods = WinMods {
            logo: true,
            ..WinMods::default()
        };
        assert_eq!(match_logical_key(&character('m'), &mods), None);
    }

    /// Builds a row with the given text and block id. The cells the
    /// text does not use stay blank.
    fn block_row(text: &str, block_id: Option<u64>) -> Row {
        let mut row = Row::new(20);
        for (cell, character) in row.cells.iter_mut().zip(text.chars()) {
            cell.text = character.to_string();
        }
        row.block_id = block_id;
        row
    }

    /// Two blocks with a plain row between them.
    fn two_block_rows() -> Vec<Row> {
        vec![
            block_row("$ make", Some(1)),
            block_row("compiling", Some(1)),
            block_row("done", Some(1)),
            block_row("plain", None),
            block_row("$ ls", Some(2)),
            block_row("files", Some(2)),
        ]
    }

    #[test]
    fn block_text_command_returns_the_command_row() {
        let rows = two_block_rows();
        assert_eq!(block_text(&rows, 1, BlockPart::Command), "$ make");
        assert_eq!(block_text(&rows, 2, BlockPart::Command), "$ ls");
    }

    #[test]
    fn block_text_output_returns_the_rows_after_the_command_row() {
        let rows = two_block_rows();
        assert_eq!(block_text(&rows, 1, BlockPart::Output), "compiling\ndone");
        assert_eq!(block_text(&rows, 2, BlockPart::Output), "files");
    }

    #[test]
    fn block_text_all_returns_the_command_row_and_the_output() {
        let rows = two_block_rows();
        assert_eq!(
            block_text(&rows, 1, BlockPart::All),
            "$ make\ncompiling\ndone"
        );
    }

    #[test]
    fn block_text_error_is_the_output() {
        // Release 1 simplification (recorded in the M3-B plan): the
        // error text is the whole output of the block.
        let rows = two_block_rows();
        assert_eq!(
            block_text(&rows, 1, BlockPart::Error),
            block_text(&rows, 1, BlockPart::Output)
        );
        assert_eq!(block_text(&rows, 1, BlockPart::Error), "compiling\ndone");
    }

    #[test]
    fn block_text_an_unknown_block_is_empty() {
        let rows = two_block_rows();
        assert_eq!(block_text(&rows, 99, BlockPart::All), "");
        assert_eq!(block_text(&[], 1, BlockPart::Command), "");
    }

    #[test]
    fn percent_encode_keeps_unreserved_bytes() {
        assert_eq!(percent_encode("abcXYZ019-._~"), "abcXYZ019-._~");
    }

    #[test]
    fn percent_encode_encodes_the_rest() {
        assert_eq!(percent_encode("a b"), "a%20b");
        assert_eq!(percent_encode("x=y&z"), "x%3Dy%26z");
        // Non-ASCII text encodes its UTF-8 bytes.
        assert_eq!(percent_encode("é"), "%C3%A9");
    }

    /// Builds a row of `cols` cells with the given text and wrap
    /// flag. The cells the text does not use stay blank.
    fn input_row(text: &str, cols: usize, wrapped: bool) -> Row {
        let mut row = Row::new(cols);
        for (cell, character) in row.cells.iter_mut().zip(text.chars()) {
            cell.text = character.to_string();
        }
        row.wrapped = wrapped;
        row
    }

    /// Seven rows of 20 cells. Row 5 holds a prompt "$ " and the
    /// input "echo hello world"; it wraps onto row 6, which holds
    /// "more". The input starts at cell (5, 2): linear index 102.
    fn click_rows() -> Vec<Row> {
        let mut rows: Vec<Row> = (0..5).map(|_| Row::new(20)).collect();
        rows.push(input_row("$ echo hello world", 20, true));
        rows.push(input_row("more", 20, false));
        rows
    }

    #[test]
    fn click_right_on_the_same_row() {
        let rows = click_rows();
        assert_eq!(
            click_move_keys(&rows, 102, (5, 10), (5, 14)),
            Some((false, 4))
        );
    }

    #[test]
    fn click_left_on_the_same_row() {
        let rows = click_rows();
        assert_eq!(
            click_move_keys(&rows, 102, (5, 10), (5, 3)),
            Some((true, 7))
        );
    }

    #[test]
    fn click_on_a_wrapped_continuation_row() {
        // The count includes the rest of row 5 from the cursor.
        let rows = click_rows();
        assert_eq!(
            click_move_keys(&rows, 102, (5, 10), (6, 2)),
            Some((false, 12))
        );
    }

    #[test]
    fn click_left_over_a_wrap() {
        let rows = click_rows();
        assert_eq!(
            click_move_keys(&rows, 102, (6, 2), (5, 8)),
            Some((true, 14))
        );
    }

    #[test]
    fn click_outside_the_input_region_is_none() {
        let rows = click_rows();
        // Above the input row, and below the end of the wrapped
        // chain (row 6 does not wrap, so the region ends there).
        assert_eq!(click_move_keys(&rows, 102, (5, 10), (4, 5)), None);
        assert_eq!(click_move_keys(&rows, 102, (5, 10), (7, 0)), None);
        // A cursor outside the region gives no move.
        assert_eq!(click_move_keys(&rows, 102, (4, 5), (5, 10)), None);
    }

    #[test]
    fn click_on_the_prompt_text_is_none() {
        // The prompt cells left of the input start are not input.
        let rows = click_rows();
        assert_eq!(click_move_keys(&rows, 102, (5, 10), (5, 1)), None);
    }

    #[test]
    fn click_past_the_input_end_clamps_to_the_end() {
        // Row 6 ends at cell 4; a click at cell 15 moves to the end.
        let rows = click_rows();
        assert_eq!(
            click_move_keys(&rows, 102, (6, 0), (6, 15)),
            Some((false, 4))
        );
    }

    #[test]
    fn click_at_the_cursor_moves_zero_cells() {
        let rows = click_rows();
        assert_eq!(
            click_move_keys(&rows, 102, (5, 10), (5, 10)),
            Some((false, 0))
        );
    }

    #[test]
    fn empty_input_clamps_to_the_input_start() {
        let rows: Vec<Row> = (0..5)
            .map(|_| Row::new(20))
            .chain([input_row("$ ", 20, false)])
            .collect();
        assert_eq!(
            click_move_keys(&rows, 102, (5, 2), (5, 10)),
            Some((false, 0))
        );
    }

    /// A terminal with a `cl=line` prompt ("$ ") and `input` as the
    /// typed text. The command did not run yet.
    fn prompt_terminal(rows: usize, cols: usize, input: &str) -> Terminal {
        let mut terminal = Terminal::new(rows, cols, 100);
        terminal.feed(b"\x1b]133;A;cl=line\x07$ \x1b]133;B\x07", 0);
        terminal.feed(input.as_bytes(), 1);
        terminal
    }

    #[test]
    fn click_move_sends_left_arrows() {
        let terminal = prompt_terminal(24, 20, "echo hello");
        // The cursor is at (0, 12); a click at (0, 5) moves 7 left.
        assert_eq!(
            click_move_bytes(&terminal, (0, 5)),
            Some(b"\x1b[D".repeat(7))
        );
    }

    #[test]
    fn click_move_sends_application_cursor_keys() {
        let mut terminal = prompt_terminal(24, 20, "echo hello");
        terminal.modes_mut().application_cursor = true;
        assert_eq!(
            click_move_bytes(&terminal, (0, 5)),
            Some(b"\x1bOD".repeat(7))
        );
    }

    #[test]
    fn click_move_sends_right_arrows_from_a_moved_cursor() {
        let mut terminal = prompt_terminal(24, 20, "echo hello");
        // The shell echoes two left moves: the cursor sits at (0, 10).
        terminal.feed(b"\x1b[D\x1b[D", 2);
        assert_eq!(
            click_move_bytes(&terminal, (0, 11)),
            Some(b"\x1b[C".to_vec())
        );
        // A click past the input end clamps to the end (0, 12).
        assert_eq!(
            click_move_bytes(&terminal, (0, 19)),
            Some(b"\x1b[C".repeat(2))
        );
    }

    #[test]
    fn click_move_walks_wrapped_rows() {
        let terminal = prompt_terminal(24, 10, "echo hello x");
        // The input wraps to row 1; the cursor sits at (1, 4).
        assert_eq!(
            click_move_bytes(&terminal, (0, 8)),
            Some(b"\x1b[D".repeat(6))
        );
        assert_eq!(
            click_move_bytes(&terminal, (1, 2)),
            Some(b"\x1b[D".repeat(2))
        );
    }

    #[test]
    fn click_move_ignores_clicks_outside_the_region() {
        let terminal = prompt_terminal(24, 10, "echo hello x");
        // The prompt text is not input.
        assert_eq!(click_move_bytes(&terminal, (0, 1)), None);
        // Below the end of the input.
        assert_eq!(click_move_bytes(&terminal, (2, 0)), None);
    }

    #[test]
    fn click_move_needs_cl_line() {
        let mut terminal = Terminal::new(24, 20, 100);
        terminal.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07echo hello", 0);
        assert_eq!(click_move_bytes(&terminal, (0, 5)), None);
    }

    #[test]
    fn click_move_stops_when_the_command_runs() {
        let mut terminal = prompt_terminal(24, 20, "echo hello");
        terminal.feed(b"\x1b]133;C;cmdline=echo%20hello\x07\r\n", 2);
        assert_eq!(click_move_bytes(&terminal, (0, 5)), None);
    }

    #[test]
    fn click_move_stops_when_the_program_tracks_the_mouse() {
        let mut terminal = prompt_terminal(24, 20, "echo hello");
        terminal.modes_mut().mouse_tracking = MouseTracking::Normal;
        assert_eq!(click_move_bytes(&terminal, (0, 5)), None);
    }

    #[test]
    fn click_move_stops_on_the_alternate_screen() {
        let mut terminal = prompt_terminal(24, 20, "echo hello");
        terminal.screens_mut().enter_alternate(true);
        assert_eq!(click_move_bytes(&terminal, (0, 5)), None);
    }

    #[test]
    fn click_move_stops_on_a_scrolled_view() {
        let mut terminal = Terminal::new(6, 20, 100);
        // Completed output rows push content into the scrollback.
        terminal.feed(
            b"one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix\r\nseven\r\n",
            0,
        );
        terminal.feed(b"\x1b]133;A;cl=line\x07$ \x1b]133;B\x07echo hello", 1);
        terminal.scroll_view(-2);
        assert!(terminal.view_offset() > 0);
        assert_eq!(click_move_bytes(&terminal, (5, 5)), None);
    }

    /// A terminal of `rows` lines with one completed block ("seq")
    /// and `lines` numbered output lines. `limit` is the scrollback
    /// limit.
    fn sticky_terminal(rows: usize, limit: usize, lines: usize) -> Terminal {
        let mut terminal = Terminal::new(rows, 30, limit);
        terminal.feed(b"\x1b]133;A\x07$ ", 0);
        terminal.feed(b"\x1b]133;B\x07seq", 1);
        terminal.feed(b"\x1b]133;C;cmdline=seq\x07\r\n", 10);
        for index in 1..=lines {
            terminal.feed(format!("{index}\r\n").as_bytes(), 11);
        }
        terminal.feed(b"\x1b]133;D;0\x07", 30);
        terminal
    }

    /// Calls `sticky_block` with the values of a fresh snapshot.
    fn sticky(terminal: &Terminal) -> Option<u64> {
        let snapshot = terminal.snapshot();
        sticky_block(
            &snapshot.rows,
            terminal.blocks(),
            terminal.scrollback().total_pushed(),
            snapshot.view_offset,
        )
    }

    #[test]
    fn sticky_block_is_none_without_blocks() {
        let mut terminal = Terminal::new(8, 30, 100);
        terminal.feed(b"one\r\ntwo\r\n", 0);
        assert_eq!(sticky(&terminal), None);
    }

    #[test]
    fn sticky_block_is_none_when_the_command_row_is_visible() {
        // Short output: nothing scrolled off, so the live view shows
        // the command row. No pin.
        let terminal = sticky_terminal(8, 100, 2);
        let id = terminal.blocks().blocks()[0].id;
        assert_eq!(terminal.snapshot().rows[0].block_id, Some(id));
        assert_eq!(sticky(&terminal), None);
    }

    #[test]
    fn sticky_block_pins_the_command_row_that_scrolled_off() {
        // 20 output lines on an 8-row screen push the command row
        // into the scrollback. The live view pins it (feature 59).
        let terminal = sticky_terminal(8, 100, 20);
        let id = terminal.blocks().blocks()[0].id;
        assert!(!terminal.scrollback().is_empty());
        assert_eq!(terminal.snapshot().rows[0].block_id, Some(id));
        assert_eq!(sticky(&terminal), Some(id));
    }

    #[test]
    fn sticky_block_stays_pinned_on_a_scrolled_view() {
        let mut terminal = sticky_terminal(8, 100, 20);
        let id = terminal.blocks().blocks()[0].id;
        terminal.scroll_view(-5);
        assert!(terminal.view_offset() == 5);
        assert_eq!(sticky(&terminal), Some(id));
        // Scrolled to the top: the command row is the top row, so
        // nothing pins.
        terminal.scroll_view(isize::MIN + 1);
        assert_eq!(sticky(&terminal), None);
    }

    #[test]
    fn sticky_block_uses_history_rows_after_scrollback_overflow() {
        // The scrollback limit is 10 and more than 10 rows scrolled
        // off, so the scrollback dropped rows. The block command row
        // is an absolute history row; the comparison must still work.
        let mut terminal = Terminal::new(8, 30, 10);
        for index in 0..10 {
            terminal.feed(format!("plain {index}\r\n").as_bytes(), 0);
        }
        terminal.feed(b"\x1b]133;A\x07$ ", 1);
        terminal.feed(b"\x1b]133;B\x07seq", 2);
        terminal.feed(b"\x1b]133;C;cmdline=seq\x07\r\n", 3);
        for index in 1..=12 {
            terminal.feed(format!("{index}\r\n").as_bytes(), 4);
        }
        terminal.feed(b"\x1b]133;D;0\x07", 5);
        let id = terminal.blocks().blocks()[0].id;
        let pushed = terminal.scrollback().total_pushed();
        assert_eq!(terminal.scrollback().len(), 10);
        assert!(pushed > 10);
        // The command row is still in the scrollback, above the view.
        let command_row = terminal.blocks().get(id).unwrap().command_row;
        assert!(command_row >= pushed - 10);
        assert_eq!(sticky(&terminal), Some(id));
    }
}
