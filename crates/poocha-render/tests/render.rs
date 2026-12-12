//! Tests for the atlas and the frame builder. No GPU needed.

use poocha_core::terminal::Terminal;
use poocha_font::{Bitmap, FontLibrary};
use poocha_render::atlas::{Atlas, GlyphKey};
use poocha_render::{FrameBuilder, Theme, rgba};

fn bitmap(width: u32, height: u32) -> Bitmap {
    Bitmap {
        width,
        height,
        left: 0,
        top: 0,
        pixels: vec![200; (width * height) as usize],
    }
}

fn glyph_key(glyph: u32) -> GlyphKey {
    GlyphKey::Glyph {
        face: 0,
        glyph,
        size_px: 16,
    }
}

#[test]
fn atlas_inserts_and_reuses_entries() {
    let mut atlas = Atlas::new(256, 256);
    let entry = atlas.entry(glyph_key(1), &bitmap(8, 8)).unwrap();
    assert!(entry.width == 8 && entry.height == 8);
    // The same key returns the same entry without a new upload.
    let uploads = atlas.take_uploads().len();
    let again = atlas.entry(glyph_key(1), &bitmap(8, 8)).unwrap();
    assert_eq!(entry, again);
    assert_eq!(atlas.take_uploads().len(), 0);
    assert_eq!(uploads, 1);
}

#[test]
fn atlas_resets_when_full() {
    let mut atlas = Atlas::new(32, 32);
    // Fill the atlas with 8x8 glyphs. Padding makes each cell 10x10,
    // so a 32x32 atlas fits 9 glyphs.
    for glyph in 0..9 {
        assert!(atlas.entry(glyph_key(glyph), &bitmap(8, 8)).is_some());
    }
    assert!(!atlas.was_reset());
    assert!(atlas.entry(glyph_key(9), &bitmap(8, 8)).is_some());
    assert!(atlas.was_reset());
}

fn builder() -> FrameBuilder {
    let library = FontLibrary::new(&[]).expect("font library");
    FrameBuilder::new(library, 16.0)
}

fn theme() -> Theme {
    let mut palette = [[0.0, 0.0, 0.0, 1.0]; 256];
    palette[0] = rgba(0, 0, 0);
    palette[7] = rgba(204, 204, 204);
    palette[1] = rgba(204, 0, 0);
    Theme {
        foreground: rgba(204, 204, 204),
        background: rgba(0, 0, 0),
        palette,
    }
}

fn snapshot(text: &str) -> poocha_core::terminal::Snapshot {
    let mut terminal = Terminal::new(4, 20, 0);
    terminal.feed(text.as_bytes(), 0);
    terminal.snapshot()
}

#[test]
fn builder_draws_text_and_the_cursor() {
    let mut builder = builder();
    let snapshot = snapshot("hello");
    let quads = builder.build(&snapshot, &theme(), true, (0.0, 0.0));
    // Each glyph of "hello" makes one quad, plus the cursor.
    assert!(quads.len() >= 6, "quads: {}", quads.len());
    // Glyph quads use the default foreground color.
    let glyphs = &quads[..5];
    assert!(glyphs.iter().all(|quad| quad.color == rgba(204, 204, 204)));
    // The cursor is the last quad.
    let cursor = quads.last().unwrap();
    assert!(cursor.width > 0.0 && cursor.height > 0.0);
}

#[test]
fn builder_draws_cell_backgrounds() {
    let mut builder = builder();
    // Red background on the first cell.
    let snapshot = snapshot("\x1b[41mAB\x1b[0m");
    let quads = builder.build(&snapshot, &theme(), false, (0.0, 0.0));
    let backgrounds: Vec<_> = quads
        .iter()
        .filter(|quad| quad.color == rgba(204, 0, 0))
        .collect();
    assert_eq!(backgrounds.len(), 2, "two red background cells");
}

#[test]
fn builder_draws_underlines() {
    let mut builder = builder();
    // SGR 4 is underline on.
    let snapshot = snapshot("\x1b[4mAB\x1b[0m");
    let quads = builder.build(&snapshot, &theme(), false, (0.0, 0.0));
    // Two glyphs and two underline decorations.
    assert!(quads.len() >= 4, "quads: {}", quads.len());
}

#[test]
fn builder_draws_box_drawing_sprites() {
    let mut builder = builder();
    let snapshot = snapshot("┌─┐");
    let quads = builder.build(&snapshot, &theme(), false, (0.0, 0.0));
    assert!(quads.len() >= 3, "quads: {}", quads.len());
}

