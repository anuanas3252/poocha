//! Builds draw quads from a terminal snapshot. Pure logic: the tests
//! need no GPU.

use std::cell::{Ref, RefCell};
use std::rc::Rc;

use poocha_core::terminal::{Color, Cursor, Row, Snapshot, Style, Underline};
use poocha_font::{Bitmap, FontLibrary, sprite};

use crate::atlas::{Atlas, AtlasEntry, GlyphKey};

/// One quad to draw. Pixel rect and atlas UV rect and color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub u: f32,
    pub v: f32,
    pub color: [f32; 4],
}

/// The cell geometry, from the primary face metrics.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellMetrics {
    /// The width of one cell in pixels.
    pub cell_width: f32,
    /// The height of one cell in pixels.
    pub cell_height: f32,
    /// The distance from the cell top to the baseline in pixels.
    pub baseline: f32,
}

impl CellMetrics {
    /// Cell metrics from the primary face at a pixel size.
    pub fn new(fonts: &FontLibrary, size_px: f32) -> CellMetrics {
        let metrics = fonts.primary().metrics(size_px);
        CellMetrics {
            cell_width: metrics.cell_width.max(1.0),
            cell_height: (metrics.ascent + metrics.descent).ceil().max(1.0),
            baseline: metrics.ascent.ceil().max(1.0),
        }
    }
}

/// The colors for the grid. `background` is the clear color; cells
/// with the default background emit no background quad.
#[derive(Clone, Debug)]
pub struct Theme {
    pub foreground: [f32; 4],
    pub background: [f32; 4],
    /// The 256 indexed colors.
    pub palette: [[f32; 4]; 256],
}

impl Theme {
    /// Resolves a core color to RGBA. `Default` resolves to `default`.
    pub fn resolve(&self, color: Color, default: [f32; 4]) -> [f32; 4] {
        match color {
            Color::Default => default,
            Color::Indexed(index) => self.palette[index as usize],
            Color::Rgb(r, g, b) => [
                f32::from(r) / 255.0,
                f32::from(g) / 255.0,
                f32::from(b) / 255.0,
                1.0,
            ],
        }
    }
}

/// Converts an sRGB byte color to linear-ish RGBA floats in 0..1.
pub fn rgba(r: u8, g: u8, b: u8) -> [f32; 4] {
    [
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        1.0,
    ]
}

/// The frame builder. Shares the font library and the atlas with the
/// builders from `share`. Rebuild the quads each frame.
pub struct FrameBuilder {
    fonts: Rc<RefCell<FontLibrary>>,
    metrics: CellMetrics,
    atlas: Rc<RefCell<Atlas>>,
    /// Glyph size in pixels. Changes with the config font size.
    size_px: f32,
}

impl FrameBuilder {
    /// A new builder. The atlas starts at 1024×1024 pixels.
    pub fn new(fonts: FontLibrary, size_px: f32) -> FrameBuilder {
        let metrics = CellMetrics::new(&fonts, size_px);
        let mut atlas = Atlas::new(1024, 1024);
        atlas.reserve_white_pixel();
        FrameBuilder {
            fonts: Rc::new(RefCell::new(fonts)),
            metrics,
            atlas: Rc::new(RefCell::new(atlas)),
            size_px,
        }
    }

    /// A second builder that shares the font library and the atlas.
    /// The metrics and the size are copies.
    pub fn share(&self) -> FrameBuilder {
        FrameBuilder {
            fonts: Rc::clone(&self.fonts),
            metrics: self.metrics,
            atlas: Rc::clone(&self.atlas),
            size_px: self.size_px,
        }
    }

    /// The cell metrics.
    pub fn metrics(&self) -> CellMetrics {
        self.metrics
    }

    /// Changes the font size and rebuilds the metrics and atlas.
    pub fn set_size(&mut self, size_px: f32) {
        self.size_px = size_px;
        self.metrics = CellMetrics::new(&self.fonts.borrow(), size_px);
        // Replace the shared atlas in place, so the other builders
        // from `share` see the reset too.
        let mut atlas = Atlas::new(1024, 1024);
        atlas.reserve_white_pixel();
        *self.atlas.borrow_mut() = atlas;
    }

