//! The Unix PTY, with `nix` for the system calls.

use std::ffi::{CString, OsString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;

use nix::errno::Errno;
use nix::pty::{Winsize, openpty};
use nix::sys::wait::{WaitStatus, waitpid};
use nix::unistd::{ForkResult, Pid, setsid};

use crate::{Command, PtySize};

/// A Unix PTY with a child process.
pub struct Pty {
    /// An Option, so drop can close the master before it signals the
    /// child. The child then sees EOF on its terminal.
    master: Option<File>,
    child: Pid,
}

impl Pty {
    /// Opens a PTY and runs the command in it. The PTY gets `TERM` and
    /// `COLORTERM` in its environment.
    pub fn spawn(command: &Command, size: PtySize) -> io::Result<Pty> {
        let winsize = Winsize {
            ws_row: size.rows,
            ws_col: size.cols,
            ws_xpixel: size.width_px,
            ws_ypixel: size.height_px,
        };
        let pty = openpty(Some(&winsize), None).map_err(to_io)?;
        // Build the child data before fork. The child must only call
        // async-signal-safe functions: after fork in a process with
        // threads, a call like malloc can deadlock on a lock that
        // another thread held at fork time.
        let exec = ExecPlan::new(command);
        // SAFETY: fork is safe to call here. The child only runs
        // async-signal-safe calls before exec.
        match unsafe { nix::unistd::fork() }.map_err(to_io)? {
            ForkResult::Parent { child } => {
                drop(pty.slave);
                Ok(Pty {
                    master: Some(File::from(pty.master)),
                    child,
                })
            }
            ForkResult::Child => {
                child_main(&exec, pty.slave);
            }
        }
    }

    /// A second handle for the PTY. Use one handle for the reader
    /// thread and one for the writer thread.
    pub fn try_clone(&self) -> io::Result<File> {
        self.master_file().and_then(|master| master.try_clone())
    }

    /// Changes the PTY size. The child gets `SIGWINCH`.
    pub fn resize(&self, size: PtySize) -> io::Result<()> {
        let winsize = Winsize {
            ws_row: size.rows,
            ws_col: size.cols,
            ws_xpixel: size.width_px,
            ws_ypixel: size.height_px,
        };
        // SAFETY: the fd is valid and winsize points to a valid struct.
        unsafe {
            nix::libc::ioctl(
                self.master_file()?.as_raw_fd(),
                nix::libc::TIOCSWINSZ,
                &winsize,
            )
        };
        Ok(())
    }

    fn master_file(&self) -> io::Result<&File> {
        self.master
            .as_ref()
            .ok_or_else(|| io::Error::from(io::ErrorKind::BrokenPipe))
    }

    /// The raw child process id.
    pub fn child_pid(&self) -> i32 {
        self.child.as_raw()
    }

    /// Waits for the child to exit. Returns the exit code, or -1 when
    /// a signal stopped the child.
    pub fn wait(&self) -> io::Result<i32> {
        loop {
            match waitpid(self.child, None) {
                Ok(WaitStatus::Exited(_, code)) => return Ok(code),
                Ok(WaitStatus::Signaled(_, signal, _)) => return Ok(-(signal as i32)),
                Ok(_) => continue,
                Err(Errno::EINTR) => continue,
                Err(e) => return Err(to_io(e)),
            }
        }
    }

    /// Sends a signal to the child's process group.
    pub fn signal_group(&self, signal: nix::sys::signal::Signal) -> io::Result<()> {
        nix::sys::signal::kill(Pid::from_raw(-self.child.as_raw()), signal).map_err(to_io)
    }
}

impl Read for Pty {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut master = self.master_file()?;
        master.read(buf)
    }
}

impl Write for Pty {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut master = self.master_file()?;
        master.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        let mut master = self.master_file()?;
        master.flush()
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        // Close the master first. The child then sees EOF on its
        // terminal, and the line discipline sends SIGHUP to the
        // foreground process group. This matters: a child that is
        // stuck in a terminal operation can stay unkillable while the
        // master stays open (seen on macOS CI).
        drop(self.master.take());
        eprintln!("DBG drop: master closed, sighup for {}", self.child);
        let _ = nix::sys::signal::kill(self.child, nix::sys::signal::Signal::SIGHUP);
        if self.reap_bounded(100) {
            return;
        }
        eprintln!("DBG drop: sigkill for {}", self.child);
        let _ = nix::sys::signal::kill(self.child, nix::sys::signal::Signal::SIGKILL);
        eprintln!("DBG drop: reaped after sigkill: {}", self.reap_bounded(100));
    }
}

impl Pty {
    /// Polls for the child exit for `polls` times 10 ms. Returns true
    /// when the child is reaped or already gone.
    fn reap_bounded(&self, polls: usize) -> bool {
        for i in 0..polls {
            match waitpid(self.child, Some(nix::sys::wait::WaitPidFlag::WNOHANG)) {
                Ok(WaitStatus::StillAlive) => {
                    std::thread::sleep(std::time::Duration::from_millis(10))
                }
                other => {
                    eprintln!("DBG drop: reaped after {i} polls: {other:?}");
                    return true;
                }
            }
        }
        false
    }
}

