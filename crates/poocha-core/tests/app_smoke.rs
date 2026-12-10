#![cfg(unix)]
//! Headless app smoke tests for the M2 app list.
//! Each test runs a real program on a PTY. It feeds the program output
//! into the poocha terminal core. It checks the screen text and the exit
//! status. These tests cover protocol compatibility. The window checks
//! are manual.

use std::ffi::CString;
use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use nix::poll::{PollFd, PollFlags, poll};
use nix::pty::openpty;
use nix::sys::signal::{Signal, kill};
use nix::sys::wait::{WaitPidFlag, WaitStatus, waitpid};
use nix::unistd::{ForkResult, Pid, execve, fork, setsid};
use poocha_core::terminal::{Terminal, TerminalEvent};

const ROWS: usize = 24;
const COLS: usize = 80;

/// A running program on a PTY, with its output in a terminal core.
struct App {
    master: File,
    child: Pid,
    terminal: Terminal,
    exit_status: Option<i32>,
}

impl App {
    /// The visible screen as text, one line per row.
    fn screen_text(&self) -> String {
        let mut text = String::new();
        for row in 0..ROWS {
            text.push_str(&self.terminal.row_text(row));
            text.push('\n');
        }
        text
    }

    /// Read the child exit status once, if it exited.
    fn try_reap(&mut self) -> Option<i32> {
        if let Some(status) = self.exit_status {
            return Some(status);
        }
        match waitpid(self.child, Some(WaitPidFlag::WNOHANG)) {
            Ok(WaitStatus::Exited(_, status)) => {
                self.exit_status = Some(status);
                Some(status)
            }
            Ok(WaitStatus::Signaled(_, signal, _)) => {
                self.exit_status = Some(-(signal as i32));
                self.exit_status
            }
            _ => None,
        }
    }

    /// Read and parse program output for the given time.
    /// Send terminal replies back to the program. Return true if the
    /// program exited.
    fn pump(&mut self, duration: Duration) -> bool {
        let deadline = Instant::now() + duration;
        while Instant::now() < deadline {
            if self.try_reap().is_some() {
                return true;
            }
            let mut poll_fd = PollFd::new(self.master.as_fd(), PollFlags::POLLIN);
            if poll(std::slice::from_mut(&mut poll_fd), 50u16).unwrap() == 0 {
                continue;
            }
            let mut chunk = [0; 8192];
            let count = match self.master.read(&mut chunk) {
                Ok(0) => break,
                Ok(count) => count,
                Err(error) if error.kind() == ErrorKind::WouldBlock => continue,
                // EIO: the child closed the PTY slave side.
                Err(error) if error.raw_os_error() == Some(5) => break,
                Err(error) => panic!("read app: {error}"),
            };
            for event in self.terminal.feed(&chunk[..count], 0) {
                if let TerminalEvent::Reply(reply) = event {
                    self.master.write_all(&reply).unwrap();
                }
            }
        }
        self.try_reap().is_some()
    }

    /// Send key input to the program.
    fn send(&mut self, bytes: &[u8]) {
        self.master.write_all(bytes).unwrap();
    }

    /// Wait until the screen contains the text, or fail.
    fn wait_screen(&mut self, needle: &str, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            self.pump(Duration::from_millis(100));
            if self.screen_text().contains(needle) {
                return;
            }
        }
        let _ = kill(self.child, Signal::SIGKILL);
        panic!("screen did not show {needle:?}:\n{}", self.screen_text());
    }

    /// Wait for the program to exit, or kill it and fail.
    fn wait_exit(&mut self, timeout: Duration) -> i32 {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if let Some(status) = self.try_reap() {
                return status;
            }
            self.pump(Duration::from_millis(100));
        }
        let _ = kill(self.child, Signal::SIGKILL);
        panic!("app did not exit:\n{}", self.screen_text());
    }
}

/// Compile the poocha terminfo entry into a fresh directory.
/// Programs need it when TERM=poocha. Tests run in parallel in one
/// process, so each test gets its own directory.
fn compile_terminfo(name: &str) -> Option<PathBuf> {
    let directory = temp_path(&format!("terminfo-{name}"));
    std::fs::create_dir_all(&directory).ok()?;
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../terminfo/poocha");
    let status = Command::new("tic")
        .arg("-x")
        .arg("-o")
        .arg(&directory)
        .arg(&source)
        .status()
        .ok()?;
    if status.success() {
        Some(directory)
    } else {
        let _ = std::fs::remove_dir_all(&directory);
        None
    }
}

/// Find a program on PATH.
fn find_on_path(name: &str) -> Option<CString> {
    let search = std::env::var_os("PATH")?;
    std::env::split_paths(&search)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
        .and_then(|candidate| CString::new(candidate.into_os_string().into_vec()).ok())
}

/// A temp file path that no other test run uses.
fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("poocha-app-smoke-{}-{name}", std::process::id()))
}

