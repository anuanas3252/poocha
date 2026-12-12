# AGENTS.md — poocha

This file is for AI coding agents. It describes the poocha project:
what it is, how the repo is organized, how to build and test it, and
which rules to follow.

## Communication rules (mandatory)

All agents must follow these rules in this project:

- Use ASD-STE100 (Simplified Technical English). Write short sentences.
  Use one instruction per sentence. Use active voice. Use simple words.
- Keep all explanations simple, short, and easy to understand.
- Do not assume. Do not invent information. Do not mix up entities.
- If information is not sufficient, say clearly what is not known. Ask
  the user for clarification. Do not guess.
- Apply these rules to code comments, commit messages, documentation,
  and all replies to the user.

## Project documents

Read these files before you do design or code work:

- `documents/PRD.md` — the product requirements. It is the source of
  truth. It holds only decisions that the project owner approved.
- `documents/target-system.md` — an analysis of Ghostty and Kitty
  (features, languages, platforms). It is the reference for the design.

Do not add a decision to `PRD.md` until the owner approves it.

## Project overview

`poocha` is a terminal emulator written in Rust. The PRD is the source
of truth. These are the key points:

- **Mission:** easy for beginners, and advanced for power users.
  Minimal UI look and a minimal first release, optimal performance
  with measurable targets, multi-OS.
- **Vision:** attract more people to use the terminal.
- **Release 1 user:** the beginner (a student or a developer who is new
  to the terminal). poocha must not block power users.
- **License:** MIT OR Apache-2.0. The license files are in the repo:
  `LICENSE-MIT` and `LICENSE-APACHE`. The copyright holder name is
  `anuanas3252`.
- **Design principle:** poocha can change old terminal *UI*
  conventions. It must keep *protocol* conventions (VT/ANSI escape
  sequences) compatible, so existing programs work.
- **New ways to use the terminal:** PRD features 52–64. The main new
  idea is command blocks (features 56 and 57).
- **AI assistant (feature 61):** off by default. It only suggests, and
  the user runs the command. The user picks a cloud provider (own API
  key) or a local model. poocha runs no AI service. It is a release 2
  candidate.
- **Shell integration:** bash, zsh, fish, and PowerShell. Release 1 has
  zsh, bash, and PowerShell. fish is a release 2 candidate.
- **Platforms:** Linux, macOS, and Windows (Windows 10 version 1809 or
  newer). All three get equal priority from the start. CI builds and
  tests all three.
