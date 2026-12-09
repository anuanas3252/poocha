//! One font face: the data and the font index inside it.
//!
//! skrifa (read-fonts 0.47) reads metrics and outlines. harfrust
//! (read-fonts 0.46) shapes. The two crates have different font
//! types, so the face keeps the raw data and builds each type. This
//! is the known two-copy case from the PRD.

use std::sync::Arc;

use skrifa::font::FontRef;
use skrifa::instance::{LocationRef, Size};
use skrifa::metrics::{GlyphMetrics, Metrics};
use skrifa::outline::OutlineGlyphCollection;
use skrifa::{GlyphId, MetadataProvider};

use crate::raster::{self, Bitmap};
use crate::shape::{self, Direction, ShapedGlyph};

/// A loaded font face.
#[derive(Clone)]
pub struct Face {
    data: Arc<[u8]>,
    index: u32,
    hr_font: harfrust::font::Font,
}

impl Face {
    /// Loads a face from font bytes. `index` selects the face inside a
    /// collection file. Returns `None` for invalid data.
    pub fn from_bytes(data: &[u8], index: u32) -> Option<Face> {
        let hr_font = harfrust::font::Font::new(data.to_vec(), index)?;
        FontRef::from_index(data, index).ok()?;
        Some(Face {
            data: data.into(),
            index,
            hr_font,
        })
    }

    fn font_ref(&self) -> FontRef<'_> {
        FontRef::from_index(&self.data[..], self.index).expect("face data was checked at load")
    }

    /// The glyph index for a character, or 0 when the face has no
    /// glyph for it.
    pub fn glyph_index(&self, character: char) -> u32 {
        self.font_ref()
            .charmap()
            .map(character)
            .map(|id| id.to_u32())
            .unwrap_or(0)
    }

    /// True when the face has a real glyph for the character.
    pub fn has_glyph(&self, character: char) -> bool {
        self.font_ref().charmap().map(character).is_some()
    }

    /// The horizontal metrics at a pixel size.
    pub fn metrics(&self, size_px: f32) -> FaceMetrics {
        let font = self.font_ref();
        let metrics = Metrics::new(&font, Size::new(size_px), LocationRef::default());
        let glyph_metrics = GlyphMetrics::new(&font, Size::new(size_px), LocationRef::default());
        // The zero glyph gives the cell width for monospace fonts.
        // The 'm' advance is the fallback.
        let zero = font.charmap().map('0').unwrap_or(GlyphId::NOTDEF);
        let m = font.charmap().map('m').unwrap_or(GlyphId::NOTDEF);
        let advance = glyph_metrics
            .advance_width(zero)
            .or_else(|| glyph_metrics.advance_width(m))
            .unwrap_or(size_px * 0.6);
        FaceMetrics {
            ascent: metrics.ascent,
            // skrifa's descent is negative (below the baseline). The
            // face metric uses a positive distance down.
            descent: -metrics.descent,
            leading: metrics.leading,
            cell_width: advance,
        }
    }

    /// The advance of one glyph at a pixel size.
    pub fn advance(&self, glyph_id: u32, size_px: f32) -> Option<f32> {
        let font = self.font_ref();
        GlyphMetrics::new(&font, Size::new(size_px), LocationRef::default())
            .advance_width(GlyphId::new(glyph_id))
    }

    /// Rasterizes a glyph to a grayscale bitmap at a pixel size.
    /// Returns `None` for glyphs with no outline (for example empty
    /// glyphs).
    pub fn rasterize(&self, glyph_id: u32, size_px: f32) -> Option<Bitmap> {
        let font = self.font_ref();
        let outlines = OutlineGlyphCollection::new(&font);
        let outline = outlines.get(GlyphId::new(glyph_id))?;
        raster::rasterize(&outline, Size::new(size_px))
    }

    /// Shapes a text run at a pixel size. The result holds glyph ids
    /// and pixel positions (feature 2).
    pub fn shape(&self, text: &str, direction: Direction, size_px: f32) -> Vec<ShapedGlyph> {
        shape::shape(&self.hr_font, text, direction, size_px)
    }
}

/// The horizontal metrics of a face at one size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceMetrics {
    /// Distance from the baseline up.
    pub ascent: f32,
    /// Distance from the baseline down. Positive value.
    pub descent: f32,
    /// Extra line spacing.
    pub leading: f32,
    /// The width of one terminal cell for this face.
    pub cell_width: f32,
}
