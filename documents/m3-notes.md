# M3-A notes: multi-window, tabs, and splits

This file records the M3-A work: the keybindings, the design
decisions, and the open follow-ups. The plan is
`docs/superpowers/plans/2026-12-10-m3a-windowing.md`.

## Default keybindings

The matcher is `match_action` in `crates/poocha/src/app.rs`. The
matcher is platform-independent: the logo key (Cmd on macOS) or
Ctrl+Shift together are the "command" modifiers for tab and window
actions. Splits and pane cycling use Ctrl+Shift only. Pane focus by
direction uses Alt only. A matched key never goes to the terminal.

| Action | Linux and Windows | macOS |
| --- | --- | --- |
| New tab | Ctrl+Shift+T | Cmd+T |
| Close tab or pane | Ctrl+Shift+W | Cmd+W |
| New window | Ctrl+Shift+N | Cmd+N |
| Next tab | Ctrl+Shift+Right | Cmd+Right |
| Previous tab | Ctrl+Shift+Left | Cmd+Left |
| Move tab forward | Ctrl+Shift+PageDown | Cmd+PageDown |
| Move tab backward | Ctrl+Shift+PageUp | Cmd+PageUp |
| Split right | Ctrl+Shift+E | Ctrl+Shift+E |
| Split down | Ctrl+Shift+O | Ctrl+Shift+O |
| Next pane | Ctrl+Shift+] | Ctrl+Shift+] |
| Previous pane | Ctrl+Shift+[ | Ctrl+Shift+[ |
| Focus pane by direction | Alt+Arrows | Alt+Arrows |

Deviation from the plan: the plan listed Ctrl+Tab and Ctrl+Shift+Tab
for next and previous tab. The implementation uses the arrow keys
instead (see the table). Ctrl+Tab is free and can be added later.

## Design decisions

- The tab bar is always visible. It is a 28-point strip at the top of
  the window. egui draws it (the PRD says egui draws all non-terminal
  UI). There is no config key to hide it.
- The tab bar geometry is pure code (`layout` and `hit` in
  `crates/poocha-ui/src/tabbar.rs`) with unit tests. `show` draws and
  maps clicks with the same tested geometry.
- Each window has its own renderer with one wgpu device. Feature 7
  allows this. The PRD has no rule against it.
- `FrameBuilder` is `!Send`. It shares one `FontLibrary` and one
  glyph atlas per window through `Rc<RefCell<_>>`, so one renderer
  draws all panes of a window. This fits the M2 decision to render
  on the main thread.
- Drag to reorder tabs is deferred. Keyboard reorder works
  (MoveTabForward and MoveTabBackward).
- New tabs and splits open in the working directory of the focused
  pane. The shell reports the directory with OSC 7. Without an
  OSC 7 report, the pane opens in the default directory.

## Follow-ups for later M3 plans

- Zero-extent panes: a pane can get zero rows or columns when the
  window is too small. The handling of this case is open.
- A split or a close resizes the panes of every tab, not only the
  active tab (`WindowEntry::resize_panes`). This is correct but does
  more work than needed.
- A new window draws for the first time when the window manager
  sends the first `RedrawRequested`. The code sends no explicit
  initial `request_redraw`.
- The split and new-tab paths call `load_config`. This call updates
  the stored config mtime, so it can mask a pending config reload
  from the file watcher check.
- `SplitTree::new()` hardcodes pane id 0. Production code does not
  use it (the app assigns unique pane ids). Only tests use it.
- Tofu text under XWayland: glyphs render as boxes on XWayland. This
  problem is pre-existing; M3-A did not cause it.
- Mouse drag across pane borders follows the cursor: motion events
  go to the pane under the cursor, not to the pane where the drag
  started.
