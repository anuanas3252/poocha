# M1 terminal core — design

Date: 2026-12-09. Status: draft, waits for owner approval.
Source of truth: `documents/PRD.md` ("Build order" row M1, "VT parser
and terminal state", "Sync vs. async", features 4, 6, 18, 22, 56, 57,
59).

## Intent and why

M1 builds the terminal core in `poocha-core`, with no UI. It has the VT
parser, the grid, scrollback, modes, features 4 (true color, OSC 8), 6
(synchronized rendering), 18 (Kitty keyboard flags), 22 (the protocol
baseline), the poocha terminfo entry, and the command-block spike.

The why:

- Every later feature needs the core (PRD "Build order").
- The grid must support command blocks from day one. Collapse, sticky
  header, reflow, scrollback, and search all depend on it in M3. The
  PRD says: without this, M3 could need a rewrite of the core. A spike
  in M1 checks the grid design.
- Tests run on program output, with no window and no PTY crate (PRD).
  The core crate has no I/O and no threads (PRD "Sync vs. async").

## Goals

1. A Rust port of Ghostty's parser design (table-driven state machine),
   with MIT attribution.
2. A block-ready grid: rows carry block identity. Collapse hides rows.
   Reflow keeps block boundaries.
3. Scrollback with configurable size (feature 4).
4. Modes: the DEC modes the baseline needs, and the Kitty keyboard
   flags stack (feature 18).
5. Feature 4 (true color, OSC 8), feature 6 (synchronized rendering),
   feature 18, and feature 22 (the protocol baseline).
6. The `terminfo/poocha` entry.
7. Tests: unit tests per sequence, fuzz tests, and `vttest` headless
   (owner decision, 2026-12-08). The app list moves to M2.
8. The command-block spike, with recorded exit criteria.

## Non-goals

- No UI, no renderer, no GPU. That is M2.
- No PTY crate. `poocha-pty` comes in its own milestone. The vttest
  harness uses a dev-only PTY dependency. This does not break the rule
  "the core crate has no I/O", because the harness is test code.
- No app-list tests (vim, tmux, and the rest). Owner decision,
  2026-12-08: they move to M2.
- No SIMD. The fast path is scalar code first. SIMD comes only after a
  benchmark shows the need (PRD).
- No Sixel and no Kitty graphics. They are release 2 candidates. The
  parser keeps the APC and DCS hooks for them.
- No real command blocks UI. M1 has the grid design and the spike.
  Shell integration and the block features come in M3.

## Anti-goals

M1 fails even if it technically works, when:

- Code is copied from Kitty (GPL-3.0). The Kitty keyboard protocol uses
  its public documentation only (`../kitty/docs/keyboard-protocol.rst`)
  plus the already-MIT Ghostty implementation as a reference.
- `poocha-core` gains I/O or threads.
- The parser moves away from the vt100.net state model without a
  reason. That model is the conformance reference.
- The block design is skipped. It must land in M1, not M3.
- Reply sequences echo program-supplied text back to the shell (PRD
  "Security"). Replies are built from known data only.

## Constraints

- All comments and documents use Simplified Technical English.
- Ported files keep Ghostty's MIT copyright notice: "Copyright (c) 2024
  Mitchell Hashimoto, Ghostty contributors" (PRD "Notes and risks").
- The port is pinned to Ghostty commit
  `9ad3c422222e45b32c5f9ab9f4cd32e0e3694ef7`. Record this in the ported
  files, so later updates have a reference point.
- `poocha-core`: no I/O, no threads (PRD).
- Commit `Cargo.lock`. `cargo fmt --check` and
  `cargo clippy --all-targets -- -D warnings` stay clean. CI stays
  green on three OSes.
- The terminal state ownership model (one mutex per terminal, reader
  thread parses under the mutex, render thread snapshots) is a M2
  wiring concern. M1's core API must allow it: state updates are plain
  method calls, snapshots are cheap copies.

## Approaches

- **A. Parser first, spike mid-milestone (picked).** The parser port
  defines every event the grid consumes. Then the block-ready grid,
  scrollback, and modes. The spike proves collapse, reflow, and
  scrollback before the baseline sequences layer on top. Then the
  baseline, terminfo, tests, and vttest.
- **B. Spike first (rejected).** A throwaway block prototype before the
  parser exists has no real parser events. It proves less, and the
  PRD's spike follows the grid anyway.
- **C. Parallel tracks (dropped).** M1 is one crate. Parallel agents on
  parser and grid would share files and conflict.

## Design

### Part 1: Parser port

Port these Ghostty files, in this shape:

