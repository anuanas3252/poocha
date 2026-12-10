//! The pane: one terminal with its PTY and its threads.
//!
//! A pane owns one terminal state, one PTY, and the reader and writer
//! threads of the PTY. The app holds one `Pane` for each pane id in
//! the tab strip. Dropping the pane drops the PTY; the PTY drop
//! handles the child process.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use poocha_core::terminal::{Terminal, TerminalEvent};
use poocha_render::FrameBuilder;
use poocha_window::winit::event_loop::EventLoopProxy;
use poocha_window::winit::window::WindowId;

use crate::app::PoochaEvent;
use crate::layout::PaneId;

/// One pane: a terminal, its PTY, and its writer channel.
pub struct Pane {
    /// The terminal state. The reader thread parses into it.
    pub terminal: Arc<Mutex<Terminal>>,
    /// Sends bytes to the writer thread.
    pub writer_tx: Sender<Vec<u8>>,
    /// The PTY. Its drop handles the child process.
    pub pty: poocha_pty::Pty,
    /// The working directory of the shell (OSC 7). The app updates
    /// it; the reader thread cannot write it.
    pub cwd: RefCell<Option<PathBuf>>,
    /// The frame builder of the pane. It shares the window atlas
    /// (Task 3).
    pub frame: FrameBuilder,
}

/// Spawns a pane: the terminal, the PTY, and the two I/O threads.
/// `command` is the ready command for the PTY (the app builds it and
/// injects the shell integration). `frame` is a shared builder from
/// the window's `FrameBuilder`.
#[allow(clippy::too_many_arguments)]
pub fn spawn(
    window: WindowId,
    pane: PaneId,
    rows: usize,
    cols: usize,
    width_px: usize,
    height_px: usize,
    command: poocha_pty::Command,
    scrollback_limit: usize,
    proxy: EventLoopProxy<PoochaEvent>,
    frame: FrameBuilder,
    start: Instant,
) -> Result<Pane, String> {
    let terminal = Arc::new(Mutex::new(Terminal::new(rows, cols, scrollback_limit)));

    let size = poocha_pty::PtySize {
        rows: rows as u16,
        cols: cols as u16,
        width_px: width_px as u16,
        height_px: height_px as u16,
    };
    let pty =
        poocha_pty::Pty::spawn(&command, size).map_err(|error| format!("pty error: {error}"))?;

    let (writer_tx, writer_rx) = channel::<Vec<u8>>();
    #[cfg(unix)]
    let reader_file = pty.try_clone().map_err(|error| error.to_string())?;
    #[cfg(unix)]
    let writer_file = pty.try_clone().map_err(|error| error.to_string())?;
    #[cfg(windows)]
    let reader_file = pty.try_clone_reader().map_err(|error| error.to_string())?;
    #[cfg(windows)]
    let writer_file = pty.try_clone_writer().map_err(|error| error.to_string())?;

    // The writer thread owns one PTY handle. The channel sends it
    // replies and user input.
    std::thread::spawn(move || {
        use std::io::Write;
        let mut file = writer_file;
        while let Ok(bytes) = writer_rx.recv() {
            if file.write_all(&bytes).is_err() {
                break;
            }
        }
    });

    // The reader thread blocks on reads. It holds the terminal mutex
    // only while it feeds the parser (Ghostty model).
    let reader_terminal = Arc::clone(&terminal);
    let reader_writer = writer_tx.clone();
    std::thread::spawn(move || {
        use std::io::Read;
        let mut file = reader_file;
        let mut buffer = [0u8; 16 * 1024];
        loop {
            match file.read(&mut buffer) {
                Ok(0) | Err(_) => {
                    let _ = proxy.send_event(PoochaEvent::ChildExited { window, pane });
                    break;
                }
                Ok(count) => {
                    let events = reader_terminal
                        .lock()
                        .expect("terminal mutex")
                        .feed(&buffer[..count], start.elapsed().as_millis() as u64);
                    for event in events {
                        match event {
                            TerminalEvent::Reply(bytes) => {
                                let _ = reader_writer.send(bytes);
                            }
                            // A bell needs only a redraw. The app
                            // marks the activity of the pane's tab
                            // on Damage.
                            TerminalEvent::Damage | TerminalEvent::Bell => {
                                let _ = proxy.send_event(PoochaEvent::Redraw { window, pane });
                            }
                            TerminalEvent::Title(title) => {
                                let _ = proxy.send_event(PoochaEvent::Title {
                                    window,
                                    pane,
                                    title,
                                });
                            }
                            TerminalEvent::WorkingDirectory(path) => {
                                let _ = proxy.send_event(PoochaEvent::WorkingDirectory {
                                    window,
                                    pane,
                                    path,
                                });
                            }
                            TerminalEvent::ClipboardSet { data, .. } => {
                                let _ = proxy.send_event(PoochaEvent::ClipboardSet { data });
                            }
                            TerminalEvent::ClipboardQuery { target } => {
                                let _ = proxy.send_event(PoochaEvent::ClipboardQuery {
                                    window,
                                    pane,
                                    target,
                                });
                            }
                            // Later plans use Progress and PointerShape.
                            TerminalEvent::Progress { .. } | TerminalEvent::PointerShape(_) => {}
                        }
                    }
                }
            }
        }
    });

    Ok(Pane {
        terminal,
        writer_tx,
        pty,
        cwd: RefCell::new(None),
        frame,
    })
}