#[test]
fn builder_respects_hidden_style() {
    let mut builder = builder();
    // SGR 8 is hidden.
    let snapshot = snapshot("\x1b[8mAB\x1b[0m");
    let quads = builder.build(&snapshot, &theme(), false, (0.0, 0.0));
    assert!(quads.is_empty(), "hidden text draws nothing: {quads:?}");
}

#[test]
fn inverse_swaps_the_colors() {
    let mut builder = builder();
    // SGR 7 is inverse.
    let snapshot = snapshot("\x1b[7mA\x1b[0m");
    let theme = theme();
    let quads = builder.build(&snapshot, &theme, false, (0.0, 0.0));
    // Background quad in the old foreground, glyph in the old
    // background.
    let bg = quads
        .iter()
        .find(|quad| quad.color == theme.foreground)
        .expect("inverse background");
    assert!(bg.width > 0.0);
    let glyph = quads
        .iter()
        .find(|quad| quad.color == theme.background)
        .expect("inverse glyph");
    assert!(glyph.height > 0.0);
}

#[test]
fn solid_quad_uses_the_atlas_white_pixel() {
    let mut builder = builder();
    let quad = builder.solid_quad(10.0, 20.0, 30.0, 40.0, rgba(1, 2, 3));
    // The quad keeps the given rect and color.
    assert_eq!(quad.x, 10.0);
    assert_eq!(quad.y, 20.0);
    assert_eq!(quad.width, 30.0);
    assert_eq!(quad.height, 40.0);
    assert_eq!(quad.color, rgba(1, 2, 3));
    // The UV is the atlas white pixel: the same UV that a background
    // quad uses (the red background of SGR 41).
    let snapshot = snapshot("\x1b[41mA\x1b[0m");
    let quads = builder.build(&snapshot, &theme(), false, (0.0, 0.0));
    let background = quads
        .iter()
        .find(|quad| quad.color == rgba(204, 0, 0))
        .expect("red background quad");
    assert_eq!((quad.u, quad.v), (background.u, background.v));
}

#[test]
fn build_row_matches_build_for_the_same_row() {
    let mut builder = builder();
    let snapshot = snapshot("hello");
    let theme = theme();
    let row = snapshot.rows[0].clone();
    let quads = builder.build_row(&row, &theme, (100.0, 50.0));
    // Every quad sits at or below the origin and inside the row.
    assert!(quads.len() >= 5, "quads: {}", quads.len());
    let height = builder.metrics().cell_height;
    for quad in &quads {
        assert!(quad.x >= 100.0);
        assert!(quad.y >= 50.0);
        assert!(quad.y < 50.0 + height);
    }
    // A one-row snapshot through `build` at the same origin gives the
    // same quads (no cursor).
    let full = builder.build(&snapshot, &theme, false, (100.0, 50.0));
    assert_eq!(quads, full);
}

#[test]
fn shared_builders_share_the_atlas() {
    let builder = builder();
    let mut a = builder.share();
    let mut b = builder.share();
    let snapshot = snapshot("hello");
    a.build(&snapshot, &theme(), false, (0.0, 0.0));
    // The first build uploads the glyphs once.
    assert!(!a.atlas_mut().take_uploads().is_empty());
    // The same build again uploads nothing.
    a.build(&snapshot, &theme(), false, (0.0, 0.0));
    assert!(a.atlas_mut().take_uploads().is_empty());
    // `b` shares the atlas: the same snapshot uploads nothing new.
    b.build(&snapshot, &theme(), false, (0.0, 0.0));
    assert!(b.atlas_mut().take_uploads().is_empty());
}

#[test]
fn build_offsets_quads_by_the_origin() {
    let mut builder = builder();
    let snapshot = snapshot("hi");
    let theme = theme();
    let base = builder.build(&snapshot, &theme, true, (0.0, 0.0));
    let moved = builder.build(&snapshot, &theme, true, (10.0, 20.0));
    assert_eq!(base.len(), moved.len());
    for (base, moved) in base.iter().zip(moved.iter()) {
        assert_eq!(moved.x, base.x + 10.0);
        assert_eq!(moved.y, base.y + 20.0);
        assert_eq!(moved.width, base.width);
        assert_eq!(moved.height, base.height);
        assert_eq!(moved.u, base.u);
        assert_eq!(moved.v, base.v);
        assert_eq!(moved.color, base.color);
    }
}
