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

- **Mission:** easy for beginners, and advanced for power users. Minimal UI look (this does not limit scope), optimal performance, multi-OS.
- **Vision:** attract more people to use the terminal.
- **Design principle:** poocha can change old terminal *UI* conventions. It must keep *protocol* conventions (VT/ANSI escape sequences) compatible, so existing programs work.
- **New ways to use the terminal:** PRD features 52–64. The main new idea is command blocks (features 56 and 57).
- **AI assistant (feature 61):** off by default. It only suggests, and the user runs the command. The user picks a cloud provider (own API key) or a local model. poocha runs no AI service.
- **Shell integration:** bash, zsh, fish, and PowerShell.
- **Language:** Rust.
- **Platforms:** Linux, macOS, Windows (Windows 10 version 1809 or newer).
- **UI:** custom GPU UI. poocha draws everything itself, like Kitty. The terminal renderer draws the grid, cursor, selection, and block decorations. `egui` (on poocha's wgpu) draws all other UI, including the settings GUI, on all three platforms.
- **Rendering:** `wgpu`. Glyphs go in a GPU texture atlas. The terminal renders to an off-screen texture first.
- **Text shaping:** `harfrust` (it replaces `rustybuzz`, which is archived).
- **Fonts:** `skrifa` plus a rasterizer on all platforms, so text looks the same on all OSes. `fontique` finds system and fallback fonts. All of this is behind a thin poocha font layer.
- **Windowing:** `winit` 0.30 behind a thin poocha window layer. Native macOS menu bar. poocha draws all other menus (no GTK).
- **VT parser and terminal state:** poocha's own parser in Rust (a port of Ghostty's design, MIT, with attribution) and its own grid, scrollback, and modes in the core crate. Tests from M1: unit tests, fuzz tests, `vttest`.
- **Threads (sync model):** no async runtime on the hot path. Each terminal has a reader thread (blocking reads) and a writer thread. Each window has a render thread. The main thread runs winit. The core crate has no I/O and no threads.
- **Crates:** a Cargo workspace with one crate for each thin layer: `poocha-core`, `poocha-pty`, `poocha-font`, `poocha-window`, `poocha-render`, `poocha-config`, `poocha-ui`, and the binary `poocha`. The PRD section "Crate layout" has the dependency rules.
- **PTY:** poocha's own thin PTY layer. Unix: `rustix` or `nix`. Windows: ConPTY, a bundled one first (after a license check), then the system one.
- **Process model:** one process can own many OS windows. Each new launch starts a new process. Window creation goes through one internal function.
- **Scope:** all approved features are in v1. There is no v2 plan. The PRD section "Build order" sets milestones M0–M7.
- **Platforms in development:** Linux, macOS, and Windows get equal priority from the start. CI builds and tests all three.
- **Settings:** a plain text config file and a settings GUI. Syntax: `key = value`, one setting on each line, `#` comments on their own lines, repeated keys for lists.

## Open decisions

All M0 technical decisions are made. See the PRD section "Technical decisions".

Many PRD items say "defined at design time". These are still open. **Ask the user before you choose one of them.**

## Current state

There is no code yet. The committed files are `README.md`, `.gitignore`, `AGENTS.md`, `CLAUDE.md`, and `documents/`. There is no `Cargo.toml` and no `crates/`.

The Rust toolchain is **not installed** on this machine (no `cargo`/`rustc` on PATH, no `~/.rustup`). Install it via rustup before you run a Cargo command.

## Reference projects

The parent directory `Poocha Terminal/` holds two terminal emulators next to this repo:

- `../ghostty`: Ghostty (Zig, **MIT**)
- `../kitty`: Kitty (C/Python/Go, **GPL-3.0**)

They are reference material and not part of this repo. Do not edit them. You can read them for design ideas.

- Do not copy code from `../kitty` into poocha unless the user accepts GPL-3.0 for the project.
- You can reuse Ghostty code under MIT, with attribution.

## Commands (once `Cargo.toml` exists)

```sh
cargo build
cargo run
cargo test
cargo test <name_substring>          # run matching tests
cargo test -- --exact path::to::test # run a single test exactly
cargo clippy --all-targets
cargo fmt
```

The `.gitignore` covers `cargo mutants` output, so mutation testing may be added later. It is not set up yet.

## Other notes

- `AGENTS.md` holds the same project information for other agents. Keep the two files consistent.
- Commit `Cargo.lock`, because this will be a binary crate.
