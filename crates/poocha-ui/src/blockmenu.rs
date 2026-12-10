//! The block context menu (features 56, 57, and 60).
//!
//! A right press on a block row (or Ctrl+Shift+M) opens the menu at
//! the cursor. The menu shows the block status (exit code, run time,
//! start time) and the block actions: collapse, copy, re-run, and
//! the error actions of a failed block. The app owns the menu state;
//! this module only draws the open menu.

use egui::Context;

use crate::text::{TextKey, text};

/// The data the menu shows. The app builds it from the
/// `CommandBlock` of the core.
pub struct BlockMenuData {
    /// The command line of the block (OSC 133 `cmdline`).
    pub command: String,
    /// The exit status, or `None` while the command runs.
    pub exit_status: Option<i32>,
    /// The run time in milliseconds, or `None` while the command
    /// runs. The menu reads it live, so the duration of a running
    /// command updates.
    pub run_time_ms: Option<u64>,
    /// The formatted local start time ("HH:MM"). The app computes it
    /// once when the menu opens (the formatting runs the platform
    /// `date` command, which must not run on the render path). Empty
    /// when the block has no start time.
    pub start_time: String,
    /// True when the block is collapsed.
    pub collapsed: bool,
    /// True when the block ended with a non-zero exit status.
    pub failed: bool,
}

/// The action a menu click triggers. The app runs the action and
/// closes the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockMenuAction {
    /// Collapses or expands the block.
    Collapse(bool),
    /// Copies the command row text to the clipboard.
    CopyCommand,
    /// Copies the output text to the clipboard.
    CopyOutput,
    /// Copies the command row and the output to the clipboard.
    CopyBlock,
    /// Writes the command line to the shell again.
    Rerun,
    /// Copies the error text to the clipboard (release 1: the whole
    /// output).
    CopyError,
    /// Opens a web search for the first output line.
    SearchWeb,
}

/// Draws the open block menu at `pos` (window points). Returns the
/// clicked action.
pub fn show(ctx: &Context, pos: (f32, f32), data: &BlockMenuData) -> Option<BlockMenuAction> {
    let mut action = None;
    egui::Area::new(egui::Id::unique("block_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(pos.0, pos.1))
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(status_line(data));
                ui.separator();
                let collapse_text = if data.collapsed {
                    text(TextKey::BlockMenuExpand)
                } else {
                    text(TextKey::BlockMenuCollapse)
                };
                if ui.button(collapse_text).clicked() {
                    action = Some(BlockMenuAction::Collapse(!data.collapsed));
                }
                if ui.button(text(TextKey::BlockMenuCopyCommand)).clicked() {
                    action = Some(BlockMenuAction::CopyCommand);
                }
                if ui.button(text(TextKey::BlockMenuCopyOutput)).clicked() {
                    action = Some(BlockMenuAction::CopyOutput);
                }
                if ui.button(text(TextKey::BlockMenuCopyBlock)).clicked() {
                    action = Some(BlockMenuAction::CopyBlock);
                }
                if ui.button(text(TextKey::BlockMenuRerun)).clicked() {
                    action = Some(BlockMenuAction::Rerun);
                }
                if data.failed {
                    ui.separator();
                    if ui.button(text(TextKey::BlockMenuCopyError)).clicked() {
                        action = Some(BlockMenuAction::CopyError);
                    }
                    if ui.button(text(TextKey::BlockMenuSearchWeb)).clicked() {
                        action = Some(BlockMenuAction::SearchWeb);
                    }
                }
            });
        });
    action
}

/// True when the open menu must close: the user pressed Escape, or
/// pressed the primary button outside the menu. Call after `show`, so
/// the menu area of this frame counts as inside.
pub fn should_close(ctx: &Context) -> bool {
    // `is_pointer_over_egui` reads the input, so it must run outside
    // the `input` closure (a nested read would deadlock).
    let (escape, primary_press) = ctx.input(|input| {
        (
            input.key_pressed(egui::Key::Escape),
            input.pointer.button_pressed(egui::PointerButton::Primary),
        )
    });
    escape || (primary_press && !ctx.is_pointer_over_egui())
}

