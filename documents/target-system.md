# Target System Analysis — Ghostty and Kitty

This document describes two open-source terminal emulators: **Ghostty** and
**Kitty**. We analyzed the source code of both projects. The goal is to
understand their features, languages, and platforms. This analysis is the
reference for the design of `poocha`.

All statements in this document come from the source code and documentation
of the two projects. The local copies are at:

- Ghostty: `../ghostty`
- Kitty: `../kitty`

## 1. Feature table

"Yes" means the feature exists. "Missing" means we did not find the feature
in the source code or documentation.

| Feature | Ghostty | Kitty |
| --- | --- | --- |
| GPU rendering | Yes — Metal on macOS, OpenGL on Linux | Yes — OpenGL on all platforms |
| Custom user shaders | Yes — GLSL, Shadertoy-compatible | Yes — Slang custom shaders (since 0.49.0) |
| Multiple OS windows | Yes | Yes |
| Tabs | Yes — native tabs with renaming and colors | Yes |
| Splits / panes | Yes | Yes — with the "Splits" layout |
| Automatic window layouts | Missing | Yes — 7 layouts: Fat, Grid, Horizontal, Splits, Stack, Tall, Vertical |
| Kitty graphics protocol | Yes | Yes — Kitty created this protocol |
| Sixel graphics | Missing | Missing — Kitty rejects Sixel by design |
| True color (24-bit) | Yes | Yes |
| Font ligatures | Yes — HarfBuzz / CoreText shaping | Yes — HarfBuzz shaping |
| Styled underlines (curly, colored) | Yes | Yes — Kitty created this extension |
| Hyperlinks (OSC 8) | Yes | Yes |
| Scrollback buffer | Yes — configurable, can use disk | Yes — with scrollback pager |
| Scrollback search | Yes — native search | Yes — via scrollback pager and kittens |
| Shell integration | Yes — bash, elvish, fish, nushell, zsh | Yes — bash, fish, zsh and more |
| Desktop notifications | Yes — OSC 9, OSC 777. The app parses the Kitty protocol (OSC 99) but does not use it | Yes — Kitty created a notification protocol |
| Clipboard escape sequences | Yes — OSC 52 | Yes — OSC 52 and Kitty clipboard protocol |
| Synchronized rendering | Yes | Yes |
| Light/dark mode notification to apps | Yes | Yes |
| Quick access (drop-down) terminal | Yes — `toggle_quick_terminal` action | Yes — `quick_access_terminal` kitten |
| SSH helper | Yes — `ssh` CLI action | Yes — `ssh` kitten |
| Remote control API | Missing | Yes — `kitten @` and the remote-control protocol |
| Startup session files | Missing | Yes — `startup_session` config option |
| Broadcast input to many windows | Missing | Yes — `broadcast` kitten |
| Diff viewer | Missing | Yes — `diff` kitten |
| Hints (keyboard selection of text, URLs, paths) | Missing | Yes — `hints` kitten |
| Unicode input helper | Missing | Yes — `unicode_input` kitten |
| File transfer over the terminal | Missing | Yes — `transfer` kitten and file-transfer protocol |
| Text sizing protocol | Missing | Yes — Kitty created this protocol |
| Built-in themes | Yes — theme list in the binary | Yes — `themes` kitten |
| Embeddable terminal library | Yes — `libghostty` / `libghostty-vt` (C API) | Missing |
| Settings GUI | Yes — on macOS | Missing — text config file only |
| AppleScript / Apple Shortcuts | Yes — on macOS | Missing |
| systemd integration | Yes — on Linux (single instance, cgroup isolation) | Missing |
| Built-in crash reporter | Yes — Sentry envelope format, saved to disk | Missing |
| Mouse support | Yes | Yes |

## 2. Languages and scripts

### Ghostty

- **Zig** — the shared core. Terminal parser, terminal state, renderer,
  font system, GTK app, configuration. Located in `src/`.
