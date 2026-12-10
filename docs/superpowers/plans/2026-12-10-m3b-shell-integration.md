# M3-B Shell Integration and Command Blocks Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** poocha injects shell integration into bash, zsh, and PowerShell (OSC 133 prompt marks + OSC 7 cwd), the user can scroll the scrollback and jump between prompts, and commands become visible blocks with status, collapse, copy, re-run, and error actions.

**Architecture:** Shell integration is a set of shell scripts in a new `shell-integration/` resource directory; `pane::spawn` injects them with env vars and command-line changes (Ghostty's mechanisms, re-implemented). The core gets a viewport (scroll offset) so the app can scroll and jump; block features read `Row.block_id` and `BlockTracker` (both exist from M1). Block decorations are extra quads the app appends after `FrameBuilder::build`. Block actions live in an egui context menu.

**Tech Stack:** Rust 2024, existing crates only. No new crate dependencies (opening a URL uses `std::process::Command` with `xdg-open`/`open`/`cmd /c start`).

## Global Constraints

- ASD-STE100 for all comments, commit messages, and docs. Short sentences. Simple words.
- `poocha-core` keeps no I/O and no threads. The viewport is pure state.
- Layer crates keep the PRD dependency rules. Only the binary uses all crates.
- Every task ends green: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo clippy --all-targets --target aarch64-apple-darwin -- -D warnings`, `cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings`, `cargo test --workspace`. Run `source ~/.cargo/env` first if needed.
- No new crate dependencies in this plan.
- Security rule (PRD): poocha never sends untrusted text back to the shell in a reply sequence. The shell scripts are poocha's own files; command text re-sent by "re-run block" comes from the user's own history and is sent as user input, not as a reply.
- New config key: `shell-integration = on | off` (default `on`).
- New keybindings (design-time decision, resolved by this plan): Shift+PageUp/PageDown scroll a page, Ctrl+Shift+Home/End scroll to top/bottom, Ctrl+Shift+Up/Down jump to previous/next prompt, Ctrl+Shift+X collapse or expand the block under the cursor. These keys must never reach the terminal as input.
- Design-time decisions resolved by this plan (recorded in `documents/m3-notes.md` by Task 8):
  - bash injection: `bash --rcfile <resources>/bash/poocha.bash` for an interactive bash with no arguments (the script sources the user's `~/.bashrc` itself). bash 3.x (macOS default) and `bash -c`/login shells get no injection.
  - zsh injection: the ZDOTDIR trick (same as Ghostty, own implementation).
  - PowerShell injection: `pwsh -NoExit -Command ". '<resources>/pwsh/poocha.ps1'"`. Supported versions: PowerShell 7+ and Windows PowerShell 5.1, both with PSReadLine.
  - Block "select" (feature 56) means: click a block's stripe to highlight it as the selected block; copy actions work on it. Full text selection is a later plan (M3-D).
  - Click to move cursor (feature 58): only the `cl=line` mode (send arrow keys). `click_events` is recorded as a follow-up.
- The resource directory resolves in this order: `$POOCHA_RESOURCES_DIR`, `<exe dir>/../share/poocha`, then the dev fallback `concat!(env!("CARGO_MANIFEST_DIR"), "/../../shell-integration")` (compile-time).

## Current state (from code read)

- `BlockTracker`/`CommandBlock` exist (`crates/poocha-core/src/terminal/block.rs`): `blocks()`, `get(id)`, `open_id()`, `prompt_start(row) -> u64`, `input_start(row)`, `output_start(row, time_ms, command)`, `command_end(time_ms, exit_status)`, `collapse(id, collapsed) -> bool`. OSC 133 A/B/C/D drive it (`terminal/mod.rs:383-421`); no `TerminalEvent` is emitted for marks (silent state + Damage). `Row.block_id: Option<u64>` survives into `Snapshot.rows` and scrollback. `snapshot()` hides collapsed rows except the command row — but does NOT remap the cursor position to the filtered rows (known caveat).
- No scroll offset/viewport exists: `Snapshot { rows, cursor, screen, modes, scrollback_rows }`; the wheel sends SGR mouse events to the program only (`app.rs:1076`, `send_mouse` app.rs:257).
- No selection model exists. OSC 52 clipboard works (consent flow, per-pane since M3-A).
- `Quad { pub x, y, width, height, u, v, color }` is public; the app already does `quads.extend(...)` (`app.rs:307`). The atlas white-pixel UV is private (`quad.rs:437`) — a helper is needed for solid quads.
- `AppAction`/`match_action` exist (`app.rs:64-153`). `Pane::spawn` builds `Command::shell()` itself (`crates/poocha/src/pane.rs`); the command must become a parameter for injection.
- OSC 133 A options (`cl`, `click_events`, `aid`) are not parsed into state; `cmdline`/`cmdline_url` are used for C.

---

### Task 1: Viewport scroll in poocha-core

**Files:**
- Modify: `crates/poocha-core/src/terminal/mod.rs` (Terminal, Snapshot)
- Test: `crates/poocha-core/tests/viewport.rs` (new integration test file)

**Interfaces:**
- Consumes: existing `Terminal`, `Scrollback`, `BlockTracker`.
- Produces (used by Tasks 2, 3, 7):
  ```rust
  impl Terminal {
      /// Scrolls the view by `delta` lines (negative = up). Clamped.
      /// No-op on the alternate screen. Resets to 0 on new output.
      pub fn scroll_view(&mut self, delta: isize);
      /// Lines the view is scrolled up. 0 = live view at the bottom.
      pub fn view_offset(&self) -> usize;
      /// Scrolls so that absolute row `row` is the top visible row (clamped).
      pub fn scroll_to_top_row(&mut self, row: usize);
      /// Absolute row index: scrollback row 0 is 0; screen row r is scrollback_len + r.
      pub fn prompt_rows(&self) -> Vec<usize>; // absolute rows of all block prompt starts, oldest first
  }
  // Snapshot gains:
  pub struct Snapshot { /* existing fields */, pub view_offset: usize }
  ```

- [ ] **Step 1: Write the failing tests** (`tests/viewport.rs`; match the style of the existing `tests/command_blocks.rs`):

```rust
// Helper: feed 30 numbered lines into a 24-row terminal so 6+ lines scroll off.
#[test]
fn view_starts_at_bottom() { /* view_offset() == 0; snapshot rows are the live screen */ }

#[test]
fn scroll_view_moves_the_view_up_and_clamps() {
    // scroll_view(-3) → view_offset == 3; snapshot.rows[0] is the 4th line from the top of the visible window counting back
    // scroll_view(-10_000) → clamped to scrollback len; scroll_view(isize::MAX) → back to 0
}

#[test]
fn new_output_resets_the_view_to_bottom() { /* scroll up, feed a byte, view_offset == 0 */ }

#[test]
fn snapshot_rows_mix_scrollback_and_screen() {
    // with view_offset 2: snapshot.rows[0] is the scrollback row 2-from-top-of-visible-window; scrollback_rows field unchanged
}

#[test]
fn prompt_rows_are_absolute() {
    // two prompts with output between them; scroll some rows off; prompt_rows() returns scrollback-relative absolute rows
}

#[test]
fn scroll_to_top_row_places_the_row() { /* prompt_rows()[0] → snapshot.rows[0].block_id is that block */ }

#[test]
fn collapsed_snapshot_remaps_the_cursor() {
    // collapse a block above the cursor; snapshot.cursor.row points at the same logical row in the filtered list
}
```

- [ ] **Step 2: Run to verify they fail** — `cargo test -p poocha-core --test viewport` → compile errors.

- [ ] **Step 3: Implement**

- Add `view_offset: usize` to `Terminal` (private), default 0.
- `feed` resets `view_offset` to 0 when output arrives (rule: any new output jumps to the bottom — this matches most terminals' default; record it in the doc comment).
- `snapshot()`: build the combined row list lazily — do NOT allocate a merged Vec when offset is 0 (hot path). With offset N: visible rows = last `rows` entries of `scrollback ++ screen` minus the bottom N. Keep the existing collapse filter; apply it after slicing. Fix the cursor remap caveat: when rows are filtered (collapse) or offset, remap `snapshot.cursor` to the filtered/offset index; when the cursor row is filtered out (inside a collapsed block or below the view), hide the cursor (add no cursor — set `cursor.row` to the last visible row and let the app decide? NO — cleaner: add `pub cursor_visible: bool` to `Snapshot`; the app passes it to `FrameBuilder::build`'s `cursor` flag logic).
- `scroll_view`, `scroll_to_top_row`, `prompt_rows` (walk `blocks()` → `command_row`, converting screen rows to absolute rows with the current scrollback length).
- Keep `poocha-core` free of I/O and threads.

- [ ] **Step 4: Run to verify they pass** — `cargo test -p poocha-core` (all suites, including the M1/M2 ones).

- [ ] **Step 5: Commit**

```bash
git add crates/poocha-core/
git commit -m "Add a scroll viewport to the terminal core"
```

---

### Task 2: Scrolling in the app

**Files:**
- Modify: `crates/poocha/src/app.rs`

**Interfaces:**
- Consumes: Task 1 (`scroll_view`, `view_offset`), `AppAction`/`match_action` (M3-A).
- Produces: new `AppAction` variants `ScrollPageUp, ScrollPageDown, ScrollToTop, ScrollToBottom`.

- [ ] **Step 1: Write the failing matcher tests** (app.rs tests, same style as the existing matcher tests):

```rust
#[test]
fn shift_pageup_scrolls_a_page() { /* Shift+PageUp → Some(AppAction::ScrollPageUp) */ }
#[test]
fn ctrl_shift_home_scrolls_to_top() { /* → Some(AppAction::ScrollToTop) */ }
```

- [ ] **Step 2: Run to verify they fail** — `cargo test -p poocha` → FAIL.

- [ ] **Step 3: Implement**

- Matcher: Shift+PageUp/PageDown → ScrollPageUp/ScrollPageDown; Ctrl+Shift+Home/End → ScrollToTop/ScrollToBottom. (These use shift alone or ctrl+shift — never plain, so shells keep PageUp/Home.)
- Wheel rule change in `window_event`'s `MouseWheel` arm: when the pane's terminal is on the primary screen AND `mouse_tracking` is `Off` → scroll the view (3 lines per wheel notch) instead of sending mouse events. Otherwise keep the M3-A behavior (send to the program). Lock the terminal, scroll, drop the lock, request redraw.
- Actions: ScrollPageUp/Down = `scroll_view(∓ pane_rows)`; ScrollToTop = `scroll_view(isize::MIN + 1)` (clamped); ScrollToBottom = `scroll_view(isize::MAX)`. Redraw after each.
- Read `view_offset` in `render_frame` indirectly — `snapshot()` handles it; no app-side row math.

- [ ] **Step 4: Verify** — `cargo test --workspace` + 3-target clippy + fmt.

- [ ] **Step 5: Manual check (Linux)**: run `seq 1 500`, scroll with the wheel and Shift+PageUp; run `vim`, wheel must go to vim (alternate screen); quit vim; Ctrl+Shift+Home/End. Record the result.

- [ ] **Step 6: Commit** — `git commit -m "Add scrollback scrolling to the app"`

---

### Task 3: Shell integration scripts and injection

**Files:**
- Create: `shell-integration/bash/poocha.bash`, `shell-integration/zsh/.zshenv`, `shell-integration/zsh/poocha-integration.zsh`, `shell-integration/pwsh/poocha.ps1`
- Create: `crates/poocha/src/shell_integration.rs` (pure injection logic, unit-tested)
- Modify: `crates/poocha/src/pane.rs` (spawn takes a ready `Command`), `crates/poocha/src/app.rs` (build + inject the command), `crates/poocha-config/src/lib.rs` (new key `shell-integration`), `crates/poocha/src/main.rs` (`mod shell_integration;`)
- Test: `crates/poocha/src/shell_integration.rs` `#[cfg(test)]`; `crates/poocha/tests/shell_injection.rs` (PTY-level, Unix only, skips when the shell is missing)

**Interfaces:**
- Consumes: `poocha_pty::Command` (M2), `Config` (M2).
- Produces:
  ```rust
  // shell_integration.rs
  /// Resolves the resource directory (see Global Constraints for the order).
  pub fn resources_dir() -> Option<PathBuf>;
  /// Injects shell integration into the command. Returns the command
  /// unchanged when integration is off, the shell is not supported, or
  /// the arguments say the shell is not interactive.
  pub fn inject(command: Command, resources: &Path, enabled: bool) -> Command;
  ```

- [ ] **Step 1: Write the shell scripts**

`shell-integration/bash/poocha.bash` (bash ≥ 5.0; sourced through `--rcfile`):

```bash
# poocha shell integration for bash. Sourced with --rcfile.
# First run the user's own startup file.
if [[ -f ~/.bashrc ]]; then source ~/.bashrc; fi
[[ -n "$POOCHA_SHELL_INTEGRATION" ]] || return 0
[[ $- == *i* ]] || return 0

__poocha_osc7() { printf '\e]7;file://%s%s\e\\' "$HOSTNAME" "$PWD"; }
__poocha_precmd() {
    local st=$?
    if [[ -n "$__poocha_cmd_running" ]]; then
        printf '\e]133;D;%d\e\\' "$st"
        __poocha_cmd_running=
    fi
    printf '\e]133;A;cl=line\e\\'
    __poocha_osc7
}
__poocha_preexec() {
    printf '\e]133;C\e\\'
    __poocha_cmd_running=1
}
# PS0 runs after the shell reads a command, before it runs it (bash 5+).
PS0='\[$(__poocha_preexec)\]'
# PROMPT_COMMAND runs before each prompt. Keep any existing entry.
case ";${PROMPT_COMMAND};" in
    *";__poocha_precmd;"*) ;;
    *) PROMPT_COMMAND="__poocha_precmd${PROMPT_COMMAND:+;$PROMPT_COMMAND}" ;;
esac
# The B mark goes at the end of the prompt: input starts after it.
PS1="${PS1}\[\e]133;B\]"
```

`shell-integration/zsh/.zshenv` (the ZDOTDIR trick; zsh sources `$ZDOTDIR/.zshenv` first):

```zsh
# poocha ZDOTDIR entry point. zsh sources this file first.
# Source the user's real .zshenv. Do NOT change ZDOTDIR here:
# zsh must still read poocha's .zshrc from this directory next.
local real="${POOCHA_ZSH_ZDOTDIR:-$HOME}"
[[ -f "$real/.zshenv" ]] && source "$real/.zshenv"
```

`shell-integration/zsh/.zshrc` (zsh reads it from poocha's ZDOTDIR; it restores the real ZDOTDIR, sources the user's real `.zshrc`, then loads the integration last so user hooks cannot clobber it):

```zsh
# poocha zsh wrapper. Runs instead of the user's .zshrc.
local real="${POOCHA_ZSH_ZDOTDIR:-$HOME}"
ZDOTDIR="$real"
[[ -f "$real/.zshrc" ]] && source "$real/.zshrc"
[[ -n "$POOCHA_SHELL_INTEGRATION" ]] && source "${POOCHA_RESOURCES_DIR}/shell-integration/zsh/poocha-integration.zsh"
```

`shell-integration/zsh/poocha-integration.zsh`:

```zsh
# poocha shell integration for zsh. Runs after the user's .zshrc.
[[ -n "$POOCHA_SHELL_INTEGRATION" ]] || return 0

__poocha_osc7() { printf '\e]7;file://%s%s\e\\' "$HOST" "$PWD"; }
__poocha_precmd() {
    local st=$?
    if [[ -n "$__poocha_cmd_running" ]]; then
        printf '\e]133;D;%d\e\\' "$st"
        __poocha_cmd_running=
    fi
    printf '\e]133;A;cl=line\e\\'
    __poocha_osc7
}
__poocha_preexec() { printf '\e]133;C\e\\'; __poocha_cmd_running=1; }
autoload -Uz add-zsh-hook
add-zsh-hook precmd __poocha_precmd
add-zsh-hook preexec __poocha_preexec
# The B mark goes at the end of the prompt.
PS1=$'%{\e]133;B\e\\%}'"$PS1"
```

`shell-integration/pwsh/poocha.ps1` (PowerShell 7+ / 5.1 with PSReadLine):

```powershell
# poocha shell integration for PowerShell. Sourced with -NoExit -Command.
if (-not $env:POOCHA_SHELL_INTEGRATION) { return }

function global:__poocha_osc7 { [Console]::Write("`e]7;file://$([System.Net.Dns]::GetHostName())$($PWD.Path)`e\") }

