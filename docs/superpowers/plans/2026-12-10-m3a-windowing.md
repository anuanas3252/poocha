# M3-A Windowing (Multi-Window, Tabs, Splits) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One poocha process owns many OS windows; each window has GPU tabs; each tab has a tree of terminal splits.

**Architecture:** The pure state (tab strip, split tree, layout) lives in new modules in the binary crate with full unit tests and no winit/GPU types. The binary's `App` changes from one window/one terminal to `HashMap<WindowId, WindowEntry>`; each `WindowEntry` owns a `TabStrip`, and each pane owns one `Terminal`, one `Pty`, and one reader/writer thread pair. `PoochaEvent` carries `WindowId` and `PaneId` so reader threads route events to the right pane. `FrameBuilder` shares one `FontLibrary` and one glyph atlas per window (via `Rc<RefCell<_>>`) and gets an origin parameter, so one `Renderer` draws all panes of a window. The tab bar is an egui strip at the top of the window (egui draws all non-terminal UI, per the PRD).

**Tech Stack:** Rust 2024, winit 0.30, wgpu, egui (existing crates only; no new dependencies).

## Global Constraints

- ASD-STE100 for all comments, commit messages, and docs. Short sentences. Simple words.
- `poocha-core` keeps no I/O and no threads. This plan does not change `poocha-core`.
- The layer crates (`poocha-window`, `poocha-pty`, `poocha-font`) do not use other poocha crates. `poocha-render` uses `poocha-core` and `poocha-font`. Only the binary uses all crates.
- All window creation goes through one internal function (PRD feature 7 rule). In the binary this is `App::create_window`.
- Every task ends green: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo clippy --all-targets --target aarch64-apple-darwin -- -D warnings`, `cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings`, `cargo test --workspace`. Run `source ~/.cargo/env` first if `cargo` is not on PATH.
- No new crate dependencies in this plan.
- New tabs and splits open in the pane's current working directory (from OSC 7, `TerminalEvent::WorkingDirectory`).
- Default keybindings (design-time decision, resolved by this plan): Ctrl+Shift+T new tab, Ctrl+Shift+W close tab or pane, Ctrl+Shift+N new window, Ctrl+Shift+Right / Ctrl+Shift+Left next/previous tab (implemented keys; the plan's first draft said Ctrl+Tab / Ctrl+Shift+Tab — the code uses the arrow keys, documented in `documents/m3-notes.md`), Ctrl+Shift+PageUp/PageDown move tab, Ctrl+Shift+E split right, Ctrl+Shift+O split down, Ctrl+Shift+]/[ next/previous pane, Alt+Arrow focus pane by direction. macOS: Cmd instead of Ctrl+Shift where macOS convention exists (Cmd+T, Cmd+W, Cmd+N, Cmd+Right/Left for tabs); splits stay Ctrl+Shift+E/O on all platforms. These keys must never reach the terminal as input.
- The tab bar reserves pixels at the top of the window: `TAB_BAR_HEIGHT_PX: f32 = 28.0` times the scale factor.

## Current state (from code read)

- `crates/poocha/src/app.rs` (666 lines) holds everything. `App` has `window: Option<Window>` and `state: Option<WindowState>` (singular). `WindowState` has `terminal: Arc<Mutex<Terminal>>`, `writer_tx: Sender<Vec<u8>>`, `renderer: Renderer`, `frame: FrameBuilder`, `egui: EguiLayer`, `pty: Pty`, `theme: Theme`, `clear: wgpu::Color`, `mods: WinMods`, `cursor_pos`, `pressed`.
- `PoochaEvent` (app.rs:25) has `Redraw`, `Title(String)`, `ClipboardSet { data }`, `ClipboardQuery { target }`, `ChildExited`. No window or pane ids.
- `App::create_window` (app.rs:130) is the one window factory: config → `FontLibrary` → `FrameBuilder` → `Window::new` → wgpu surface → `Renderer::new` → `EguiLayer::new` → `Terminal::new` → `Pty::spawn` → reader/writer threads. The reader thread (app.rs:206) feeds the terminal and maps `TerminalEvent` to `PoochaEvent`; it drops `Bell`, `WorkingDirectory`, `Progress`, `PointerShape` (app.rs:239, `_ => {}`).
- `poocha_window::Window` is `Clone` (holds `Arc<winit::window::Window>`); `Window::new(&ActiveEventLoop, &WindowConfig)` can be called many times; `Window::id()` exists for routing.
- `poocha_render::Renderer` owns one surface, one off-screen texture, one atlas texture; `Renderer::new(&wgpu::Instance, surface, width, height)`. `FrameBuilder` (quad.rs:82) owns `fonts: FontLibrary` and `atlas: Atlas`; `build(&mut self, snapshot: &Snapshot, theme: &Theme, cursor: bool) -> Vec<Quad>` lays quads at origin (0,0).
- `poocha_ui::EguiLayer`: `new(&winit::window::Window, &wgpu::Device, format)`, `on_window_event(...) -> bool`, `run(...) -> R`, `paint(&mut PaintContext)`. `Overlay` (per window by doc comment) has `config_error`, `clipboard_consent`, `ime_preedit`; `show(&mut self, ctx) -> ConsentAnswer`.
- `poocha_window::Mods` (input.rs:11) has `shift, alt, ctrl` only; `Mods::from_winit` exists. `encode_key(&KeyEvent, Mods, application_cursor) -> Option<Vec<u8>>`.
- `poocha_pty::Command { program, args, env, cwd: Option<PathBuf> }`; `Command::shell()`.
- The binary's modules: `main.rs` (69), `app.rs` (666), `paths.rs` (51), `base64.rs` (83).

---

### Task 1: Split-tree layout model (pure, unit-tested)

**Files:**
- Create: `crates/poocha/src/layout.rs`
- Modify: `crates/poocha/src/main.rs` (add `mod layout;` — the binary root is `main.rs`; check how `app` is declared and match it)

**Interfaces:**
- Consumes: nothing.
- Produces (used by Tasks 4, 5, 6):
  ```rust
  pub type PaneId = u64;
  #[derive(Clone, Copy, PartialEq, Eq, Debug)]
  pub enum SplitAxis { Vertical, Horizontal } // Vertical: panes side by side ("split right"). Horizontal: panes stacked ("split down").
  #[derive(Clone, Copy, PartialEq, Eq, Debug)]
  pub enum Direction { Left, Right, Up, Down }
  #[derive(Clone, Copy, PartialEq, Debug)]
  pub struct CellRect { pub x: usize, pub y: usize, pub cols: usize, pub rows: usize }
  pub struct SplitTree { /* private */ }
  impl SplitTree {
      pub fn new() -> SplitTree;                       // one pane, id 0, focused
      pub fn focus(&self) -> PaneId;
      pub fn panes(&self) -> Vec<PaneId>;              // in tree order
      pub fn contains(&self, pane: PaneId) -> bool;
      pub fn split(&mut self, pane: PaneId, axis: SplitAxis) -> PaneId; // new pane takes the second half; ids increase; new pane is NOT focused
      pub fn close(&mut self, pane: PaneId) -> Option<PaneId>; // removes pane; returns the pane that gets focus (sibling first, else the remaining pane); None when the tree is now empty; closing the focused pane moves focus
      pub fn set_focus(&mut self, pane: PaneId) -> bool;       // false when the pane is not in the tree
      pub fn focus_direction(&mut self, dir: Direction, cols: usize, rows: usize) -> bool; // geometric focus move using layout; false when no neighbor
      pub fn layout(&self, cols: usize, rows: usize) -> Vec<(PaneId, CellRect)>; // equal sizes per split; remainder cells go to the second child
  }
  ```

- [ ] **Step 1: Write the failing tests**

Put these tests at the bottom of `layout.rs` in `#[cfg(test)] mod tests`:

