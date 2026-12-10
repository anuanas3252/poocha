//! poocha-ui: the egui UI (tab bar, overlays, dialogs, settings).
//!
//! egui draws all UI that is not the terminal grid: the tab bar, the
//! config error overlay (feature 28), the OSC 52 consent dialog, the
//! block context menu (features 56, 57, and 60), and the IME preedit
//! display. All user-visible text goes through `text`
//! (feature 29).
//!
//! Spike result: egui shapes and rasterizes text with its own font
//! stack (its own copy of harfrust). It cannot use the poocha-font
//! layer. This is fine: the terminal grid uses poocha-render, and
//! egui only draws the UI on top. See `documents/m2-spikes.md`.

pub mod blockmenu;
mod egui_layer;
mod overlay;
pub mod tabbar;
pub mod text;

pub use egui_layer::{EguiLayer, EventResponse, PaintContext};
pub use overlay::{ClipboardConsent, ConsentAnswer, Overlay};

// Re-exports for the binary, so only poocha-ui depends on egui.
pub use egui::Context;
