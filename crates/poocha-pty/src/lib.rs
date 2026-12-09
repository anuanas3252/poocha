//! poocha-pty: the thin PTY layer.
//!
//! Unix: `nix` for the system calls. Windows: the system ConPTY.
//! This crate owns the PTY. Other poocha crates do not.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use unix::Pty;
#[cfg(windows)]
pub use windows::Pty;

use std::ffi::OsString;
use std::path::PathBuf;

/// The size of the terminal in cells and pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PtySize {
    pub rows: u16,
    pub cols: u16,
    pub width_px: u16,
    pub height_px: u16,
}

impl PtySize {
    /// A size in cells, with no pixel size.
    pub fn cells(rows: u16, cols: u16) -> Self {
        PtySize {
            rows,
            cols,
            width_px: 0,
            height_px: 0,
        }
    }
}

/// A command to run in the PTY.
#[derive(Debug, Clone)]
pub struct Command {
    /// The program to run. The OS searches `PATH` for a bare name.
    pub program: OsString,
    /// The arguments, without the program name.
    pub args: Vec<OsString>,
    /// Extra environment variables. They override the inherited ones.
    pub env: Vec<(OsString, OsString)>,
    /// The working directory. `None` keeps the current directory.
    pub cwd: Option<PathBuf>,
}

impl Command {
    /// A command for the user's default shell.
    pub fn shell() -> Self {
        Command {
            program: default_shell(),
            args: Vec::new(),
            env: Vec::new(),
            cwd: None,
        }
    }
}

/// The user's default shell.
#[cfg(unix)]
fn default_shell() -> OsString {
    std::env::var_os("SHELL").unwrap_or_else(|| OsString::from("/bin/sh"))
}

/// The user's default shell on Windows.
#[cfg(windows)]
fn default_shell() -> OsString {
    std::env::var_os("COMSPEC").unwrap_or_else(|| OsString::from("cmd.exe"))
}