- **Swift / SwiftUI** — the macOS application. Located in `macos/`.
- **C** — the `libghostty` public API. Header files in `include/`.
- **Objective-C** — small macOS integration parts.
- **GLSL** — GPU shaders for the renderers. Directory `src/renderer/shaders/`.
- **Python** — code generation helper `src/font/nerd_font_codegen.py`.
- Build system: **Zig build** (`build.zig`). Also CMake files for
  `libghostty` packaging.

### Kitty

- **Python** — the main application logic and UI. Package `kitty/`.
- **C** — the performance-critical parts. Rendering, parsing, data types.
  Files `kitty/*.c` and `kitty/*.h`.
- **Go** — the command-line kittens. Module `tools/` and kittens.
- **Objective-C** — macOS Cocoa integration. Files `kitty/cocoa_window.m`,
  `kitty/core_text.m`.
- **Slang** — GPU shaders (`kitty/shaders/*.slang`), compiled to GLSL by
  `slangc`.
- Build system: **`setup.py`** (Python) with a `Makefile`.

## 3. Supported platforms

### Ghostty

| Platform | Support |
| --- | --- |
| macOS | Yes — native SwiftUI app, Metal renderer, CoreText fonts |
| Linux | Yes — GTK4 / libadwaita app, OpenGL renderer, X11 and Wayland |
| Windows | Missing — no GUI app. The `libghostty-vt` library supports Windows |
| WebAssembly | The `libghostty-vt` library supports WebAssembly. No GUI app |

### Kitty

| Platform | Support |
| --- | --- |
| Linux | Yes — X11 and Wayland (both optional at build time) |
| macOS | Yes — Cocoa integration through Objective-C |
| Windows | Missing |
| BSD | Not an official target. Third-party ports exist in package repositories |

## 4. Additional features (second scan, 2026-11-23)

The first feature table did not list these features. Two search agents
scanned both projects. We checked the conflicts and the key claims by hand.

- "Yes" means the feature exists.
- "Partial" means only a part of the feature exists. The note tells which part.
- "Missing" means a search did not find it. Most searches used grep, so the
  feature can exist under a different name.
- "Unknown" means the search did not give a clear result.

Paths start at each project root (`../ghostty` or `../kitty`).

### 4.1 Protocols and escape sequences

