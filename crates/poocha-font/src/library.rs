//! The font library: one primary face and fallback faces.
//!
//! The primary face is the embedded font (feature 23) or the first
//! family in the config. `fontique` finds system and fallback fonts.

use fontique::{Collection, CollectionOptions, SourceCache};

use crate::face::Face;
use crate::{EMBEDDED_FONT, sprite};

/// An error from the font library.
#[derive(Debug)]
pub enum FontError {
    /// A config font family is not installed.
    FamilyNotFound(String),
}

impl std::fmt::Display for FontError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FontError::FamilyNotFound(name) => {
                write!(f, "font family \"{name}\" not found")
            }
        }
    }
}

impl std::error::Error for FontError {}

/// The primary face plus fallback faces, in order.
#[derive(Default)]
pub struct FontLibrary {
    faces: Vec<Face>,
    collection: Collection,
    source_cache: SourceCache,
    // Cached face index for characters that needed a search.
    cache: std::collections::HashMap<char, usize>,
}

impl FontLibrary {
    /// Builds the library. `families` is the config `font-family`
    /// list. An empty list uses the embedded font as the primary face.
    /// The embedded font is always in the fallback list.
    pub fn new(families: &[String]) -> Result<FontLibrary, FontError> {
        let mut collection = Collection::new(CollectionOptions::default());
        collection.load_system_fonts();

        let mut faces = Vec::new();
        for name in families {
            let family = collection
                .family_by_name(name)
                .ok_or_else(|| FontError::FamilyNotFound(name.clone()))?;
            let mut found = None;
            for font_info in family.fonts() {
                if let Some(blob) = font_info.load(None)
                    && let Some(face) = Face::from_bytes(blob.as_ref(), font_info.index())
                {
                    found = Some(face);
                    break;
                }
            }
            faces.push(found.ok_or_else(|| FontError::FamilyNotFound(name.clone()))?);
        }
        if let Some(face) = Face::from_bytes(EMBEDDED_FONT, 0) {
            faces.push(face);
        }
        Ok(FontLibrary {
            faces,
            collection,
            source_cache: SourceCache::default(),
            cache: std::collections::HashMap::new(),
        })
    }

    /// The primary face. Terminal cell metrics come from this face.
    pub fn primary(&self) -> &Face {
        &self.faces[0]
    }

    /// Finds a face that has a glyph for the character and returns its
    /// index in the face list. Box-drawing characters, block elements,
    /// and Powerline symbols are sprites (feature 1); they report the
    /// primary face.
    pub fn face_for(&mut self, character: char) -> usize {
        if sprite::is_sprite(character) {
            return 0;
        }
        if let Some(&index) = self.cache.get(&character) {
            return index;
        }
        for (index, face) in self.faces.iter().enumerate() {
            if face.has_glyph(character) {
                self.cache.insert(character, index);
                return index;
            }
        }
        if let Some(face) = self.system_fallback(character) {
            let index = self.faces.len();
            self.faces.push(face);
            self.cache.insert(character, index);
            return index;
        }
        0
    }

    /// The face at an index from `face_for`.
    pub fn face(&self, index: usize) -> &Face {
        &self.faces[index.min(self.faces.len() - 1)]
    }

    /// The number of loaded faces.
    pub fn face_count(&self) -> usize {
        self.faces.len()
    }

    /// Asks the system for a fallback font for a character. Loads each
    /// family default font and checks its character map.
    fn system_fallback(&mut self, character: char) -> Option<Face> {
        let ids: Vec<fontique::FamilyId> = self.collection.family_ids().collect();
        for id in ids {
            let Some(family) = self.collection.family(id) else {
                continue;
            };
            for font_info in family.fonts() {
                let Some(blob) = font_info.load(Some(&mut self.source_cache)) else {
                    continue;
                };
                let data: &[u8] = blob.as_ref();
                let Some(charmap) = font_info.charmap_index().charmap(data) else {
                    continue;
                };
                if charmap.map(character).is_none() {
                    continue;
                }
                if let Some(face) = Face::from_bytes(data, font_info.index()) {
                    return Some(face);
                }
            }
        }
        None
    }
}
