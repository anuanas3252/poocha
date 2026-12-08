# Competitor Analysis — Warp and Windows Terminal

This document analyzes two terminal emulators: **Warp** and **Windows
Terminal**. The PRD ("Mission and vision") gives this analysis one
question to answer: what does poocha give a beginner that these terminals
do not? The answer feeds the command-block design (PRD features 56 and
57).

"Beginner" means the release 1 user of poocha: a student or a developer
who is new to the terminal.

All facts were checked on 2026-12-07. The sources are at the end. Pricing
and licensing can change; check the sources again before big decisions.

## 1. Warp

Warp is a terminal with built-in AI agents. Warp describes itself as "an
agentic development environment, born out of the terminal" [W4]. It runs
on macOS, Linux, and Windows [W2].

### Strengths for a beginner

- **Blocks.** Every command and its output form one Block. The user can
  copy the command, copy the output, jump to the start of the output,
  re-input the command, bookmark it, and share it with formatting [W1].
- The user can search and filter inside one Block, and move between
  Blocks with keys [W2].
- **A modern input editor.** It supports multi-line editing and click to
  place the cursor, like a text editor [W2].
- **Autosuggestions and completions.** Warp suggests commands from the
  shell history. Tab shows completions for commands, flags, and paths
  [W2].
- **A settings UI with themes.** The user picks a theme in
  Settings > Appearance. There is also a settings file [W5, W6].
- **No forced account.** Sign-up is optional. The user can skip it and
  use Warp at once [W2].

### Weaknesses for a beginner

- **The product is built around AI agents.** Agent Mode is the main
  pitch [W2, W4]. A beginner who wants a simple terminal gets a complex
  product.
- **AI costs money.** The pricing page shows a $0 plan and usage-based
  pricing for agent work (checked on 2026-12-07) [W3]. Agent work
  beyond the free plan costs money.
- **An account was required for years.** Warp required login at launch
  in 2022 and lifted the requirement in November 2024 [W7].
- **Warp replaces the shell's prompt editor.** Warp's input editor is
  "not a standard terminal prompt" [W2]. poocha's PRD rejected this
  model ("Own input editor", rejected features): it breaks shell
  features such as vi mode, Ctrl+R history search, and Tab completion.
- **License.** Warp's client code is AGPL v3. Only its UI framework
  crates are MIT [W4]. poocha is MIT OR Apache-2.0, so poocha cannot
  copy Warp code.

### Warp's block model (input for the command-block design)

- One Block = one command plus its output [W1].
- Block actions: copy command, copy output, scroll to the start of the
  output, re-input the command, bookmark, share with formatting [W1].
- Output from a background process goes into a separate "background
  block" [W8].
- Blocks are also AI context. The user attaches blocks to agent prompts,
  so the agent can read errors and outputs [W9].
- Note for poocha: Warp couples blocks to its AI and to cloud sharing.
  PRD features 56 and 57 define a local block: select, copy, collapse,
  re-run, exit status, run time. No account and no cloud. Warp's model
  shows which block actions users expect. It also shows what poocha can
  drop.

## 2. Windows Terminal

Windows Terminal is Microsoft's terminal for Windows. It is free and
open source (MIT license) [T2]. It needs Windows 10 version 2004 or
newer [T2]. Since Windows 11 22H2 it is the default command-line
experience on Windows 11 [T3].

### Strengths for a beginner

- **It is already on the machine.** It is the default terminal on
  Windows 11 [T3].
- **Free and open source** under the MIT license [T2].
- **Modern basics:** tabs, panes, Unicode and UTF-8 support, and GPU
  text rendering [T1].
- **A settings UI** for the common settings [T4]. Some advanced settings
  need the JSON file [T5].
- **A command palette** (Ctrl+Shift+P) that lists the actions [T3].
- **Shell integration marks.** Windows Terminal supports OSC 133. This
  gives marks on the scrollbar, jump between commands, select the full
  output of a command, and recent command suggestions [T6].