```rust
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
    let b = tree.split(0, SplitAxis::Vertical);
    let layout = tree.layout(81, 24);
    assert_eq!(layout, vec![
        (0, CellRect { x: 0, y: 0, cols: 40, rows: 24 }),
        (b, CellRect { x: 40, y: 0, cols: 41, rows: 24 }),
    ]);
    assert_eq!(tree.focus(), 0); // the new pane is not focused
}

#[test]
fn split_down_shares_rows() {
    let mut tree = SplitTree::new();
    let b = tree.split(0, SplitAxis::Horizontal);
    let layout = tree.layout(80, 25);
    assert_eq!(layout, vec![
        (0, CellRect { x: 0, y: 0, cols: 80, rows: 12 }),
        (b, CellRect { x: 0, y: 12, cols: 80, rows: 13 }),
    ]);
}

#[test]
fn nested_split_only_splits_one_pane() {
    let mut tree = SplitTree::new();
    let b = tree.split(0, SplitAxis::Vertical);
    let c = tree.split(b, SplitAxis::Horizontal);
    let layout = tree.layout(80, 24);
    assert_eq!(layout, vec![
        (0, CellRect { x: 0, y: 0, cols: 40, rows: 24 }),
        (b, CellRect { x: 40, y: 0, cols: 40, rows: 12 }),
        (c, CellRect { x: 40, y: 12, cols: 40, rows: 12 }),
    ]);
}

#[test]
fn close_returns_focus_to_sibling() {
    let mut tree = SplitTree::new();
    let b = tree.split(0, SplitAxis::Vertical);
    tree.set_focus(b);
    let focus = tree.close(b);
    assert_eq!(focus, Some(0));
    assert_eq!(tree.focus(), 0);
    assert_eq!(tree.panes(), vec![0]);
    // Layout is whole again.
    assert_eq!(tree.layout(80, 24), vec![(0, CellRect { x: 0, y: 0, cols: 80, rows: 24 })]);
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
    let b = tree.split(0, SplitAxis::Vertical);
    assert_eq!(tree.close(b), Some(0));
    assert_eq!(tree.focus(), 0);
}

#[test]
fn focus_direction_finds_geometric_neighbor() {
    let mut tree = SplitTree::new();
    let b = tree.split(0, SplitAxis::Vertical);
    assert!(tree.focus_direction(Direction::Right, 80, 24));
    assert_eq!(tree.focus(), b);
    assert!(!tree.focus_direction(Direction::Right, 80, 24)); // no further neighbor
    assert!(tree.focus_direction(Direction::Left, 80, 24));
    assert_eq!(tree.focus(), 0);
}

#[test]
fn focus_direction_stacks_vertically() {
    let mut tree = SplitTree::new();
    let b = tree.split(0, SplitAxis::Horizontal);
    assert!(tree.focus_direction(Direction::Down, 80, 24));
    assert_eq!(tree.focus(), b);
    assert!(tree.focus_direction(Direction::Up, 80, 24));
    assert_eq!(tree.focus(), 0);
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p poocha layout`
Expected: FAIL to compile (`layout` module does not exist yet), then FAIL (`SplitTree` not implemented).

