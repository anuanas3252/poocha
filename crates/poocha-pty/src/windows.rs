//! The Windows PTY, with the system ConPTY.
//!
//! Needs Windows 10 version 1809 or newer. The bundled ConPTY is a
//! packaging step after its license check. This file uses the system
//! ConPTY only.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::FromRawHandle;
use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Console::{
    COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole,
};
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, InitializeProcThreadAttributeList,
    LPPROC_THREAD_ATTRIBUTE_LIST, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION,
    STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
};
use windows::core::{PCWSTR, PWSTR};

use crate::{Command, PtySize};

/// A Windows PTY (ConPTY) with a child process.
pub struct Pty {
    con: HPCON,
    input_write: File,
    output_read: File,
    process: HANDLE,
    thread: HANDLE,
}

// The handles are owned by this struct. The reader and writer threads
// use duplicated File handles.
unsafe impl Send for Pty {}
unsafe impl Sync for Pty {}

impl Pty {
    /// Creates a ConPTY and runs the command in it. The child gets
    /// `TERM` and `COLORTERM` in its environment.
    pub fn spawn(command: &Command, size: PtySize) -> io::Result<Pty> {
        let mut pipe_in_read = HANDLE::default();
        let mut pipe_in_write = HANDLE::default();
        let mut pipe_out_read = HANDLE::default();
        let mut pipe_out_write = HANDLE::default();
        // SAFETY: all pointers are valid. The handles are not
        // inheritable, which is what ConPTY needs.
        unsafe {
            CreatePipe(&mut pipe_in_read, &mut pipe_in_write, None, 0)?;
            CreatePipe(&mut pipe_out_read, &mut pipe_out_write, None, 0)?;
        }
        // SAFETY: the pipe handles are valid. The ConPTY keeps its own
        // copies of pipe_in_read and pipe_out_write.
        let con = unsafe {
            let con = CreatePseudoConsole(size.coord(), pipe_in_read, pipe_out_write, 0);
            let _ = CloseHandle(pipe_in_read);
            let _ = CloseHandle(pipe_out_write);
            con
        };
        let con = con.inspect_err(|_| unsafe {
            let _ = CloseHandle(pipe_in_write);
            let _ = CloseHandle(pipe_out_read);
        })?;

        match spawn_process(con, command) {
            Ok(info) => Ok(Pty {
                con,
                // SAFETY: these handles are valid and owned here.
                input_write: unsafe { File::from_raw_handle(pipe_in_write.0) },
                output_read: unsafe { File::from_raw_handle(pipe_out_read.0) },
                process: info.hProcess,
                thread: info.hThread,
            }),
            Err(e) => {
                // SAFETY: all handles are valid and owned here.
                unsafe {
                    ClosePseudoConsole(con);
                    let _ = CloseHandle(pipe_in_write);
                    let _ = CloseHandle(pipe_out_read);
                }
                Err(e)
            }
        }
    }

    /// A handle for the writer thread. Writes go to the child.
    pub fn try_clone_writer(&self) -> io::Result<File> {
        self.input_write.try_clone()
    }

    /// A handle for the reader thread. Reads come from the child.
    pub fn try_clone_reader(&self) -> io::Result<File> {
        self.output_read.try_clone()
    }

    /// Changes the PTY size. ConPTY does not use the pixel size.
    pub fn resize(&self, size: PtySize) -> io::Result<()> {
        // SAFETY: self.con is a valid pseudo console handle.
        unsafe { ResizePseudoConsole(self.con, size.coord()) }?;
        Ok(())
    }

    /// Waits for the child to exit and returns the exit code.
    pub fn wait(&self) -> io::Result<i32> {
        // SAFETY: self.process is a valid process handle.
        unsafe {
            WaitForSingleObject(self.process, u32::MAX);
            let mut code = 0u32;
            GetExitCodeProcess(self.process, &mut code)?;
            Ok(code as i32)
        }
    }
}

impl Read for Pty {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.output_read.read(buf)
    }
}

impl Write for Pty {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.input_write.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.input_write.flush()
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        // SAFETY: all handles are valid and owned by this struct.
        unsafe {
            let _ = TerminateProcess(self.process, 0);
            ClosePseudoConsole(self.con);
            let _ = CloseHandle(self.process);
            let _ = CloseHandle(self.thread);
        }
    }
}

trait Coord {
    fn coord(&self) -> COORD;
}

impl Coord for PtySize {
    fn coord(&self) -> COORD {
        COORD {
            X: self.cols as i16,
            Y: self.rows as i16,
        }
    }
}

/// Runs the command in the ConPTY, with a pseudo-console process
/// attribute.
fn spawn_process(con: HPCON, command: &Command) -> io::Result<PROCESS_INFORMATION> {
    // SAFETY: the attribute list lifecycle follows the documented
    // order: size query, initialize, update, use, delete.
    unsafe {
        let mut size = 0usize;
        let _ = InitializeProcThreadAttributeList(None, 1, None, &mut size);
        let mut buffer = vec![0u8; size];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(buffer.as_mut_ptr() as *mut _);
        InitializeProcThreadAttributeList(Some(list), 1, None, &mut size)?;
        UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
            Some(con.0 as *const _),
            size_of::<HPCON>(),
            None,
            None,
        )?;

        let command_line = quote_command_line(command);
        let environment = environment_block(command);
        let cwd = command.cwd.as_deref().map(|p| {
            let mut v = wide(p);
            v.push(0);
            v
        });
        let startup = STARTUPINFOEXW {
            StartupInfo: windows::Win32::System::Threading::STARTUPINFOW {
                cb: size_of::<STARTUPINFOEXW>() as u32,
                ..Default::default()
            },
            lpAttributeList: list,
        };
        let mut info = PROCESS_INFORMATION::default();
        let result = CreateProcessW(
            PCWSTR::null(),
            Some(PWSTR(command_line.as_ptr() as *mut _)),
            None,
            None,
            false,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
            Some(environment.as_ptr() as *const _),
            cwd.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
            &startup.StartupInfo,
            &mut info,
        );
        DeleteProcThreadAttributeList(list);
        result?;
        Ok(info)
    }
}

/// Builds the `prog arg arg` command line. A value with a space gets
/// double quotes.
fn quote_command_line(command: &Command) -> Vec<u16> {
    let mut text = OsString::new();
    let mut first = true;
    for part in std::iter::once(&command.program).chain(command.args.iter()) {
        if !first {
            text.push(" ");
        }
        first = false;
        let lossy = part.to_string_lossy();
        if lossy.contains(' ') && !lossy.starts_with('"') {
            text.push("\"");
            text.push(lossy.as_ref());
            text.push("\"");
        } else {
            text.push(lossy.as_ref());
        }
    }
    let mut wide: Vec<u16> = text.encode_wide().collect();
    wide.push(0);
    wide
}

/// Builds the environment block: inherited variables, then the
/// command's own variables, then TERM and COLORTERM. The block is a
/// list of `key=value` wide strings, ended by two zero characters.
fn environment_block(command: &Command) -> Vec<u16> {
    let mut vars: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    for (key, value) in command.env.iter().cloned().chain([
        (OsString::from("TERM"), OsString::from("poocha")),
        (OsString::from("COLORTERM"), OsString::from("truecolor")),
    ]) {
        vars.retain(|(k, _)| !k.eq_ignore_ascii_case(&key));
        vars.push((key, value));
    }
    let mut block = Vec::new();
    for (key, value) in vars {
        block.extend(key.encode_wide());
        block.push(u16::from(b'='));
        block.extend(value.encode_wide());
        block.push(0);
    }
    block.push(0);
    block
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().collect()
}