### Weaknesses for a beginner

- **Shell integration is manual.** The user must edit the shell prompt
  by hand: a PowerShell profile function, bash hooks, or zsh hooks. The
  tutorial scripts are long [T6]. A beginner cannot do this.
- **No block model.** The marks let the user jump and select. There is
  no collapse, no re-run, and no per-block actions [T6].
- **Windows only.** There is no Linux or macOS version [T2].
- **Some settings are JSON only.** The settings UI does not cover all
  settings [T5].
- The official feature lists name no AI features and no first-run guide
  [T1, T3].

## 3. The answer: what does poocha give a beginner?

1. **Command blocks with no account, no cloud, and no AI price tag, on
   all three OSes.** Warp has blocks, but they sit inside an AI agent
   product with usage pricing [W1, W3]. Windows Terminal has no blocks.
   It has marks that the user must set up by hand [T6].
2. **Shell integration out of the box.** poocha ships the integration
   for bash, zsh, and PowerShell in release 1 (PRD feature 14). In
   Windows Terminal, the beginner must edit the prompt by hand [T6].
3. **A beginner-first product.** poocha ships a first-run guide (PRD
   feature 54), a command palette, a small settings GUI, and a minimal
   look. Warp builds for developers who want AI agents, and its UI and
   pricing follow that goal [W2, W3, W4].
4. **The shell keeps control of the prompt.** Warp replaces the shell's
   line editor with its own editor [W2]. The PRD rejected that model
   because it breaks shell features. A beginner's skills should also
   transfer to other terminals and to servers over SSH.
5. **A permissive license.** poocha is MIT OR Apache-2.0. Windows
   Terminal is MIT [T2]. Warp's client is AGPL v3 [W4]. poocha cannot
   copy Warp code, so poocha keeps its own grid and block design.

## Sources

Warp:

- [W1] Terminal Blocks overview — https://docs.warp.dev/terminal/blocks/
- [W2] Warp quickstart — https://docs.warp.dev/quickstart/
- [W3] Warp pricing — https://www.warp.dev/pricing (checked 2026-12-07;
  the page shows the agent usage pricing)
- [W4] Warp on GitHub — https://github.com/warpdotdev/Warp (About text
  and license: AGPL v3, UI framework crates MIT)
- [W5] Customizing Warp —
  https://docs.warp.dev/getting-started/quickstart/customizing-warp/
- [W6] Settings file — https://docs.warp.dev/terminal/settings/
- [W7] Lifting the login requirement (Warp blog, 2024-11-22) —
  https://www.warp.dev/blog/lifting-login-requirement
- [W8] Background Blocks —
  https://docs.warp.dev/terminal/blocks/background-blocks/
- [W9] Blocks as Context —
  https://docs.warp.dev/agents/local-agents/agent-context/blocks-as-context/

Windows Terminal:

- [T1] An overview on Windows Terminal —
  https://learn.microsoft.com/en-us/windows/terminal/
- [T2] microsoft/terminal on GitHub — https://github.com/microsoft/terminal
  (source code, MIT license, requires Windows 10 version 2004 or newer)
- [T3] "Windows Terminal is now the default in Windows 11" (Microsoft
  Command Line blog, 2022-10-18) —
  https://devblogs.microsoft.com/commandline/windows-terminal-is-now-the-default-in-windows-11/
- [T4] Windows Terminal installation —
  https://learn.microsoft.com/en-us/windows/terminal/install (the
  Settings menu entry opens the settings UI)
- [T5] Windows Terminal advanced profile settings —
  https://learn.microsoft.com/en-us/windows/terminal/customize-settings/profile-advanced
  (some properties are not configurable via the settings UI)
- [T6] Shell integration in the Windows Terminal —
  https://learn.microsoft.com/en-us/windows/terminal/tutorials/shell-integration
