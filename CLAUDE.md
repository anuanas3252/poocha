# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Communication rules (mandatory)

These rules apply to every response and explanation, from the main session and from all subagents.

1. **Write in ASD-STE100 (Simplified Technical English).**
   - Keep procedural sentences to 20 words or fewer, and descriptive sentences to 25 words or fewer.
   - Put one instruction in each sentence. Write instructions in the imperative ("Run the test.").
   - Use the active voice.
   - Use simple words, and use each word with only one meaning.
   - Keep paragraphs to 6 sentences or fewer.
2. **Be simple and concise.** Give only the necessary information. Use short lists and steps when they make the text clearer.
3. **Do not guess.**
   - Do not make assumptions, hallucinate, confuse entities, or invent information.
   - If you are not sure, or if the information is not sufficient, say clearly what is unknown.
   - Ask the user for clarification. Do not guess.

When you start a subagent, include these rules in its prompt.

## Project documents

Read these files before you do design or code work:

- `documents/PRD.md`: the product requirements. It holds only decisions that the project owner approved.
- `documents/target-system.md`: an analysis of Ghostty and Kitty (features, languages, platforms).

Do not add a decision to `PRD.md` until the owner approves it.

## Product summary

poocha is a terminal emulator. The PRD is the source of truth. These are the key points:

- **Mission:** easy for beginners, and advanced for power users. Minimal UI look and a minimal first release, optimal performance with measurable targets, multi-OS.
- **Vision:** attract more people to use the terminal.
- **Release 1 user:** the beginner (a student or a developer who is new to the terminal). poocha must not block power users.
- **License:** MIT OR Apache-2.0. The license files are in the repo: `LICENSE-MIT` and `LICENSE-APACHE`.
- **Design principle:** poocha can change old terminal *UI* conventions. It must keep *protocol* conventions (VT/ANSI escape sequences) compatible, so existing programs work.
- **New ways to use the terminal:** PRD features 52–64. The main new idea is command blocks (features 56 and 57).
- **AI assistant (feature 61):** off by default. It only suggests, and the user runs the command. The user picks a cloud provider (own API key) or a local model. poocha runs no AI service. It is a release 2 candidate.
- **Shell integration:** bash, zsh, fish, and PowerShell. Release 1 has zsh, bash, and PowerShell. fish is a release 2 candidate.
- **Language:** Rust.
- **Platforms:** Linux, macOS, Windows (Windows 10 version 1809 or newer).
- **UI:** custom GPU UI. poocha draws everything itself, like Kitty. The terminal renderer draws the grid, cursor, selection, and block decorations. `egui` (on poocha's wgpu) draws all other UI, including the settings GUI, on all three platforms.
- **Rendering:** `wgpu`. Glyphs go in a GPU texture atlas. Render-to-texture: decided in M2 (2026-12-10). poocha keeps it. The renderer draws the grid into an off-screen texture and blits it to the surface.
- **Text shaping:** `harfrust` (it replaces `rustybuzz`, which is archived).
- **Fonts:** `skrifa` plus a rasterizer on all platforms, so text looks the same on all OSes. `fontique` finds system and fallback fonts. All of this is behind a thin poocha font layer.
- **Windowing:** `winit` 0.30 behind a thin poocha window layer. Native macOS menu bar. poocha draws all other menus (no GTK).
- **VT parser and terminal state:** poocha's own parser in Rust (a port of Ghostty's design, MIT, with attribution) and its own grid, scrollback, and modes in the core crate. M1 tests cover parser cases, deterministic random input, `vttest`, and command blocks. The app test list is M2 work. Write the plain-text fast path as scalar code first. Add SIMD only after a benchmark.
- **Threads (sync model):** no async runtime on the hot path. Each terminal has a reader thread (blocking reads) and a writer thread. Each window has a render thread. The main thread runs winit. The core crate has no I/O and no threads.
- **Terminal state ownership (Ghostty model):** each terminal state has one mutex. The reader thread parses while it holds the mutex. The render thread holds it only to copy a snapshot, then draws without it.
- **Crates:** a Cargo workspace with one crate for each thin layer: `poocha-core`, `poocha-pty`, `poocha-font`, `poocha-window`, `poocha-render`, `poocha-config`, `poocha-ui`, and the binary `poocha`, all under `crates/`. Create each crate when its milestone starts. All crates exist now.
  - Dependency rules: `poocha-core`, `poocha-pty`, `poocha-font`, `poocha-window`, and `poocha-config` use no other poocha crate. `poocha-render` uses `poocha-core` and `poocha-font`. `poocha-ui` uses `poocha-config`. Only the binary uses all crates. No crate uses the binary.
  - Not crates: `shell-integration/` (scripts for each shell) and `terminfo/` (the poocha terminfo source).
  - The AI code goes in `poocha-ai`, behind a Cargo feature, so a build can remove it.