/// Spawn a program on a PTY with TERM=poocha.
fn spawn(path: &CString, args: &[CString], terminfo: &Path, home: &Path) -> App {
    let pty = openpty(None, None).expect("open a test PTY");
    let slave_fd = pty.slave.as_raw_fd();
    unsafe {
        let size = nix::libc::winsize {
            ws_row: ROWS as u16,
            ws_col: COLS as u16,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        nix::libc::ioctl(slave_fd, nix::libc::TIOCSWINSZ as _, &size);
    }
    let master = pty.master;
    let child = match unsafe { fork() } {
        Ok(ForkResult::Child) => {
            drop(master);
            setsid().expect("start a PTY session");
            unsafe {
                // The request type is u32 on macOS and c_ulong on Linux.
                nix::libc::ioctl(slave_fd, nix::libc::TIOCSCTTY as _, 0);
                nix::libc::dup2(slave_fd, 0);
                nix::libc::dup2(slave_fd, 1);
                nix::libc::dup2(slave_fd, 2);
                nix::libc::close(slave_fd);
            }
            let environment = [
                CString::new(format!(
                    "PATH={}",
                    std::env::var("PATH").unwrap_or_default()
                ))
                .unwrap(),
                CString::new("TERM=poocha").unwrap(),
                CString::new(format!("TERMINFO={}", terminfo.display())).unwrap(),
                CString::new(format!("HOME={}", home.display())).unwrap(),
                CString::new("LC_ALL=C").unwrap(),
            ];
            execve(path, args, &environment).expect("start the app");
        }
        Ok(ForkResult::Parent { child }) => child,
        Err(error) => panic!("fork app: {error}"),
    };
    drop(pty.slave);
    App {
        master: File::from(master),
        child,
        terminal: Terminal::new(ROWS, COLS, 200),
        exit_status: None,
    }
}

fn arg(text: &str) -> CString {
    CString::new(text).unwrap()
}

#[test]
fn less_shows_a_file_and_quits() {
    let Some(terminfo) = compile_terminfo("less") else {
        return;
    };
    let Some(less) = find_on_path("less") else {
        return;
    };
    let home = temp_path("home-less");
    std::fs::create_dir_all(&home).unwrap();
    let file = temp_path("less.txt");
    std::fs::write(&file, "LESSMARK one\nLESSMARK two\nLESSMARK three\n").unwrap();

    let mut app = spawn(
        &less,
        &[arg("less"), arg(file.to_str().unwrap())],
        &terminfo,
        &home,
    );
    app.wait_screen("LESSMARK one", Duration::from_secs(10));
    app.send(b"q");
    assert_eq!(app.wait_exit(Duration::from_secs(5)), 0);

    let _ = std::fs::remove_file(&file);
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&terminfo);
}

#[test]
fn vim_edits_a_file_and_saves() {
    let Some(terminfo) = compile_terminfo("vim") else {
        return;
    };
    let Some(vi) = find_on_path("vi") else {
        return;
    };
    let home = temp_path("home-vim");
    std::fs::create_dir_all(&home).unwrap();
    let file = temp_path("vim.txt");

    let mut app = spawn(
        &vi,
        &[arg("vi"), arg(file.to_str().unwrap())],
        &terminfo,
        &home,
    );
    // Vim shows the new-file notice with the file name at the bottom
    // line. The notice text differs between Vim builds, so wait for
    // the file name.
    app.wait_screen("vim.txt", Duration::from_secs(10));
    app.send(b"iHello poocha vim\x1b");
    std::thread::sleep(Duration::from_millis(300));
    app.pump(Duration::from_millis(300));
    app.send(b":wq\r");
    assert_eq!(app.wait_exit(Duration::from_secs(10)), 0);
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(text.trim_end(), "Hello poocha vim");

    let _ = std::fs::remove_file(&file);
    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&terminfo);
}

#[test]
fn tmux_runs_a_session() {
    let Some(terminfo) = compile_terminfo("tmux") else {
        return;
    };
    let Some(tmux) = find_on_path("tmux") else {
        return;
    };
    let home = temp_path("home-tmux");
    std::fs::create_dir_all(&home).unwrap();
    let socket = format!("poocha-smoke-{}", std::process::id());

    let mut app = spawn(
        &tmux,
        &[
            arg("tmux"),
            arg("-L"),
            arg(&socket),
            arg("new-session"),
            arg("echo TMUXOK; sleep 30"),
        ],
        &terminfo,
        &home,
    );
    app.wait_screen("TMUXOK", Duration::from_secs(10));
    // The tmux status line is on the last row. It shows the window list.
    let last_row = app.terminal.row_text(ROWS - 1);
    assert!(last_row.contains("[0]"), "no tmux status line: {last_row}");

    // Kill the tmux server. The client then exits.
    let _ = Command::new("tmux")
        .args(["-L", &socket, "kill-server"])
        .status();
    app.wait_exit(Duration::from_secs(5));

    let _ = std::fs::remove_dir_all(&home);
    let _ = std::fs::remove_dir_all(&terminfo);
}
