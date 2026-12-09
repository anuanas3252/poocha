//! Tests for poocha-font. Uses the embedded font, so the tests need
//! no system fonts.

use std::time::Instant;

use poocha_font::{Direction, EMBEDDED_FONT, Face, FontLibrary, sprite};

fn embedded_face() -> Face {
    Face::from_bytes(EMBEDDED_FONT, 0).expect("embedded font must load")
}

#[test]
fn the_embedded_font_loads_and_has_metrics() {
    let face = embedded_face();
    let metrics = face.metrics(16.0);
    assert!(metrics.ascent > 0.0, "ascent was {}", metrics.ascent);
    assert!(metrics.descent > 0.0, "descent was {}", metrics.descent);
    assert!(metrics.cell_width > 0.0);
    assert!(metrics.cell_width < 16.0, "cell width too large");
}

#[test]
fn glyph_index_maps_common_characters() {
    let face = embedded_face();
    assert!(face.glyph_index('a') > 0);
    assert!(face.has_glyph('a'));
    assert!(!face.has_glyph('\u{10fffe}'));
    // Nerd Font symbol (powerline separator, private use area).
    assert!(face.has_glyph('\u{e0b0}') || sprite::is_sprite('\u{e0b0}'));
}

#[test]
fn rasterize_makes_a_grayscale_bitmap() {
    let face = embedded_face();
    let glyph = face.glyph_index('a');
    let bitmap = face.rasterize(glyph, 16.0).expect("'a' must rasterize");
    assert!(
        bitmap.width > 0 && bitmap.width < 40,
        "width {}",
        bitmap.width
    );
    assert!(bitmap.height > 0 && bitmap.height < 40);
    assert_eq!(bitmap.pixels.len(), (bitmap.width * bitmap.height) as usize);
    assert!(bitmap.pixels.iter().any(|&p| p > 128), "glyph has no ink");
    assert!(
        bitmap.top > 0,
        "'a' sits above the baseline, top={}",
        bitmap.top
    );
}

#[test]
fn rasterize_empty_glyph_gives_none_or_empty() {
    let face = embedded_face();
    let glyph = face.glyph_index(' ');
    let bitmap = face.rasterize(glyph, 16.0);
    assert!(bitmap.is_none() || bitmap.map(|b| b.is_empty()).unwrap_or(true));
}

#[test]
fn shaping_gives_glyph_positions_in_pixels() {
    let face = embedded_face();
    let shaped = face.shape("hello", Direction::LeftToRight, 16.0);
    assert_eq!(shaped.len(), 5);
    let cell = face.metrics(16.0).cell_width;
    for glyph in &shaped {
        assert!(glyph.glyph_id > 0);
        assert!(glyph.x_advance > 0.0);
        // Monospace: each advance is near the cell width.
        assert!(
            (glyph.x_advance - cell).abs() < cell * 0.3,
            "advance {} vs cell {}",
            glyph.x_advance,
            cell
        );
    }
}

#[test]
fn shaping_finds_ligatures() {
    let face = embedded_face();
    let shaped = face.shape("=>", Direction::LeftToRight, 16.0);
    // JetBrains Mono has a ligature for =>. One glyph means the
    // ligature was used. Two glyphs is also valid output.
    assert!(!shaped.is_empty());
    assert!(shaped.len() <= 2);
}

#[test]
fn zeno_spike_quality_and_speed() {
    // The rasterizer spike: rasterize a set of release-1 glyphs with
    // zeno through Face::rasterize. Checks output quality (ink, size)
    // and speed (time for 2000 rasterizations at 16 px).
    let face = embedded_face();
    let sample = "abcdefghKM0123456789|_-.";
    for c in sample.chars() {
        let glyph = face.glyph_index(c);
        let bitmap = face
            .rasterize(glyph, 16.0)
            .unwrap_or_else(|| panic!("{c} must rasterize"));
        assert!(bitmap.width > 0 && bitmap.height > 0);
        assert!(bitmap.pixels.iter().any(|&p| p > 128));
    }
    let glyphs: Vec<u32> = sample.chars().map(|c| face.glyph_index(c)).collect();
    let start = Instant::now();
    let mut ink = 0usize;
    for _ in 0..100 {
        for &glyph in &glyphs {
            if let Some(bitmap) = face.rasterize(glyph, 16.0) {
                ink += bitmap.pixels.iter().filter(|&&p| p > 128).count();
            }
        }
    }
    let elapsed = start.elapsed();
    assert!(ink > 0);
    // 2400 rasterizations must stay under 10 seconds on a dev machine.
    // This is a spike check, not a performance target.
    assert!(elapsed.as_secs() < 10, "too slow: {elapsed:?}");
    println!(
        "zeno spike: 2400 glyph rasterizations in {elapsed:?} ({:.0} per second)",
        2400.0 / elapsed.as_secs_f64().max(0.001)
    );
}

#[test]
fn the_library_uses_the_embedded_font_by_default() {
    let library = FontLibrary::new(&[]).expect("library");
    let metrics = library.primary().metrics(16.0);
    assert!(metrics.cell_width > 0.0);
    assert!(library.face_count() >= 1);
}

#[test]
fn sprites_fill_the_cell() {
    // Box drawing: the top-left corner connects right and down.
    let bitmap = sprite::draw('┌', 8, 16, 1).expect("sprite");
    assert_eq!((bitmap.width, bitmap.height), (8, 16));
    // Ink on the middle row, right of the middle column.
    let mid_y = 16 / 2;
    let right = bitmap.pixels[mid_y * 8 + 7];
    assert_eq!(right, 255);
    // Ink in the middle column below the middle row.
    let below = bitmap.pixels[14 * 8 + 8 / 2];
    assert_eq!(below, 255);
    // Full block fills the cell.
    let full = sprite::draw('█', 8, 16, 1).expect("sprite");
    assert!(full.pixels.iter().all(|&p| p == 255));
    assert!(sprite::is_sprite('─'));
    assert!(!sprite::is_sprite('a'));
}