- [ ] **Step 3: Implement `SplitTree`**

Design notes for the implementer (write the full code; the shape is fixed):

```rust
enum Node {
    Leaf(PaneId),
    Split { axis: SplitAxis, first: Box<Node>, second: Box<Node> },
}

pub struct SplitTree {
    root: Option<Node>, // None after the last pane closes
    focused: PaneId,
    next_id: u64,
}
```

- `layout` walks the tree. At each split it divides the available extent along the axis: `first` gets `extent / 2`, `second` gets the rest (this gives the remainder rule in the tests).
- `focus_direction`: compute `layout(cols, rows)`, find the focused pane's rect center, then pick the candidate whose center is strictly past the focused center in `dir` and has the smallest distance (compare squared distances; among candidates prefer the one with the smallest perpendicular offset, then smallest distance). No neighbor → return false, keep focus.
- `close` on the focused pane: focus goes to the sibling that replaces the split node (the `first` subtree's leftmost leaf when the closed pane was `second`, else the `second` subtree's leftmost leaf); simpler correct rule: after removal, focus the first pane in `panes()` order of the sibling subtree.
- All public functions must not panic on unknown pane ids (except `focus()` on an empty tree may be avoided: the app never calls it on an empty tree — document that `focus()` panics on an empty tree, or return the last focus; choose panic with a doc comment).

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test -p poocha layout`
Expected: 9 passed.

- [ ] **Step 5: Commit**

```bash
git add crates/poocha/src/layout.rs crates/poocha/src/main.rs
git commit -m "Add the split-tree layout model for panes"
```

---

### Task 2: Tab strip model (pure, unit-tested)

**Files:**
- Create: `crates/poocha/src/tabs.rs`
- Modify: `crates/poocha/src/main.rs` (add `mod tabs;`)

**Interfaces:**
- Consumes: `SplitTree`, `PaneId` from Task 1 (`crate::layout`).
- Produces (used by Tasks 4, 6):
  ```rust
  pub type TabId = u64;
  pub struct Tab { pub id: TabId, pub title: String, pub activity: bool, pub tree: SplitTree }
  pub struct TabStrip { /* private */ }
  impl TabStrip {
      pub fn new() -> TabStrip;                 // one tab, id 0, title "poocha", active
      pub fn tabs(&self) -> &[Tab];
      pub fn active_index(&self) -> usize;
      pub fn active(&self) -> &Tab;             // panics on empty strip; the app never shows an empty strip (empty strip closes the window)
      pub fn active_mut(&mut self) -> &mut Tab;
      pub fn get_mut(&mut self, id: TabId) -> Option<&mut Tab>;
      pub fn new_tab(&mut self) -> TabId;       // title "poocha"; the new tab becomes active
      pub fn close(&mut self, id: TabId) -> Option<TabId>; // id of the tab that is active after the close (neighbor on the left, else right); None when the strip is empty
      pub fn select(&mut self, id: TabId) -> bool;         // clears the tab's activity flag
      pub fn select_index(&mut self, index: usize) -> bool;
      pub fn next(&mut self);                   // wraps around
      pub fn prev(&mut self);                   // wraps around
      pub fn move_active(&mut self, delta: i32);           // reorder, clamped at both ends
      pub fn set_title(&mut self, id: TabId, title: String);
      pub fn mark_activity(&mut self, id: TabId);          // no-op when the tab is active
  }
  ```

- [ ] **Step 1: Write the failing tests** in `tabs.rs` `#[cfg(test)] mod tests`:

```rust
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
fn close_active_tab_activates_left_neighbor() {
    let mut strip = TabStrip::new();
    let b = strip.new_tab();
    let _c = strip.new_tab();
    let active = strip.close(_c);
    assert_eq!(active, Some(b));
    assert_eq!(strip.active().id, b);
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
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p poocha tabs`
Expected: FAIL to compile.

- [ ] **Step 3: Implement `TabStrip`**

Straightforward `Vec<Tab>` + `active: usize` + `next_id: u64`. Each `Tab::new` makes a fresh `SplitTree` (one pane). Keep the STE doc comments on every public item.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test -p poocha tabs`
Expected: 8 passed.

- [ ] **Step 5: Commit**

```bash
git add crates/poocha/src/tabs.rs crates/poocha/src/main.rs
git commit -m "Add the tab strip model"
```

---

### Task 3: Shared font library and atlas in poocha-render, with quad origin

**Files:**
- Modify: `crates/poocha-render/src/quad.rs` (the `FrameBuilder`)
- Test: `crates/poocha-render/src/quad.rs` (extend its `#[cfg(test)]` module; keep all existing tests passing)

