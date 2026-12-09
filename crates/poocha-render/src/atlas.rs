//! The glyph texture atlas. Glyphs and sprites go in a GPU texture.
//! Each text cell references a region of the atlas (feature 1).
//!
//! The packing logic is pure Rust, so the tests need no GPU. The
//! upload data goes to the renderer, which writes it into the texture.

use std::collections::HashMap;

use poocha_font::Bitmap;

/// A key for one atlas entry: a glyph in a face at a size, or a
/// sprite.
#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
pub enum GlyphKey {
    /// A font glyph: face index, glyph id, size in pixels.
    Glyph { face: u16, glyph: u32, size_px: u16 },
    /// A poocha sprite: the character, the cell size, and the line
    /// thickness in pixels.
    Sprite {
        character: char,
        width: u16,
        height: u16,
        thickness: u16,
    },
    /// A decoration bitmap: style index, cell width, thickness.
    Decoration {
        style: u8,
        width: u16,
        thickness: u16,
    },
}

/// One region in the atlas, with the bearings for placement.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AtlasEntry {
    /// Pixel position of the bitmap in the atlas.
    pub x: u32,
    pub y: u32,
    /// Bitmap size in pixels.
    pub width: u32,
    pub height: u32,
    /// Horizontal bearing (FreeType convention).
    pub left: i32,
    /// Vertical bearing: distance from the baseline to the top.
    pub top: i32,
}

/// A bitmap upload for the GPU.
#[derive(Clone, Debug)]
pub struct AtlasUpload {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    /// One byte per pixel, row by row.
    pub pixels: Vec<u8>,
}

/// The atlas. Simple shelf packing: each shelf is a horizontal row.
/// When the atlas is full it resets: all entries are dropped and the
/// caller must rebuild them from the next frame.
pub struct Atlas {
    width: u32,
    height: u32,
    entries: HashMap<GlyphKey, AtlasEntry>,
    shelves: Vec<Shelf>,
    uploads: Vec<AtlasUpload>,
    full: bool,
}

struct Shelf {
    y: u32,
    height: u32,
    cursor: u32,
}

/// One pixel of padding between entries.
const PADDING: u32 = 1;

impl Atlas {
    /// A new atlas with the given texture size.
    pub fn new(width: u32, height: u32) -> Atlas {
        Atlas {
            width,
            height,
            entries: HashMap::new(),
            shelves: Vec::new(),
            uploads: Vec::new(),
            full: false,
        }
    }

    /// The texture size.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// True when the atlas reset itself. The caller must drop its
    /// cached glyph entries and rebuild them.
    pub fn was_reset(&self) -> bool {
        self.full
    }

    /// Clears the reset flag after the caller rebuilt its caches.
    pub fn clear_reset(&mut self) {
        self.full = false;
    }

    /// Gets an entry. Inserts the bitmap when the key is new. Returns
    /// `None` when the bitmap does not fit; then the atlas resets and
    /// the next call succeeds.
    pub fn entry(&mut self, key: GlyphKey, bitmap: &Bitmap) -> Option<AtlasEntry> {
        if let Some(&entry) = self.entries.get(&key) {
            return Some(entry);
        }
        if bitmap.width == 0 || bitmap.height == 0 {
            return Some(AtlasEntry::default());
        }
        if bitmap.width > self.width || bitmap.height > self.height {
            return None;
        }
        if let Some(entry) = self.place(key, bitmap) {
            return Some(entry);
        }
        // No space: reset the atlas. The caller rebuilds the entries
        // from the next frame.
        self.entries.clear();
        self.shelves.clear();
        self.uploads.clear();
        self.full = true;
        self.place(key, bitmap)
    }

    /// Reserves the first pixel as solid white. Background and cursor
    /// quads sample this pixel with alpha 1.
    pub fn reserve_white_pixel(&mut self) {
        let white = Bitmap {
            width: 1,
            height: 1,
            left: 0,
            top: 0,
            pixels: vec![255],
        };
        self.entry(
            GlyphKey::Decoration {
                style: 255,
                width: 0,
                thickness: 0,
            },
            &white,
        );
    }

    /// The white pixel position for background and cursor quads.
    pub fn white_pixel(&self) -> (u32, u32) {
        self.entries
            .get(&GlyphKey::Decoration {
                style: 255,
                width: 0,
                thickness: 0,
            })
            .map_or((0, 0), |entry| (entry.x, entry.y))
    }

    /// Takes the pending uploads. Each upload writes one bitmap into
    /// the atlas texture.
    pub fn take_uploads(&mut self) -> Vec<AtlasUpload> {
        std::mem::take(&mut self.uploads)
    }

    fn place(&mut self, key: GlyphKey, bitmap: &Bitmap) -> Option<AtlasEntry> {
        let width = bitmap.width + PADDING * 2;
        let height = bitmap.height + PADDING * 2;
        // Find a shelf with space, or make a new one.
        let mut shelf_index = None;
        for (index, shelf) in self.shelves.iter_mut().enumerate() {
            if shelf.height >= height && shelf.cursor + width <= self.width {
                shelf_index = Some(index);
                break;
            }
        }
        let index = match shelf_index {
            Some(index) => index,
            None => {
                let y = self.shelves.last().map_or(0, |s| s.y + s.height);
                if y + height > self.height {
                    return None;
                }
                self.shelves.push(Shelf {
                    y,
                    height,
                    cursor: 0,
                });
                self.shelves.len() - 1
            }
        };
        let shelf = &mut self.shelves[index];
        let entry = AtlasEntry {
            x: shelf.cursor + PADDING,
            y: shelf.y + PADDING,
            width: bitmap.width,
            height: bitmap.height,
            left: bitmap.left,
            top: bitmap.top,
        };
        shelf.cursor += width;
        self.uploads.push(AtlasUpload {
            x: entry.x,
            y: entry.y,
            width: bitmap.width,
            height: bitmap.height,
            pixels: bitmap.pixels.clone(),
        });
        self.entries.insert(key, entry);
        Some(entry)
    }
}