    /// The atlas, for the renderer upload pass.
    pub fn atlas(&self) -> Ref<'_, Atlas> {
        self.atlas.borrow()
    }

    /// The atlas, mutable.
    pub fn atlas_mut(&self) -> std::cell::RefMut<'_, Atlas> {
        self.atlas.borrow_mut()
    }

    /// Builds the quads for one frame. `cursor` is the cursor position
    /// and visibility. `origin` is the pixel offset of the pane in the
    /// window. Returns the quads in draw order: backgrounds, glyphs,
    /// decorations, cursor.
    pub fn build(
        &mut self,
        snapshot: &Snapshot,
        theme: &Theme,
        cursor: bool,
        origin: (f32, f32),
    ) -> Vec<Quad> {
        if self.atlas.borrow().was_reset() {
            self.atlas.borrow_mut().clear_reset();
        }
        let mut quads = Vec::with_capacity(snapshot.rows.len() * 16);
        let mut decorations = Vec::new();
        for (row_index, row) in snapshot.rows.iter().enumerate() {
            let y = row_index as f32 * self.metrics.cell_height;
            self.build_row_at(row, y, theme, &mut quads, &mut decorations);
        }
        quads.extend(decorations);
        if cursor {
            let quad = self.cursor_quad(&snapshot.cursor, theme);
            quads.push(quad);
        }
        for quad in &mut quads {
            quad.x += origin.0;
            quad.y += origin.1;
        }
        quads
    }

    /// Builds the quads for one row at `origin` (window pixels), in
    /// draw order: backgrounds, then glyphs and decorations. The app
    /// uses it for the sticky command header (feature 59).
    pub fn build_row(&mut self, row: &Row, theme: &Theme, origin: (f32, f32)) -> Vec<Quad> {
        let mut quads = Vec::with_capacity(row.cells.len());
        let mut decorations = Vec::new();
        self.build_row_at(row, 0.0, theme, &mut quads, &mut decorations);
        quads.extend(decorations);
        for quad in &mut quads {
            quad.x += origin.0;
            quad.y += origin.1;
        }
        quads
    }

    fn build_row_at(
        &mut self,
        row: &Row,
        y: f32,
        theme: &Theme,
        backgrounds: &mut Vec<Quad>,
        decorations: &mut Vec<Quad>,
    ) {
        let cell_w = self.metrics.cell_width;
        let cell_h = self.metrics.cell_height;
        // 1. Background quads for cells with a non-default background.
        for (index, cell) in row.cells.iter().enumerate() {
            let (_, bg) = resolve_colors(&cell.style, theme);
            if let Some(bg) = bg {
                let x = index as f32 * cell_w;
                let span = match cell.width {
                    poocha_core::terminal::CellWidth::WideStart => 2.0,
                    _ => 1.0,
                };
                backgrounds.push(Quad {
                    x,
                    y,
                    width: cell_w * span,
                    height: cell_h,
                    u: self.white_uv().0,
                    v: self.white_uv().1,
                    color: bg,
                });
            }
        }
        // 2. Text runs. Group consecutive drawable cells into one run
        // and shape it, so ligatures work (feature 2).
        let mut start = None;
        for (index, cell) in row.cells.iter().enumerate() {
            let drawable = !cell.is_blank()
                && cell.width != poocha_core::terminal::CellWidth::WideContinuation
                && !cell.style.hidden;
            match (start, drawable) {
                (None, true) => start = Some(index),
                (Some(run_start), false) => {
                    self.build_run(row, run_start, index, y, theme, decorations);
                    start = None;
                }
                _ => {}
            }
        }
        if let Some(run_start) = start {
            self.build_run(row, run_start, row.cells.len(), y, theme, decorations);
        }
    }

    /// Shapes and draws one run of drawable cells. The run starts at
    /// cell `run_start` and ends before cell `run_end`.
    fn build_run(
        &mut self,
        row: &Row,
        run_start: usize,
        run_end: usize,
        y: f32,
        theme: &Theme,
        decorations: &mut Vec<Quad>,
    ) {
        let cell_w = self.metrics.cell_width;
        let cell_h = self.metrics.cell_height;
        let cells = &row.cells[run_start..run_end];
        let text: String = cells.iter().map(|cell| cell.text.as_str()).collect();

        // The byte offset where each cell starts in the run text.
        let mut cell_offsets = Vec::with_capacity(cells.len() + 1);
        let mut offset = 0u32;
        for cell in cells {
            cell_offsets.push(offset);
            offset += cell.text.len() as u32;
        }
        cell_offsets.push(offset);

        // Sprites and underlines come first: they are not shaped.
        for (index, cell) in cells.iter().enumerate() {
            let character = first_char(&cell.text);
            let x = (run_start + index) as f32 * cell_w;
            if let Some(character) = character
                && sprite::is_sprite(character)
            {
                let thickness = self.line_thickness();
                let key = GlyphKey::Sprite {
                    character,
                    width: cell_w as u16,
                    height: cell_h as u16,
                    thickness: thickness as u16,
                };
                if let Some(bitmap) =
                    sprite::draw(character, cell_w as u32, cell_h as u32, thickness)
                {
                    let entry = self.atlas.borrow_mut().entry(key, &bitmap);
                    if let Some(entry) = entry {
                        let (fg, _) = resolve_colors(&cell.style, theme);
                        let (u, v) = self.uv(&entry);
                        // Sprites fill the cell; they are placed by
                        // the cell corner, not the baseline.
                        decorations.push(Quad {
                            x,
                            y,
                            width: cell_w,
                            height: cell_h,
                            u,
                            v,
                            color: fg,
                        });
                    }
                }
            }
            self.build_decoration(cell, x, y, theme, decorations);
        }

        // Shape the run. Clusters map back to cells by byte offset.
        let shaped = self.fonts.borrow().primary().shape(
            &text,
            poocha_font::Direction::LeftToRight,
            self.size_px,
        );
        for glyph in shaped {
            // Find the cell whose text contains this cluster.
            let cell_index = cell_offsets
                .windows(2)
                .position(|window| glyph.cluster >= window[0] && glyph.cluster < window[1])
                .unwrap_or(cells.len().saturating_sub(1));
            if cell_index >= cells.len() {
                continue;
            }
            let cell = &cells[cell_index];
            let character = first_char(&cell.text);
            if character.is_some_and(sprite::is_sprite) {
                continue;
            }
            if glyph.glyph_id == 0 {
                continue;
            }
            let face_index = character.map_or(0, |c| self.fonts.borrow_mut().face_for(c));
            let key = GlyphKey::Glyph {
                face: face_index as u16,
                glyph: glyph.glyph_id,
                size_px: self.size_px as u16,
            };
            let bitmap = self
                .fonts
                .borrow()
                .face(face_index)
                .rasterize(glyph.glyph_id, self.size_px);
            let Some(bitmap) = bitmap else {
                continue;
            };
            let entry = self.atlas.borrow_mut().entry(key, &bitmap);
            let Some(entry) = entry else {
                continue;
            };
            if entry.width == 0 {
                continue;
            }
            let (fg, _) = resolve_colors(&cell.style, theme);
            let x = (run_start + cell_index) as f32 * cell_w;
            decorations.push(self.glyph_quad(x, y, entry, fg));
        }
    }

    fn glyph_quad(&self, cell_x: f32, cell_y: f32, entry: AtlasEntry, color: [f32; 4]) -> Quad {
        let (u, v) = self.uv(&entry);
        Quad {
            x: cell_x + entry.left as f32,
            y: cell_y + self.metrics.baseline - entry.top as f32,
            width: entry.width as f32,
            height: entry.height as f32,
            u,
            v,
            color,
        }
    }

    /// Underlines (feature 3) and strikeout for one cell.
    fn build_decoration(
        &mut self,
        cell: &poocha_core::terminal::Cell,
        x: f32,
        y: f32,
        theme: &Theme,
        decorations: &mut Vec<Quad>,
    ) {
        let (fg, _) = resolve_colors(&cell.style, theme);
        let cell_w = self.metrics.cell_width;
        let cell_h = self.metrics.cell_height;
        let thickness = self.line_thickness();
        if cell.style.underline != Underline::None {
            let style_index = match cell.style.underline {
                Underline::Single => 0,
                Underline::Double => 1,
                Underline::Curly => 2,
                Underline::Dotted => 3,
                Underline::Dashed => 4,
                Underline::None => unreachable!(),
            };
            let key = GlyphKey::Decoration {
                style: style_index,
                width: cell_w as u16,
                thickness: thickness as u16,
            };
            let bitmap = decoration_bitmap(cell.style.underline, cell_w as u32, thickness);
            let entry = self.atlas.borrow_mut().entry(key, &bitmap);
            if let Some(entry) = entry {
                let color = if cell.style.underline_color == Color::Default {
                    fg
                } else {
                    theme.resolve(cell.style.underline_color, fg)
                };
                let (u, v) = self.uv(&entry);
                // The underline sits just under the baseline.
                let underline_y = y + self.metrics.baseline + thickness as f32;
                let underline_y = underline_y.min(y + cell_h - entry.height as f32);
                decorations.push(Quad {
                    x,
                    y: underline_y,
                    width: entry.width as f32,
                    height: entry.height as f32,
                    u,
                    v,
                    color,
                });
            }
        }
        if cell.style.strikeout {
            let (u, v) = self.white_uv();
            decorations.push(Quad {
                x,
                y: y + self.metrics.baseline * 0.5 - thickness as f32 / 2.0,
                width: cell_w,
                height: thickness as f32,
                u,
                v,
                color: fg,
            });
        }
    }

    fn cursor_quad(&mut self, cursor: &Cursor, theme: &Theme) -> Quad {
        let (u, v) = self.white_uv();
        // The cursor color is the default foreground on the default
        // background, so it stands out.
        let color = theme.foreground;
        Quad {
            x: cursor.col as f32 * self.metrics.cell_width,
            y: cursor.row as f32 * self.metrics.cell_height,
            width: self.metrics.cell_width,
            height: self.metrics.cell_height,
            u,
            v,
            color,
        }
    }

    /// A solid-color quad at the given pixel rect. Uses the atlas
    /// white pixel as the texture, so the quad draws as one flat
    /// color. Use it for app-side decorations (block stripes).
    pub fn solid_quad(&self, x: f32, y: f32, width: f32, height: f32, color: [f32; 4]) -> Quad {
        let (u, v) = self.white_uv();
        Quad {
            x,
            y,
            width,
            height,
            u,
            v,
            color,
        }
    }

    fn line_thickness(&self) -> u32 {
        (self.metrics.cell_height / 18.0).ceil().max(1.0) as u32
    }

    fn white_uv(&self) -> (f32, f32) {
        let atlas = self.atlas.borrow();
        let (x, y) = atlas.white_pixel();
        let (w, h) = atlas.size();
        ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32)
    }

    fn uv(&self, entry: &AtlasEntry) -> (f32, f32) {
        let (w, h) = self.atlas.borrow().size();
        (
            (entry.x as f32 + 0.5) / w as f32,
            (entry.y as f32 + 0.5) / h as f32,
        )
    }
}

