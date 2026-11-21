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

## Current state

`poocha` is an empty Rust project. The only committed files are a one-line `README.md` and Cargo's generated `.gitignore`. There is no `Cargo.toml`, no `src/`, and no code yet, so there is no architecture to describe. Update this file once the crate is scaffolded.

The Rust toolchain is **not installed** on this machine (no `cargo`/`rustc` on PATH, no `~/.rustup`). Install it via rustup before running any Cargo command.

## Intended direction (unconfirmed)

The parent directory is `Poocha Terminal/`, and it holds full clones of two terminal emulators next to this repo:

- `../ghostty`: Ghostty (Zig, **MIT**)
- `../kitty`: kitty (C/Python/Go, **GPL-3.0**)

Together they suggest poocha is meant to be a terminal emulator and that these clones are reference material. They are not part of this repo, so don't edit them. Reading them for design ideas is fine. Don't copy code from `../kitty` into poocha unless the user accepts GPL-3.0 for the project. Ghostty code can be reused under MIT with attribution.

Nothing in the repo settles the major choices yet: windowing/GPU stack, renderer, PTY handling, VT parser, sync vs. async, or crate layout. **Ask the user before committing to any of them.**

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

The `.gitignore` covers `cargo mutants` output, so mutation testing may be added later. It isn't set up yet.

## Other notes

- There is also an untracked `AGENTS.md` describing the same empty state. Keep the two files consistent, or merge them, once the project takes shape.
- Commit `Cargo.lock`, since this will be a binary crate.
