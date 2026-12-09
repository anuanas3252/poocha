# Benchmark results

One table per OS. Fill it per `README.md`.
Per-tab delta = (RSS 10 tabs - RSS 1 tab) / 9.

## Linux

| terminal | version | startup ms | idle CPU % | RSS 1 tab kB | RSS 10 tabs kB | per-tab delta kB | throughput s | binary size kB | latency ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Ghostty | 1.3.0-dev+0000000 (tip channel) | 288 | 0.37 | 205916 | 2044144 | 204248 | 0.945 | 27608 |  |
| Kitty | 0.45.0 | 556 | 0.62 | 205432 | 295940 | 10056 | 0.559 | 84 |  |
| Alacritty | 0.16.1 | 110 | 0.05 | 146300 | 1456916 | 145624 | 0.994 | 8532 |  |
| bigfile sha256 | fff990e29ba6babcf8f4666940e322a3fc5a6ecdf20e98ea0a42854db502c649 |  |  |  |  |  |  |  |  |
| measured by | Kimi agent on the owner's machine |  |  |  |  |  |  |  |  |

Notes:

- Machine: Ubuntu 26.04.1 LTS. Kernel 7.0.0-44-generic. AMD Ryzen 7 7445HS. GNOME Wayland session.
- Power cable: connected. (Owner confirmed 2026-12-08.)
- The protocol needs the same window size for all terminals. The default sizes differed (Ghostty 26x79, Kitty 22x71, Alacritty 33x88). We set 80 columns x 24 rows for all runs. We verified the size with `stty size` inside each terminal.
- Launch prefixes used:
  - Ghostty: `ghostty --window-width=81 --window-height=27 -e`. Ghostty needs 81 and 27 to give an 80x24 grid on this GNOME session.
  - Kitty: `kitty -o remember_window_size=no -o initial_window_width=80c -o initial_window_height=24c`. Kitty runs the first argument as the command.
  - Alacritty: `alacritty -o window.dimensions.columns=80 -o window.dimensions.lines=24 -e`.
- Startup: we quit every instance of the terminal before each run (anti-handoff rule). 10 launches per terminal. The numbers are medians in ms.
- Idle CPU: one tab or window, 60 s settle, then 10 samples 6 s apart. The numbers are averages in percent.
- Memory method per terminal:
  - Ghostty: tabs cannot be scripted. We used 10 windows instead. Each window is one process. RSS 10 is the sum of the 10 process trees. The per-tab delta is a per-window delta.
  - Kitty: 10 tabs. We opened the tabs with kitty remote control (`kitty @ --to <socket> launch --type=tab`). The socket needs `-o allow_remote_control=yes --listen-on unix:/tmp/kitty-bench.sock` at launch. All tabs share one process. `kitty @ ls` confirmed 10 tabs.
  - Alacritty: no tabs. We used 10 windows instead. The per-tab delta is a per-window delta.
- RSS 1 tab: Ghostty 205916 kB (1 window), Kitty 205432 kB (1 tab), Alacritty 146300 kB (1 window).
- Throughput: `time cat benchmarks/bigfile.txt`, 3 runs per terminal. Medians in seconds. We launched the command with the terminal's run-a-command flag. We captured `time` output from stderr. Runs: Ghostty 0.886 / 1.041 / 0.945. Kitty 0.559 / 0.661 / 0.504. Alacritty 0.994 / 1.021 / 0.913.
- Binary size: `/usr/bin/ghostty`, `/usr/bin/kitty`, `/usr/bin/alacritty` with `du -sk`. Note: kitty's binary is a small ELF launcher. Its support files in `/usr/lib/kitty` add 10972 kB.
- Latency: empty. The owner films it per `latency-protocol.md`.

## macOS

| terminal | version | startup ms | idle CPU % | RSS 1 tab kB | RSS 10 tabs kB | per-tab delta kB | throughput s | binary size kB | latency ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Ghostty |  |  |  |  |  |  |  |  |  |
| Kitty |  |  |  |  |  |  |  |  |  |
| Alacritty |  |  |  |  |  |  |  |  |  |
| bigfile sha256 | fff990e29ba6babcf8f4666940e322a3fc5a6ecdf20e98ea0a42854db502c649 |  |  |  |  |  |  |  |  |
| measured by |  |  |  |  |  |  |  |  |  |

Notes:

## Windows

| terminal | version | startup ms | idle CPU % | RSS 1 tab kB | RSS 10 tabs kB | per-tab delta kB | throughput s | binary size kB | latency ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Alacritty |  |  |  |  |  |  |  |  |  |
| Windows Terminal |  |  |  |  |  |  |  |  |  |
| bigfile sha256 | fff990e29ba6babcf8f4666940e322a3fc5a6ecdf20e98ea0a42854db502c649 |  |  |  |  |  |  |  |  |
| measured by |  |  |  |  |  |  |  |  |  |

Notes:

## M1 parser and terminal core

Date: 2026-12-09. Machine: Ubuntu 26.04.1 LTS, AMD Ryzen 7 7445HS.

Command: `cargo run --release -p poocha-core --example parser_throughput`.

| input | size MiB | median ms | throughput MiB/s |
| --- | ---: | ---: | ---: |
| plain-text benchmark | 50.00 | 11975 | 4.18 |
| sequence-heavy benchmark | 8.00 | 2686 | 2.98 |

Notes:

- Five runs per input. The table uses the median.
- The benchmark feeds 64 KiB chunks through `poocha_core::Terminal`.
- These numbers are the first scalar baseline. They do not add SIMD.
- M0 task 7 is still open. The owner has not set the performance targets yet.
