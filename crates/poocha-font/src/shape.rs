//! Text shaping with `harfrust` (feature 2).

use harfrust::{Buffer, ShapeOptions, ShaperFont};

/// The text direction for shaping.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    LeftToRight,
    RightToLeft,
}

/// One shaped glyph with its pixel position data.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapedGlyph {
    /// The glyph id in the face.
    pub glyph_id: u32,
    /// The byte offset of the character cluster in the input text.
    pub cluster: u32,
    /// The horizontal advance in pixels.
    pub x_advance: f32,
    /// The horizontal offset in pixels.
    pub x_offset: f32,
    /// The vertical offset in pixels.
    pub y_offset: f32,
}

/// Shapes one text run. Advances and offsets come back in pixels.
pub fn shape(
    font: &harfrust::font::Font,
    text: &str,
    direction: Direction,
    size_px: f32,
) -> Vec<ShapedGlyph> {
    if text.is_empty() {
        return Vec::new();
    }
    let units_per_em = font.units_per_em() as f32;
    if units_per_em == 0.0 {
        return Vec::new();
    }
    let scale = (size_px * units_per_em) as i32;
    let shaper_font = ShaperFont::new(font).with_scale(scale);
    let mut buffer = Buffer::new();
    buffer.push_str(text);
    buffer.set_direction(match direction {
        Direction::LeftToRight => harfrust::Direction::LeftToRight,
        Direction::RightToLeft => harfrust::Direction::RightToLeft,
    });
    buffer.guess_segment_properties();
    if harfrust::shape(&shaper_font, &mut buffer, ShapeOptions::new()).is_err() {
        return Vec::new();
    }
    // The scale makes advances come out in `size_px * upem` units, so
    // a division by upem gives pixels.
    let to_pixels = 1.0 / units_per_em;
    buffer
        .glyph_infos()
        .iter()
        .zip(buffer.glyph_positions())
        .map(|(info, position)| ShapedGlyph {
            glyph_id: info.glyph_id,
            cluster: info.cluster,
            x_advance: position.x_advance as f32 * to_pixels,
            x_offset: position.x_offset as f32 * to_pixels,
            y_offset: position.y_offset as f32 * to_pixels,
        })
        .collect()
}
