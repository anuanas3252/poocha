#![cfg(unix)]

use std::ffi::CString;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::ffi::OsStringExt;
use std::time::{Duration, Instant};

use nix::poll::{PollFd, PollFlags, poll};
use nix::pty::openpty;
use nix::sys::signal::{Signal, kill};
use nix::sys::wait::{WaitPidFlag, WaitStatus, waitpid};
use nix::unistd::{ForkResult, execv, fork, setsid};
use poocha_core::terminal::{Terminal, TerminalEvent};

#[test]
fn vttest_cursor_movement_screen() {
    let Some(path) = vttest_path() else {
        return;
    };
    run_vttest(&path);
}

fn vttest_path() -> Option<CString> {
    if let Ok(path) = std::env::var("POOCHA_VTTEST") {
        return CString::new(path).ok();
    }
    // Search PATH, because Homebrew does not install to /usr/bin.
    let search = std::env::var_os("PATH")?;
    std::env::split_paths(&search)
        .map(|dir| dir.join("vttest"))
        .find(|candidate| candidate.is_file())
        .and_then(|candidate| CString::new(candidate.into_os_string().into_vec()).ok())
}

fn run_vttest(path: &CString) {
    let pty = openpty(None, None).expect("open a test PTY");
    let slave_fd = pty.slave.as_raw_fd();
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
            let arg0 = CString::new("vttest").unwrap();
            let arg1 = CString::new("-q").unwrap();
            execv(path, &[arg0, arg1]).expect("start vttest");
        }
        Ok(ForkResult::Parent { child }) => child,
        Err(error) => panic!("fork vttest: {error}"),
    };
    drop(pty.slave);

    let mut master = File::from(master);
    let mut terminal = Terminal::new(24, 80, 200);
    let mut output = Vec::new();
    let mut selected = false;
    let mut exited = false;
    let mut last_return = Instant::now();
    let deadline = Instant::now() + Duration::from_secs(20);

    loop {
        if Instant::now() > deadline {
            let _ = kill(child, Signal::SIGKILL);
            panic!("vttest timed out");
        }
        if let Ok(WaitStatus::Exited(_, status)) = waitpid(child, Some(WaitPidFlag::WNOHANG)) {
            assert_eq!(status, 0);
            break;
        }
        let mut poll_fd = PollFd::new(master.as_fd(), PollFlags::POLLIN);
        if poll(std::slice::from_mut(&mut poll_fd), 100u16).unwrap() == 0 {
            if selected && !exited && last_return.elapsed() > Duration::from_millis(400) {
                master.write_all(b"\r").unwrap();
                last_return = Instant::now();
            }
            continue;
        }
        let mut chunk = [0; 8192];
        let count = match master.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => continue,
            Err(error) if error.raw_os_error() == Some(5) => break,
            Err(error) => panic!("read vttest: {error}"),
        };
        output.extend_from_slice(&chunk[..count]);
        for event in terminal.feed(&chunk[..count], 0) {
            if let TerminalEvent::Reply(reply) = event {
                master.write_all(&reply).unwrap();
            }
        }
        let text = String::from_utf8_lossy(&output);
        let prompts = text.matches("Enter choice number").count();
        if !selected && prompts == 1 {
            master.write_all(b"1\r").unwrap();
            selected = true;
            last_return = Instant::now();
        } else if selected && !exited && prompts >= 2 {
            master.write_all(b"0\r").unwrap();
            exited = true;
        }
    }

    assert!(
        selected,
        "vttest did not show its menu: {}",
        String::from_utf8_lossy(&output)
    );
    assert!(
        exited,
        "vttest did not return to its menu: {}",
        String::from_utf8_lossy(&output)
    );
}