| Feature | What it does | Ghostty | Kitty |
| --- | --- | --- | --- |
| OSC 133 semantic prompts | Marks prompt, input, and output zones. Part of shell integration. | Yes — `src/terminal/osc/parsers/semantic_prompt.zig` | Yes — `kitty/vt-parser.c` |
| OSC 7 working directory | The shell reports its current directory. | Yes — `src/terminal/osc/parsers/report_pwd.zig` | Yes — `kitty/vt-parser.c` |
| OSC 9;4 progress | A program shows a progress bar. | Yes — `src/terminal/osc/parsers/osc9.zig` | Yes — `kitty/progress.py` |
| OSC 7501 program status | A program reports idle, working, done, or error. | Partial — parser only; the app ignores it (`src/termio/stream_handler.zig`) | Yes — `docs/misc-protocol.rst` |
| OSC 22 pointer shapes | A program sets the mouse pointer shape. | Partial — set and reset only (`src/terminal/stream.zig`) | Yes — set, push, pop, query (`docs/pointer-shapes.rst`) |
| Color query, set, reset (OSC 4, 5, 10–19, 104, 105, 110–119) | A program reads or changes colors. | Yes — `src/terminal/osc/parsers/color.zig` | Yes — `kitty/vt-parser.c` |
| OSC 21 Kitty color protocol | Reads or sets colors with string keys. | Yes — `src/terminal/osc/parsers/kitty_color.zig` | Yes — `docs/color-stack.rst` |
| Color stack (XTPUSHCOLORS, OSC 30001/30101) | Saves and restores all colors on a stack. | Missing | Yes — `docs/color-stack.rst` |
| Kitty drag-and-drop (OSC 72) | Programs accept drops and start drags. | Partial — libghostty-vt only; the app ignores it (`src/termio/stream_handler.zig`) | Yes — `docs/dnd-protocol.rst` |
| OSC 1337 (iTerm2) subset | iTerm2 extensions. | Partial — `Copy`, `CurrentDir` only (`src/terminal/osc/parsers/iterm2.zig`) | Partial — `SetUserVar` only (`kitty/window.py`) |
| Glyph protocol (APC `25a1`) | A program registers custom glyphs. Ghostty extension. | Partial — parsed; no rendering found (`src/terminal/apc/glyph.zig`) | Missing |
| Multiple cursors | A program shows extra cursors. | Missing | Yes — `docs/multiple-cursors-protocol.rst` |
| Unscroll (`CSI n + T`) | Scrolls down and fills lines from the scrollback. | Missing | Yes — `docs/unscroll.rst` |
| Extended DECCARA | Applies any SGR style to a rectangle. | Missing | Yes — `docs/deccara.rst` |
| XTSAVE/XTRESTORE with no parameters | Saves and restores all modes. | Partial — listed modes only (`src/terminal/stream.zig`) | Yes — `docs/misc-protocol.rst` |
| SGR 221/222 | Resets bold and faint separately. | Missing | Yes — `docs/misc-protocol.rst` |
| Mouse-leave reporting | Reports when the mouse leaves the window. | Missing | Yes — `docs/misc-protocol.rst` |
| `CSI 22 J` | Moves the screen into the scrollback, then clears. | Yes — `src/terminal/csi.zig` | Yes — `docs/misc-protocol.rst` |
| Mode 1004 focus events | Tells the program about focus in and out. | Yes — `src/terminal/modes.zig` | Yes — `kitty/screen.c` |
| Mode 2004 bracketed paste | Puts markers around pasted text. | Yes — `src/terminal/modes.zig` | Yes — `kitty/screen.h` |
| Mode 2027 grapheme clustering | Uses Unicode grapheme widths. | Yes — `src/terminal/modes.zig` | Missing |
| Mode 2033 visibility reports | Tells the program if the window is visible. | Yes — `src/terminal/modes.zig` | Yes — `kitty/modes.h` |
| Mode 2048 in-band resize | Sends size changes in the data stream. | Yes — `src/terminal/modes.zig` | Yes — `kitty/modes.h` |
| XTGETTCAP | A program asks for terminfo values. | Yes — `src/terminal/dcs.zig` | Yes — also `kitty-query-*` keys (`docs/kittens/query_terminal.rst`) |
| DECRQSS | A program asks for current settings. | Yes — `src/terminal/dcs.zig` | Yes — `kitty/screen.c` |
| XTVERSION | A program asks for the terminal name and version. | Yes — `src/termio/stream_handler.zig` | Yes — `kitty/screen.c` |
| Size reports (`CSI 14/16/18 t`) | A program asks for window and cell size. | Yes — `src/terminal/size_report.zig` | Yes — `kitty/vt-parser.c` |
| Window resize by a program (`CSI 8 t`) | A program resizes the window. | Yes — off by default (`vt-window-resize-allowed`) | Missing — rejected on purpose (`kitty/vt-parser.c`) |
| Title report (`CSI 21 t`) | A program reads the title. | Yes — off by default (`title-report`) | Missing |
| Title stack (push/pop) | Saves and restores the title. | Partial — the app ignores it (`src/termio/stream_handler.zig`) | Yes — `kitty/vt-parser.c` |
| DECRQCRA / XTCHECKSUM | Checksum of a screen area. | Yes — off by default (`src/terminal/xt_checksum.zig`) | Missing |
| DECSLRM left/right margins | Sets left and right scroll margins. | Yes — `src/terminal/modes.zig` | Missing |
| Protected areas (DECSCA, SPA/EPA) | Protects cells from selective erase. | Yes — `src/terminal/stream.zig` | Missing |
| KAM keyboard lock | A program locks keyboard input. | Yes — off by default (`vt-kam-allowed`) | Missing |
| ENQ answerback | Replies to ENQ with a set string. | Yes — `enquiry-response` | Missing |
| XTSHIFTESCAPE | A program gets Shift with mouse clicks. | Yes — `mouse-shift-capture` | Missing |
| xterm modifyOtherKeys | xterm extended key reports. | Yes — `src/termio/stream_handler.zig` | Missing — rejected on purpose (`kitty/screen.c`) |
| tmux control mode | Shows `tmux -CC` windows as native windows. | Partial — parsed; window mapping is TODO (`src/terminal/tmux/control.zig`) | Missing |