**Interfaces:**
- Consumes: nothing new.
- Produces (used by Task 4):
  ```rust
  impl FrameBuilder {
      pub fn share(&self) -> FrameBuilder; // same fonts, atlas, and size; own copy of the metrics
      pub fn build(&mut self, snapshot: &Snapshot, theme: &Theme, cursor: bool,
                   origin: (f32, f32)) -> Vec<Quad>;
  }
  ```
  `atlas()` / `atlas_mut()` keep working: any shared `FrameBuilder` sees the same atlas.

- [ ] **Step 1: Write the failing tests**

Add to the existing test module in `quad.rs` (read the file first and match its test style):

```rust
#[test]
fn shared_builders_share_the_atlas() {
    // Build a FrameBuilder with the embedded font (see how the existing tests build one).
    let builder = /* existing test helper */;
    let mut a = builder.share();
    let b = builder.share();
    // Draw with `a`, then check that `b`'s atlas has the same uploads/glyphs.
    // Concretely: build a frame for a snapshot with text, then
    // assert `a.atlas_mut().take_uploads()` is empty on the second call
    // and that building the same snapshot with `b` produces no new uploads.
}

#[test]
fn build_offsets_quads_by_the_origin() {
    let mut builder = /* existing test helper */;
    // Build the same snapshot with origin (0.0, 0.0) and with (10.0, 20.0).
    // Assert every quad in the second result is offset by exactly (10.0, 20.0)
    // in x and y, with u/v and color unchanged.
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p poocha-render`
Expected: FAIL to compile (`share` missing, `build` has 3 parameters).

- [ ] **Step 3: Implement the change**

- Change `FrameBuilder`'s fields to `fonts: Rc<std::cell::RefCell<FontLibrary>>`, `atlas: Rc<std::cell::RefCell<Atlas>>`, keep `metrics: CellMetrics` and `size_px: f32` per builder. `FrameBuilder::new` wraps its arguments in `Rc::new(RefCell::new(...))`. `share` clones the `Rc`s and copies `size_px`.
- `build` borrows `self.fonts.borrow_mut()` and `self.atlas.borrow_mut()` internally, and adds `origin.0` / `origin.1` to every quad's `x` / `y`.
- Update every caller inside poocha-render tests to pass an origin (use `(0.0, 0.0)` where the offset is not the point of the test).
- The binary (`crates/poocha/src/app.rs`, one call site, `frame.build(&snapshot, &state.theme, true)`) will break; fix it minimally by passing `(0.0, 0.0)` so the workspace compiles (Task 4 rewrites this call site).
- `Rc<RefCell<_>>` makes `FrameBuilder` `!Send`. Check that no code moves a `FrameBuilder` across threads today (it lives in `WindowState` on the main thread — it does not). If a compile error proves otherwise, stop and report; do not redesign.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test -p poocha-render && cargo build --workspace`
Expected: all pass; workspace compiles.

- [ ] **Step 5: Commit**

```bash
git add crates/poocha-render/src/quad.rs crates/poocha/src/app.rs
git commit -m "Share one atlas and font library per window in the renderer"
```

---

### Task 4: Restructure the binary around windows, tabs, and panes

This is the core task. The app's behavior after this task: one window, one tab, one pane — exactly like M2, but the structures and event routing are the M3 ones. New modules keep `app.rs` small.

**Files:**
- Create: `crates/poocha/src/pane.rs` — the `Pane` unit (terminal + PTY + threads)
- Modify: `crates/poocha/src/app.rs` — full rewrite around `WindowEntry`
- Modify: `crates/poocha/src/main.rs` — add `mod pane;`

**Interfaces:**
- Consumes: Task 1 (`SplitTree`, `PaneId`), Task 2 (`TabStrip`, `TabId`, `Tab`), Task 3 (`FrameBuilder::share`, origin parameter), existing layer APIs from "Current state".
- Produces (used by Tasks 5, 6, 7):
  ```rust
  // pane.rs
  pub struct Pane {
      pub terminal: Arc<Mutex<Terminal>>,
      pub writer_tx: std::sync::mpsc::Sender<Vec<u8>>,
      pub pty: poocha_pty::Pty,
      pub cwd: std::cell::RefCell<Option<std::path::PathBuf>>, // from OSC 7; reader thread cannot write it, the app updates it
      pub frame: FrameBuilder, // shared atlas (Task 3)
  }
  // app.rs
  pub enum PoochaEvent {
      Redraw { window: winit::window::WindowId },
      Title { window: winit::window::WindowId, pane: PaneId, title: String },
      ClipboardSet { data: String },
      ClipboardQuery { window: winit::window::WindowId, target: String },
      ChildExited { window: winit::window::WindowId, pane: PaneId },
      WorkingDirectory { window: winit::window::WindowId, pane: PaneId, path: String },
  }
  ```

- [ ] **Step 1: Write `pane.rs`**

Move the terminal+PTY+thread setup out of `App::create_window` into one function:

```rust
pub fn spawn(
    window: WindowId,
    pane: PaneId,
    rows: usize,
    cols: usize,
    width_px: usize,
    height_px: usize,
    cwd: Option<PathBuf>,
    scrollback_limit: usize,
    proxy: EventLoopProxy<PoochaEvent>,
    frame: FrameBuilder,
    start: Instant,
) -> Result<Pane, String>
```

It must do what app.rs:163-245 does today, with these changes:
- `Terminal::new(rows, cols, scrollback_limit)`; `Arc<Mutex<_>>`.
- `let mut command = poocha_pty::Command::shell(); command.cwd = cwd;` then `Pty::spawn(&command, PtySize { .. })`.
- The reader thread maps every `TerminalEvent` — including the ones M2 dropped:
  - `Reply(bytes)` → `writer_tx.send(bytes)`
  - `Damage` → `proxy.send_event(PoochaEvent::Redraw { window })`
  - `Title(t)` → `PoochaEvent::Title { window, pane, title: t }`
  - `ClipboardSet { target: _, data }` → `PoochaEvent::ClipboardSet { data }` (the target is always the clipboard in M2/M3; the consent flow uses `ClipboardQuery`)
  - `ClipboardQuery { target }` → `PoochaEvent::ClipboardQuery { window, target }`
  - `WorkingDirectory(path)` → `PoochaEvent::WorkingDirectory { window, pane, path }`
  - `Bell` → `PoochaEvent::Redraw { window }` plus mark the pane's tab for activity (see below: the app decides activity on `Damage`, so `Bell` only needs a redraw)
  - `Progress` and `PointerShape` → keep dropping them (later plans use them)
- On `Ok(0)` or read error: `proxy.send_event(PoochaEvent::ChildExited { window, pane })`.
- The writer thread is unchanged from M2.
- Keep the platform split (`try_clone` on Unix, `try_clone_reader`/`try_clone_writer` on Windows) exactly as in M2.

Unit tests: none here (thread/PTY wiring is covered by the existing `poocha-pty` tests and the M2 app smoke tests). The file must be clippy-clean.

- [ ] **Step 2: Rewrite `app.rs` around `WindowEntry`**

```rust
struct WindowEntry {
    window: Window,
    renderer: Renderer,
    egui: EguiLayer,
    overlay: Overlay,
    frame: FrameBuilder,              // the window's shared builder (per-pane clones via share())
    theme: Theme,
    clear: wgpu::Color,
    mods: WinMods,
    cursor_pos: (f64, f64),
    pressed: Option<CoreMouseButton>,
    consent_target: Option<String>,   // moved here from App
    tabs: TabStrip,
    panes: HashMap<PaneId, Pane>,
}

