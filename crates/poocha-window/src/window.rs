//! Window creation and the window handle.

use std::sync::Arc;

use winit::dpi::LogicalSize;
use winit::event_loop::ActiveEventLoop;

/// The settings for a new window.
#[derive(Debug, Clone)]
pub struct WindowConfig {
    /// The window title.
    pub title: String,
    /// The start size in logical pixels.
    pub width: f32,
    /// The start height in logical pixels.
    pub height: f32,
}

impl Default for WindowConfig {
    fn default() -> Self {
        WindowConfig {
            title: "poocha".to_string(),
            width: 960.0,
            height: 640.0,
        }
    }
}

/// One OS window. All window creation goes through `Window::new`
/// (feature 7 design rule).
#[derive(Clone)]
pub struct Window {
    window: Arc<winit::window::Window>,
}

impl Window {
    /// Creates a window. `WindowConfig` holds all settings, so every
    /// window is made the same way.
    pub fn new(event_loop: &ActiveEventLoop, config: &WindowConfig) -> Result<Window, String> {
        let attributes = winit::window::Window::default_attributes()
            .with_title(&config.title)
            .with_inner_size(LogicalSize::new(config.width, config.height));
        let window = event_loop
            .create_window(attributes)
            .map_err(|e| e.to_string())?;
        Ok(Window {
            window: Arc::new(window),
        })
    }

    /// The raw winit window, for surface creation.
    pub fn raw(&self) -> Arc<winit::window::Window> {
        self.window.clone()
    }

    /// The window id, for event routing.
    pub fn id(&self) -> winit::window::WindowId {
        self.window.id()
    }

    /// The inner size in physical pixels.
    pub fn inner_size(&self) -> (u32, u32) {
        let size = self.window.inner_size();
        (size.width, size.height)
    }

    /// The scale factor (dots per inch).
    pub fn scale_factor(&self) -> f64 {
        self.window.scale_factor()
    }

    /// Sets the window title (OSC 0/2).
    pub fn set_title(&self, title: &str) {
        self.window.set_title(title);
    }

    /// Asks winit for a redraw. Use with redraw-only-on-change
    /// (feature 1).
    pub fn request_redraw(&self) {
        self.window.request_redraw();
    }

    /// Enables IME for the window.
    pub fn set_ime_allowed(&self, allowed: bool) {
        self.window.set_ime_allowed(allowed);
    }

    /// Sets the IME cursor area for the preedit window (feature 24).
    /// The position is in physical pixels.
    pub fn set_ime_cursor_area(&self, x: f32, y: f32, width: u32, height: u32) {
        self.window.set_ime_cursor_area(
            winit::dpi::Position::Physical(winit::dpi::PhysicalPosition::new(x as i32, y as i32)),
            winit::dpi::PhysicalSize::new(width, height),
        );
    }
}