Note: Ghostty also parses OSC 66 (text sizing) and OSC 99 (Kitty
notifications) but does not use them (`src/terminal/stream.zig`).

### 4.2 Rendering and visual

| Feature | What it does | Ghostty | Kitty |
| --- | --- | --- | --- |
| Background image | Shows an image behind the text. | Yes — `background-image` | Yes — `kitty/options/definition.py` |
| Background opacity and blur | Transparent, blurred window. A key toggles it. | Yes — `background-opacity`, `background-blur` | Yes — `kitty/options/definition.py` |
| Per-color transparent backgrounds | Only chosen cell colors are transparent. | Missing — all cells only | Yes — `kitty/options/definition.py` |
| Dim unfocused splits | Fades splits that do not have focus. | Yes — `unfocused-split-opacity` | Yes — `inactive_text_alpha` |
| Minimum contrast | Changes text color to keep it readable. | Yes — `minimum-contrast` | Yes — `text_fg_override_threshold` |
| 256-color palette generation | Builds colors 16–255 from the base 16. | Yes — `palette-generate` | Yes — `kitty/colors.c` |
| Display P3 color space | Uses Display P3 colors. | Yes — `window-colorspace` | Yes — `kitty/options/definition.py` |
| Wide-gamut config colors (OKLCH, LAB) | Perceptual color formats in the config. | Missing | Yes — `docs/wide-gamut-colors.rst` |
| Scrollbar | Shows and drags the scroll position. | Yes — `scrollbar` | Yes — `kitty/options/definition.py` |
| Link target preview | Shows the URL on hover. | Yes — `link-previews` | Yes — `show_hyperlink_targets` |
| Resize overlay | Shows the grid size during a resize. | Yes — `resize-overlay` | Unknown |
| Bell handling | Audio, visual, urgency, title mark. | Partial — no command on bell (`bell-features`) | Yes — also a command on bell |
| Cursor trail | Animates a trail behind the cursor. | Missing — custom shaders can do it | Yes — `cursor_trail` |
| Window logo | Draws an image over each window. | Missing | Yes — `window_logo_path` |
| Blinking text (SGR 5) | Renders blinking text. | Partial — parsed, not rendered | Yes — `docs/changelog.rst` |
| Terminal inspector | A debug view of terminal state. | Yes — `src/inspector/Inspector.zig` | Partial — `kitty/debug_config.py` only |

### 4.3 Windowing and UI

