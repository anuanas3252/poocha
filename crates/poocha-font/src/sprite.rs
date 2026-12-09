//! Sprites: poocha draws box-drawing characters, block elements, and
//! Powerline symbols with its own code (feature 1). Each sprite fills
//! the cell exactly, so frames have no gaps.
//!
//! The release 1 groups: box drawing (U+2500–257F), block elements
//! (U+2580–259F), and Powerline symbols (U+E0A0–E0FF).

use crate::raster::Bitmap;

/// True when poocha draws the character as a sprite.
pub fn is_sprite(character: char) -> bool {
    matches!(
        character,
        '\u{2500}'..='\u{257f}'
            | '\u{2580}'..='\u{259f}'
            | '\u{e0a0}'..='\u{e0ff}'
    )
}

/// Draws the sprite for a character at a cell size. `thickness` is
/// the line thickness in pixels. Returns `None` for characters that
/// are not sprites.
pub fn draw(character: char, width: u32, height: u32, thickness: u32) -> Option<Bitmap> {
    if !is_sprite(character) || width == 0 || height == 0 {
        return None;
    }
    let mut pixels = vec![0u8; (width * height) as usize];
    draw_character(character, width, height, thickness.max(1), &mut pixels);
    Some(Bitmap {
        width,
        height,
        left: 0,
        // Sprites are drawn in cell coordinates. The renderer places
        // them by the cell, not by the baseline.
        top: 0,
        pixels,
    })
}

fn set(pixels: &mut [u8], width: u32, x: u32, y: u32, value: u8) {
    if x < width && (y as usize) < pixels.len() / width as usize {
        pixels[y as usize * width as usize + x as usize] = value;
    }
}

fn fill_rect(pixels: &mut [u8], width: u32, x: u32, y: u32, w: u32, h: u32, value: u8) {
    for row in y..y.saturating_add(h) {
        for col in x..x.saturating_add(w) {
            set(pixels, width, col, row, value);
        }
    }
}

fn hline(pixels: &mut [u8], width: u32, height: u32, x0: u32, x1: u32, thickness: u32) {
    let y = height / 2 - thickness / 2;
    fill_rect(pixels, width, x0, y, x1.saturating_sub(x0), thickness, 255);
}

fn vline(pixels: &mut [u8], width: u32, _height: u32, y0: u32, y1: u32, thickness: u32) {
    let x = width / 2 - thickness / 2;
    fill_rect(pixels, width, x, y0, thickness, y1.saturating_sub(y0), 255);
}

fn draw_character(character: char, width: u32, height: u32, thickness: u32, pixels: &mut [u8]) {
    let mid_x = width / 2;
    let mid_y = height / 2;
    match character {
        // Light box drawing. The arms go from the cell middle to the
        // edges, so adjacent cells connect without gaps.
        '─' => hline(pixels, width, height, 0, width, thickness),
        '│' => vline(pixels, width, height, 0, height, thickness),
        '┌' => {
            hline(pixels, width, height, mid_x, width, thickness);
            vline(pixels, width, height, mid_y, height, thickness);
        }
        '┐' => {
            hline(pixels, width, height, 0, mid_x + thickness / 2, thickness);
            vline(pixels, width, height, mid_y, height, thickness);
        }
        '└' => {
            hline(pixels, width, height, mid_x, width, thickness);
            vline(pixels, width, height, 0, mid_y + thickness / 2, thickness);
        }
        '┘' => {
            hline(pixels, width, height, 0, mid_x + thickness / 2, thickness);
            vline(pixels, width, height, 0, mid_y + thickness / 2, thickness);
        }
        '├' => {
            vline(pixels, width, height, 0, height, thickness);
            hline(pixels, width, height, mid_x, width, thickness);
        }
        '┤' => {
            vline(pixels, width, height, 0, height, thickness);
            hline(pixels, width, height, 0, mid_x + thickness / 2, thickness);
        }
        '┬' => {
            hline(pixels, width, height, 0, width, thickness);
            vline(pixels, width, height, mid_y, height, thickness);
        }
        '┴' => {
            hline(pixels, width, height, 0, width, thickness);
            vline(pixels, width, height, 0, mid_y + thickness / 2, thickness);
        }
        '┼' => {
            hline(pixels, width, height, 0, width, thickness);
            vline(pixels, width, height, 0, height, thickness);
        }
        // Full block and shades.
        '█' => fill_rect(pixels, width, 0, 0, width, height, 255),
        '░' => {
            for y in 0..height {
                for x in 0..width {
                    if (x + y) % 4 == 0 {
                        set(pixels, width, x, y, 255);
                    }
                }
            }
        }
        '▒' => {
            for y in 0..height {
                for x in 0..width {
                    if (x + y) % 3 == 0 {
                        set(pixels, width, x, y, 255);
                    }
                }
            }
        }
        '▓' => {
            for y in 0..height {
                for x in 0..width {
                    if (x + y) % 2 == 0 {
                        set(pixels, width, x, y, 255);
                    }
                }
            }
        }
        // Half blocks.
        '▀' => fill_rect(pixels, width, 0, 0, width, height / 2, 255),
        '▄' => fill_rect(pixels, width, 0, height / 2, width, height / 2, 255),
        '▌' => fill_rect(pixels, width, 0, 0, width / 2, height, 255),
        '▐' => fill_rect(pixels, width, width / 2, 0, width / 2, height, 255),
        // Powerline triangles.
        '\u{e0b0}' | '\u{e0b2}' => {
            let left_point = character == '\u{e0b2}';
            for y in 0..height {
                let t = y as f32 / height.max(1) as f32;
                let run = (t * width as f32) as u32;
                let (x0, x1) = if left_point {
                    (run.min(width), width)
                } else {
                    (0, width.saturating_sub(run))
                };
                for x in x0..x1 {
                    set(pixels, width, x, y, 255);
                }
            }
        }
        _ => {
            // Not yet drawn sprites stay empty. The glyph from the font
            // is not used, so frames keep their exact cell size.
        }
    }
}