pub struct App {
    event_loop: Option<EventLoop<PoochaEvent>>,
    proxy: EventLoopProxy<PoochaEvent>,
    config_path: PathBuf,
    config_mtime: Option<SystemTime>,
    start: Instant,
    last_config_check: Instant,
    windows: HashMap<WindowId, WindowEntry>,
    flags: Vec<(String, String)>,
}
```

Behavior rules (exact):
- `resumed`: create the first window when `windows` is empty. Remove the M2 early return.
- `create_window(&mut self, event_loop) -> Result<WindowId, String>`: same steps as M2, but builds a `WindowEntry` with a fresh `TabStrip` (one tab, one `SplitTree` pane), spawns the pane with `pane::spawn(...)` using `cwd: None`, and inserts into `self.windows`. Subtract the tab bar height from the terminal area: rows come from `(height_px - tab_bar_height) / cell_height`.
- `tab_bar_height(entry) -> f32`: `28.0 * entry.window.scale_factor() as f32`.
- `user_event`: route by `window` id to the right `WindowEntry`; `Title` → `entry.tabs` find the tab that owns `pane` (search `entry.panes` membership via each tab's `tree.panes()`) → `set_title` + `set_title` on the OS window when it is the active tab; `WorkingDirectory` → `entry.panes[&pane].cwd = Some(path.into())`; `ChildExited` → `close_pane(window, pane)` (Step 3); `ClipboardSet`/`ClipboardQuery` → as M2, but the consent target lives on the entry.
- `window_event(window_id, event)`: look up the entry by `window_id`; unknown id → return. Then the M2 flow, with the terminal/writer replaced by the focused pane of the active tab:
  - `RedrawRequested` → `render_frame(window_id)`
  - `Resized` → `renderer.resize` + resize every pane of every tab (each pane's rect from `layout`; a pane keeps its own rows/cols) + redraw
  - Keyboard/mouse/IME → the focused pane only (mouse coordinates: pane-local, see Task 5 — in this task there is one pane at origin (0, tab_bar_height))
  - `CloseRequested` → close the window (drop the entry, which drops panes → PTYs) and `event_loop.exit()` when `windows` is empty.
- `render_frame(window_id)`: for the active tab, `layout(cols, rows)`; for each pane: lock terminal, `snapshot()`, `pane.frame.build(&snapshot, &entry.theme, cursor: pane == focused, origin: (rect.x * cell_width, tab_bar_height + rect.y * cell_height))`; collect all quads; one `upload_atlas` from `entry.frame.atlas_mut().take_uploads()`; one `renderer.render(&quads, entry.clear, overlay)`.
- Damage/activity: when a `Redraw` arrives and the pane's tab is not active, call `tabs.mark_activity(tab)` (Task 6 draws the marker).
- `reload_config`, `resize_terminal`, `send_mouse`, the consent flow, IME: move them onto `WindowEntry`; logic unchanged except per-pane terminal selection.
- Keep `main.rs` and `paths.rs` unchanged (only the `mod pane;` line is new).

- [ ] **Step 3: Implement `close_pane(window: WindowId, pane: PaneId)`**

- Remove the pane from `entry.panes` (drop order: drop the `Pane`, which drops the `Pty` — the M2 `Pty::drop` handles the child).
- Remove the pane from its tab's `tree`: `tab.tree.close(pane)`.
- `tree.close` returned `None` (tab empty) → `tabs.close(tab_id)`; strip empty → close the window as in `CloseRequested`.
- Otherwise request a redraw.

- [ ] **Step 4: Verify the build and the tests**

Run: `cargo fmt --all && cargo clippy --all-targets -- -D warnings && cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings && cargo test --workspace`
Expected: all green. The M2 smoke tests (`poocha-core/tests/app_smoke.rs`) are unchanged and must still pass.

- [ ] **Step 5: Manual check (Linux)**

Run: `cargo build && ./target/debug/poocha` (or `cargo run`)
Expected: one window opens, shell runs, typing works, resize works, closing the window exits cleanly. Record the result in the task report. If no display is available in the environment, say so and rely on the build + tests.

- [ ] **Step 6: Commit**

```bash
git add crates/poocha/src/
git commit -m "Restructure the app around windows, tabs, and panes"
```

---

### Task 5: Splits

**Files:**
- Modify: `crates/poocha/src/app.rs`
- Modify: `crates/poocha-window/src/input.rs` (add the logo modifier to `Mods`)
- Test: `crates/poocha/src/app.rs` `#[cfg(test)]` for the key matcher; existing `poocha-window` tests must keep passing