| Feature | What it does | Ghostty | Kitty |
| --- | --- | --- | --- |
| Undo/redo close | Brings back a closed window, tab, or split. | Yes — macOS (`undo-timeout`) | Missing |
| Split zoom | One split fills the tab. | Yes — `toggle_split_zoom` | Yes — stack layout |
| Drag to rearrange splits | Moves splits with the mouse. | Yes — `drag-handle` | Yes — `kitty/options/definition.py` |
| Drag tabs and windows | Reorders or detaches with the mouse. | Yes — GTK (`src/apprt/gtk/class/window.zig`) | Yes — `docs/overview.rst` |
| Detach to new OS window | Moves a tab or window to a new OS window. | Partial — tabs only (`move_tab_to_new_window`) | Yes — `kitty/boss.py` |
| Tab overview / chooser | Shows all tabs to pick one. | Yes — GTK (`toggle_tab_overview`) | Partial — `select_tab` |
| Restore after relaunch or logout | Restores windows after restart. | Partial — macOS only (`window-save-state`) | Yes — `restore_session_after_logout` |
| Session switching and saving | Switches sessions and saves the current state. | Missing | Yes — `docs/sessions.rst` |
| Float on top | Keeps the window above others. | Yes — macOS | Missing |
| Show/hide all windows | One action hides or shows all windows. | Yes — `toggle_visibility` | Partial — macOS only |
| Read-only mode | Blocks input to the program. | Yes — `toggle_readonly` | Missing |
| Rename title | The user renames a tab or window. | Yes — `prompt_*_title` | Yes — `kitty/options/definition.py` |
| Tab colors | The user picks a tab color. | Yes — macOS | Yes — `kitty/rc/set_tab_color.py` |
| Title bar per split | Shows a title bar on each split. | Missing | Yes — `kitty/options/definition.py` |
| Tab bar styles and templates | Powerline and other tab styles. | Missing — native tabs | Yes — `kitty/options/definition.py` |
| Overlay windows | Opens a program on top of the current window. | Missing | Yes — `kitty/launch.py` |
| `launch` action | Runs a program in a new window, tab, or overlay, with screen text as stdin. | Partial — `+new-window` only | Yes — `docs/launch.rst` |
| Visual window select | Focuses a window by pressing its shown letter. | Missing | Yes — `kitty/tabs.py` |
| Interactive resize mode | Resizes windows with keys in a mode. | Missing — `resize_split` only | Yes — `kittens/resize_window/` |
| Right-click context menu | A menu on right click. | Yes — `right-click-action` | Missing |
| Close confirmation | Asks before it closes a running process. | Yes — `confirm-close-surface` | Yes — `kitty/options/definition.py` |
| Quit after last window | Quits when the last window closes. | Yes | Yes |
| Focus follows mouse | Focus moves to the split under the mouse. | Yes | Yes |
| Inherit working directory | New tabs and splits open in the current directory. | Yes — `*-inherit-working-directory` | Yes — `launch --cwd` |
| Command-finished notification | Notifies when a long command ends. | Yes — `notify-on-command-finish` | Yes — `kitty/options/definition.py` |
| Hold after exit | Keeps the window open after the program exits. | Yes — `wait-after-command` | Yes — `--hold` |
| In-app notices (toasts) | Small messages inside the app. | Yes — GTK (`app-notifications`) | Missing |
| Config error display | Shows config errors in the UI. | Yes — GTK and macOS dialogs | Yes — `kitty/boss.py` |
| Key sequence indicator | Shows the keys pressed so far. | Yes — GTK | Partial — mode in tab title |
| GUI translations | The UI in many languages. | Yes — 34 files in `po/` | Missing |
| On-screen keyboard | Opens the OS on-screen keyboard. | Yes — GTK | Missing |

### 4.4 Input, keyboard, and mouse

