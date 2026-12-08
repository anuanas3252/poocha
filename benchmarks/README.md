# Benchmark protocol

These instructions measure other terminals on Linux, macOS, and Windows.
The results go into `results.md`.
The owner sets poocha's performance targets from these numbers.

## Terminals under test

- Linux: Ghostty, Kitty, Alacritty.
- macOS: Ghostty, Kitty, Alacritty.
- Windows: Alacritty, Windows Terminal.

## Rules for every run

- Use the same machine for all terminals on one OS.
- Connect the power cable. Do not measure on battery.
- Use the default configuration of each terminal. Do not change its settings.
- Use the same window size for all terminals.
- Use the OS default shell for the commands inside the terminal.
- Close all other applications before you measure.
- Record the version of each terminal in `results.md`. Run `<terminal> --version`.
- Compare memory and CPU numbers only inside one OS. Linux RSS and
  Windows private bytes are different metrics. They are not comparable
  across OSes.

## Install and remove the terminals on Linux (owner step)

The owner runs these commands. They need sudo.
Package names verified with `apt-cache policy` on Ubuntu 26.04.

Install:

```bash
sudo apt update
sudo apt install ghostty kitty alacritty
```

Purge after the benchmark:

```bash
sudo apt purge ghostty kitty alacritty
sudo apt autoremove
```

## Startup time

Script: `benchmarks/unix/startup.sh <name> <launch-prefix...>`

The launch prefix is the terminal's run-a-command flag.
Find the flag at run time in each terminal's help output.
Record what you used in the notes under the results table.
Examples:

- Alacritty: `alacritty -e`
- Kitty: `kitty` (Kitty runs the first argument as the command)
- Ghostty: `ghostty -e`

Run it per terminal, for example:

```bash
benchmarks/unix/startup.sh alacritty alacritty -e
```

Quit every instance of the terminal before each startup run.
Reason: kitty and ghostty reuse a running process.
If an instance is running, the measurement covers a handoff to that
process, not a launch.
The number is then wrong.

The script does 10 launches and prints the median in ms.
Printed key: `startup_median_ms <N>`.

## Idle CPU

Script: `benchmarks/unix/idle-cpu.sh <pid>`

1. Start the terminal with one tab.
2. Let it sit idle. Do not type.
3. Pass the terminal's PID to the script.

The script waits 60 s so the terminal can settle.
Then it takes 10 samples, 6 s apart.
Each sample sums the CPU of the process tree.
The script prints the average.
Printed key: `idle_cpu_avg_percent <N>`.

Note: `ps %cpu` is a lifetime average for the process.
A startup CPU spike dilutes into the number.
Interpret it as "low is good", not as an exact idle value.

## Memory

Script: `benchmarks/unix/memory.sh <pid>`

The script prints the RSS sum of the terminal's process tree in kB.
Printed key: `rss_kb_total <N>`.

- RSS 1 tab: measure with one tab open.
- RSS 10 tabs: open 10 tabs with the terminal's own key binding.
  Then measure again.
- Per-tab delta: `(RSS 10 tabs - RSS 1 tab) / 9`.
- Alacritty has no tabs. Use 10 windows instead.
  Record this in the notes under the results table.

## Throughput

Script: `benchmarks/unix/throughput.sh`

The script regenerates `benchmarks/bigfile.txt` (exactly 52428800 bytes).
It prints the sha256 of the file.
Then run this command inside each terminal, from the repo root:

```bash
time cat benchmarks/bigfile.txt
```

Record the real time in seconds.
Run it 3 times per terminal and record the median.
Check that the printed sha256 matches the sha256 in `results.md` on every OS.
A different hash means a different file.
Numbers from different files are not comparable.

### Bigfile format (byte contract)

The Windows generator must produce the same bytes.
The format is:

- Total size: exactly 52428800 bytes (50 MiB).
- Line pattern: `line NNNNNNNN the quick brown fox jumps over the lazy dog 0123456789`.
  `NNNNNNNN` is the line number with leading zeros. It starts at 00000001.
- Every 10th line has one space and a fixed color block at the end:
  `ESC[31mRED` `ESC[0m ESC[32mGRN` `ESC[0m ESC[33mYEL` `ESC[0m ESC[34mBLU` `ESC[0m`.
  `ESC` is one byte, 0x1B. The bytes have no space after `ESC`.
  The spaces between the quoted groups above are display separators only.
  They are not part of the file bytes.
- Each line ends with LF (`\n`). Never use CRLF.
- Write lines until the total size is at least 52428800 bytes.
  Then cut the extra bytes from the end.
  The file must be exactly 52428800 bytes.
- All bytes are ASCII.

## Binary size

Script: `benchmarks/unix/binary-size.sh <path>`

The script prints the disk usage of the path in kB.
Printed key: `size_kb <N>`.
On Linux, pass the installed binary's path.
On macOS, pass the `.app` bundle.

## Windows notes

- Use the scripts in `benchmarks/windows/`. They take the same arguments
  and print the same keys as the unix scripts.
- Run each script with
  `powershell -ExecutionPolicy Bypass -File benchmarks/windows/<script>.ps1`.
- The Windows subjects are Alacritty and Windows Terminal.
- Throughput on Windows: `throughput.ps1` prints the in-terminal command.
  It runs `type benchmarks\bigfile.txt` in `cmd`, wrapped in PowerShell
  `Measure-Command`. All Windows terminals use the same writer (`cmd type`).
  Record the printed `TotalSeconds` value. Run it 3 times per terminal and
  record the median.
- Memory on Windows: Windows Terminal has tabs. Alacritty has no tabs.
  Use 10 windows for Alacritty. Record this in the notes under the table.
- `Start-Sleep -Milliseconds 5` has a Windows timer floor of about 15.6 ms.
  The real sleep can be longer than 5 ms.
  This affects all Windows terminals equally.

## Latency

See `latency-protocol.md`.

## How to fill results.md

- Fill one OS section for each OS.
- Fill each terminal's row after you run all its metrics.
- Fill the version column with the `--version` output.
- Fill the bigfile sha256 row with the hash that `throughput.sh` printed.
  On Windows, use the hash that `throughput.ps1` printed.
- Fill the measured-by row with the name of the person who ran the tests.
- Under each table, record the launch prefixes you used.
  Also record unusual notes, such as "windows instead of tabs".