- **PTY:** poocha's own thin PTY layer. Unix: `rustix` or `nix`. Windows: ConPTY. Build the system ConPTY path first. Bundle ConPTY only after a license check.
- **Process model:** one process can own many OS windows. Each new launch starts a new process. Window creation goes through one internal function.
- **Scope:** release 1 is public after M3. Later features come in groups, based on user feedback (PRD section "Releases"). The PRD section "Build order" sets milestones M0–M3. Features 10, 34, 37, 39, and 44 are rejected.
- **Current milestone:** M2 is done on Linux. M3-A (windowing) and M3-B (shell integration and command blocks) are done on Linux: one process owns many OS windows, each window has tabs, each tab has splits. The keybindings, design decisions, and follow-ups are in `documents/m3-notes.md`. macOS and Windows manual runs are still open. Next in M3: settings GUI, installers.
- **Security rule:** never send untrusted text back to the shell in a reply sequence. Example: do not report a window title that a program set.
- **Platforms in development:** Linux, macOS, and Windows get equal priority from the start. CI builds and tests all three.
- **Settings:** a plain text config file and a settings GUI. Syntax: `key = value`, one setting on each line, `#` comments on their own lines, repeated keys for lists.

## Core architecture (`poocha-core`)

- **Data flow:** the host calls `Terminal::feed(bytes, time_ms)`. `Parser::feed` turns the bytes into `Action` values. `Terminal::handle_action` applies each action to the terminal state.
- **Parser:** a table-driven state machine (`parser/table.rs`), ported from Ghostty. `osc.rs`, `dcs.rs`, and `apc.rs` decode the string sequences.
- **Handlers:** `terminal/handlers.rs` continues `impl Terminal`. It has the CSI, ESC, SGR, mode, color, and DCS handling. Most new sequence work goes there.
- **Output:** `feed` returns `Vec<TerminalEvent>`. The host must write `Reply` bytes back to the PTY. `Damage` means that the screen changed. The other events go to the UI.
- **Time:** the caller gives `time_ms`. The core reads no clock. Block start and run times come from this value.
- **Screens:** `Screens` holds the primary and alternate grids. Only primary rows that scroll off go to `Scrollback`.
- **Command blocks:** OSC 133 `A`, `B`, `C`, and `D` drive `BlockTracker` (`terminal/block.rs`). Each `Row` has a `block_id`, which stays through resize and scrollback. The alternate screen makes no blocks.
- **Snapshot:** `Terminal::snapshot()` gives the copy for the render thread. It hides the rows of collapsed blocks, except the command row.
- **Ported files:** `parser/mod.rs`, `parser/table.rs`, and `parser/utf8.rs` come from Ghostty. Each has the MIT header and the Ghostty commit. Keep the header when you change these files.

## Open decisions

All M0 technical decisions are made. See the PRD section "Technical decisions".

Many PRD items say "defined at design time". These are still open. **Ask the user before you choose one of them.**

Other open items: the performance target numbers (after the M0 benchmark). The owner decided the copyright holder name for the license files: `anuanas3252`.

## Current state

M0 setup is done except task 7. M2 is done on Linux. M3-A (windowing) and M3-B (shell integration and command blocks) are done on Linux:

- The Rust toolchain is installed on this machine (rustup, channel stable, with clippy and rustfmt). `rust-toolchain.toml` pins it. If `cargo` is not on PATH, run `source ~/.cargo/env` first.
- All crates exist: `poocha-core`, `poocha-pty`, `poocha-font`, `poocha-render`, `poocha-window`, `poocha-ui`, `poocha-config`, and the binary `poocha`.
- `crates/poocha-core` has the parser, grid, scrollback, modes, mouse modes (1000/1002/1003, SGR 1006), OSC 52, command-block tracking, protocol handlers, terminfo, tests, and throughput example. The library has no I/O and no threads.
- The M2 layers: `poocha-pty` (nix on Unix, ConPTY on Windows), `poocha-font` (skrifa + harfrust + zeno, embedded JetBrains Mono Nerd Font), `poocha-render` (wgpu, glyph atlas, off-screen pass), `poocha-window` (winit, key and mouse encoding), `poocha-ui` (egui overlays), `poocha-config` (basic config, live reload), and the binary (threads, clipboard, crash hook).
- The M3-A windowing: the binary has `layout.rs` (split tree, pure and tested), `tabs.rs` (tab strip, pure and tested), `pane.rs` (one terminal + PTY + threads per pane, OSC 7 working directory), and `app.rs` (multi-window event loop, tabs, splits, keybindings). `poocha-ui` has `tabbar.rs` (28-point tab bar, tested pure geometry). `poocha-render` shares one font library and one atlas per window (`FrameBuilder` is `!Send`). See `documents/m3-notes.md`.
- The M3-B work: the shell-integration scripts live in `shell-integration/` (bash, zsh, PowerShell). The config key `shell-integration = on|off` turns the injection on or off (default on). The block UI has scrolling keybindings, prompt jumps, collapse, a block menu, and the sticky command header (`sticky_block` in `app.rs`, `Terminal::block_command_row`, `FrameBuilder::build_row`). See the M3-B section of `documents/m3-notes.md`.
- M2 decisions: zeno is the rasterizer. The owner decided to keep render-to-texture. egui cannot use the poocha font layer; it draws UI text with its own font stack. Details are in `documents/m2-spikes.md`.
- Known deviation: M2 renders on the main thread, not on a render thread per window as the PRD sync model says. See `documents/m2-spikes.md` for the follow-up.
- The local checks pass: the full workspace test suite, clippy, and rustfmt. The Windows build compiles (`cargo check --target x86_64-pc-windows-msvc`). macOS and Windows manual runs are open owner work.
- CI runs on GitHub Actions (`.github/workflows/ci.yml`). Run `gh run list --branch dev` to see the CI result.
- The benchmark: the Linux runs are done. The numbers are in `benchmarks/results.md`. The owner purged the benchmark packages from this machine after the runs.
- The competitor analysis is done: `documents/competitor-analysis.md`.
- Open owner work for M0: the macOS and Windows benchmark runs, all latency videos, and the performance targets in the PRD.
- Git: the repo has two branches, `main` and `dev`. All work is on `dev`. The current checkout is `dev`.

## Reference projects

The parent directory `Poocha Terminal/` holds two terminal emulators next to this repo:

- `../ghostty`: Ghostty (Zig, **MIT**)
- `../kitty`: Kitty (C/Python/Go, **GPL-3.0**)

They are reference material and not part of this repo. Do not edit them. You can read them for design ideas.

- Do not copy code from `../kitty` into poocha. poocha is MIT OR Apache-2.0, and Kitty is GPL-3.0.
- You can reuse Ghostty code under MIT. Keep the MIT copyright notice and attribution in each ported file.

## Commands

```sh
cargo build --workspace
cargo test --workspace
cargo test <name_substring>          # run matching tests
cargo test -- --exact path::to::test # run a single test exactly
cargo test -p poocha-core            # test one crate
cargo test -p poocha-core --test command_blocks  # run one integration test file
cargo clippy --all-targets -- -D warnings
cargo fmt --all -- --check
cargo run                            # run the terminal window
cargo check --workspace --target x86_64-pc-windows-msvc  # check the Windows build
cargo run --release -p poocha-core --example parser_throughput
POOCHA_VTTEST=/path/to/vttest cargo test -p poocha-core --test vttest
```

Some tests pass with no check when a tool is missing. A pass does not prove that they ran:

- `tests/vttest.rs` runs on Unix only. It needs vttest at `$POOCHA_VTTEST` or on `PATH`. CI sets `POOCHA_VTTEST` on Linux and macOS, so the CI step fails if vttest is missing.
- `tests/terminfo.rs` needs `tic` and `infocmp`.
- The PTY-level shell-injection tests in `crates/poocha/src/shell_integration.rs` (Unix only) skip when bash or zsh is missing. CI has both shells on macOS, and bash on Linux.

The `.gitignore` covers `cargo mutants` output, so mutation testing may be added later. It is not set up yet.

## Other notes

- `AGENTS.md` holds the same project information for other agents. Keep the two files consistent.
- Commit `Cargo.lock`, because this will be a binary crate.