| Feature | What it does | Ghostty | Kitty |
| --- | --- | --- | --- |
| Key sequences | Shortcuts with several keys, such as `ctrl+a>n`. | Yes — `keybind` | Yes — `docs/mapping.rst` |
| Key tables (modal keys) | Named sets of shortcuts. | Yes — `activate_key_table` | Yes — `docs/mapping.rst` |
| Chained actions | One key runs several actions. | Yes — `chain` | Yes — `combine` |
| Keybind prefixes | Pass the key through, or bind only if the action can run. | Yes — `unconsumed:`, `performable:` | Partial |
| Conditional mappings | A shortcut works only in matching windows. | Missing | Yes — `docs/mapping.rst` |
| Action aliases | The user names custom actions. | Missing | Yes — `kitty/options/definition.py` |
| Non-Latin layout shortcuts | Shortcuts work on non-Latin layouts. | Partial — physical keys | Yes — `docs/mapping.rst` |
| Modifier remap | One modifier acts as another. | Yes — `key-remap` | Yes — `remap_modifiers` |
| Option as Alt (macOS) | The Option key works as Alt. | Yes — `macos-option-as-alt` | Yes — `kitty/options/definition.py` |
| Send text or keys | A shortcut sends bytes to the program. | Yes — `text`, `csi`, `esc` | Yes — `docs/mapping.rst` |
| Global keybinds | Shortcuts that work without focus. Uses the macOS event tap, the XDG portal, and a Wayland protocol. | Yes — `src/apprt/gtk/class/global_shortcuts.zig`, `macos/Sources/Features/Global Keybinds/` | Missing |
| Keyboard grab | Takes all keys, including OS shortcuts. | Missing | Yes — `kitty/boss.py` |
| Secure keyboard entry (macOS) | Blocks other apps from reading keys. | Yes — also auto-detect at password prompts | Partial — manual only |
| Keyboard text selection | Changes the selection with keys. | Yes — `adjust_selection` | Missing |
| Mouse reporting toggle | Stops programs from taking the mouse. | Yes — `toggle_mouse_reporting` | Partial — grabbed/ungrabbed mouse maps |
| Click to move cursor at prompt | A click moves the shell cursor. Needs OSC 133. | Yes — `cursor-click-to-move` | Yes — `kitty/window.py` |
| Hide mouse while typing | Hides the pointer while the user types. | Yes | Yes |
| Copy on select | Copies the selection automatically. | Yes | Yes |
| Paste protection | Asks before an unsafe paste. | Yes — `clipboard-paste-protection` | Yes — `paste_actions` (more options) |
| Copy with formatting | Copies with ANSI codes or HTML. | Yes — `copy_to_clipboard` formats | Yes — `kitty/window.py` |
| Clipboard codepoint map | Replaces chosen characters on copy. | Yes — `clipboard-codepoint-map` | Missing |
| Named copy buffers | Many private clipboards. | Missing | Yes — `docs/overview.rst` |
| URL detection | URLs are clickable without OSC 8. | Yes | Yes |
| Regex links | Text that matches a regex is clickable. | Partial — the `link` option "can't currently be set" (`src/config/Config.zig`) | Yes — `detect_url_regex` |
| Open actions | Rules for what a link click does. | Missing | Yes — `docs/open_actions.rst` |
| Drag text and URLs out | Drags a selection to other apps. | Missing | Yes — `docs/changelog.rst` |
| IME composition | Shows preedit text for CJK input methods. | Yes — `src/Surface.zig` | Yes — `glfw/ibus_glfw.c`, `glfw/wl_text_input.c` |
| Marks | Highlights text that matches a regex. | Missing | Yes — `docs/marks.rst` |

### 4.5 Fonts and text

| Feature | What it does | Ghostty | Kitty |
| --- | --- | --- | --- |
| Built-in default font | A font ships in the binary (JetBrains Mono). | Yes — `src/font/embedded.zig` | Missing |
| Built-in Nerd Font symbols | Icons work without patched fonts. | Yes — `src/font/SharedGridSet.zig` | Yes — `setup.py` |
| Built-in emoji font | Noto emoji fonts as the fallback. | Yes — `src/font/embedded.zig` | Missing |
| System font fallback | Finds a system font for missing glyphs. | Yes — `src/font/CodepointResolver.zig` | Yes — `kitty/fonts.c` |
| Codepoint-to-font map | Uses a chosen font for chosen ranges. | Yes — `font-codepoint-map` | Yes — `symbol_map` |
| OpenType features and variable fonts | Glyph variants and font axes. | Yes — `font-feature`, `font-variation` | Yes — `kitty/options/definition.py` |
| Synthetic bold and italic | Makes missing styles from the regular face. | Yes — `font-synthetic-style` | Yes — `kitty/fonts/common.py` |
| Font metric changes | Changes cell size, baseline, underline position. | Yes — `adjust-*` | Yes — `modify_font` |
| Thicker strokes (macOS) | Draws thicker font strokes. | Yes — `font-thicken` | Yes — `kitty/options/definition.py` |
| Font size change at runtime | Keys change the font size. | Yes — `increase_font_size` | Yes — `kitty/boss.py` |
| Font chooser | An interactive font picker with preview. | Partial — `+list-fonts` CLI only | Yes — `choose-fonts` kitten |
| COLRv1 color fonts | Modern color font format. | Unknown | Yes — Linux (`docs/changelog.rst`) |

### 4.6 CLI and tools