- **UI:** custom GPU UI. poocha draws everything itself, like Kitty.
  The terminal renderer draws the grid, cursor, selection, and block
  decorations. `egui` (on poocha's wgpu) draws all other UI, including
  the settings GUI, on all three platforms.
- **Rendering:** `wgpu`. Glyphs go in a GPU texture atlas.
  Render-to-texture is open: its reason (custom shaders, feature 34)
  is rejected. M2 decides it.
- **Text shaping:** `harfrust` (it replaces `rustybuzz`, which is
  archived).
- **Fonts:** `skrifa` plus a rasterizer on all platforms, so text looks
  the same on all OSes. `fontique` finds system and fallback fonts.
  All of this is behind a thin poocha font layer.
- **Windowing:** `winit` 0.30 behind a thin poocha window layer
  (poocha moves to 0.31 when it is stable). Native macOS menu bar.
  poocha draws all other menus (no GTK).
- **VT parser and terminal state:** poocha's own parser in Rust (a port
  of Ghostty's design, MIT, with attribution) and its own grid,
  scrollback, and modes in the core crate. Write the plain-text fast
  path as scalar code first. Add SIMD only after a benchmark. Plan the
  grid for command blocks from M1 (a spike runs in M1).
- **Threads (sync model):** no async runtime on the hot path. Each
  terminal has a reader thread (blocking reads) and a writer thread.
  Each window has a render thread. The main thread runs winit (macOS
  requires this). The core crate has no I/O and no threads.
- **Terminal state ownership (Ghostty model):** each terminal state has
  one mutex. The reader thread parses while it holds the mutex. The
  render thread holds it only to copy a snapshot, then draws without
  it.
- **PTY:** poocha's own thin PTY layer. Unix: `rustix` or `nix`.
  Windows: ConPTY. poocha prefers a bundled ConPTY (after a license
  check) and falls back to the system one. Build the system ConPTY
  path first.
- **Process model:** one process can own many OS windows. Each new
  launch starts a new process. Window creation goes through one
  internal function.
- **Settings:** a plain text config file and a settings GUI. Syntax:
  `key = value`, one setting on each line, `#` comments on their own
  lines, repeated keys for lists.
- **Scope:** release 1 is public after M3. Later features come in
  groups, based on user feedback (PRD section "Releases"). Features
  10, 34, 37, 39, and 44 are rejected.

## Technology stack

- **Language:** Rust, edition 2024, stable toolchain.
  `rust-toolchain.toml` pins the channel and adds clippy and rustfmt.
- **Build system:** Cargo workspace (`Cargo.toml` at the root).
  `Cargo.lock` is committed.
- **CI:** GitHub Actions (`.github/workflows/ci.yml`) on Linux, macOS,
  and Windows.
- **Runtime architecture (target):** thin crates with one job each.
  No async runtime on the hot path. Blocking reader/writer threads
  for each terminal, one render thread for each window, and the winit
  event loop on the main thread.

## Code organization

The workspace has all crates of the target layout now. The PRD
section "Crate layout" shows the target layout:

```
poocha-core      parser, grid, scrollback, modes (no UI, no I/O, no threads)
poocha-pty       thin PTY layer (Unix, ConPTY)
poocha-font      thin font layer (harfrust, skrifa, rasterizer, fontique)
poocha-window    thin window layer (winit, macOS menu bar, global hotkey)
poocha-render    wgpu renderer (atlas, grid, block decorations)
poocha-config    config parser and line-preserving writer
poocha-ui        egui UI (tabs, menus, palette, dialogs, settings)
poocha           the binary: windows, threads, PTY-to-core I/O, actions
```

Dependency rules (from the PRD): the layer crates do not use other
poocha crates. `poocha-render` uses `poocha-core` and `poocha-font`.
`poocha-ui` uses `poocha-config`. Only the binary uses all crates.
Create each crate when its milestone starts.

`crates/poocha-core` is implemented now:

- `src/parser/` — the VT parser (`mod.rs`, `table.rs`, `utf8.rs`,
  `osc.rs`, `dcs.rs`, `apc.rs`).
- `src/terminal/` — the terminal state (`grid.rs`, `screen.rs`,
  `cell.rs`, `style.rs`, `scrollback.rs`, `modes.rs`, `handlers.rs`,
  `keyboard.rs`, `block.rs` for command-block tracking).
- `tests/` — integration tests (see "Testing instructions").
- `examples/parser_throughput.rs` — the M1 throughput benchmark.

How the core works:

- Data flow: the host calls `Terminal::feed(bytes, time_ms)`.
  `Parser::feed` turns the bytes into `Action` values.
  `Terminal::handle_action` applies each action to the terminal state.
- Parser: a table-driven state machine (`parser/table.rs`), ported
  from Ghostty. `osc.rs`, `dcs.rs`, and `apc.rs` decode the string
  sequences.
- Handlers: `terminal/handlers.rs` continues `impl Terminal`. It has
  the CSI, ESC, SGR, mode, color, and DCS handling. Most new sequence
  work goes there.
- Output: `feed` returns `Vec<TerminalEvent>`. The host must write
  `Reply` bytes back to the PTY. `Damage` means that the screen
  changed. The other events go to the UI.
- Time: the caller gives `time_ms`. The core reads no clock. Block
  start and run times come from this value.
- Screens: `Screens` holds the primary and alternate grids. Only
  primary rows that scroll off go to `Scrollback`.
- Command blocks: OSC 133 `A`, `B`, `C`, and `D` drive `BlockTracker`
  (`terminal/block.rs`). Each `Row` has a `block_id`, which stays
  through resize and scrollback. The alternate screen makes no blocks.
- Snapshot: `Terminal::snapshot()` gives the copy for the render
  thread. It hides the rows of collapsed blocks, except the command
  row.
- Ported files: `parser/mod.rs`, `parser/table.rs`, and
  `parser/utf8.rs` come from Ghostty. Each has the MIT header and the
  Ghostty commit. Keep the header when you change these files.

`crates/poocha` (the binary) has these modules:

- `app.rs` — the event loop, the windows, the tabs, the panes, and
  the keybinding matcher (`match_action`).
- `layout.rs` — the split-tree layout model for panes. It is pure:
  no winit types and no GPU types, with unit tests.
- `tabs.rs` — the tab strip model. Each tab owns one split tree.
  It is pure, with unit tests.
- `pane.rs` — one pane: a terminal state, its PTY, and its reader
  and writer threads. It tracks the shell working directory (OSC 7).
- `main.rs`, `base64.rs`, `paths.rs` — startup, base64 for OSC 52,
  and config paths.

## Milestones

The PRD section "Build order" sets milestones M0–M3 for release 1.
Each milestone gives a working program that we can test.

| Milestone | Work | Result |
| --- | --- | --- |
| M0 | Setup: Rust toolchain, Cargo workspace with `poocha-core`, CI for all three platforms, license files, benchmark of other terminals, competitor analysis | We can build and test on all three platforms |
| M1 | Terminal core with no UI: VT parser, grid, scrollback, modes, terminfo entry, command-block spike | Tests run on program output with no window |
| M2 | First window: renderer, fonts, input, basic config, egui text spike, render-to-texture decision | One usable terminal window |
| M3 | Daily use: tabs, splits, shell integration, command blocks, small settings GUI, signed installers | Release 1 is public |

## Repository layout

```
README.md                    one-line project title, with the license note
AGENTS.md                    this file
CLAUDE.md                    the same project information for Claude Code
Cargo.toml                   the workspace root
Cargo.lock                   the committed lockfile
rust-toolchain.toml          pins the stable toolchain, with clippy and rustfmt
LICENSE-MIT                  the MIT license text
LICENSE-APACHE               the Apache-2.0 license text
crates/poocha-core/          parser, terminal state, tests, and throughput example
crates/poocha-pty/           the PTY layer (nix on Unix, ConPTY on Windows)
crates/poocha-font/          fonts: skrifa, harfrust, zeno, the embedded font
crates/poocha-render/        the wgpu renderer: atlas, quads, off-screen pass
crates/poocha-window/        the winit layer: window, key and mouse encoding
crates/poocha-ui/            the egui UI: tab bar, overlays, dialogs, IME preedit
crates/poocha-config/        the config file layer (basic M2 config)
crates/poocha/               the binary: windows, tabs, splits, panes, threads, crash hook
shell-integration/           the bash, zsh, and PowerShell integration scripts
benchmarks/                  protocol, scripts, and benchmark results
terminfo/                    the poocha terminfo source
.github/workflows/ci.yml     CI for Linux, macOS, and Windows
documents/                   PRD.md, analyses, M1 notes, M2 spikes, M3 notes
.gitignore                   standard Rust/Cargo ignores, plus cargo mutants output
```

## Current state

- M0 setup is done except task 7. The macOS and Windows benchmark
  runs, all latency videos, and the performance targets are still
  owner work.
- M2 is done on Linux. The binary opens a window, runs the shell, and
  renders text. The Windows build compiles
  (`cargo check --target x86_64-pc-windows-msvc`). macOS and Windows
  manual runs are still open.
- M3-A (windowing) is done on Linux: one process owns many OS
  windows, each window has tabs, and each tab has splits. The default
  keybindings, the design decisions, and the follow-ups are in
  `documents/m3-notes.md`. macOS and Windows manual runs of the new
  windowing are still open.
- M3-B (shell integration and command blocks) is done on Linux. The
  shell-integration scripts live in `shell-integration/`. The new
  config key is `shell-integration = on|off` (default on). The
  keybindings, the design decisions, and the follow-ups are in the
  M3-B section of `documents/m3-notes.md`.
- The M2 crates: `poocha-config`, `poocha-pty`, `poocha-font`,
  `poocha-render`, `poocha-window`, `poocha-ui`, and the binary
  `poocha`. poocha-core got mouse modes (1000/1002/1003, SGR 1006)
  and OSC 52.
- M2 decisions: zeno is the rasterizer (spike passed). The owner
  decided to keep render-to-texture. egui cannot use the poocha font
  layer; it draws UI text with its own font stack. Details are in
  `documents/m2-spikes.md`.
- Known deviation: M2 renders on the main thread, not on a render
  thread per window as the PRD sync model says. See
  `documents/m2-spikes.md` for the follow-up.
- The Rust toolchain is installed on this machine (rustup, channel
  stable, with clippy and rustfmt). `rust-toolchain.toml` pins it. If
  `cargo` is not on PATH, run `source ~/.cargo/env` first.
- The M1 terminal core is implemented in `crates/poocha-core`. It has
  a VT parser, grid, scrollback, modes, command-block tracking,
  protocol handlers, and a terminfo entry. The library has no I/O and
  no threads.
- The local checks pass: the full workspace test suite, clippy, and
  rustfmt. The terminfo entry is installed locally
  (`tic -x terminfo/poocha`).
- CI runs on GitHub Actions. Run `gh run list --branch dev` to see the
  CI result.
- The benchmark: the Linux runs are done. The numbers are in
  `benchmarks/results.md`. The owner purged the benchmark packages
  from this machine after the runs.
- The competitor analysis is done: `documents/competitor-analysis.md`.
- Git: the repo has two branches, `main` and `dev`. All work is on
  `dev`. The current checkout is `dev`.

## Build and test commands

Standard Cargo commands work now:

- `cargo build --workspace` — compile
- `cargo test --workspace` — run tests
- `cargo clippy --all-targets -- -D warnings` — lint
- `cargo fmt --all -- --check` — check format
- `cargo run` — run the terminal window
- `cargo check --workspace --target x86_64-pc-windows-msvc` — check the
  Windows build locally
- `cargo run --release -p poocha-core --example parser_throughput` —
  run the M1 throughput benchmark
- `POOCHA_VTTEST=/path/to/vttest cargo test -p poocha-core --test vttest` —
  run the vttest harness

CI runs these steps on all three platforms: fmt check, clippy with
`-D warnings`, workspace build, and workspace tests. CI installs
vttest and ncurses on Linux and macOS.

## Code style guidelines

Follow standard Rust defaults: rustfmt formatting, idiomatic naming
(`snake_case` functions/modules, `CamelCase` types), and clippy-clean
code. Write code comments in Simplified Technical English (see
"Communication rules"). Keep `poocha-core` free of I/O and threads.

## Testing instructions

The M1 test suite has 70 tests. It covers the parser, grid,
scrollback, modes, command blocks, protocol handlers, terminfo,
deterministic random input, and one vttest screen. The M3-B work added
two core integration suites: `tests/viewport.rs` (the snapshot window
and the view offset) and `tests/click_mode.rs` (OSC 133 `cl=line` and
the click-to-move helpers).

The binary and poocha-ui have unit tests for the M3-A windowing: the
split tree, the tab strip, the tab bar geometry, and the keybinding
matcher. The binary has more in-src unit tests for the M3-B work: the
sticky header, the block menu actions, and the shell-injection
rewrites.

The binary also has PTY-level shell-injection tests in
`crates/poocha/src/shell_integration.rs` (Unix only). A real bash or
zsh runs the injected scripts, and a terminal core parses the output.
Each test skips when the shell is missing, so a pass does not prove
that it ran. CI has both shells on macOS, and bash on Linux.

The core library has no I/O and no threads. Test code can use I/O.
The vttest harness uses a Unix-only PTY through the audited `nix`
development dependency. Windows runs the portable tests only.

Two tests pass with no check when a tool is missing. A pass does not
prove that they ran:

- `tests/vttest.rs` runs on Unix only. It needs vttest at
  `$POOCHA_VTTEST` or on `PATH`. CI sets `POOCHA_VTTEST` on Linux and
  macOS, so the CI step fails if vttest is missing.
- `tests/terminfo.rs` needs `tic` and `infocmp`.

The app compatibility list moves to M2: vim, neovim, tmux, htop, less,
fzf, and ssh.

The `.gitignore` covers `cargo mutants` output, so mutation testing
may be added later. It is not set up yet.

## Security considerations

- The library has no runtime dependencies. The vttest test uses `nix`
  as a Unix-only development dependency. Its license and transitive
  licenses are MIT or Apache-2.0.
- Commit `Cargo.lock`, because this is a binary crate.
- Audit new dependencies before you add them.
- Never commit credentials.
- Design rule from the PRD: poocha never sends untrusted text back to
  the shell in a reply sequence. Example: a program sets the window
  title to text that contains a command. If poocha reports the title
  back, the shell can run that command.
- Follow the license rules in "Reference projects" for all reused
  code.

## Reference projects

The parent directory `Poocha Terminal/` holds two terminal emulators
next to this repo:

- `../ghostty` — Ghostty (Zig, **MIT**)
- `../kitty` — Kitty (C/Python/Go, **GPL-3.0**)

They are reference material and not part of this repo. Do not edit
them. You can read them for design ideas.

- Do not copy code from `../kitty` into poocha. poocha is MIT OR
  Apache-2.0, and Kitty is GPL-3.0.
- You can reuse Ghostty code under MIT, with attribution. Keep the MIT
  copyright notice and attribution in each ported file.

## Notes for agents

All M0 technical decisions are made. See the PRD section "Technical
decisions".

Many PRD items say "defined at design time". These are still open.
**Ask the user before you choose one of them.**

Other open items: the performance target numbers (after the M0
benchmark) and render-to-texture (M2). The owner decided the copyright
holder name for the license files: `anuanas3252`.

Keep this file consistent with `CLAUDE.md`.
