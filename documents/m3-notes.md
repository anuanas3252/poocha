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
- `SplitTree::new()` hardcodes pane id 0. Production code does not
  use it (the app assigns unique pane ids). Only tests use it.
- Tofu text under XWayland: glyphs render as boxes on XWayland. This
  problem is pre-existing; M3-A did not cause it.
- Mouse drag across pane borders follows the cursor: motion events
  go to the pane under the cursor, not to the pane where the drag
  started.

# M3-B notes: shell integration and command blocks

This section records the M3-B work: shell integration, the command
block UI, scrolling, and the sticky command header. The plan is
`docs/superpowers/plans/2026-12-10-m3b-shell-integration.md`.

## M3-B keybindings

| Action | Key |
| --- | --- |
| Scroll one page up | Shift+PageUp |
| Scroll one page down | Shift+PageDown |
| Jump to the top | Ctrl+Shift+Home |
| Jump to the bottom | Ctrl+Shift+End |
| Jump to the previous prompt | Ctrl+Shift+Up |
| Jump to the next prompt | Ctrl+Shift+Down |
| Collapse or expand the block | Ctrl+Shift+X |
| Open the block menu | Ctrl+Shift+M |

## M3-B design decisions

- Shell integration injects the startup files for bash, zsh, and
  PowerShell. bash gets `--rcfile` injection that sources the user's
  own `~/.bashrc` first. poocha does not inject for bash 3.x, for
  `bash -c`, or for login shells. zsh uses the ZDOTDIR trick: a
  temporary directory with a `.zshrc` that sources the user's zshrc.
  PowerShell gets `-NoExit -Command` with the integration script.
- Resource resolution order: `$POOCHA_RESOURCES_DIR`, then
  `<exe>/../share/poocha`, then the `CARGO_MANIFEST_DIR` fallback for
  development builds.
- The config key `shell-integration = on|off` turns the injection on
  or off. The default is `on`.
- A block's stripe shows its state: gray while it runs, green on
  exit 0, red on a failure. A click on the stripe toggles collapse.
  The block menu has the copy and re-run actions. Full text selection
  comes in a later plan (M3-D).
- Click to move cursor (feature 58) supports the `cl=line` mode only.
  The `click_events` modes (SGR mouse events to the shell) are a
  follow-up.
- The sticky command header pins the command row of the active block
  at the top of the pane when the row scrolls off. `sticky_block` in
  `app.rs` takes `pushed` (`Scrollback::total_pushed`), not the
  scrollback length. The block rows are absolute history indexes, so
  the length alone cannot express the comparison after scrollback
  overflow. A unit test proves the brief's `scrollback_len` math
  would fail.
- The sticky header draws one background quad in the theme background
  color, then the command row with `FrameBuilder::build_row`.
  `Terminal::block_command_row` resolves a block id to its command
  row in the screen or the scrollback.
- Block "select" (feature 56): the selected block is the block
  menu's implicit target (a right press on a block row, or
  Ctrl+Shift+M). There is no selection state and no highlight. A
  separate selection highlight is dropped until the M3-D
  text-selection work. This supersedes the plan's "click a stripe to
  highlight" line (2026-12-12, controller decision).

## M3-B follow-ups

- The PowerShell integration script is not verified on Windows. The
  `` `e `` escape does not exist in Windows PowerShell 5.1, and the
  `$global:?` semantics are unknown. Verify and fix on Windows. The
  new `cmdline=` C mark in the Enter handler (PSReadLine
  `GetBufferState`) is part of this unverified script.
- bash with `HISTCONTROL=ignorespace` or `ignoreboth`: a command with
  a leading space gets no history entry, so it gets no D mark (the
  block stays "running"). Its C mark can carry the previous command
  as cmdline, so a re-run would run the wrong command. Known
  limitation.
- bash 3.2 (the macOS default bash) gets only the A marks and OSC 7.
  It has no PS0, so it sends no C and D marks: the blocks stay gray
  and carry no command line. The injection cannot detect the bash
  version.
- The zsh `__poocha_precmd` runs after the user's precmd hooks, so
  `$?` can reflect a user hook instead of the user's command.
- The sticky header overlays pane row 0: one content row is hidden
  under the pin.
- `BlockTracker.blocks` grows without bound in long sessions.
- Re-run has no "shell is at a prompt" guard: a re-run while a
  program reads stdin types the command into that program.
- The click select counts cells, not graphemes.
- "Copy command" includes the prompt text of the command row.
- "Copy error" copies the whole output, not only the failed lines.
- The collapse chevron is a square placeholder, not a real glyph.
- The start time on Windows is UTC, not local time.
- The renderer can hang under RustDesk (the M2 render-on-main-thread
  deviation). A stuck instance needs a restart.
- The mouse wheel scroll is not end-to-end verified.
- The touchpad wheel sends a different event cadence on the program
  path; this is not tuned.
