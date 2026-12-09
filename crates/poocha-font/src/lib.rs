//! poocha-font: the thin font layer.
//!
//! `fontique` finds fonts. `harfrust` shapes text. `skrifa` makes the
//! glyph outlines. `zeno` rasterizes the outlines to grayscale
//! bitmaps. Other poocha crates use only this API.

mod face;
mod library;
mod raster;
mod shape;
pub mod sprite;

pub use face::{Face, FaceMetrics};
pub use library::{FontError, FontLibrary};
pub use raster::Bitmap;
pub use shape::{Direction, ShapedGlyph};

/// The embedded default font (feature 23): JetBrains Mono with the
/// Nerd Font symbols. See `assets/README.md` for the licenses.
pub const EMBEDDED_FONT: &[u8] = include_bytes!("../assets/JetBrainsMonoNerdFont-Regular.ttf");