$global:__poocha_cmd_running = $false
$global:__poocha_last_id = $null

# The Enter key sends the C mark before the line runs.
Set-PSReadLineKeyHandler -Key Enter -ScriptBlock {
    [Console]::Write("`e]133;C`e\")
    $global:__poocha_cmd_running = $true
    [Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine()
}

# prompt runs before each prompt: D for the last command, then A, OSC 7, B.
function global:prompt {
    if ($global:__poocha_cmd_running) {
        $code = if ($global:?) { 0 } else { if ($LASTEXITCODE) { $LASTEXITCODE } else { 1 } }
        [Console]::Write("`e]133;D;$code`e\")
        $global:__poocha_cmd_running = $false
    }
    [Console]::Write("`e]133;A;cl=line`e\")
    __poocha_osc7
    [Console]::Write("`e]133;B`e\")
    "PS $($PWD.Path)> "
}
```

- [ ] **Step 2: Write the failing injection tests** (`shell_integration.rs` tests):

```rust
#[test]
fn plain_bash_gets_rcfile_injection() {
    // Command { program: "bash", args: [] } + resources /tmp/res + enabled
    // → program "bash", args ["--rcfile", "/tmp/res/bash/poocha.bash"], env has POOCHA_SHELL_INTEGRATION=1 and POOCHA_RESOURCES_DIR
}
#[test]
fn bash_with_c_is_not_touched() { /* args ["-c", "ls"] → unchanged */ }
#[test]
fn zsh_gets_zdotdir() { /* env ZDOTDIR=<res>/zsh, POOCHA_ZSH_ZDOTDIR=<old or unset→HOME not set here> */ }
#[test]
fn pwsh_gets_command_injection() { /* program "pwsh" or "powershell" → args ["-NoExit", "-Command", ". '<res>/pwsh/poocha.ps1'"] */ }
#[test]
fn unknown_shell_is_not_touched() { /* program "fish" (release 2) → unchanged */ }
#[test]
fn disabled_is_not_touched() { /* enabled: false → unchanged */ }
```

- [ ] **Step 3: Run to verify they fail** — `cargo test -p poocha shell_integration` → compile errors.

- [ ] **Step 4: Implement `shell_integration.rs` + the wiring**

- `resources_dir()` per Global Constraints order. It must exist and contain `shell-integration/` to return `Some`.
- `inject(command, resources, enabled)`: detect the shell from `command.program`'s basename (`bash`, `zsh`, `pwsh`, `powershell`). Rules per script above. Always set `POOCHA_SHELL_INTEGRATION=1` and `POOCHA_RESOURCES_DIR` when injecting. For zsh, preserve a user ZDOTDIR in `POOCHA_ZSH_ZDOTDIR` only when it was set.
- `pane::spawn` signature change: replace the internal `Command::shell()` with a `command: Command` parameter. The app builds it: `let mut cmd = poocha_pty::Command::shell(); cmd.cwd = cwd; let cmd = shell_integration::inject(cmd, &res, config.shell_integration());`
- poocha-config: add `shell_integration: bool`, key `shell-integration`, values `on`/`off`, default `on`, with a config test. Read poocha-config's `apply` first and match its error style.
- Callers of `pane::spawn` (`create_window`, `new_tab`, `split_focused`) pass the injected command.

- [ ] **Step 5: Write the PTY-level test** (`crates/poocha/tests/shell_injection.rs`; model it on `crates/poocha-pty/tests/pty.rs` and `crates/poocha-core/tests/app_smoke.rs` patterns):

```rust
// Unix only. Skip when bash/zsh is missing from PATH.
// Spawn bash through inject() with the repo's shell-integration dir,
// run "true", then read the PTY output into a poocha_core::Terminal,
// and assert: blocks() has a block with exit_status Some(0), and the
// WorkingDirectory event arrived (OSC 7).
// Same for zsh when present.
```

- [ ] **Step 6: Run the tests** — `cargo test --workspace` + 3-target clippy + fmt. The PTY test runs on CI (Linux/macOS have bash and zsh; Windows skips).

- [ ] **Step 7: Commit** — `git commit -m "Add shell integration for bash, zsh, and PowerShell"`

---

### Task 4: Jump between prompts

**Files:**
- Modify: `crates/poocha/src/app.rs`

**Interfaces:**
- Consumes: Task 1 (`prompt_rows`, `scroll_to_top_row`, `view_offset`).
- Produces: `AppAction::JumpToPrevPrompt`, `AppAction::JumpToNextPrompt` (Ctrl+Shift+Up/Down).

- [ ] **Step 1: Write the failing matcher tests** — Ctrl+Shift+Up → `JumpToPrevPrompt`, Ctrl+Shift+Down → `JumpToNextPrompt`, plain Up → `None`.

- [ ] **Step 2: Run to verify they fail** — `cargo test -p poocha` → FAIL.

- [ ] **Step 3: Implement**

- Matcher arms (command modifier + Up/Down — Ctrl+Shift, and on macOS also Cmd, per the M3-A `command` rule).
- Action: lock the focused pane's terminal; `let rows = terminal.prompt_rows();` find the current position: the topmost visible absolute row is `scrollback_len - view_offset` (add a small `Terminal::top_visible_row() -> usize` helper in core if the app cannot compute it — prefer the helper, unit-test it in the viewport test file). Prev = the largest prompt row strictly above it (minus nothing); Next = the smallest strictly below. `scroll_to_top_row(target)`. Redraw.
- No prompt rows → no-op.

- [ ] **Step 4: Verify** — `cargo test --workspace` + clippy 3 targets + fmt.

- [ ] **Step 5: Manual check (Linux)**: run several commands, Ctrl+Shift+Up jumps to the previous command's prompt row; Ctrl+Shift+Down goes forward; at the bottom it returns to live view. Record the result.

- [ ] **Step 6: Commit** — `git commit -m "Add jump between prompts"`

---

### Task 5: Block decorations and collapse

**Files:**
- Modify: `crates/poocha-render/src/quad.rs` (public solid-quad helper)
- Modify: `crates/poocha/src/app.rs` (decorations, click hit-test, collapse action)
- Test: `crates/poocha-render/tests/render.rs` (helper test), `crates/poocha/src/app.rs` tests for the block hit-test

**Interfaces:**
- Consumes: `Snapshot.rows` with `block_id`, `BlockTracker::get`, `collapse`.
- Produces:
  ```rust
  // poocha-render quad.rs
  impl FrameBuilder {
      /// A solid-color quad at window pixels. Uses the atlas white pixel.
      pub fn solid_quad(&self, x: f32, y: f32, width: f32, height: f32, color: [f32; 4]) -> Quad;
  }
  // app.rs
  pub enum AppAction { /* … */, ToggleCollapse }
  ```

- [ ] **Step 1: Write the failing tests**

- render: `solid_quad` returns a quad with the given rect and color and the atlas white-pixel UV (assert `u`/`v` equal the values a background quad uses — read how `build` makes background quads and assert against the same source).
- app: a pure helper `block_at(tabs-pane-layout-args…) -> Option<(PaneId, u64)>` — design a small pure function `block_id_at(rows: &[Row], cell_row: usize) -> Option<u64>` (returns `rows[cell_row].block_id`) plus the pixel→cell math already in `pane_at`; test `block_id_at` with synthetic rows.

- [ ] **Step 2: Run to verify they fail** — `cargo test -p poocha-render solid` and `cargo test -p poocha` → FAIL.

- [ ] **Step 3: Implement**

- `solid_quad`: expose the white-pixel UV through it (read `white_uv` usage in `build`; the helper borrows the shared atlas read-only).
- Decorations in `render_frame` (per pane, after `frame.build`, before `quads.extend`): for each visible row with a `block_id`, look up the block and draw a 3 px stripe at the pane's left edge, the row's full cell height:
  - block running (`exit_status == None`): gray `rgba(128, 128, 128)`
  - exit 0: green `rgba(80, 200, 80)`
  - exit ≠ 0: red `rgba(220, 60, 60)` (the PRD's "red mark")
  - collapse marker: on the block's `command_row` (when it is visible), draw a small triangle/chevron as a solid quad (a 6×6 px square is acceptable — record the simplification) that reads as a button.
- Click on the stripe or chevron (left press, primary screen, pane-local cell math already exists): if the click x is within the first 8 px of the pane → toggle `collapse` for that block (`terminal.blocks_mut()` — add `blocks_mut` to `Terminal` if missing; check). Redraw.
- `ToggleCollapse` action (Ctrl+Shift+X): toggles the block that owns the cursor row (cursor row → `rows[cursor.row].block_id` → `collapse`). Matcher test included.

- [ ] **Step 4: Verify** — `cargo test --workspace` + clippy 3 targets + fmt.

- [ ] **Step 5: Manual check (Linux)**: `true`, `false`, `sleep 2` → gray while running, green/red when done. Click the stripe of a long-output block (`seq 1 100`): the output collapses to the command row; click again to expand. Ctrl+Shift+X toggles the block under the cursor. Record the result.

- [ ] **Step 6: Commit** — `git commit -m "Draw block decorations and add block collapse"`

---

### Task 6: Block context menu (status, copy, re-run, error actions)

**Files:**
- Create: `crates/poocha-ui/src/blockmenu.rs`
- Modify: `crates/poocha-ui/src/lib.rs`, `crates/poocha-ui/src/text.rs` (new TextKeys)
- Modify: `crates/poocha/src/app.rs` (open the menu, run the actions)
- Test: `crates/poocha/src/app.rs` tests for the pure text helpers (block text extraction)

**Interfaces:**
- Consumes: `BlockTracker` data, the clipboard path (M2's `arboard` usage in app.rs), the pane writer.
- Produces:
  ```rust
  // poocha-ui/src/blockmenu.rs
  pub struct BlockMenuData {
      pub command: String,
      pub exit_status: Option<i32>,
      pub run_time_ms: Option<u64>,
      pub start_time_ms: Option<u64>,
      pub collapsed: bool,
      pub failed: bool,
  }
  pub enum BlockMenuAction { Collapse(bool), CopyCommand, CopyOutput, CopyBlock, Rerun, CopyError, SearchWeb }
  /// Draws the open block menu at `pos` (window points). Returns the clicked action.
  pub fn show(ctx: &egui::Context, pos: (f32, f32), data: &BlockMenuData) -> Option<BlockMenuAction>;
  // app.rs pure helpers (unit-tested):
  fn block_text(rows: &[Row], block_id: u64, what: BlockPart) -> String; // BlockPart { Command, Output, All, Error }
  ```

- [ ] **Step 1: Write the failing tests** for `block_text`: synthetic rows with two block ids; `Command` returns the command row's text; `Output` returns the rows after the command row; `All` returns both; `Error` returns the output rows (same as Output for release 1 — record it). Trailing empty cells are trimmed per row; rows joined with `\n`.

- [ ] **Step 2: Run to verify they fail** — `cargo test -p poocha` → FAIL.

- [ ] **Step 3: Implement**

- Right-click on a block stripe (or Ctrl+Shift+M with the cursor in a block — matcher test included) opens the menu at the cursor: `entry.block_menu = Some((pane_id, block_id, pos))`; the egui closure draws it next to the tab bar/overlay in `render_frame`.
- Menu content (all strings through `text::text(TextKey::…)`):
  - Status line: exit code, run time (`run_time_ms` → "12 s" / "1 m 3 s"), start time (`start_time_ms` is ms since app start — the app converts with its `start: Instant` to a wall-clock `HH:MM`; use `std::time::SystemTime` arithmetic: `SystemTime::now() - (now_instant - (start + start_time_ms))`; format hours:minutes manually, no chrono).
  - `Collapse` / `Expand` (per `collapsed`), `Copy command`, `Copy output`, `Copy block`, `Re-run command`.
  - When `failed`: `Copy error`, `Search the web for the error`.
- Actions: Collapse → Task 5's path. Copy* → `block_text` → `arboard` set_text (same pattern as the M2 ClipboardSet handler). Re-run → write `command + "\n"` to the pane's `writer_tx` (user input, not a reply — allowed). SearchWeb → first non-empty output line, URL-encode (percent-encode by hand: keep alphanumerics and `-._~`, encode the rest), `https://www.google.com/search?q=…`, open with `std::process::Command::new("xdg-open")` on Linux, `"open"` on macOS, `cmd /c start ""` on Windows (`#[cfg]` per OS).
- The menu closes on any action, on Escape, and on click elsewhere (egui `Area` + `Sense` pattern — check how egui popups do it in the egui version in Cargo.lock).

- [ ] **Step 4: Verify** — `cargo test --workspace` + clippy 3 targets + fmt.

- [ ] **Step 5: Manual check (Linux)**: run `false`; right-click the red stripe: the menu shows "exit code 1"; Copy error puts the error text on the clipboard (`xclip -o` or paste elsewhere to verify); Re-run command runs it again. Record the result.

- [ ] **Step 6: Commit** — `git commit -m "Add the block menu with status, copy, re-run, and error actions"`

---

### Task 7: Click to move cursor (cl=line)

**Files:**
- Modify: `crates/poocha-core/src/terminal/block.rs` + `crates/poocha-core/src/terminal/mod.rs` (click mode state)
- Modify: `crates/poocha/src/app.rs` (click handling)
- Test: `crates/poocha-core/tests/viewport.rs` or a new `tests/click_mode.rs`; `crates/poocha/src/app.rs` tests for the move math

**Interfaces:**
- Consumes: OSC 133 A options text (already parsed), the open block's prompt/input rows.
- Produces:
  ```rust
  // poocha-core block.rs
  #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
  pub enum ClickMode { #[default] None, Line } // click_events is a follow-up
  impl BlockTracker {
      pub fn click_mode(&self) -> ClickMode;
      /// Rows of the open block's prompt and input regions (absolute screen rows).
      pub fn open_prompt_row(&self) -> Option<usize>;
      pub fn open_input_row(&self) -> Option<usize>;
  }
  // app.rs (pure, unit-tested)
  /// Arrow-key count and direction to move the cursor from (cur_row, cur_col)
  /// to (target_row, target_col) inside the input region, over wrapped rows.
  fn click_move_keys(rows: &[Row], input_start: usize, cur: (usize, usize), target: (usize, usize)) -> Option<(bool /*left*/, usize /*count*/)>;
  ```

- [ ] **Step 1: Write the failing tests**

- core: feed `OSC 133 A;cl=line` → `blocks().click_mode() == ClickMode::Line`; plain `OSC 133 A` → `None`.
- app `click_move_keys`: cursor at (5, 10), click at (5, 14) → `(false, 4)`; click at (5, 3) → `(true, 7)`; wrapped input row (row 6 is a continuation of the input) click at (6, 2) → count includes the rest of row 5 from the cursor; click outside the input region → `None`.

- [ ] **Step 2: Run to verify they fail** — `cargo test -p poocha-core click_mode` and `cargo test -p poocha` → FAIL.

- [ ] **Step 3: Implement**

- Core: parse the `cl=line` option in `handle_semantic_prompt` (the options text is available there; find how `cmdline` is read and match it). Store `click_mode` on `BlockTracker`.
- App: on left RELEASE (not press — press focuses, release without drag = click) in the focused pane, primary screen, `click_mode == Line`, cursor at the prompt (`Terminal` needs a small helper or the app checks: cursor row ≥ open input row of the open block): compute `click_move_keys`; send `count` × `\x1b[D` (left) or `\x1b[C` (right) to the pane's writer. Application cursor mode sends `\x1bOD`/`\x1bOC` instead (check `modes().application_cursor`).
- Clicks in any other state: unchanged behavior.

- [ ] **Step 4: Verify** — `cargo test --workspace` + clippy 3 targets + fmt.

- [ ] **Step 5: Manual check (Linux)**: type a long command without Enter, click in the middle of it: the cursor moves there. Record the result.

- [ ] **Step 6: Commit** — `git commit -m "Add click to move cursor in the prompt"`

---

### Task 8: Sticky command header, docs, and CI

**Files:**
- Modify: `crates/poocha/src/app.rs`
- Modify: `AGENTS.md`, `CLAUDE.md`, `documents/m3-notes.md`
- Test: app tests for the pure sticky-header decision

**Interfaces:**
- Consumes: Tasks 1–7.
- Produces:
  ```rust
  // app.rs (pure, unit-tested)
  /// The block whose header sticks, if any: the block that owns the top
  /// visible row and whose command row is scrolled above the view.
  fn sticky_block(rows: &[Row], blocks: &BlockTracker, scrollback_len: usize, view_offset: usize) -> Option<u64>;
  ```

- [ ] **Step 1: Write the failing tests** for `sticky_block`: output longer than the screen, scrolled into the middle → `Some(block_id)`; at the bottom → `None` (the live view shows everything up to date — decide: sticky applies to the live view too when the command row scrolled off; test BOTH: live view with command row above → `Some`; view where the command row is visible → `None`).

- [ ] **Step 2: Run to verify they fail** — `cargo test -p poocha` → FAIL.

- [ ] **Step 3: Implement the sticky header**

- In `render_frame`, per pane: `sticky_block(...)` → draw the block's command row pinned at the pane's top (below the tab bar): get the command row's cells — add `Terminal::block_command_row(id) -> Option<Row>` to core (look in screen, then scrollback) with a unit test. Render it by building quads for that one row at the pane origin (use `FrameBuilder::build` on a synthetic one-row `Snapshot`? NO — simpler: `FrameBuilder` gets a small public helper `build_row(row: &Row, theme: &Theme, origin: (f32, f32)) -> Vec<Quad>`; check what `build` already factors out and reuse it). Draw a solid background quad first (theme background color) so the output does not show through.
- Docs: update `AGENTS.md` / `CLAUDE.md` (shell integration, block features, new keys, new config key, `shell-integration/` directory in the layout) and `documents/m3-notes.md` (the design-time decisions from Global Constraints, the follow-ups: click_events mode, block "Error" = output, chevron is a square, `Terminal::top_visible_row` helper).

- [ ] **Step 4: Verify the full gate** — fmt, clippy 3 targets, `cargo test --workspace`.

- [ ] **Step 5: Manual check (Linux)**: `seq 1 500`; while at the bottom the command row `seq 1 500` stays pinned at the top of the pane; scroll up: still pinned; scroll to another block's region: the pin changes or disappears. Record the result.

- [ ] **Step 6: Push and watch CI**

```bash
git add -A && git commit -m "Add the sticky command header and document M3-B"
git push origin dev
gh run list --branch dev --limit 1
gh run watch <run-id> --exit-status
```

Expected: CI green on ubuntu-latest, macos-latest, windows-latest. Fix and re-push on failure.

---

## Self-review notes (plan author)

- Spec coverage: feature 14 (Tasks 1, 3, 4: prompt marks, cwd tracking via OSC 7, jump between prompts; bash/zsh/PowerShell), 56 (Tasks 5, 6: select=highlight via stripe click recorded as decision, copy, collapse, re-run), 57 (Task 5 stripe + Task 6 status line), 58 (Task 7), 59 (Task 8), 60 (Task 6: copy error, search web).
- Features 46 (notifications) and 16 (mode 2031) were pulled OUT of M3-B into M3-C to keep this plan one subsystem (shell integration family). The PRD dependency rule (14 before 46) is still honored by the order.
- Task 3 is the riskiest (shell quirks). Its PTY tests are the safety net; they skip cleanly when a shell is missing.
- Known simplifications recorded in the plan: block select = stripe highlight; chevron is a square; Error = whole output; click_events not implemented; bash login shells get no integration.
