# M0 setup — design

Date: 2026-12-06. Status: draft, waits for owner approval.
Source of truth: `documents/PRD.md`, section "Build order", row M0.

## Intent and why

M0 starts the poocha codebase. After M0 we can build and test on Linux,
macOS, and Windows. We also have benchmark numbers for other terminals
and a short competitor analysis.

The PRD needs this before later work:

- The owner sets poocha's performance targets only after the benchmark
  numbers exist (PRD "Performance targets").
- The competitor analysis comes before all command-block work (PRD
  "Build order").
- Linux, macOS, and Windows have equal priority from M0. CI must test
  all three in every milestone (PRD "Build order", platform rule).

## Goals

1. Install the Rust toolchain on the development machine (Linux).
2. Create the Cargo workspace with one skeleton crate, `poocha-core`.
3. CI that builds and tests all three platforms on each push.
4. License files: MIT OR Apache-2.0, copyright holder `anuanas3252`.
5. Benchmark of other terminals on three OSes. Method: hybrid (scripts
   for five metrics, phone video for latency). The owner runs the macOS
   and Windows parts.
6. `documents/competitor-analysis.md`: a short analysis of Warp and
   Windows Terminal. It answers one question: what does poocha give a
   beginner that these terminals do not?

## Non-goals

- No terminal features. No parser code. That is M1.
- No other crates. `poocha-pty`, `poocha-font`, and the rest come with
  their milestones (PRD "Crate layout", creation order).
- No performance targets set by the builder. The owner sets them after
  the benchmark.
- No packaging, installers, or signing.
- No fuzz tests. They come with the parser in M1.

## Anti-goals

M0 fails even if it technically works, when:

- CI does not run on all three OSes.
- The benchmark uses different methods for different terminals. Then
  the numbers are not comparable.
- Code or text is copied from Kitty (GPL-3.0). Reading Kitty is fine.
- The license files use a different copyright name than `anuanas3252`.

## Constraints

- Only this Linux machine is reachable by the builder. The owner runs
  the benchmark scripts on macOS and Windows.
- All documents and code comments use Simplified Technical English
  (AGENTS.md "Communication rules").
- Ghostty code is MIT and can be reused with attribution. Kitty code is
  GPL-3.0 and cannot be copied (AGENTS.md "Reference projects").
- Commit `Cargo.lock` (AGENTS.md "Security considerations").
- `AGENTS.md` and `CLAUDE.md` must stay consistent. Update both when
  the repo layout changes.

## Approaches

**CI host.** Picked: GitHub Actions. The repo is on GitHub. Actions has
free runners for Linux, macOS, and Windows. Other CI systems add an
account and give nothing more.

**Benchmark automation.** Three options were on the table:

- All manual: a written protocol only. Cheap to build, hard to repeat.
- Hybrid (picked): scripts for startup, idle CPU, memory, throughput,
  and binary size. A phone slow-motion video for key-to-screen latency.
- Fully automated: software key injection and screen capture for
  latency too. Fragile on all three OSes (permissions, capture delay).
  It would take a large part of M0.

**Workspace content.** Picked: one skeleton crate. The alternative, all
eight crates now, goes against the PRD creation order: create each
crate when its milestone starts.

**Throughput method.** Picked: `time cat bigfile` inside each terminal.
The PTY buffer couples `cat`'s runtime to the terminal's drain speed,
so the number reflects the terminal. The alternative, screen capture to
detect a completion marker, is fragile.

**Latency method.** Picked: phone slow-motion video (240 fps). It works
on all three OSes with no software. Resolution is about 4 ms, good
enough for a target.

## Design

### Part 1: Rust toolchain

- Install rustup on this machine. Install the stable toolchain.
- Add `rust-toolchain.toml` at the repo root: channel `stable`,
  components `clippy` and `rustfmt`. Local runs and CI then use the
  same toolchain.
- Verify: `cargo --version` and `rustc --version` work.

### Part 2: Cargo workspace

- Root `Cargo.toml`: `[workspace]`, resolver `2`, one member
  `crates/poocha-core`. `[workspace.package]` sets
  `license = "MIT OR Apache-2.0"` and edition 2024.
- `crates/poocha-core/`: a skeleton `lib.rs` with crate docs, one small
  function, and one unit test. CI then has something real to build and
  test. The PRD says the core has no I/O and no threads. The skeleton
  follows this from the first line.
- Commit `Cargo.lock`.

### Part 3: CI

- One workflow file: `.github/workflows/ci.yml`.
- Runs on: push to any branch, and pull requests to `main`.
- Matrix: `ubuntu-latest`, `macos-latest`, `windows-latest`.
- Steps on each OS: `cargo fmt --all -- --check`,
  `cargo clippy --all-targets -- -D warnings`, `cargo build --workspace`,
  `cargo test --workspace`.
- Done when a push to `dev` is green on all three OSes.

### Part 4: License files

- `LICENSE-MIT`: the standard MIT text. Line:
  `Copyright (c) 2026 anuanas3252`.