/// Resolves the style colors. `inverse` swaps foreground and
/// background. Returns the foreground and the background (`None` for
/// the default background).
fn resolve_colors(style: &Style, theme: &Theme) -> ([f32; 4], Option<[f32; 4]>) {
    let mut fg = theme.resolve(style.foreground, theme.foreground);
    let mut bg = if style.background == Color::Default {
        None
    } else {
        Some(theme.resolve(style.background, theme.background))
    };
    if style.inverse {
        let old_fg = fg;
        fg = bg.unwrap_or(theme.background);
        bg = Some(old_fg);
    }
    if style.faint {
        fg[0] *= 0.5;
        fg[1] *= 0.5;
        fg[2] *= 0.5;
    }
    (fg, bg)
}

fn first_char(text: &str) -> Option<char> {
    text.chars().next()
}

/// Makes a decoration bitmap for an underline style (feature 3).
fn decoration_bitmap(style: Underline, width: u32, thickness: u32) -> Bitmap {
    let height = thickness * 3;
    let mut pixels = vec![0u8; (width * height) as usize];
    let mut set = |x: u32, y: u32| {
        if x < width && y < height {
            pixels[(y * width + x) as usize] = 255;
        }
    };
    match style {
        Underline::Single => {
            for x in 0..width {
                for t in 0..thickness {
                    set(x, thickness + t);
                }
            }
        }
        Underline::Double => {
            for x in 0..width {
                for t in 0..thickness {
                    set(x, t);
                    set(x, thickness * 2 + t);
                }
            }
        }
        Underline::Dotted => {
            for x in 0..width {
                if x % (thickness * 3) < thickness * 2 {
                    for t in 0..thickness {
                        set(x, thickness + t);
                    }
                }
            }
        }
        Underline::Dashed => {
            let dash = thickness * 4;
            for x in 0..width {
                if x % (dash * 2) < dash {
                    for t in 0..thickness {
                        set(x, thickness + t);
                    }
                }
            }
        }
        Underline::Curly => {
            let mut y_pos = vec![false; (width * height) as usize];
            for x in 0..width {
                let phase = x as f32 / (thickness as f32 * 4.0).max(1.0);
                let wave = (phase * std::f32::consts::TAU).sin();
                let y = (thickness as f32 + wave * thickness as f32) as u32;
                for t in 0..thickness {
                    let yy = y.saturating_add(t).min(height - 1);
                    if !y_pos[(yy * width + x) as usize] {
                        set(x, yy);
                        y_pos[(yy * width + x) as usize] = true;
                    }
                }
            }
        }
        Underline::None => {}
    }
    Bitmap {
        width,
        height,
        left: 0,
        top: 0,
        pixels,
    }
}