**Interfaces:**
- Consumes: everything from Tasks 1–4.
- Produces:
  ```rust
  // poocha-window/src/input.rs
  pub struct Mods { pub shift: bool, pub alt: bool, pub ctrl: bool, pub logo: bool }
  // app.rs
  pub enum AppAction {
      NewTab, CloseTabOrPane, NewWindow, NextTab, PrevTab,
      MoveTabForward, MoveTabBackward,
      SplitRight, SplitDown, NextPane, PrevPane,
      FocusPane(Direction),
  }
  pub fn match_action(key: &KeyEvent, mods: &Mods) -> Option<AppAction>;
  ```

- [ ] **Step 1: Add `logo` to `poocha_window::Mods`**

- Add the field; set it in `Mods::from_winit` from `ModifiersState::super_key()`.
- Check `encode_key`'s modifier encoding: the core mouse/key protocol encoding uses shift/alt/ctrl bits only; keep `logo` out of the encoded bytes (the Kitty keyboard protocol is a later milestone's concern).
- Update the crate's existing tests for the new field.

- [ ] **Step 2: Write the failing key-matcher tests**

In `app.rs` tests, build `KeyEvent` values the way winit constructs them (see how `encode_key` is tested in `poocha-window` for a pattern) and assert:

```rust
#[test]
fn ctrl_shift_t_is_new_tab() { /* mods { ctrl: true, shift: true, .. }, logical key "t" → Some(AppAction::NewTab) */ }

#[test]
fn plain_t_is_not_an_action() { /* no modifiers → None */ }

#[test]
fn ctrl_shift_e_splits_right() { /* → Some(AppAction::SplitRight) */ }

#[test]
fn alt_right_focuses_right() { /* mods { alt: true }, NamedKey::ArrowRight → Some(AppAction::FocusPane(Direction::Right)) */ }

#[test]
fn cmd_t_is_new_tab_on_macos() { /* mods { logo: true }, "t" → NewTab; gate with #[cfg(target_os = "macos")] if the matcher is platform-dependent, else make it pass on all platforms */ }
```

Design the matcher so it is one pure function: logo OR (ctrl AND shift) both count as "command" modifiers for tab/window actions (this makes the macOS test platform-independent); splits and pane focus use Ctrl+Shift and Alt only. The terminal never sees a matched key.

- [ ] **Step 3: Run the tests to verify they fail**

Run: `cargo test -p poocha`
Expected: FAIL to compile.

- [ ] **Step 4: Implement the matcher and the split actions**

In `window_event`'s `KeyboardInput` path, call `match_action` first; on `Some(action)` run it and return (the key never reaches `encode_key`).

`split_focused(window: WindowId, axis: SplitAxis)`:
1. `let entry = ...; let tab = entry.tabs.active_mut();`
2. `let new_id = tab.tree.split(tab.tree.focus(), axis);`
3. Compute the new pane's rect: re-layout the tab with the current grid size, find `new_id`'s `CellRect`.
4. `pane::spawn(window, new_id, rect.rows, rect.cols, rect.cols * cell_w, rect.rows * cell_h, cwd: focused pane's cwd.clone(), scrollback_limit from config, proxy.clone(), entry.frame.share(), self.start)`.
   - The cwd comes from the focused pane's `cwd` (OSC 7), falling back to `None`.
5. Focus stays on the old pane (the model does not move focus on split) — then call `tab.tree.set_focus(new_id)` so the new pane gets focus (this matches Ghostty/Kitty behavior).
6. Resize all panes of the tab (their rects changed) and request redraw.

`close_tab_or_pane(window)`: focused pane → reuse Task 4's `close_pane`. `NextPane`/`PrevPane`: move focus along `tree.panes()` order with wraparound. `FocusPane(dir)`: `tree.focus_direction(dir, cols, rows)` + redraw.