| Feature | What it does | Ghostty | Kitty |
| --- | --- | --- | --- |
| List fonts | Lists the fonts the terminal finds. | Yes — `+list-fonts` | Yes — `kitty/entry_points.py` |
| List keybinds | Lists active shortcuts. | Yes — `+list-keybinds` | Partial — `kitty/debug_config.py` |
| List actions | Lists all actions. | Yes — `+list-actions` | Unknown |
| List themes with preview | Browses themes. | Yes — `+list-themes` | Yes — `themes` kitten |
| Show config | Prints the current config. | Yes — `+show-config` | Yes — `kitty/debug_config.py` |
| Explain config | Prints the docs for one option. | Yes — `+explain-config` | Missing |
| Edit config | Opens the config in an editor. | Yes — `+edit-config` | Yes — action in `kitty/boss.py` |
| Validate config | Checks a config file. | Yes — `+validate-config` | Unknown |
| Show font for a codepoint | Shows which font draws a character. | Yes — `+show-face` | Partial — `--debug-font-fallback` |
| Key inspector | Shows the codes a key sends. | Yes — inspector key widget | Yes — `show_key` kitten |
| Control a running instance | New window or tab from the CLI. | Yes — `src/apprt/gtk/ipc/` | Yes — remote control |
| Shell completions | Completions for bash, zsh, fish. | Yes — `src/extra/` | Yes — `tools/cmd/completion/` |
| Editor syntax files | Vim and Sublime syntax for the config. | Yes — `src/extra/vim.zig` | Missing |
| Image viewer (`icat`) | Shows images from the shell. | Missing | Yes — kitten |
| File picker (`choose-files`) | Fuzzy file picker with preview. | Missing | Yes — kitten |
| Desktop panels (`panel`) | Docks or wallpaper from terminal programs. | Missing | Yes — kitten |
| XDG portal backend (`desktop-ui`) | File dialogs and color scheme for the desktop. | Missing | Yes — kitten |
| Drag and drop from the shell (`dnd`) | Drags files to GUI apps, also over SSH. | Missing | Yes — kitten |
| Remote file (`remote_file`) | Opens files on an SSH host with a click. | Missing | Yes — kitten |
| Hyperlinked grep | Clickable ripgrep results. | Missing | Yes — kitten |
| Edit in terminal (`edit-in-kitty`) | Edits a file in an overlay, also over SSH. | Missing | Yes — `tools/cmd/edit_in_kitty/` |
| Clone shell (`clone-in-kitty`) | Copies the shell state to a new window. | Missing | Yes — `docs/shell-integration.rst` |
| Notify and clipboard CLIs | Shell commands for notifications and the clipboard. | Missing | Yes — kittens |

### 4.7 Platform integration

| Feature | What it does | Ghostty | Kitty |
| --- | --- | --- | --- |
| Update check | Checks for new versions. | Yes — `Config.zig` | Yes — `kitty/update_check.py` |
| Auto-update (macOS) | Downloads and installs updates (Sparkle). | Yes — `macos/Sources/Features/Update/` | Partial — check only |
| macOS Services | Opens the terminal from Finder. | Yes | Yes |
| Dock drop (macOS) | A file dropped on the dock icon opens a tab or window. | Yes | Yes |
| Custom app icon (macOS) | Icon variants. | Yes | Yes |
| Hide dock icon (macOS) | Removes the dock icon. | Yes | Yes |
| Titlebar proxy icon (macOS) | Shows the current folder icon in the titlebar. | Yes | Missing |
| Titlebar styles (macOS) | Native, transparent, or hidden titlebar. | Yes | Partial |
| Non-native fullscreen (macOS) | Fast fullscreen with no animation. | Yes | Yes |
| macOS custom menu items | Adds entries to the menu bar. | Missing | Yes — `kitty/options/definition.py` |
| Dock badge on bell (macOS) | Shows a badge on the dock icon. | Yes | Yes |
| File manager "Open in" (Linux) | Nautilus and Dolphin menu entries. | Yes — `dist/linux/` | Missing |
| Single-instance mode | One process serves all windows. | Yes — `gtk-single-instance` | Yes — `kitty/utils.py` |
| D-Bus activation (Linux) | D-Bus can start the terminal. | Yes — `dist/linux/app.desktop.in` | Missing |

