//! poocha-render: the wgpu renderer for the terminal.
//! Draws the grid, the cursor, the selection, and block decorations.
//! Uses `poocha-core` for the snapshot and `poocha-font` for glyphs.

pub mod atlas;
mod quad;
mod renderer;

pub use quad::{CellMetrics, FrameBuilder, Quad, Theme, rgba};
pub use renderer::{OverlayContext, RenderError, Renderer, backends};

// Re-export for the binary, so only poocha-render depends on wgpu.
pub use wgpu;