- `LICENSE-APACHE`: the standard Apache-2.0 text.
- README gets a short License section: dual MIT OR Apache-2.0.

### Part 5: Benchmark

Layout:

```
benchmarks/
  README.md              the protocol: environment rules, how to run
  results.md             the results table
  latency-protocol.md    the phone video method
  unix/                  bash scripts, run on Linux and macOS
    startup.sh  idle-cpu.sh  memory.sh  throughput.sh  binary-size.sh
  windows/               PowerShell scripts, run on Windows
    startup.ps1 idle-cpu.ps1 memory.ps1 throughput.ps1 binary-size.ps1
```

Terminals per OS (from the PRD): Linux and macOS: Ghostty, Kitty,
Alacritty. Windows: Alacritty, Windows Terminal.

Environment rules (in `benchmarks/README.md`): same machine for all
terminals on one OS. Power connected. Default terminal config. Same
window size. The OS default shell. Close other apps. Record the version
of each terminal in `results.md`.

Methods:

- Startup: the script launches the terminal with a shell command that
  writes a timestamp file. The script polls for the file. Startup time
  is launch to file-found. 10 runs, median.
- Idle CPU: launch, wait 60 s, then sample the process CPU for 60 s.
  Report the average.
- Memory per tab: RSS with one tab, then with ten tabs. Per-tab value
  is the delta divided by nine. Alacritty has no tabs. For terminals
  without tabs, use windows. The protocol says which one each terminal
  used.
- Throughput: generate one fixed large file (size and content recorded
  in the protocol, identical for all terminals). Run
  `time cat bigfile` inside each terminal. 3 runs, median (owner
  decision, 2026-12-08; was 10).
- Binary size: installed size on disk, per OS.
- Latency: phone slow-motion video at 240 fps. Film the keyboard and
  the screen. Press one key in a shell. Count frames from key press to
  the glyph on screen. 20 samples, median. Full steps in
  `latency-protocol.md`.

Execution split: the builder runs the Linux part on this machine. The
builder has no sudo here. So the builder prepares one apt command with
the three packages (Ghostty, Kitty, Alacritty), and the owner runs it
with sudo. After the Linux runs, the owner removes and purges the
packages again. The protocol has the exact purge commands, so the
machine stays clean. The owner runs the macOS and Windows parts and all
latency videos. The owner's phone films 240 fps or more, so the latency
method works as designed. All numbers go into `benchmarks/results.md`.

After the numbers from all three OSes exist, the owner sets poocha's
performance targets in the PRD section "Performance targets". This is
an owner action, not a builder action. M0 stays open until the macOS
and Windows numbers exist (owner decision, 2026-12-06).

### Part 6: Competitor analysis

- File: `documents/competitor-analysis.md`. Short, per the PRD.
- Subjects: Warp and Windows Terminal.
- Sources: official sites and docs, public reviews. Cite each source
  with a URL.
- Structure: what each terminal gives a beginner; where each one fails
  beginners; then the answer to the PRD question: what does poocha give
  a beginner that these terminals do not?
- The owner approves the document. The answer feeds later design work
  (command blocks, first-run guide).

### Part 7: Repo hygiene

- Update `AGENTS.md` and `CLAUDE.md`: the repo now has code, CI, and
  `benchmarks/`. The build commands now work. Keep both files
  consistent.

## Calls made in this design

The owner picked: hybrid benchmark method, all three benchmark
platforms, copyright holder `anuanas3252`, targets set only after
numbers from all three OSes exist, and apt install plus purge after the
Linux runs. The builder made these calls:

- GitHub Actions as the CI host.
- One skeleton crate in M0, not eight.
- `rust-toolchain.toml` pins channel `stable`.
- Edition 2024 for the workspace.
- Benchmark directory layout, and the method for each metric
  (timestamp file for startup, `time cat` for throughput, tab-or-window
  rule for memory, 240 fps phone video for latency).
- Competitor analysis lives in `documents/competitor-analysis.md`.

## Left to the builder

- Exact CI action versions and the caching action.
- Script internals: polling intervals, sleeps, and exact commands per
  OS, as long as the methods above hold.
- The exact content of the throughput test file. It must be identical
  for all terminals and recorded in the protocol.
- Which package versions of Ghostty, Kitty, and Alacritty get
  installed. Record them in `results.md`.
- How tabs or windows are opened per terminal (CLI or by hand). Record
  it in the protocol.

## Verification

M0 is done when:

1. `cargo build`, `cargo test`, `cargo clippy --all-targets`, and
   `cargo fmt --check` pass on this machine and in CI on all three
   OSes.
2. Both license files exist with the correct copyright name.
3. The benchmark scripts run on Linux. `benchmarks/results.md` has the
   numbers from all three OSes. The benchmark packages are purged from
   the Linux machine after the runs.
4. `documents/competitor-analysis.md` is written and the owner approved
   it.
5. The owner set the performance targets in the PRD.
6. `AGENTS.md` and `CLAUDE.md` are updated and consistent.
