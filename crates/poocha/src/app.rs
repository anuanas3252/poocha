//! The application state and the winit event handling.

use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use poocha_config::{Config, ConfigError, load};
use poocha_core::terminal::{
    Mods as CoreMods, MouseButton as CoreMouseButton, MouseEventKind, Terminal, TerminalEvent,
};
use poocha_render::{FrameBuilder, Renderer, Theme, backends, rgba, wgpu};
use poocha_ui::{ClipboardConsent, ConsentAnswer, EguiLayer, Overlay, PaintContext};
use poocha_window::winit::application::ApplicationHandler;
use poocha_window::winit::event::{ElementState, Ime, MouseScrollDelta, WindowEvent};
use poocha_window::winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use poocha_window::winit::window::WindowId;
use poocha_window::{Mods as WinMods, MouseButtonKind, encode_key, mouse_button};
use poocha_window::{Window, WindowConfig, event_loop};

use crate::base64;
use crate::paths;

/// Events that other threads send to the main thread.
pub enum PoochaEvent {
    /// The terminal content changed; redraw the window.
    Redraw,
    /// The program set the window title (OSC 0/2).
    Title(String),
    /// OSC 52 set: the program set the clipboard.
    ClipboardSet { data: String },
    /// OSC 52 query: the program asks for the clipboard. Needs user
    /// consent (feature 13).
    ClipboardQuery { target: String },
    /// The child process ended.
    ChildExited,
}

/// The whole application state.
pub struct App {
    event_loop: Option<EventLoop<PoochaEvent>>,
    proxy: poocha_window::winit::event_loop::EventLoopProxy<PoochaEvent>,
    config_path: PathBuf,
    config_mtime: Option<SystemTime>,
    overlay: Overlay,
    consent_target: Option<String>,
    start: Instant,
    last_config_check: Instant,
    window: Option<Window>,
    state: Option<WindowState>,
    flags: Vec<(String, String)>,
}

/// The state that belongs to the window.
struct WindowState {
    terminal: Arc<Mutex<Terminal>>,
    writer_tx: Sender<Vec<u8>>,
    renderer: Renderer,
    frame: FrameBuilder,
    egui: EguiLayer,
    pty: poocha_pty::Pty,
    theme: Theme,
    clear: wgpu::Color,
    mods: WinMods,
    cursor_pos: (f64, f64),
    pressed: Option<CoreMouseButton>,
}

impl App {
    /// Creates the app. `flags` are `--key=value` config overrides.
    pub fn new(flags: Vec<(String, String)>) -> Result<App, String> {
        let event_loop = event_loop::<PoochaEvent>()?;
        event_loop.set_control_flow(ControlFlow::Wait);
        let proxy = event_loop.create_proxy();
        Ok(App {
            event_loop: Some(event_loop),
            proxy,
            config_path: paths::config_path(),
            config_mtime: None,
            overlay: Overlay::default(),
            consent_target: None,
            start: Instant::now(),
            last_config_check: Instant::now() - Duration::from_secs(3),
            window: None,
            state: None,
            flags,
        })
    }

    /// Runs the event loop. Never returns.
    pub fn run(mut self) -> Result<(), String> {
        let event_loop = self.event_loop.take().expect("event loop");
        event_loop
            .run_app(&mut self)
            .map_err(|error| error.to_string())
    }

