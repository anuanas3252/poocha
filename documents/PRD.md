# PRD — poocha

Product Requirements Document for `poocha`, a terminal emulator.
Only finalized decisions are recorded here. Every feature was discussed
and approved by the project owner.

Reference projects analyzed: Ghostty and Kitty
(see `documents/target-system.md`).

## Mission and vision

**Mission:** poocha is easy to use for normal and beginner users. It is
also an advanced terminal for power users.

- **Minimal:** a clean, simple UI look. This does not limit the feature
  scope.
- **Optimal:** optimal performance.
- **Multi-OS:** Linux, macOS, Windows.

**Vision:** poocha will attract more people to use the terminal.

**Design principle — new conventions:**

- poocha can drop old terminal *UI* conventions and try new ways to use
  the terminal. Examples: keybindings, copy and paste, menus, how users
  find features.
- poocha keeps *protocol* conventions (VT/ANSI escape sequences)
  compatible. Existing programs such as `vim`, `htop`, and `ssh` must
  work.
- The first approved new UI ideas are in "New ways to use the terminal"
  (features 52–64). The main new idea is command blocks (features 56
  and 57). More ideas will be discussed during the project.

## Framing decisions

| Decision | Choice |
| --- | --- |
| Language | Rust |
| Platforms | Linux, macOS, Windows (Windows 10 version 1809 or newer) |
| UI approach | Custom GPU UI (draw everything ourselves, like Kitty). The non-terminal UI uses `egui` on poocha's wgpu (see "Technical decisions"). |
| Settings | Plain text config file **plus** a settings GUI. The syntax is in "Technical decisions". |
| Terminal core | A separate crate with no UI code (parsing and terminal state). This makes tests easier and keeps an embeddable library possible later. The full crate layout is in "Technical decisions". |

## Technical decisions

These are owner decisions for the open technical questions. They are
discussed in this order, because later items depend on earlier ones:

1. Windowing crate (decided, see below)
2. PTY handling (decided, see below)
3. VT parser (decided, see below)
4. Sync vs. async (decided, see below)
5. Font rasterizer and font discovery (decided, see below)
6. Config syntax (decided, see below)
7. Settings GUI approach (decided, see below)
8. Crate layout (decided, see below)

### Windowing (decided 2026-11-23)

- Base: `winit` 0.30 (stable). Move to 0.31 when it is stable.
- poocha puts winit behind a thin window layer of its own. Then a later
  fork of winit, or native code, does not change the rest of poocha.
- Menus:
  - macOS: a native menu bar. The crate for it (`muda` or direct
    `objc2`) is defined at design time.
  - All other menus: poocha draws them itself (with `egui`), on all
    platforms. There is no GTK dependency.
- Quick terminal (feature 11): `global-hotkey` gives the global hotkey
  on Windows, macOS, and X11. The Wayland hotkey and the Wayland
  layer-shell window are decided at the design of feature 11.
- Screen reader (deferred): the plan is `accesskit_winit`. It is checked
  when the feature gets a target.
- Effect: on macOS, the winit event loop must run on the main thread.
  This affects the sync vs. async decision.