- `Parser.zig` → the state machine: 14 states (ground, escape,
  escape_intermediate, csi_entry, csi_intermediate, csi_param,
  csi_ignore, dcs_entry, dcs_param, dcs_intermediate, dcs_passthrough,
  dcs_ignore, osc_string, sos_pm_apc_string). `next(byte)` returns up to
  three actions.
- `parse_table.zig` → the transition table, built from the vt100.net
  model plus Ghostty's change (csi_param accepts `:` for SGR colon
  params). In Rust, the table is a `const` array built by a `const fn`
  or `build.rs`. The builder picks.
- `UTF8Decoder.zig` → UTF-8 decoding for print actions.
- `osc.zig` → the OSC command parser (number + payload).
- `dcs.zig` and `apc.zig` → the DCS and APC event shims. The hooks stay
  for XTGETTCAP, DECRQSS, and later Sixel and Kitty graphics.

The action enum mirrors Ghostty's union: `print(codepoint)`,
`execute(c0)`, `csi { intermediates, params, separators, final }`,
`esc { intermediates, final }`, `osc(command)`, `dcs_hook`, `dcs_put`,
`dcs_unhook`, `apc_start`, `apc_put`, `apc_end`. Same limits as
Ghostty: at most 24 params and 4 intermediates.

Fast path (PRD): the core's feed function scans plain text in blocks.
It looks for control bytes with scalar code. The parser handles the
rest. Add SIMD only after a benchmark (the reference is
`../ghostty/src/simd/vt.zig`).

Each ported file keeps the MIT notice and a line with the pinned
Ghostty commit.

### Part 2: Grid, scrollback, modes

