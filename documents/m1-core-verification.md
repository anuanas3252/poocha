# M1 core verification

Date: 2026-12-09.

## Command-block spike

The permanent spike tests are in `crates/poocha-core/tests/command_blocks.rs`.

The tests prove these rules:

- OSC 133 `A` starts a prompt.
- OSC 133 `B` starts command input.
- OSC 133 `C` starts execution and records the start time.
- OSC 133 `D` records the exit status and run time.
- A new `A` closes an interrupted block.
- A `D` without a valid `C` has no status.
- Collapse hides output and keeps the command row visible.
- Resize keeps block IDs on rows.
- Scrollback keeps block IDs.
- The alternate screen creates no blocks.
- Output without markers creates no blocks.

Result: pass. Eight tests pass.

## Deterministic random input

The test is in `crates/poocha-core/tests/random_input.rs`.
It uses 64 fixed seeds. It sends 64 structured random inputs for each seed.
The inputs contain random bytes, CSI, OSC, DCS, UTF-8, and command-block markers.
The test checks for panics and invalid cursor state.

Result: pass.

## vttest

The Unix harness is in `crates/poocha-core/tests/vttest.rs`.
It uses a test-only PTY. It runs the cursor-movement screen.
It answers terminal queries from known terminal state.
It returns to the vttest menu and exits with status 0.

Result on Linux: pass with vttest 2.7 (20251205).

Skipped vttest screens:

- Double-width and double-height lines: release 1 has no text sizing protocol.
- National replacement charsets: release 1 has no NRC support.
- DECFI and other VT220 features: they are outside the M1 baseline.
- Keyboard tests: M2 owns input handling.
- Mouse tests: M2 owns mouse input.

## Parser throughput

The command and numbers are in `benchmarks/results.md`, section "M1 parser and terminal core".
The code uses the scalar fast path only.