- Facts checked on 2026-11-23:
  - `winit` 0.30.13 is the latest stable. 0.31.0-beta.4 is in beta.
  - winit has no Wayland layer-shell support (issue #2582 is open).
  - `global-hotkey` 0.10.0 supports Windows, macOS, and Linux X11 only.
  - `muda` 0.21.2 needs GTK 3 or GTK 4 on Linux.
  - Alacritty uses `winit` 0.30.9. Rio uses `rio-window`, a winit fork.
  - `accesskit_winit` 0.34.2 exists.

### PTY handling (decided 2026-11-23)

- Approach: poocha has its own thin PTY layer. Other crates do not own
  the PTY.
- Unix: `rustix` or `nix` for the system calls. The choice is made at
  design time, after a check of macOS support.
- Windows: the `windows` crate (`CreatePseudoConsole`, ConPTY).
  - poocha prefers a bundled ConPTY (`conpty.dll` and `OpenConsole.exe`)
    and falls back to the system ConPTY. This is the WezTerm method.
  - poocha bundles ConPTY only if its license allows it. Check the
    license first.
- Minimum Windows version: Windows 10 October 2018 (version 1809) or
  newer. The system ConPTY needs this version.
- Current directory and running processes (features 26, 27): OSC 7 from
  shell integration is the main source. On Unix, poocha can also read
  the foreground process from the PTY. The Windows method is not checked
  yet.
- How poocha reads the PTY: blocking reads on a reader thread (see
  "Sync vs. async").
- Code reuse: Ghostty `src/pty.zig` (MIT, Unix and ConPTY) and WezTerm
  `portable-pty` (MIT) can be reused with attribution.
- Facts checked on 2026-11-23:
  - `portable-pty` 0.9.0: last crate release 2025-02-11.
  - `alacritty_terminal` 0.26.0 has a `tty` module, but it brings a full
    terminal core.
  - WezTerm first checks that `kernel32.dll` has ConPTY. Then it uses a
    bundled `conpty.dll` if one exists. If not, it uses the system
    ConPTY.
  - Microsoft publishes `Microsoft.Windows.Console.ConPTY` on NuGet. The
    latest version is 1.26.261109003-preview. Its license is not checked.

### VT parser and terminal state (decided 2026-11-23)

- Parser: poocha's own parser in Rust, in the terminal core crate.
  - It ports Ghostty's parser and SIMD design (MIT), with attribution.
    Sources: `../ghostty/src/terminal/Parser.zig`,
    `../ghostty/src/simd/vt.zig`.
  - Reason: the parser is small (Ghostty's `Parser.zig` has 1128
    lines). poocha needs APC (Kitty graphics), DCS (Sixel, XTGETTCAP,
    DECRQSS), and a fast path for plain text.
- Terminal state: poocha's own grid, scrollback, and modes, in the core
  crate. poocha does not use `alacritty_terminal` or `libghostty-vt`.
  - Reason: neither has Sixel. Neither is a Rust core that poocha
    controls.
- Tests from M1:
  - Unit tests for each sequence.
  - Fuzz tests for the parser.
  - `vttest` for conformance.
- Facts checked on 2026-11-23:
  - `vte` 0.15.0 drops APC strings (its `SosPmApcString` state ignores
    the data).
  - GitHub code search finds no "sixel" in the Alacritty repo.
  - `libghostty-vt` 1.0.1 (2026-11-11) is Zig with a C API. Ghostty has
    no Sixel code in `src/terminal`.
  - Rust bindings for `libghostty-vt` are third-party only (`ghostty-vt`
    0.9.0).

### Sync vs. async (decided 2026-11-23)

- Model: sync, with threads and blocking I/O (the Ghostty model). There
  is no async runtime on the hot path (PTY, parser, renderer).
- Core crate: no I/O and no threads. It takes bytes and changes the
  terminal state. M1 tests run with no PTY.
- Threads:
  - Each terminal: one reader thread with blocking reads, and one writer
    thread.
  - Each window: one render thread (feature 1).
  - Main thread: the winit event loop, because macOS requires it. Other
    threads wake it through the winit event-loop proxy.
- Messages between threads: channels. The crate is defined at design
  time.
- Network features (51, 61, and possibly 38): each feature picks its
  library at its own design. If a feature uses an async runtime, that
  runtime runs on its own background thread.
- If many splits cause too many threads, poocha can move to one
  event-loop thread for all terminals (the Kitty model). The thin PTY
  layer keeps this change local.
- Facts checked on 2026-11-23:
  - Ghostty: for each terminal, an `io-reader` thread (blocking reads)
    and a writer thread (libxev event loop). Also a renderer thread.
  - Kitty: one `io_loop` thread for all terminals, and a `talk_loop`
    thread.
  - Alacritty: one "PTY reader" thread for each terminal, with the
    `polling` crate.
  - None of the three uses an async runtime.
  - Windows: anonymous pipes do not support overlapped I/O (comment in
    `../ghostty/src/pty.zig`). Blocking threads work with them.

### Fonts: shaping, rasterizer, and discovery (decided 2026-11-23)

- Text shaping: `harfrust`. It replaces `rustybuzz` (owner decision,
  2026-11-23).
  - Reason: `rustybuzz` is archived. Its README says: "This project is
    not developed further, unmaintained, and archived. We recommend that
    all users [switch] to HarfRust instead."
  - `harfrust` comes from the HarfBuzz organization. It uses
    `read-fonts`, the same parser as `skrifa`.
- Rasterizer: pure Rust on all platforms. `skrifa` makes the glyph
  outlines (with hinting), and a rasterizer makes the pixels.
  - Result: text looks the same on all OSes. There is no C dependency.
  - The rasterizer crate (`zeno` or poocha's own) is defined at design
    time.
  - If macOS users want the native look, poocha can add CoreText later
    as an option.
- Discovery and fallback: `fontique`. Its backends are CoreText,
  DirectWrite, and fontconfig. If it misses a feature, poocha calls the
  native API for that feature.
- poocha puts shaping, rasterizing, and discovery behind a thin font
  layer of its own.
- Color emoji: the `skrifa` `color` and `bitmap` modules. Check the
  format of the emoji font when the font is chosen (feature 23).
- Facts checked on 2026-11-23:
  - `rustybuzz` 0.20.1 (last release 2024-11-12) is archived.
  - `harfrust` 0.16.1 (2026-11-19, MIT) "Matches HarfBuzz 15.2.0".
  - `skrifa` 0.50.0 (MIT OR Apache-2.0) "ships as the font rendering
    backend for Chrome on Android and Linux". It is "tested glyph by
    glyph against FreeType".
  - `fontique` 0.13.0 (Apache-2.0 OR MIT) is before 1.0.
  - Ghostty uses CoreText on macOS, fontconfig + FreeType on Linux, and
    FreeType with a font-folder scanner on Windows. Kitty uses CoreText
    on macOS and fontconfig + FreeType on Linux.

### Config syntax (decided 2026-11-23)

- The config is a plain text file. The framing decision "Kitty style"
  means a plain text file like Kitty's, not Kitty's exact syntax (owner
  clarification, 2026-11-23).
- Syntax: `key = value`, one setting on each line. Example:
  `font-size = 12`.
- Comments: lines that start with `#`. Comments are on their own lines.
- Lists: repeat the key. Example: one `keybind = ...` line for each
  keybinding.
- Includes: a key loads another file. Theme files use the same syntax.
- Command line: flags use the same names (`--key=value`).
- Settings GUI: it changes only the lines that it edits. It keeps the
  user's comments and the order of the lines.
- Parser: poocha's own small parser. Each error shows the line number
  (feature 28).
- Defined at design time: the key naming (`font-size` or `font_size`)
  and per-OS settings.
- Facts checked on 2026-11-23:
  - Kitty: `key value`. Comments after a value are "not generally
    supported". Includes: `include`, `globinclude`, `envinclude`,
    `geninclude`.
  - Ghostty: `key = value`. Repeated keys make lists. `config-file`
    includes a file. Theme files use "the same syntax and same
    configuration options".
  - Alacritty: TOML.

### Settings GUI and non-terminal UI (decided 2026-11-23)

- Toolkit: `egui`, drawn on poocha's wgpu. It is for the settings GUI
  and all non-terminal UI.
- Platforms: Linux, macOS, and Windows, with the same look.
- Split of work:
  - The terminal renderer draws the grid, the cursor, the selection,
    and the block decorations (features 56, 57, 59).
  - `egui` draws everything else: tabs, menus, the command palette,
    dialogs, popups, overlays, the first-run guide, the font chooser,
    AI setup, and settings.
- Style: a custom egui style for the minimal look.
- Versions: use the same `harfrust` and `skrifa` versions as egui where
  possible. This is decided at design time.
- Check at design time: egui must fit "redraw only on change"
  (feature 1).
- Trade-off (accepted by the owner): a thin layer does not work well for
  a UI toolkit. This choice is harder to change later than the other
  decisions.
- Facts checked on 2026-11-23:
  - `egui` 0.37.0 (MIT OR Apache-2.0). `egui-wgpu` needs `wgpu ^30.0`.
    `egui-winit` needs `winit ^0.30.13` and `accesskit_winit ^0.34`.
    These match poocha's choices.
  - `egui-winit` handles IME events (`WindowEvent::Ime`).
  - egui's text stack (`epaint` 0.37.0): `harfrust ^0.12`,
    `skrifa ^0.44`, `vello_cpu ^0.2`.
  - Other toolkits did not fit: `iced` 0.14.0 needs `wgpu ^27`,
    `floem` 0.2.0 needs `wgpu ^22`, `xilem`/`masonry` 0.4.0 need
    `accesskit_winit ^0.29`, and `slint` 1.19.0 is GPL-3.0 or Slint's
    own licenses.
  - `wry` (webview) supports "Linux (X11 Only)" with a window handle.
    For Wayland, it recommends a GTK build.

### Crate layout (decided 2026-11-23)

- Approach: one crate for each thin layer. Then Cargo enforces each
  boundary, builds can run in parallel, and each layer can be tested
  alone.
- Layout:

  ```
  poocha/                    Cargo workspace
    crates/
      poocha-core/           parser, grid, scrollback, modes (no UI, no I/O, no threads)
      poocha-pty/            thin PTY layer (Unix, ConPTY)
      poocha-font/           thin font layer (harfrust, skrifa, rasterizer, fontique)
      poocha-window/         thin window layer (winit, macOS menu bar, global hotkey)
      poocha-render/         wgpu renderer for the terminal (atlas, grid, block decorations)
      poocha-config/         config parser and line-preserving writer
      poocha-ui/             egui UI (tabs, menus, palette, dialogs, settings)
      poocha/                the binary: windows, threads, PTY-to-core I/O, actions
    shell-integration/       scripts for bash, zsh, fish, PowerShell (data, not a crate)
    terminfo/                the poocha terminfo source
  ```

- Dependency rules:
  - `poocha-core`, `poocha-pty`, `poocha-font`, `poocha-window`, and
    `poocha-config` do not use other poocha crates.
  - `poocha-render` uses `poocha-core` and `poocha-font`.
  - `poocha-ui` uses `poocha-config`.
  - Only the binary `poocha` uses all crates.
  - No crate uses the binary crate.
- Feature crates: some features get their own crate when their
  milestone starts. Examples: `poocha-ai` (feature 61) and
  `poocha-remote` (feature 38).
- `poocha-ai` is behind a Cargo feature. This is the build option that
  removes the AI code (feature 61).
- Facts checked on 2026-11-23:
  - Alacritty has 4 workspace crates, for example `alacritty_terminal`
    and `alacritty_config`.
  - Rio has 15, for example `rio-vt`, `rio-window`, `rio-fonts`, and
    `teletypewriter` (PTY).
  - WezTerm lists 16 workspace members.

## Approved features

All approved features are in v1. There is no v2 plan (owner decision,
2026-11-23).

### Rendering

**1. GPU rendering**

- Implementation: `wgpu` crate. It selects Vulkan, Metal, or DirectX 12
  per platform. One renderer covers Linux, macOS, and Windows.
- Technique (proven by both reference projects): font glyphs cached in a
  GPU texture atlas; each text cell drawn as a quad referencing the atlas.
- Design requirement: render-to-texture. Draw the terminal into an
  off-screen texture first, then to the screen. This keeps a slot open
  for post-processing (custom shaders, feature 34).
- Anti-aliasing: grayscale only in v1. No subpixel (LCD) anti-aliasing.
  Reason: most new screens are high resolution. Subpixel anti-aliasing
  also causes color fringes and problems with transparent backgrounds.
- Text blending: corrected linear mixing by default (like Ghostty's
  `linear-corrected`). This prevents dark text edges. It also keeps text
  thickness the same in light and dark themes. A config setting lets
  power users change the mode. The exact options are defined at design
  time.
- Box-drawing characters: poocha draws them with its own code, so each
  one fills the cell exactly. v1 groups: box drawing, block elements,
  Powerline symbols. Reference: Ghostty's sprite face
  (`../ghostty/src/font/sprite/`, MIT).
- Frame timing: vsync on by default. This prevents tearing. A config
  option turns on a low-latency mode (vsync off) for power users.
  Risk: Ghostty's docs say that out-of-sync rendering on macOS 14.4+ can
  cause kernel panics. Test this before the option is available on macOS.
- Redraw only on change: poocha redraws a window only when something on
  the screen changes. An idle window uses almost no power.
- Render thread: rendering runs on a separate thread, like Ghostty
  (`../ghostty/src/renderer/Thread.zig`).
- GPU backend fallback:
  - Linux: Vulkan first, then the `wgpu` OpenGL/GLES backend.
  - Windows: DirectX 12 first, then the `wgpu` OpenGL backend.
  - macOS: Metal only. `wgpu` supports GL on macOS only through ANGLE.
  - If no backend works, poocha shows a clear error message.
- Screen reader support: the design must allow it from the start. It is
  built later (see "Deferred features").

**2. Font ligatures and text shaping**

- Implementation: `harfrust` (pure-Rust HarfBuzz port). No C dependency.
  It replaces `rustybuzz`, which is archived (see "Technical
  decisions").

**3. Styled underlines**

- Curly, dotted, dashed, and colored underlines (Kitty's extension,
  also in Ghostty).

**4. Standard basics**

- True color (24-bit).
- Clickable hyperlinks (OSC 8).
- Mouse support.
- Scrollback buffer with configurable size.

**5. Scrollback search**

- Simple text search in the scrollback buffer.

**6. Synchronized rendering**

- Applications can redraw the screen atomically. Prevents flicker.

### Windowing

**7. Multiple OS windows**

- Process model (changed on 2026-11-23): one poocha process can own many
  OS windows. Each new launch of poocha starts a new process. This is
  Kitty's model (`new_os_window`, `detach_tab` in
  `../kitty/kitty/boss.py`).
- There is no IPC between poocha processes.
- Crash isolation is per process, not per window.
- Design requirement: window creation goes through one internal function.
  A single-instance mode can be added later.

**8. Tabs**

- Self-drawn tab bar in the GPU UI (Kitty's approach).
- Scope: new, close, switch, reorder; keyboard shortcuts; titles from
  OSC 0/2 (fallback: program name); activity marker on background tabs.
- Extras (moved into v1 on 2026-11-23): manual renaming, tab colors,
  Powerline tab styles, drag a tab to a new window. The new window is in
  the same process (feature 7).

**9. Splits / panes**

- Horizontal and vertical splits inside one window.

**10. Automatic window layouts**

- Kitty-style layouts (Kitty has 7: Fat, Grid, Horizontal, Splits, Stack,
  Tall, Vertical). Exact set for poocha to be defined at design time.

**11. Quick access drop-down terminal**

- Drop-down terminal on a global hotkey. Needs per-platform hotkey code.

**12. Session files**

- Save and restore a set of windows/tabs from a session file
  (Kitty's `startup_session` concept).

### Protocols and integration

**13. Clipboard escape sequences (OSC 52)**

- Programs can set the clipboard. With protection: clipboard *reads*
  need user consent (Kitty's model). Prevents data theft.

**14. Shell integration**

- For bash, zsh, fish, and PowerShell: prompt marks, current-directory
  tracking, jump between prompts.
- Reason for PowerShell: Windows has equal priority. PowerShell is a
  shell built into Windows. Features 56–60 need shell integration.
- Neither reference project has PowerShell integration, so there is no
  reference code for it.
- The supported PowerShell versions are defined at design time.

**15. Desktop notifications**

- Simple version: terminal programs send OSC 9/777; poocha passes the
  notification to the OS.

**16. Light/dark mode notification**

- Tell terminal applications when the OS theme changes (mode 2031).

**17. Sixel graphics**

- Support the Sixel image format. The Kitty graphics protocol is also in
  v1 (feature 35).

**18. Kitty keyboard protocol**

- Programs can read key combinations that the old encoding cannot
  express, such as key release events.
- Reason: the design principle keeps protocols compatible. Both
  reference projects support it.
- Reference: `../kitty/docs/keyboard-protocol.rst`,
  `../ghostty/src/terminal/kitty/key.zig`.

### User experience

**19. Built-in themes**

- poocha ships a set of color themes.
- Users select a theme in the settings GUI with no file editing. The
  config file can also select a theme.
- Reference: Ghostty bundles the iTerm2 theme set (MIT license, see
  `../ghostty/build.zig.zon`). The exact theme set is defined at design
  time.

**20. Command palette (with Unicode input)**

- One search box that finds and runs every action and shortcut.
- Reason: beginners find features with it.
- Unicode input: users search characters by name or hex code in the
  command palette, then insert them. There is no separate Unicode UI.
- Reference: Kitty `command_palette` and `unicode_input` kittens,
  Ghostty `toggle_command_palette` action.

### Reliability

**21. Crash reporter**

- poocha saves crash reports to local files.
- poocha never uploads reports automatically.
- Reason: users can attach a report to a bug report. This helps us fix
  bugs early.
- The report format is defined at design time.
- Reference: Ghostty `../ghostty/src/crash/` (Sentry envelope format,
  saved to disk).

### Protocol baseline

**22. Protocol baseline**

- Rule: poocha supports every protocol that both reference projects
  support (see `documents/target-system.md`, section 4.1).
- List: OSC 133 (semantic prompts), OSC 7 (working directory), OSC 9;4
  (progress), OSC 22 (pointer shapes), color query/set/reset (OSC 4, 5,
  10–19, 104, 105, 110–119), OSC 21 (Kitty color protocol), `CSI 22 J`,
  mode 1004 (focus events), mode 2004 (bracketed paste), mode 2033
  (visibility reports), mode 2048 (in-band resize), XTGETTCAP, DECRQSS,
  XTVERSION, size reports (`CSI 14/16/18 t`).
- poocha ships its own terminfo entry.
- Protocols that only one reference project supports: target not set.
  They are decided during VT parser design.

### Beginner basics

**23. Built-in fonts and fallback**

- poocha embeds a default font, Nerd Font symbols, and an emoji fallback
  font. Text works with no font install.
- poocha finds a system font for glyphs that are missing.
- Reference: Ghostty embeds JetBrains Mono, Symbols Nerd Font, and Noto
  emoji fonts (`../ghostty/src/font/embedded.zig`).
- License status (from `../ghostty/src/font/res/README.md`): JetBrains
  Mono and Noto Emoji are OFL-1.1. The licenses of Noto Color Emoji and
  the Nerd Font symbols are not verified yet.
- The exact fonts are defined at design time, after the license check.

**24. International and platform input**

- IME composition: poocha shows preedit text for CJK and other input
  methods.
- macOS: the Option key can work as Alt.

**25. Readability**

- Light/dark theme pair: one theme for each OS mode. poocha changes the
  theme automatically.
- Minimum contrast: poocha changes the text color to keep text readable.

**26. Safety prompts**

- Paste protection: poocha asks before an unsafe paste, for example text
  with newlines.
- Close confirmation: poocha asks before it closes a terminal with a
  running process.

**27. Everyday basics**

- New tabs and splits open in the current working directory.
- URL detection: URLs are clickable without OSC 8.
- Link preview: poocha shows the target URL on hover.
- Right-click context menu.
- Scrollbar.
- Keys to change the font size.

**28. Config reload and errors**

- poocha reloads the config while it runs.
- poocha shows config errors in the UI.

**29. Translation-ready UI**

- Design requirement: the UI design must allow translations.
- The translations are not scheduled (see "Deferred features").

### Power-user basics

**30. Keyboard customization**

- Key sequences: several keys in one shortcut, such as `ctrl+a>n`.
- Key tables: named sets of shortcuts.
- Chained actions: one key runs several actions.
- Send text or key codes to the program.
- Modifier remap: one modifier acts as another.

**31. Window appearance**

- Background opacity and blur.
- Dim unfocused splits.
- Split zoom: one split fills the tab.

**32. Selection and scrollback options**

- Copy on select (an option).
- Hide the mouse pointer while the user types.
- Save the scrollback to a file.

**33. CLI tools**

- List fonts, list themes, show config, validate config.
- Shell completions for bash, zsh, fish, and PowerShell.

### Advanced features

These features were planned for v2. The owner moved them into v1 on
2026-11-23.

**34. Custom user shaders**

- The render-to-texture design (feature 1) supports this.
- Shader language (WGSL vs. GLSL/Shadertoy) is decided at
  implementation time.

**35. Kitty graphics protocol**

- Modern image protocol. It is in v1 together with Sixel (feature 17).

**36. SSH helper**

- Like `ghostty +ssh` and the Kitty `ssh` kitten.
- Copies shell integration and terminfo to remote servers.

**37. File transfer**

- Copy files over an open SSH session.
- Build it together with the SSH helper (feature 36).

**38. Remote control API**

- Script control of the terminal (Kitty's `kitten @`).
- Needs a socket API and a security model.

**39. AppleScript / Apple Shortcuts**

- macOS only.
- Build it as a thin layer on top of the remote control API (feature
  38), so all OSes share one scripting model.

**40. Hints**

- Select URLs, file names, words, or lines on the screen with the
  keyboard. Then open, copy, or paste them.

**41. Broadcast input**

- Type the same input into many terminals.
- Scope: all tabs, splits, and OS windows in one poocha process. There is
  no broadcast to other processes, because there is no IPC (feature 7).

**42. Keyboard selection and marks**

- Keyboard text selection: the user changes the selection with keys.
- Marks: poocha highlights text that matches a regex.

**43. Regex links and open actions**

- Regex links: text that matches a regex is clickable.
- Open actions: rules that decide what a link click does.

**44. Background image**

- Show an image behind the text.

**45. Window controls**

- Read-only mode: block input to the program.
- Float on top: keep the window above other windows.
- Undo close: bring back a closed window, tab, or split.

**46. Command-finished notification**

- Notify the user when a long command ends. This uses shell integration
  (feature 14).

**47. Session management**

- Switch between sessions, and save the current state as a session. This
  extends feature 12.
- Restore windows after logout or restart.

**48. Program and scrollback tools**

- Overlay windows: open a program on top of the current window.
- Pipe the screen or the scrollback to a program.
- Open the scrollback in a pager.

**49. Window navigation**

- Visual window select: focus a window by pressing the letter shown on
  it.
- Interactive resize mode: resize windows with keys.

**50. Font chooser**

- Pick and preview fonts in the settings GUI.

**51. Platform integration**

- Auto-update.
- File manager "Open in poocha" entries (Linux).
- macOS Services and dock drop.

### New ways to use the terminal

These features change UI conventions. They do not change protocols.
Features 56–60, 62, and 63 need shell integration (feature 14). Owner
decision, 2026-11-23.

**52. Modern copy and paste**

- Ctrl+C copies when text is selected. With no selection, Ctrl+C goes
  to the program as usual (interrupt).
- Ctrl+V pastes.
- macOS: both key sets work. Cmd+C / Cmd+V copy and paste. Ctrl+C /
  Ctrl+V work as described above.
- Default: on. A setting turns it off. Reason: beginners expect these
  keys. Power users can turn it off.
- Ctrl+V also has a job in shells (insert the next key literally) and
  in vim (block select). To send Ctrl+V to the program, the user presses
  a key that sends key codes (feature 30). The default key is defined
  at design time.

**53. Visible menus**

- A menu bar or a toolbar shows the main actions.
- Power users can hide it.

**54. First-run guide**

- poocha shows a short welcome screen on the first start.
- The user picks a theme and a font, and learns a few keys.

**55. Shortcut overlay**

- The user holds one key to see all shortcuts on the screen.
- The key is defined at design time.

**56. Command blocks (main new idea)**

- Each command and its output make one block.
- The user can select, copy, collapse, or re-run a block.
- Reference: Kitty `show_last_command_output` and
  `mouse_show_command_output` (`../kitty/kitty/options/definition.py`).

**57. Block status**

- Each block shows its exit status, run time, and start time.
- A failed command gets a red mark.

**58. Click to move cursor**

- The user clicks in the prompt to move the text cursor.
- Reference: Ghostty `cursor-click-to-move`
  (`../ghostty/src/config/Config.zig`), Kitty
  `mouse_handle_click ... prompt` (`../kitty/kitty/options/definition.py`).

**59. Sticky command header**

- When the output is long, the command stays at the top of the view.

**60. Error actions**

- When a command fails, poocha offers actions. Examples: copy the error,
  search the web for it.

**61. AI assistant**

- Actions:
  - Plain language to a command. poocha types the command into the
    prompt without Enter.
  - Explain an error. This is an action of feature 60.
  - Explain a command or its output.
- Model: the user picks the provider. There are two kinds:
  - A cloud provider, with the user's own API key.
  - A local model on the user's computer.
- poocha does not run its own AI service.
- The supported providers and API formats are defined at design time.
- Off by default. The first-run guide (feature 54) asks the user to turn
  it on.
- Safety:
  - The AI only suggests. The user must press Enter to run a command.
  - poocha shows the data before it sends it.
  - By default, poocha sends only what the user selects, such as one
    command block. It never sends the full scrollback by default.
  - poocha keeps API keys in the OS key store: Keychain (macOS),
    Credential Manager (Windows), Secret Service (Linux).
- Controls:
  - A setting turns the AI off.
  - An admin can turn the AI off fully. The method is defined at design
    time.
  - A build option removes the AI code, for example for Linux
    distributions. This is a Cargo feature (see "Crate layout").
- Entry points: the command palette (feature 20), the error actions
  (feature 60), and one shortcut.
- Performance: AI work does not block input or rendering.
- Reference: neither reference project has built-in AI. Kitty's docs
  list a third-party kitten, `gattino` (`../kitty/docs/kittens/custom.rst`).

**62. Autocomplete popup**

- While the user types, a popup shows commands, flags, and files.
  Example: for `git ch`, it shows `checkout` and `cherry-pick`.
- Data: the shell's own completion engine. Shell integration asks the
  shell for completions and sends them to poocha.
- This uses a private escape sequence between poocha and its own shell
  scripts. Existing protocols do not change.
- Over SSH, it works when the shell integration is on the remote server
  (feature 36).
- The popup shows only at the shell prompt. It never shows in other
  programs, such as vim.
- Shells: fish (`complete -C`) and PowerShell (`TabExpansion2`) first.
  For bash and zsh, a spike (a short test project) decides the method.
- Open: the shell's Tab completion and the popup can show at the same
  time. The design must solve this.
- Reference: neither reference project has this. `microsoft/inshellisense`
  (MIT) and `withfig/autocomplete` (MIT) use a different method:
  completion specs. The Fig specs contain JavaScript functions.

**63. Command help**

- The user hovers over a command name and sees a short description.
  Example: `tar` shows "an archiving utility".
- Sources:
  - Linux and macOS: local man pages (`whatis`).
  - Windows: PowerShell `Get-Help`.
  - When the AI assistant (feature 61) is on, it can explain more.
- Open: how well `Get-Help` covers programs that are not PowerShell
  commands is not checked.

**64. Command editor overlay**

- The user opens a multi-line text box and writes a command.
- poocha pastes the text into the prompt without Enter. The shell keeps
  control, so shell features do not break.
- Open: it is not known if PowerShell supports bracketed paste (mode
  2004). Without it, multi-line text can run line by line.

## Deferred features

No deferred feature has a target version. "Not set" means we may add the
feature later.

| Feature | Target | Note |
| --- | --- | --- |
| Text sizing protocol | Not set | Kitty's protocol for text in different sizes. Few programs use it today. |
| systemd integration | Not set | Linux only. Single instance and memory limits for each terminal (cgroups), like Ghostty. |
| Embeddable terminal library | Not set | No public library in v1. The separate terminal core crate keeps this possible. |
| Subpixel (LCD) anti-aliasing | Not set | v1 uses grayscale anti-aliasing only. |
| More self-drawn symbol groups | Not set | Braille, geometric shapes, symbols for legacy computing, branch symbols. v1 draws box drawing, block elements, and Powerline only. |
| Screen reader support | Not set | A custom GPU UI gives screen readers no text. The v1 design must allow this feature to be added later. |
| GUI translations | Not set | Feature 29 makes the UI ready for translations. |
| Protocols that only one reference project supports | Not set | Decided during VT parser design. See `target-system.md` section 4.1. |
| Other features in `target-system.md` section 4 | Not set | All items in section 4 that this PRD does not list. |
| tldr-pages for command help | Not set | Example pages for feature 63. The pages are CC BY 4.0, so poocha must give attribution. Needs a way to bundle or download the pages. |
| AI chat panel | Not set | A chat panel next to the terminal. It extends the AI assistant (feature 61). |

## Rejected features

| Feature | Reason |
| --- | --- |
| Kittens-style extension system | A full plugin ecosystem is out of scope. poocha stays focused. |
| Diff viewer | A separate program, not a terminal feature. Other tools already do this (for example `git diff`, `delta`). |
| Watchers | Scripts that run on window events (Kitty). This is a form of plugin system, which is out of scope. |
| Kitty's separate tools | `icat`, `choose-files`, `panel`, `desktop-ui`, `remote_file`, hyperlinked grep, `edit-in-kitty`, `clone-in-kitty`, notify and clipboard CLIs. They are separate programs, not terminal features. |
| Window logo | An image drawn over each window (Kitty). Low value for users. |
| AI agent mode | The AI runs commands by itself. Prompt injection makes this dangerous: text in a file or web page can tell the model to do bad things. Rejected for now. |
| Own input editor (full replacement) | poocha's text box replaces the shell's line editor. It breaks shell features: custom keybindings, vi mode, Ctrl+R history search, Tab completion, and plugin syntax highlighting. Rejected for now. Feature 64 is the lighter version. |

## Build order

All features are in v1. This order puts them in milestones. Each
milestone gives a working program that we can test.

**Platform rule:** Linux, macOS, and Windows get equal priority from M0.
CI builds and tests all three platforms in every milestone.

| # | Milestone | Features | Result |
| --- | --- | --- | --- |
| M0 | Setup and open decisions | Rust toolchain, Cargo workspace, CI for all three platforms. The M0 decisions are made: windowing, PTY handling, VT parser, sync vs. async, fonts, and config syntax (see "Technical decisions"). | We can build and test on all three platforms. |
| M1 | Terminal core (no UI) | VT parser, grid, scrollback, modes, 4 (true color, OSC 8), 6, 18, 22, terminfo entry | Tests run on program output with no window. |
| M2 | First window | 1, 2, 3, 4 (mouse), 13, 21, 23, 24, basic config, 28 | One usable terminal window. |
| M3 | Daily use | 5, 7, 8, 9, 14, 15, 16, 19, 25, 26, 27, 32, 46, 52, 53, 56, 57, 58 | A beginner can use poocha every day. |
| M4 | Power users | 10, 20, 30, 31, 33, 40, 41, 42, 43, 45, 48, 49, 55, 59, 60, 62, 63, 64 | Power users can customize poocha. |
| M5 | Graphics | 17, 34, 35, 44 | Images and custom shaders. |
| M6 | Settings GUI and sessions | Settings GUI, 11, 12, 47, 50, 54, 61 | Beginners need no file editing. |
| M7 | Remote and platform | 36, 37, 38, 39, 51 | SSH, scripting, and OS integration. |

**Rules for this order**

- The terminal core comes first. All other features need it. We can
  test it with no GPU and no window.
- Two design requirements start in M2: the translation-ready UI
  (feature 29) and screen reader support (deferred feature). They are
  cheap to plan early and expensive to add later.
- Dependencies:
  - Shell integration (14) comes before the command-finished
    notification (46), features 56–60, and features 62 and 63.
  - The SSH helper (36) comes before file transfer (37).
  - The remote control API (38) comes before AppleScript (39).
  - The settings GUI comes before the font chooser (50).
  - Command blocks (56) come before the sticky command header (59)
    and error actions (60).
  - Keyboard customization (30) comes before the shortcut overlay
    (55).
  - The settings GUI and the font chooser (50) come before the
    first-run guide (54).
  - The first-run guide (54) and error actions (60) come before the AI
    assistant (61).
- The quick terminal (11) comes late, because it needs global hotkey
  code for each platform.

## Notes and risks

- Scope: v1 scope grew during discussion. On 2026-11-23 the owner moved
  all v2 items into v1, so there is no v2 plan. v1 now has 64 features.
  Expect a long first release. The "Minimal" goal applies to the UI look
  only, not to the scope.
- Images: Sixel and the Kitty graphics protocol are both in v1.
- IPC: feature 7 has no IPC between poocha processes. The remote
  control API (feature 38) needs a socket. The design must define how
  these fit together.
- Platforms: equal priority for three platforms needs macOS and Windows
  machines (or CI runners) from M0.
- Fonts: verify the licenses of all embedded fonts before the fonts are
  chosen (feature 23).
- PowerShell: neither reference project has PowerShell integration
  (feature 14). poocha must design it with no reference code.
- Autocomplete (feature 62): there is no verified method yet to get
  completions from bash and zsh. A spike decides this.
- Windowing: winit 0.31 can change the API. The thin window layer limits
  the effect on the rest of poocha.
- ConPTY: check the license of the bundled ConPTY before poocha ships
  it. Without a license that allows it, poocha uses the system ConPTY
  only.
- Ported Ghostty code: keep the MIT copyright notice and attribution in
  each ported file.
- Fonts: `fontique` is before 1.0, so its API can change. The thin font
  layer limits the effect on the rest of poocha.
- UI toolkit: `egui` is hard to replace later. Its `harfrust` and
  `skrifa` versions can differ from poocha's. Then Cargo builds two
  copies, and the binary gets larger.