Mouse: `CursorMoved`/`MouseInput` must translate window pixels to pane-local cells: find the pane whose rect (in pixels, origin `(rect.x*cell_w, tab_bar_height + rect.y*cell_h)`, size `(rect.cols*cell_w, rect.rows*cell_h)`) contains the cursor; subtract the origin before the pixel→cell math; a left press also `set_focus` on that pane. Mouse wheel scrolls the pane under the cursor (M2 sends wheel as mouse events; keep that behavior per pane).

Resize: `Resized` and split/close re-layout the active tab **and all inactive tabs** (inactive tabs' panes have terminals that need the new size when their tab becomes visible — simplest correct rule: resize all panes of all tabs of the window on window resize; on split/close, only the active tab's panes change).

- [ ] **Step 5: Run the tests to verify they pass**

Run: `cargo test --workspace && cargo clippy --all-targets -- -D warnings && cargo clippy --all-targets --target aarch64-apple-darwin -- -D warnings && cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings`
Expected: all green.

- [ ] **Step 6: Manual check (Linux)**

Run `cargo run`. Press Ctrl+Shift+E: a second pane appears to the right, focused, running a shell in the same directory (test: `cd /tmp` in pane 1, split, `pwd` shows `/tmp`). Ctrl+Shift+O stacks. Alt+Arrows move focus. Ctrl+Shift+W closes the focused pane. Record results in the task report.

- [ ] **Step 7: Commit**

```bash
git add crates/poocha/src/ crates/poocha-window/src/
git commit -m "Add terminal splits with keybindings and mouse focus"
```

---

### Task 6: Tab bar UI and tab actions

**Files:**
- Create: `crates/poocha-ui/src/tabbar.rs`
- Modify: `crates/poocha-ui/src/lib.rs` (export the new module)
- Modify: `crates/poocha-ui/src/text.rs` (new `TextKey` variants for the tab bar)
- Modify: `crates/poocha/src/app.rs` (wire the bar and the tab actions)
- Test: `crates/poocha-ui/src/tabbar.rs` `#[cfg(test)]` for the pure layout/hit-testing part

**Interfaces:**
- Consumes: `TabStrip`/`Tab` shape from Task 2 (the UI crate must not depend on the binary — pass plain data).
- Produces:
  ```rust
  // poocha-ui/src/tabbar.rs
  pub struct TabBarItem { pub id: u64, pub title: String, pub active: bool, pub activity: bool }
  pub enum TabBarAction { Select(u64), Close(u64), New }
  /// Draws the tab bar into `ctx` (one egui TopBottomPanel) and returns the
  /// action the user triggered, if any.
  pub fn show(ctx: &egui::Context, items: &[TabBarItem]) -> Option<TabBarAction>;
  ```

- [ ] **Step 1: Write the failing tests for the pure part**

Separate the hit-test/order logic from egui so it is testable without a context. Example shape (the implementer may adjust names, but must keep a pure, tested core):

```rust
/// One row of tab rectangles, left to right, each `TAB_WIDTH` wide
/// (clamped by the title), plus a trailing "+" button rectangle.
pub struct TabBarLayout { /* rects per tab id + the new button rect */ }
pub fn layout(items: &[TabBarItem], width_px: f32) -> TabBarLayout;
pub fn hit(layout: &TabBarLayout, x: f32, y: f32) -> Option<TabBarAction>;
```

Tests: two items fill the left of the bar; a click on the second item's rect selects it; a click on the "+" rect returns `New`; a click on a close button rect returns `Close(id)`; a click below the bar height returns `None`.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p poocha-ui`
Expected: FAIL to compile.

- [ ] **Step 3: Implement the tab bar**