/// The status line: the exit code (or "running"), the run time, and
/// the start time.
fn status_line(data: &BlockMenuData) -> String {
    let mut line = match data.exit_status {
        Some(code) => format!("{} {code}", text(TextKey::BlockMenuExitCode)),
        None => text(TextKey::BlockMenuRunning).to_string(),
    };
    if let Some(run_time_ms) = data.run_time_ms {
        line.push_str(&format!(" · {}", run_time_text(run_time_ms)));
    }
    if !data.start_time.is_empty() {
        line.push_str(&format!(" · {}", data.start_time));
    }
    line
}

/// Formats a run time as "12 s", or "1 m 3 s" at one minute or more.
fn run_time_text(run_time_ms: u64) -> String {
    let seconds = run_time_ms / 1000;
    if seconds < 60 {
        format!("{seconds} s")
    } else {
        format!("{} m {} s", seconds / 60, seconds % 60)
    }
}

/// Formats an epoch time as local "HH:MM". std has no local time zone
/// support and the project adds no dependencies, so the platform time
/// command does the conversion. Falls back to UTC when the platform
/// gives no answer. This runs a subprocess, so the app calls it once
/// when the menu opens; it must not run on the render path.
pub fn local_hhmm(epoch_ms: u64) -> String {
    platform_hhmm(epoch_ms).unwrap_or_else(|| utc_hhmm(epoch_ms))
}

/// The local "HH:MM" of an epoch time from `date` (GNU syntax), or
/// `None` when the command is missing or fails.
#[cfg(target_os = "linux")]
fn platform_hhmm(epoch_ms: u64) -> Option<String> {
    command_stdout(
        std::process::Command::new("date")
            .arg("-d")
            .arg(format!("@{}", epoch_ms / 1000))
            .arg("+%H:%M"),
    )
}

/// The local "HH:MM" of an epoch time from `date` (BSD syntax), or
/// `None` when the command is missing or fails.
#[cfg(target_os = "macos")]
fn platform_hhmm(epoch_ms: u64) -> Option<String> {
    command_stdout(
        std::process::Command::new("date")
            .arg("-r")
            .arg((epoch_ms / 1000).to_string())
            .arg("+%H:%M"),
    )
}

/// Windows has no quiet command for the conversion (a PowerShell call
/// would flash a console window), so release 1 shows UTC on Windows.
#[cfg(target_os = "windows")]
fn platform_hhmm(_epoch_ms: u64) -> Option<String> {
    None
}

/// Runs the command and returns its trimmed stdout when it succeeds.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn command_stdout(command: &mut std::process::Command) -> Option<String> {
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?.trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

/// Formats an epoch time as UTC "HH:MM" (pure arithmetic).
fn utc_hhmm(epoch_ms: u64) -> String {
    let seconds = epoch_ms / 1000;
    format!("{:02}:{:02}", (seconds / 3600) % 24, (seconds / 60) % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_time_formats_seconds_and_minutes() {
        assert_eq!(run_time_text(0), "0 s");
        assert_eq!(run_time_text(12_000), "12 s");
        assert_eq!(run_time_text(59_999), "59 s");
        assert_eq!(run_time_text(60_000), "1 m 0 s");
        assert_eq!(run_time_text(63_000), "1 m 3 s");
        assert_eq!(run_time_text(3_725_000), "62 m 5 s");
    }

    #[test]
    fn utc_fallback_formats_hours_and_minutes() {
        assert_eq!(utc_hhmm(0), "00:00");
        // 2024-04-05 14:22:30 UTC.
        assert_eq!(utc_hhmm(1_712_326_950_000), "14:22");
        assert_eq!(utc_hhmm(86_399_000), "23:59");
    }
}
