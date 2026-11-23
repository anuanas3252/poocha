# AGENTS.md — poocha

## Communication rules (mandatory)

All agents and Kimi must follow these rules in this project:

- Use ASD-STE100 (Simplified Technical English). Write short sentences. Use
  one instruction per sentence. Use active voice. Use simple words.
- Keep all explanations simple, short, and easy to understand.
- Do not assume. Do not invent information. Do not mix up entities.
- If information is not sufficient, say clearly what is not known. Ask the
  user for clarification. Do not guess.
- Apply these rules to code comments, commit messages, documentation, and
  all replies to the user.

## Project documents

Read these files before you do design or code work:

- `documents/PRD.md` — the product requirements. It holds only decisions
  that the project owner approved.
- `documents/target-system.md` — an analysis of Ghostty and Kitty
  (features, languages, platforms).

Do not add a decision to `PRD.md` until the owner approves it.

## Project overview

`poocha` is a terminal emulator. The PRD is the source of truth. These are
the key points:

- **Mission:** easy for beginners, and advanced for power users. Minimal UI
  look (this does not limit scope), optimal performance, multi-OS.
- **Vision:** attract more people to use the terminal.
- **Design principle:** poocha can change old terminal *UI* conventions. It
  must keep *protocol* conventions (VT/ANSI escape sequences) compatible, so
  existing programs work.
- **New ways to use the terminal:** PRD features 52–64. The main new
  idea is command blocks (features 56 and 57).
- **AI assistant (feature 61):** off by default. It only suggests, and
  the user runs the command. The user picks a cloud provider (own API
  key) or a local model. poocha runs no AI service.
- **Shell integration:** bash, zsh, fish, and PowerShell.
- **Language:** Rust.
- **Platforms:** Linux, macOS, Windows (Windows 10 version 1809 or
  newer).
- **UI:** custom GPU UI. poocha draws everything itself, like Kitty.
  The terminal renderer draws the grid, cursor, selection, and block
  decorations. `egui` (on poocha's wgpu) draws all other UI, including
  the settings GUI, on all three platforms.
- **Rendering:** `wgpu`. Glyphs go in a GPU texture atlas. The terminal
  renders to an off-screen texture first.
- **Text shaping:** `harfrust` (it replaces `rustybuzz`, which is
  archived).
- **Fonts:** `skrifa` plus a rasterizer on all platforms, so text looks
  the same on all OSes. `fontique` finds system and fallback fonts. All
  of this is behind a thin poocha font layer.
- **Windowing:** `winit` 0.30 behind a thin poocha window layer. Native
  macOS menu bar. poocha draws all other menus (no GTK).
- **VT parser and terminal state:** poocha's own parser in Rust (a port
  of Ghostty's design, MIT, with attribution) and its own grid,
  scrollback, and modes in the core crate.
- **Threads (sync model):** no async runtime on the hot path. Each
  terminal has a reader thread (blocking reads) and a writer thread.
  Each window has a render thread. The main thread runs winit. The core
  crate has no I/O and no threads.
- **Crates:** a Cargo workspace with one crate for each thin layer:
  `poocha-core`, `poocha-pty`, `poocha-font`, `poocha-window`,
  `poocha-render`, `poocha-config`, `poocha-ui`, and the binary
  `poocha`. The PRD section "Crate layout" has the dependency rules.
- **PTY:** poocha's own thin PTY layer. Unix: `rustix` or `nix`.
  Windows: ConPTY, a bundled one first (after a license check), then
  the system one.
- **Process model:** one process can own many OS windows. Each new launch
  starts a new process. Window creation goes through one internal
  function.
- **Scope:** all approved features are in v1. There is no v2 plan. The
  PRD section "Build order" sets milestones M0–M7.
- **Platforms in development:** Linux, macOS, and Windows get equal
  priority from the start. CI builds and tests all three.
- **Settings:** a plain text config file and a settings GUI. Syntax:
  `key = value`, one setting on each line, `#` comments on their own
  lines, repeated keys for lists.

## Current state

There is no code yet. The committed files are `README.md`, `.gitignore`,
`AGENTS.md`, `CLAUDE.md`, and `documents/`. There is no `Cargo.toml` and
no `crates/`.

The Rust toolchain is **not installed** on this machine. Install it via
rustup before you run a Cargo command.

## Reference projects

The parent directory `Poocha Terminal/` holds two terminal emulators next to
this repo:

- `../ghostty` — Ghostty (Zig, **MIT**)
- `../kitty` — Kitty (C/Python/Go, **GPL-3.0**)

They are reference material and not part of this repo. Do not edit them.
You can read them for design ideas.

- Do not copy code from `../kitty` into poocha unless the user accepts
  GPL-3.0 for the project.
- You can reuse Ghostty code under MIT, with attribution.

## Build and test commands

Standard Cargo commands apply once the crate is scaffolded:

- `cargo build` — compile
- `cargo run` — run the binary
- `cargo test` — run tests
- `cargo clippy --all-targets` — lint
- `cargo fmt` — format

These commands **will fail** now, because `Cargo.toml` does not exist. The
`.gitignore` covers `cargo mutants` output, so mutation testing may be added
later. It is not set up yet.

## Code style guidelines

No source code exists yet, so there are no project conventions. When
scaffolding starts, follow standard Rust defaults: rustfmt formatting,
idiomatic naming (`snake_case` functions/modules, `CamelCase` types), and
clippy-clean code.

## Testing instructions

No tests exist yet. The PRD sets the tests for the terminal core: unit
tests for each sequence, fuzz tests for the parser, and `vttest`, from
M1. The rest of the test strategy is not decided.

## Security considerations

No code, dependencies, or secrets handling exists yet. Commit `Cargo.lock`,
because this is a binary crate. Audit new dependencies before you add them.
Never commit credentials.

## Notes for agents

All M0 technical decisions are made. See the PRD section "Technical
decisions".

Many PRD items say "defined at design time". These are still open. **Ask
the user before you choose one of them.**

Keep this file consistent with `CLAUDE.md`.