- `show` uses `egui::TopBottomPanel::top("tab_bar").exact_height(28.0)` and `egui::SidePanel`-free horizontal layout: for each item a `selectable_label`-style button with the title, an activity dot (`●`, painted with the theme's accent — use plain `egui::Color32`, e.g. yellow) when `activity && !active`, and a small `×` close button. A trailing `+` button returns `New`.
- All visible strings go through `text::text(TextKey::…)` (PRD feature 29 rule: all UI text goes through one function). Add keys: `TabBarNew` ("+"), `TabBarClose` ("×"). Titles come from the data, not from `text()`.
- Drag to reorder: skip in this task (PRD lists reorder in scope; keyboard reorder exists from Task 5's `MoveTab*` — drag reorder needs egui dnd plumbing and is recorded as a follow-up in the task report).

- [ ] **Step 4: Wire it into the app**

In `render_frame`'s egui closure (Task 4 already runs `overlay.show` there): build `Vec<TabBarItem>` from `entry.tabs`, call `tabbar::show`, apply the returned action with the Task 4/5 machinery (`Select` → `tabs.select` + OS window title update + redraw; `Close` → close the tab's focused pane path — closing a tab closes its panes one by one through `close_pane` semantics but without the per-pane shell question; `New` → new tab + spawn one pane with the focused pane's cwd).

Also wire the tab actions from Task 5's matcher in `window_event`: `NewTab`, `CloseTabOrPane`, `NextTab`, `PrevTab`, `MoveTabForward`, `MoveTabBackward`. `NewTab` spawns the pane with the active tab's focused pane's cwd. Tab switch resizes nothing (all panes already track the window size from Task 5) but must redraw and update the OS window title.

- [ ] **Step 5: Run the tests**

Run: `cargo test --workspace && cargo clippy --all-targets -- -D warnings && cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings`
Expected: all green.

- [ ] **Step 6: Manual check (Linux)**

Run `cargo run`. Ctrl+Shift+T opens a tab; the bar shows two tabs. `ls` in the background tab, switch back: the activity dot shows on output ( Damage on an inactive tab marks activity — see Task 4 rule). Click a tab to select it; click × to close; Ctrl+Shift+PageUp/Down reorders. Record results.

- [ ] **Step 7: Commit**

```bash
git add crates/poocha-ui/src/ crates/poocha/src/
git commit -m "Add the tab bar and tab actions"
```

---

### Task 7: Multiple OS windows

**Files:**
- Modify: `crates/poocha/src/app.rs`
- Test: extend the `match_action` tests for `NewWindow`

**Interfaces:**
- Consumes: Tasks 4–6.
- Produces: no new interfaces; `App::create_window` (already one function) is called for every new window.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn ctrl_shift_n_is_new_window() { /* mods { ctrl, shift }, "n" → Some(AppAction::NewWindow) */ }
```

- [ ] **Step 2: Run to verify it fails**

Run: `cargo test -p poocha`
Expected: FAIL.

- [ ] **Step 3: Implement**

- `window_event`'s action path: `AppAction::NewWindow` → `self.create_window(event_loop)` (the matcher runs inside `window_event`, which has `&ActiveEventLoop`).
- Each window gets its own wgpu `Instance` + surface + `Renderer` (as M2 does for the single window). Do not share devices across windows in this task.
- Verify the close semantics from Task 4 work per window: `ChildExited`/`CloseRequested` close panes/tabs/window; the process exits only when `windows` is empty.
- wgpu note: `Instance::create_surface(window.raw())` needs the window alive as long as the surface; `WindowEntry` drops the renderer before the window (field order: declare `window` before `renderer` is wrong — Rust drops fields in declaration order, so declare `renderer` first? No: fields drop in declaration order, first declared drops first. The surface must drop before the window. The `Renderer` owns the surface. So declare `renderer` before `window` in `WindowEntry`, or keep M2's drop order whatever it is — read M2's `WindowState` and keep the same relative order.)

- [ ] **Step 4: Run the tests**

Run: `cargo test --workspace && cargo clippy --all-targets -- -D warnings && cargo clippy --all-targets --target aarch64-apple-darwin -- -D warnings && cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings`
Expected: all green.

- [ ] **Step 5: Manual check (Linux)**

Run `cargo run`, press Ctrl+Shift+N: a second window opens with a fresh shell. Both windows work independently. Closing one leaves the other running. Closing the last one exits the process. Record results.

- [ ] **Step 6: Commit**

```bash
git add crates/poocha/src/
git commit -m "Add multiple OS windows in one process"
```

---

### Task 8: Docs, config keys, and CI verification

**Files:**
- Modify: `AGENTS.md`, `CLAUDE.md` (keep them consistent — same content rules)
- Modify: `documents/m2-spikes.md` or a new `documents/m3-notes.md` (design decisions and follow-ups)
- Modify: `crates/poocha-config/src/lib.rs` only if a new config key is added in this plan (none planned; the tab bar is always visible — record the design decision)

- [ ] **Step 1: Update the docs**

- `AGENTS.md` and `CLAUDE.md`: the repository layout section (new modules in the binary, `tabbar.rs` in poocha-ui), the current state section (M3-A done: multi-window, tabs, splits), and the build commands if they changed (they did not).
- `documents/m3-notes.md` (new): the default keybindings table, the design decisions (tab bar always visible; egui draws it; one wgpu device per window; drag-to-reorder deferred; `FrameBuilder` is `!Send`), and the follow-ups for later M3 plans.

- [ ] **Step 2: Run the full gate**

Run: `cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo clippy --all-targets --target aarch64-apple-darwin -- -D warnings && cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings && cargo test --workspace`
Expected: all green.

- [ ] **Step 3: Push and watch CI**

```bash
git push origin dev
gh run list --branch dev --limit 1
gh run watch <run-id> --exit-status
```

Expected: CI green on ubuntu-latest, macos-latest, windows-latest. Fix and re-push on failure.

- [ ] **Step 4: Commit**

```bash
git add AGENTS.md CLAUDE.md documents/m3-notes.md
git commit -m "Document the M3-A windowing work"
```

---

## Self-review notes (plan author)

- Spec coverage: feature 7 (Tasks 4, 7), feature 8 scope new/close/switch/reorder/shortcuts/titles/activity (Tasks 2, 5, 6; drag-to-reorder deferred with the other extras — the PRD moved the extras to release 2, but reorder is in the release-1 scope line; keyboard reorder is in, drag reorder is a recorded follow-up), feature 9 (Tasks 1, 5).
- "New tabs and splits open in the current working directory" (feature 27, one line) is covered by the cwd plumbing in Tasks 4–6.
- Known plan-level deviation to verify at review time: `Renderer` keeps one wgpu device per window (feature 7 allows it; the PRD has no rule against it).
