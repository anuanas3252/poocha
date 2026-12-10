//! Unix tests for poocha-pty. Windows is compile-checked in CI.
#![cfg(unix)]

use std::ffi::OsString;
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::time::{Duration, Instant};

use nix::poll::{PollFd, PollFlags, poll};
use poocha_pty::{Command, Pty, PtySize};

/// Reads until `needle` is in the output or the timeout passes.
/// Polls before each read, so the timeout fires even when the child
/// sends no more output.
fn read_until(pty: &mut Pty, needle: &[u8], timeout: Duration) -> Vec<u8> {
    let mut reader = pty.try_clone().expect("clone the PTY");
    let start = Instant::now();
    let mut output = Vec::new();
    let mut buf = [0u8; 4096];
    while start.elapsed() < timeout {
        let mut poll_fd = PollFd::new(reader.as_fd(), PollFlags::POLLIN);
        if poll(std::slice::from_mut(&mut poll_fd), 100u16).unwrap() == 0 {
            continue;
        }
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                output.extend_from_slice(&buf[..n]);
                if output.windows(needle.len()).any(|w| w == needle) {
                    return output;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            // EIO: the child closed its side. Normal after exit.
            Err(e) if e.raw_os_error() == Some(5) => break,
            Err(e) => panic!("read failed: {e}"),
        }
    }
    output
}

#[test]
fn cat_echoes_the_input() {
    let mut pty = Pty::spawn(
        &Command {
            program: OsString::from("cat"),
            args: Vec::new(),
            env: Vec::new(),
            cwd: None,
        },
        PtySize::cells(24, 80),
    )
    .expect("spawn cat");
    pty.write_all(b"hello poocha\n").expect("write");
    let output = read_until(&mut pty, b"hello poocha", Duration::from_secs(10));
    assert!(
        output.windows(12).any(|w| w == b"hello poocha"),
        "output was: {output:?}"
    );
}

#[test]
fn shell_gets_term_and_reports_size() {
    eprintln!("DBG shell: spawn start");
    let mut pty = Pty::spawn(
        &Command {
            program: OsString::from("/bin/sh"),
            args: Vec::new(),
            env: Vec::new(),
            cwd: None,
        },
        PtySize::cells(30, 100),
    )
    .expect("spawn sh");
    eprintln!("DBG shell: spawn done");
    pty.write_all(b"echo T=$TERM; stty size\n").expect("write");
    eprintln!("DBG shell: write done");
    let output = read_until(&mut pty, b"30 100", Duration::from_secs(10));
    eprintln!("DBG shell: read done, {} bytes", output.len());
    let text = String::from_utf8_lossy(&output);
    assert!(text.contains("T=poocha"), "output was: {text}");
    assert!(text.contains("30 100"), "output was: {text}");
    pty.write_all(b"exit\n").ok();
    eprintln!("DBG shell: exit written");
}

#[test]
fn resize_changes_the_reported_size() {
    let mut pty = Pty::spawn(
        &Command {
            program: OsString::from("/bin/sh"),
            args: Vec::new(),
            env: Vec::new(),
            cwd: None,
        },
        PtySize::cells(24, 80),
    )
    .expect("spawn sh");
    std::thread::sleep(Duration::from_millis(200));
    pty.resize(PtySize::cells(40, 120)).expect("resize");
    pty.write_all(b"stty size\n").expect("write");
    let output = read_until(&mut pty, b"40 120", Duration::from_secs(10));
    let text = String::from_utf8_lossy(&output);
    assert!(text.contains("40 120"), "output was: {text}");
    pty.write_all(b"exit\n").ok();
}

#[test]
fn wait_returns_the_exit_code() {
    let pty = Pty::spawn(
        &Command {
            program: OsString::from("/bin/sh"),
            args: vec![OsString::from("-c"), OsString::from("exit 42")],
            env: Vec::new(),
            cwd: None,
        },
        PtySize::cells(24, 80),
    )
    .expect("spawn sh");
    let code = pty.wait().expect("wait");
    assert_eq!(code, 42);
    // The Pty drop reaps or signals an already-exited child.
    drop(pty);
}