The grid is rows × cols of cells. A cell holds: the grapheme data, the
style (fg and bg as palette index or 24-bit RGB, bold, italic,
underline, and the other SGR flags), wide-char markers, a hyperlink ID
(OSC 8), and protection bits. Sparse storage per row is allowed
(Ghostty's page does this). The builder picks the layout, inside the
block-ready constraint.

Block identity (the M1 requirement):

- Each row can carry a block ID. A block record holds the metadata that
  features 56 and 57 need: the command text, exit status, start time,
  and run time. The caller injects a clock value with each OSC 133
  marker, so the core stays I/O-free. Start time is the clock value at
  `B`. Run time is the clock value at `D` minus the start time. Exit
  status comes from the argument of `D`.
- OSC 133 makes the boundaries: `A` starts the prompt, `B` starts the
  command, `C` ends output and starts the exit marker, `D` ends the
  block with the exit code.
- Robustness rules (builder calls, 2026-12-09):
  - A new `A` closes any open block. The block then has no exit status
    (the command was interrupted).
  - A `D` without a `C` closes the block and the status is ignored.
  - Markers are honored whenever they arrive. Program output can forge
    them. Every terminal has this property. Accepted risk, recorded.
  - Over SSH without shell integration, no markers arrive. The result
    is a plain terminal with no blocks. This answers the SSH half of
    the PRD's open item for feature 56.
- Collapse: rows of a collapsed block get a hidden flag. The viewport
  skips them. The block record keeps a reference to its command row, so
  the sticky header (feature 59) can read it later.
- Reflow (builder calls, 2026-12-09): a block's row range is derived
  from the block IDs on the rows. It is never stored as a fixed range.
  Reflow rewrites rows and preserves the IDs, so block boundaries
  survive reflow by construction. M1 reflows the active screen only.
  Scrollback rows keep their original wrap and their block IDs. Known
  limitation: scrollback text can mismatch a new width. M3 decides full
  reflow (Ghostty rewrites the whole list, see
  `../ghostty/src/terminal/PageList.zig` resizeCols). On resize, rows
  can move between the grid and scrollback. The IDs travel with the
  rows.
- Alternate screen: a separate screen, like Ghostty's `ScreenSet`.
  Blocks exist only on the primary screen. This answers the
  alternate-screen half of the PRD's open item: no blocks inside
  full-screen programs. Block metadata freezes while the alternate
  screen is active.

Scrollback: a list of rows above the viewport, with a configurable
size limit (feature 4). Rows move from the grid into scrollback when
they scroll off. Block IDs survive the move, so scrollback search and
collapse work later.

Modes: one struct. It holds the DEC private modes, origin mode,
wraparound, insert mode, the SGR state, the charset state, and the
Kitty keyboard flags stack (feature 18: `CSI > u` push, `CSI = u` set,
`CSI < u` pop, `CSI ? u` query). Input handling comes in M2; M1 stores
the flags. Feature 6: the core stores the synchronized-rendering flag
(mode 2026) and exposes it. Updates apply normally in M1. M2's
renderer owns the atomic snapshots when the flag is set (builder call,
2026-12-09).

### Part 3: Sequence handlers (the baseline, feature 22)

- CSI: cursor movement, erase (including `CSI 22 J` for mode 2033),
  insert and delete lines and chars, SGR with true color and colon
  params, scrolling, tab stops, save and restore, mode set and reset
  (1004 focus, 2004 bracketed paste, 2033 visibility, 2048 in-band
  resize, 2026 synchronized rendering), size reports
  (`CSI 14/16/18 t`).
- OSC: 4, 5, 10–19, 104, 105, 110–119 (color query, set, reset),
  OSC 21 (Kitty color protocol), OSC 7 (working directory), OSC 8
  (hyperlinks, feature 4), OSC 9;4 (progress), OSC 22 (pointer shapes;
  stored only in M1), OSC 133 (blocks).
- DCS: XTGETTCAP and DECRQSS replies.
- ESC: charset selection (DEC special graphics), DECSC and DECRC, RIS.
- XTVERSION and DA replies.
- Reply sequences are built from known data only (PRD "Security").

### Part 4: terminfo

`terminfo/poocha` holds the entry for the implemented set. Tests compile
it with `tic` and read it back. The builder writes it from the
implemented capabilities.

### Part 5: Command-block spike

A test binary feeds a scripted session through the core: OSC 133
markers, several commands with output, a collapse, and a resize. It
asserts: blocks are created, collapse hides the right rows, reflow
keeps block boundaries, scrollback keeps block IDs. Exit criteria are
recorded in the spike report. If the spike passes, its checks stay as
regular tests (PRD: the spike checks the grid design).

### Part 6: Tests

- Unit tests: one per baseline sequence, plus parser unit tests ported
  from Ghostty's `Parser.zig` tests where useful.
- Fuzz tests: random bytes into the parser and the terminal state. The
  goal is no panic, no crash. The builder picks the tool
  (`cargo-fuzz` needs nightly; a deterministic random harness in normal
  tests works on stable). The choice is recorded.
- vttest: a dev-only PTY harness (Unix only in M1: `openpty` through a
  dev-dependency). The harness runs vttest, answers its queries from
  known data, feeds the output into the core, and asserts the grid
  after key screens. The vttest bar (builder call, 2026-12-09): every
  screen that covers an implemented baseline feature must pass. Out of
  scope in M1: double-width and double-height lines, national
  replacement charsets, DECFI, and other features outside the baseline.
  Each skipped screen is recorded with its reason. vttest runs on Linux
  and macOS CI. Windows CI runs the cargo tests only. vttest is not
  available there.
- Parser benchmark: measure the fast path on the 50 MB benchmark file
  from M0 (and a sequences-heavy variant). The result informs the SIMD
  decision. The numbers go in the M1 close-out notes.

### Part 7: Repo hygiene

At the end of M1: update `AGENTS.md` and `CLAUDE.md` (crate state, test
commands, M1 status). Keep them consistent.

## Calls made in this design

The owner picked: test scope (unit + fuzz + vttest in M1, app list in
M2), and approach A (parser first). The builder made these calls:

- Parser module structure mirrors Ghostty's files.
- Block metadata struct: command, exit status, start time, run time
  (features 56 and 57). The caller injects the clock value with each
  OSC 133 marker.
- OSC 133 robustness rules (implicit close on a new `A`, `D` without
  `C`, forged markers accepted, no blocks over plain SSH).
- Reflow rules (IDs on rows, active screen only, scrollback keeps its
  wrap, IDs travel with rows on resize).
- Alternate-screen rule: no blocks in full-screen programs (answers the
  PRD open item).
- Feature 6 in M1: flag storage plus exposure; M2 owns atomic
  snapshots.
- The vttest bar: in-scope screens pass, skipped screens recorded.
- Dev-only PTY harness for vttest, Unix only in M1.
- Fuzz tool is the builder's pick, recorded.
- The parser benchmark uses the M0 50 MB file.

## Left to the builder

- Exact Rust type shapes (the action enum, CSI param storage at 24,
  intermediates at 4 — same limits as Ghostty).
- Cell memory layout (dense or sparse per row), inside the block-ready
  constraint.
- How the transition table is built in Rust (`const fn` or `build.rs`).
- The vttest harness specifics, and how CI installs vttest on Linux and
  macOS.
- The fuzz tool and corpus.

## Verification

M1 is done when:

1. `cargo test` is green: one unit test per baseline sequence, plus the
   parser tests.
2. The fuzz harness runs clean for its recorded iteration count.
3. The vttest screens pass on Linux and macOS CI. Windows CI runs the
   cargo tests only.
4. The spike exit criteria are met and recorded.
5. `terminfo/poocha` compiles with `tic`.
6. The parser benchmark numbers are recorded.
7. `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`
   pass. CI is green on three OSes.
8. `AGENTS.md` and `CLAUDE.md` match the M1 state.
