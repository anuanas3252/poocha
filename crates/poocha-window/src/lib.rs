//! poocha-window: the thin window layer over `winit`.
//!
//! Window creation goes through one internal function (feature 7
//! design rule). The binary owns the event loop logic; this crate
//! maps winit types to poocha types.

mod input;
mod window;

pub use input::{Mods, MouseButtonKind, encode_key, encode_logical_key, mouse_button};
pub use window::{Window, WindowConfig};

// Re-exports for the binary, so only poocha-window depends on winit.
pub use winit;
pub use winit::event::{Ime, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
pub use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
pub use winit::keyboard::{Key, NamedKey};

/// Creates the event loop. The main thread runs it (macOS needs
/// this). `T` is the user event type: other threads wake the main
/// thread through an `EventLoopProxy`.
pub fn event_loop<T: 'static>() -> Result<EventLoop<T>, String> {
    EventLoop::with_user_event()
        .build()
        .map_err(|e| e.to_string())
}