/// All data the child process needs, built before fork.
struct ExecPlan {
    /// Owns the argument strings. The raw pointers in `argv_raw` point
    /// into these. Never read directly: keep-alive only.
    _argv: Vec<CString>,
    /// Owns the environment strings. Keep-alive for `envp_raw`.
    _envp: Vec<CString>,
    /// Candidate program paths for the PATH search. One entry when the
    /// program has a slash.
    candidates: Vec<CString>,
    /// Raw argv and envp for libc::execve, with null terminators. The
    /// child uses these directly, so it never allocates after fork.
    argv_raw: Vec<*const nix::libc::c_char>,
    envp_raw: Vec<*const nix::libc::c_char>,
    cwd: Option<CString>,
}

impl ExecPlan {
    fn new(command: &Command) -> ExecPlan {
        let program = cstring(&command.program);
        let mut argv = Vec::with_capacity(command.args.len() + 1);
        argv.push(program.clone());
        for arg in &command.args {
            argv.push(cstring(arg));
        }
        let mut envp: Vec<CString> = std::env::vars_os()
            .map(|(key, value)| {
                let mut bytes = key.as_bytes().to_vec();
                bytes.push(b'=');
                bytes.extend_from_slice(value.as_bytes());
                CString::new(bytes).unwrap_or_default()
            })
            .collect();
        // The command's own variables override the inherited ones, and
        // TERM/COLORTERM describe poocha.
        let mut extra = command.env.clone();
        extra.push((OsString::from("TERM"), OsString::from("poocha")));
        extra.push((OsString::from("COLORTERM"), OsString::from("truecolor")));
        for (key, value) in &extra {
            let mut bytes = key.as_bytes().to_vec();
            bytes.push(b'=');
            bytes.extend_from_slice(value.as_bytes());
            let entry = CString::new(bytes).unwrap_or_default();
            let prefix = format!("{}=", key.to_string_lossy());
            envp.retain(|e| !e.to_bytes().starts_with(prefix.as_bytes()));
            envp.push(entry);
        }
        let candidates = if command.program.as_bytes().contains(&b'/') {
            vec![program]
        } else {
            let path = std::env::var_os("PATH").unwrap_or_default();
            std::env::split_paths(&path)
                .map(|dir| {
                    let candidate = dir.join(std::ffi::OsStr::from_bytes(program.as_bytes()));
                    CString::new(candidate.as_os_str().as_bytes()).unwrap_or_default()
                })
                .collect()
        };
        let cwd = command
            .cwd
            .as_ref()
            .map(|cwd| CString::new(cwd.as_os_str().as_bytes()).unwrap_or_default());
        // Build the raw pointer arrays last. The CString vectors must
        // not change after this, or the pointers become stale.
        let argv_raw = argv
            .iter()
            .map(|arg| arg.as_ptr())
            .chain(std::iter::once(std::ptr::null()))
            .collect();
        let envp_raw = envp
            .iter()
            .map(|entry| entry.as_ptr())
            .chain(std::iter::once(std::ptr::null()))
            .collect();
        ExecPlan {
            _argv: argv,
            _envp: envp,
            candidates,
            argv_raw,
            envp_raw,
            cwd,
        }
    }
}

/// Runs in the child process after fork. Never returns: it execs the
/// command, or exits on error. Only async-signal-safe calls are allowed
/// here: no allocation, no locks.
fn child_main(exec: &ExecPlan, slave: OwnedFd) -> ! {
    let fail = |_: Errno| -> ! {
        // No allocation-free way to report the error. Exit code 127 is
        // the shell convention for "command not found".
        // SAFETY: _exit is always safe.
        unsafe { nix::libc::_exit(127) }
    };
    setsid().unwrap_or_else(|e| fail(e));
    // Make the slave the controlling terminal.
    // SAFETY: the fd is valid. The ioctl has no memory access.
    unsafe {
        nix::libc::ioctl(slave.as_raw_fd(), nix::libc::TIOCSCTTY as _, 0);
    }
    let raw: RawFd = slave.as_raw_fd();
    // SAFETY: both fds are valid. dup2 is async-signal-safe.
    unsafe {
        if nix::libc::dup2(raw, 0) < 0 || nix::libc::dup2(raw, 1) < 0 || nix::libc::dup2(raw, 2) < 0
        {
            fail(Errno::last());
        }
    }
    if raw > 2 {
        nix::unistd::close(slave).unwrap_or_else(|e| fail(e));
    }
    if let Some(cwd) = &exec.cwd {
        // SAFETY: the path is a valid C string.
        if unsafe { nix::libc::chdir(cwd.as_ptr()) } != 0 {
            fail(Errno::ENOENT);
        }
    }
    for candidate in &exec.candidates {
        // SAFETY: the pointer arrays are null-terminated and point to
        // valid C strings. libc::execve does not allocate.
        unsafe {
            nix::libc::execve(
                candidate.as_ptr(),
                exec.argv_raw.as_ptr(),
                exec.envp_raw.as_ptr(),
            );
        }
        match Errno::last() {
            // PATH errors: try the next directory.
            Errno::ENOENT | Errno::EACCES | Errno::ENOEXEC => {}
            // Other errors: exec is not possible. Exit.
            other => fail(other),
        }
    }
    fail(Errno::ENOENT);
}

fn cstring(value: &OsString) -> CString {
    CString::new(value.as_bytes()).unwrap_or_default()
}

fn to_io(error: Errno) -> io::Error {
    io::Error::from_raw_os_error(error as i32)
}