### 4.8 Config and other

| Feature | What it does | Ghostty | Kitty |
| --- | --- | --- | --- |
| Light/dark theme pair | One theme for each OS mode. | Yes — `theme = light:X,dark:Y` | Yes — `kitty/colors.py` |
| Config includes | A config file loads other files. | Yes — `config-file` | Yes — `kitty/conf/utils.py` |
| Config reload | Reloads the config while it runs. | Yes — `reload_config` | Yes — `kitty/child-monitor.c` |
| Auto reload on file change | Reloads when the file changes. | Missing | Yes — `kitty/options/definition.py` |
| Generated config (`geninclude`) | A program's output becomes config. | Missing | Yes — `kitty/conf/utils.py` |
| Startup input | Writes data to the program at start. | Yes — `input` | Unknown |
| Scrollback compression | Compresses idle scrollback. | Yes — `src/terminal/compress.zig` | Missing |
| Save scrollback to a file | Writes screen or scrollback to a file. | Yes — `write_scrollback_file` | Yes — `docs/pipe.rst` |
| Pipe screen to a program | Sends screen text to a program's stdin. | Missing | Yes — `docs/pipe.rst` |
| Scrollback in a pager | Opens the scrollback in `less`. | Partial — `write_scrollback_file:open` | Yes — `kitty/options/definition.py` |
| Own terminfo entry | Ships its own terminfo entry. | Yes — `xterm-ghostty` | Yes — `kitty/terminfo.py` |
| Watchers | Python scripts run on window events. | Missing | Yes — `docs/launch.rst` |
| Custom kittens | Python plugins with full terminal access. | Missing | Yes — `docs/kittens/custom.rst` |

## Source verification

We verified the facts above in these locations:

- Ghostty renderers: `../ghostty/src/renderer/Metal.zig`,
  `../ghostty/src/renderer/OpenGL.zig`
- Ghostty platform apps: `../ghostty/src/apprt/` (GTK, embedded),
  `../ghostty/macos/` (Swift)
- Ghostty Kitty-graphics support: `../ghostty/src/terminal/kitty.zig`
- Ghostty notifications: `../ghostty/src/terminal/osc/parsers/`
  (`kitty_desktop_notification.zig`, `osc9.zig`, `rxvt_extension.zig`)
- Ghostty quick terminal: `../ghostty/src/config/Config.zig`
  (`toggle_quick_terminal`)
- Ghostty Sixel check: only an enum value in
  `../ghostty/src/terminal/device_attributes.zig`. No Sixel parser exists.
- Ghostty license: `../ghostty/LICENSE` — MIT
- Kitty languages: `../kitty/docs/overview.rst` — "C, Python and Go"
- Kitty layouts: `../kitty/docs/overview.rst` — 7 layouts listed
- Kitty kittens: directory `../kitty/kittens/`
- Kitty remote control: `../kitty/docs/remote-control.rst`,
  `../kitty/docs/rc_protocol.rst`
- Kitty platforms: `../kitty/docs/build.rst` — Linux (X11, Wayland) and macOS
- Kitty Sixel check: no Sixel code found in the repository
- Kitty license: `../kitty/LICENSE` — GNU GPL v3
- Kitty shaders: `../kitty/kitty/shaders/*.slang`; custom shaders in
  `../kitty/docs/custom-shaders.rst` (since 0.49.0)
- Ghostty OSC handlers that the app does not use:
  `../ghostty/src/termio/stream_handler.zig` (title stack, `kitty_dnd`,
  `program_status`) and `../ghostty/src/terminal/stream.zig`
  (`kitty_text_sizing`, `kitty_desktop_notification`)
- Ghostty regex links: `../ghostty/src/config/Config.zig` (`link` option,
  "TODO: This can't currently be set!")
- Kitty modifier remap: `remap_modifiers` in
  `../kitty/kitty/options/definition.py`
- Kitty regex links: `detect_url_regex` in
  `../kitty/kitty/options/definition.py`
- Kitty restore after logout: `../kitty/docs/sessions.rst`
  (`restore_session_after_logout`)
