//! Rasterizes glyph outlines to grayscale bitmaps with `zeno`.

use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlineGlyph, OutlinePen};

/// A grayscale glyph bitmap. `left` is the horizontal bearing in
/// pixels. `top` is the distance from the baseline to the top edge.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
    /// One byte per pixel, row by row. 0 is empty, 255 is full ink.
    pub pixels: Vec<u8>,
}

impl Bitmap {
    /// True when the bitmap has no pixels (a space glyph).
    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }
}

/// Collects skrifa outline commands as zeno commands. Font outlines
/// use y-up coordinates; bitmaps are y-down. The pen flips the y
/// axis.
struct Pen {
    commands: Vec<zeno::Command>,
}

impl Pen {
    fn point(x: f32, y: f32) -> zeno::Point {
        zeno::Point { x, y: -y }
    }
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.commands.push(zeno::Command::MoveTo(Self::point(x, y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.commands.push(zeno::Command::LineTo(Self::point(x, y)));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.commands.push(zeno::Command::QuadTo(
            Self::point(cx, cy),
            Self::point(x, y),
        ));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.commands.push(zeno::Command::CurveTo(
            Self::point(cx0, cy0),
            Self::point(cx1, cy1),
            Self::point(x, y),
        ));
    }

    fn close(&mut self) {
        self.commands.push(zeno::Command::Close);
    }
}

/// Rasterizes one outline glyph. Returns `None` when the glyph has no
/// drawable outline.
pub fn rasterize(outline: &OutlineGlyph, size: Size) -> Option<Bitmap> {
    let mut pen = Pen {
        commands: Vec::new(),
    };
    outline
        .draw(
            DrawSettings::unhinted(size, LocationRef::default()),
            &mut pen,
        )
        .ok()?;
    if pen.commands.is_empty() {
        return None;
    }
    let (pixels, placement) = zeno::Mask::new(&pen.commands[..])
        .style(zeno::Fill::NonZero)
        .format(zeno::Format::Alpha)
        .origin(zeno::Origin::TopLeft)
        .render();
    if placement.width == 0 || placement.height == 0 {
        return None;
    }
    // The pen flips the y axis, so placement.top is the flipped
    // coordinate of the bitmap top: the negated font top bearing.
    Some(Bitmap {
        width: placement.width,
        height: placement.height,
        left: placement.left,
        top: -placement.top,
        pixels,
    })
}