    /// Loads the config and sets the error text for the overlay
    /// (feature 28). Command-line flags override the file. A missing
    /// config file is not an error; the defaults apply.
    fn load_config(&mut self) -> Config {
        let (mut config, mut errors) = if self.config_path.exists() {
            load(&self.config_path)
        } else {
            (Config::default(), Vec::new())
        };
        for (key, value) in &self.flags {
            if let Err(error) = config.apply(key, value, 0) {
                errors.push(error);
            }
        }
        self.config_mtime = std::fs::metadata(&self.config_path)
            .and_then(|meta| meta.modified())
            .ok();
        self.overlay.config_error = if errors.is_empty() {
            None
        } else {
            Some(
                errors
                    .iter()
                    .map(|error: &ConfigError| error.to_string())
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        };
        config
    }

    /// Creates the window and all window state.
    fn create_window(
        &mut self,
        event_loop: &ActiveEventLoop,
    ) -> Result<(Window, WindowState), String> {
        let config = self.load_config();
        let fonts = poocha_font::FontLibrary::new(&config.font_family)
            .map_err(|error| format!("font error: {error}"))?;
        let frame = FrameBuilder::new(fonts, config.font_size);
        let metrics = frame.metrics();

        let window = Window::new(
            event_loop,
            &WindowConfig {
                title: "poocha".to_string(),
                width: 80.0 * metrics.cell_width,
                height: 24.0 * metrics.cell_height,
            },
        )?;
        window.set_ime_allowed(true);

        let (width, height) = window.inner_size();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: backends(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance
            .create_surface(window.raw())
            .map_err(|error| format!("surface error: {error}"))?;
        let renderer =
            Renderer::new(&instance, surface, width, height).map_err(|error| error.to_string())?;
        let egui = EguiLayer::new(window.raw().as_ref(), renderer.device(), renderer.format());

        let (rows, cols) = grid_size(&frame, width, height);
        let terminal = Arc::new(Mutex::new(Terminal::new(
            rows,
            cols,
            config.scrollback_limit,
        )));

        let size = poocha_pty::PtySize {
            rows: rows as u16,
            cols: cols as u16,
            width_px: width as u16,
            height_px: height as u16,
        };
        let pty = poocha_pty::Pty::spawn(&poocha_pty::Command::shell(), size)
            .map_err(|error| format!("pty error: {error}"))?;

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

        // The reader thread blocks on reads. It holds the terminal
        // mutex only while it feeds the parser (Ghostty model).
        let reader_terminal = Arc::clone(&terminal);
        let reader_writer = writer_tx.clone();
        let proxy = self.proxy.clone();
        let start = self.start;
        std::thread::spawn(move || {
            use std::io::Read;
            let mut file = reader_file;
            let mut buffer = [0u8; 16 * 1024];
            loop {
                match file.read(&mut buffer) {
                    Ok(0) | Err(_) => {
                        let _ = proxy.send_event(PoochaEvent::ChildExited);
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
                                TerminalEvent::Damage => {
                                    let _ = proxy.send_event(PoochaEvent::Redraw);
                                }
                                TerminalEvent::Title(title) => {
                                    let _ = proxy.send_event(PoochaEvent::Title(title));
                                }
                                TerminalEvent::ClipboardSet { data, .. } => {
                                    let _ = proxy.send_event(PoochaEvent::ClipboardSet { data });
                                }
                                TerminalEvent::ClipboardQuery { target } => {
                                    let _ =
                                        proxy.send_event(PoochaEvent::ClipboardQuery { target });
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        });

        let theme = theme(&terminal, &config);
        let clear = wgpu::Color {
            r: theme.background[0] as f64,
            g: theme.background[1] as f64,
            b: theme.background[2] as f64,
            a: 1.0,
        };
        let state = WindowState {
            terminal,
            writer_tx,
            renderer,
            frame,
            egui,
            pty,
            theme,
            clear,
            mods: WinMods::default(),
            cursor_pos: (0.0, 0.0),
            pressed: None,
        };
        Ok((window, state))
    }

    /// Draws one frame: the grid, then the egui overlay on top.
    fn render_frame(&mut self) {
        let Some(window) = &self.window else { return };
        let Some(state) = &mut self.state else { return };
        let snapshot = state.terminal.lock().expect("terminal mutex").snapshot();
        let quads = state.frame.build(&snapshot, &state.theme, true, (0.0, 0.0));
        let uploads = state.frame.atlas_mut().take_uploads();
        state.renderer.upload_atlas(&uploads);

        // The IME preedit window follows the cursor (feature 24).
        let metrics = state.frame.metrics();
        window.set_ime_cursor_area(
            snapshot.cursor.col as f32 * metrics.cell_width,
            snapshot.cursor.row as f32 * metrics.cell_height,
            metrics.cell_width.max(1.0) as u32,
            metrics.cell_height.max(1.0) as u32,
        );

        let consent = if self.overlay.is_visible() {
            let (width, height) = state.renderer.size();
            let consent = state.egui.run(
                window.raw().as_ref(),
                state.renderer.device(),
                state.renderer.queue(),
                width,
                height,
                |ctx| self.overlay.show(ctx),
            );
            let mut paint = |context: &mut poocha_render::OverlayContext<'_>| {
                let mut paint = PaintContext {
                    device: context.device,
                    queue: context.queue,
                    encoder: context.encoder,
                    view: context.view,
                    width_px: context.width_px,
                    height_px: context.height_px,
                };
                state.egui.paint(&mut paint);
            };
            state.renderer.render(&quads, state.clear, Some(&mut paint));
            consent
        } else {
            state.renderer.render(&quads, state.clear, None);
            ConsentAnswer::None
        };

        if consent != ConsentAnswer::None {
            let writer = state.writer_tx.clone();
            if let Some(target) = self.consent_target.take() {
                let data = match consent {
                    ConsentAnswer::Allow => {
                        let text = arboard::Clipboard::new()
                            .ok()
                            .and_then(|mut board| board.get_text().ok())
                            .unwrap_or_default();
                        base64::encode(text.as_bytes())
                    }
                    // A deny sends an empty reply (feature 13).
                    _ => String::new(),
                };
                let _ = writer.send(Terminal::clipboard_reply(&target, &data));
            }
        }
    }

    /// Handles one terminal resize (window resize, font size change).
    fn resize_terminal(state: &WindowState, width: u32, height: u32) {
        let (rows, cols) = grid_size(&state.frame, width, height);
        let events = state.terminal.lock().expect("terminal mutex").resize(
            rows,
            cols,
            width as usize,
            height as usize,
        );
        for event in events {
            if let TerminalEvent::Reply(bytes) = event {
                let _ = state.writer_tx.send(bytes);
            }
        }
        let _ = state.pty.resize(poocha_pty::PtySize {
            rows: rows as u16,
            cols: cols as u16,
            width_px: width as u16,
            height_px: height as u16,
        });
    }

    /// Sends a mouse event at the cursor cell to the writer thread.
    fn send_mouse(
        state: &WindowState,
        kind: MouseEventKind,
        button: CoreMouseButton,
        mods: CoreMods,
    ) {
        let metrics = state.frame.metrics();
        let col = (state.cursor_pos.0 as f32 / metrics.cell_width) as usize + 1;
        let row = (state.cursor_pos.1 as f32 / metrics.cell_height) as usize + 1;
        let terminal = state.terminal.lock().expect("terminal mutex");
        let size = terminal.size();
        let col = col.clamp(1, size.cols);
        let row = row.clamp(1, size.rows);
        if let Some(bytes) = terminal.mouse_event(kind, button, col, row, mods) {
            let _ = state.writer_tx.send(bytes);
        }
    }

    /// Applies a config that changed on disk (feature 28).
    fn reload_config(&mut self) {
        let config = self.load_config();
        let Some(window) = &self.window else { return };
        let Some(state) = &mut self.state else { return };
        let scale = window.scale_factor() as f32;
        state.frame.set_size(config.font_size * scale);
        state.theme = theme(&state.terminal, &config);
        state.clear = wgpu::Color {
            r: state.theme.background[0] as f64,
            g: state.theme.background[1] as f64,
            b: state.theme.background[2] as f64,
            a: 1.0,
        };
        let (width, height) = window.inner_size();
        Self::resize_terminal(state, width, height);
        window.request_redraw();
    }
}

impl ApplicationHandler<PoochaEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        match self.create_window(event_loop) {
            Ok((window, state)) => {
                self.state = Some(state);
                window.request_redraw();
                self.window = Some(window);
            }
            Err(error) => {
                eprintln!("poocha: {error}");
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: PoochaEvent) {
        match event {
            PoochaEvent::Redraw => {
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            PoochaEvent::Title(title) => {
                if let Some(window) = &self.window {
                    window.set_title(&title);
                }
            }
            PoochaEvent::ClipboardSet { data, .. } => {
                // The program sets the clipboard. poocha decodes the
                // base64 data and stores it.
                if let Some(bytes) = base64::decode(&data)
                    && let Ok(text) = String::from_utf8(bytes)
                    && let Ok(mut board) = arboard::Clipboard::new()
                {
                    let _ = board.set_text(text);
                }
            }
            PoochaEvent::ClipboardQuery { target } => {
                self.consent_target = Some(target.clone());
                self.overlay.clipboard_consent = Some(ClipboardConsent {
                    target: target.chars().next().unwrap_or('c'),
                });
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            PoochaEvent::ChildExited => {
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(window) = self.window.clone() else {
            return;
        };
        let consumed = match &mut self.state {
            Some(state) => state.egui.on_window_event(window.raw().as_ref(), &event),
            None => false,
        };

        match event {
            WindowEvent::RedrawRequested => self.render_frame(),
            WindowEvent::Resized(size) => {
                let Some(state) = &mut self.state else { return };
                state.renderer.resize(size.width, size.height);
                Self::resize_terminal(state, size.width, size.height);
                window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                let config = self.load_config();
                let Some(state) = &mut self.state else { return };
                state.frame.set_size(config.font_size * scale_factor as f32);
                window.request_redraw();
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                let Some(state) = &mut self.state else { return };
                state.mods = WinMods::from_winit(modifiers.state());
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if consumed || event.state != ElementState::Pressed {
                    return;
                }
                let Some(state) = &mut self.state else { return };
                let application_cursor = state
                    .terminal
                    .lock()
                    .expect("terminal mutex")
                    .modes()
                    .application_cursor;
                if let Some(bytes) = encode_key(&event, state.mods, application_cursor) {
                    let _ = state.writer_tx.send(bytes);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let Some(state) = &mut self.state else { return };
                state.cursor_pos = (position.x, position.y);
                if !consumed {
                    let button = state.pressed.unwrap_or(CoreMouseButton::None);
                    let mods = core_mods(state.mods);
                    Self::send_mouse(state, MouseEventKind::Move, button, mods);
                }
            }
            WindowEvent::MouseInput {
                state: button_state,
                button,
                ..
            } => {
                if consumed {
                    return;
                }
                let Some(core) = core_button(mouse_button(button)) else {
                    return;
                };
                let Some(state) = &mut self.state else { return };
                let mods = core_mods(state.mods);
                match button_state {
                    ElementState::Pressed => {
                        state.pressed = Some(core);
                        Self::send_mouse(state, MouseEventKind::Press, core, mods);
                    }
                    ElementState::Released => {
                        state.pressed = None;
                        Self::send_mouse(state, MouseEventKind::Release, core, mods);
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if consumed {
                    return;
                }
                let Some(state) = &mut self.state else { return };
                let (button, lines) = match delta {
                    MouseScrollDelta::LineDelta(_, y) if y > 0.0 => {
                        (CoreMouseButton::WheelUp, y as usize)
                    }
                    MouseScrollDelta::LineDelta(_, y) if y < 0.0 => {
                        (CoreMouseButton::WheelDown, (-y) as usize)
                    }
                    MouseScrollDelta::PixelDelta(position) if position.y > 0.0 => {
                        (CoreMouseButton::WheelUp, 1)
                    }
                    MouseScrollDelta::PixelDelta(position) if position.y < 0.0 => {
                        (CoreMouseButton::WheelDown, 1)
                    }
                    _ => return,
                };
                let mods = core_mods(state.mods);
                for _ in 0..lines.max(1) {
                    Self::send_mouse(state, MouseEventKind::Press, button, mods);
                }
            }
            WindowEvent::Focused(focused) => {
                let Some(state) = &mut self.state else { return };
                let focus_events = state
                    .terminal
                    .lock()
                    .expect("terminal mutex")
                    .modes()
                    .focus_events;
                if focus_events {
                    let bytes = if focused {
                        b"\x1b[I".to_vec()
                    } else {
                        b"\x1b[O".to_vec()
                    };
                    let _ = state.writer_tx.send(bytes);
                }
            }
            WindowEvent::Ime(ime) => match ime {
                Ime::Preedit(text, _) => {
                    self.overlay.ime_preedit = text;
                    window.request_redraw();
                }
                Ime::Commit(text) => {
                    self.overlay.ime_preedit = String::new();
                    let Some(state) = &mut self.state else { return };
                    let _ = state.writer_tx.send(text.into_bytes());
                    window.request_redraw();
                }
                _ => {}
            },
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        // Config reload (feature 28): poll the file time every 2 s.
        if self.last_config_check.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.last_config_check = Instant::now();
        let mtime = std::fs::metadata(&self.config_path)
            .and_then(|meta| meta.modified())
            .ok();
        if mtime != self.config_mtime {
            self.reload_config();
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        // Drop the PTY; its Drop sends SIGHUP to the child and reaps it.
        self.state = None;
    }
}

/// Maps the window modifiers to the core modifiers.
fn core_mods(mods: WinMods) -> CoreMods {
    CoreMods {
        shift: mods.shift,
        alt: mods.alt,
        ctrl: mods.ctrl,
    }
}

/// Computes the grid size from the window pixels.
fn grid_size(frame: &FrameBuilder, width: u32, height: u32) -> (usize, usize) {
    let metrics = frame.metrics();
    let cols = ((width as f32 / metrics.cell_width) as usize).max(1);
    let rows = ((height as f32 / metrics.cell_height) as usize).max(1);
    (rows, cols)
}

/// Builds the draw theme from the terminal palette and the config.
fn theme(terminal: &Arc<Mutex<Terminal>>, config: &Config) -> Theme {
    let mut theme = Theme {
        foreground: rgba(
            config.foreground.r,
            config.foreground.g,
            config.foreground.b,
        ),
        background: rgba(
            config.background.r,
            config.background.g,
            config.background.b,
        ),
        palette: [[0.0; 4]; 256],
    };
    let mut palette = [[0.0; 4]; 256];
    {
        let terminal = terminal.lock().expect("terminal mutex");
        for (index, slot) in palette.iter_mut().enumerate() {
            let color = terminal.palette_color(index as u8);
            *slot = theme.resolve(color, theme.foreground);
        }
    }
    theme.palette = palette;
    theme
}

/// Maps a winit mouse button to the core button, or `None` for
/// unknown buttons.
fn core_button(kind: MouseButtonKind) -> Option<CoreMouseButton> {
    match kind {
        MouseButtonKind::Left => Some(CoreMouseButton::Left),
        MouseButtonKind::Middle => Some(CoreMouseButton::Middle),
        MouseButtonKind::Right => Some(CoreMouseButton::Right),
        MouseButtonKind::Other => None,
    }
}
