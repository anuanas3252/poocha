use super::style::Style;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CellWidth {
    #[default]
    Single,
    WideStart,
    WideContinuation,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cell {
    pub text: String,
    pub style: Style,
    pub width: CellWidth,
    pub protected: bool,
    pub hyperlink: Option<u32>,
}

impl Default for Cell {
    fn default() -> Self {
        Self::blank()
    }
}

impl Cell {
    pub fn blank() -> Self {
        Self {
            text: " ".into(),
            style: Style::default(),
            width: CellWidth::Single,
            protected: false,
            hyperlink: None,
        }
    }

    pub fn clear(&mut self) {
        *self = Self::blank();
    }

    pub fn is_blank(&self) -> bool {
        self.text == " "
            && self.style == Style::default()
            && self.width == CellWidth::Single
            && !self.protected
            && self.hyperlink.is_none()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Row {
    pub cells: Vec<Cell>,
    pub wrapped: bool,
    pub block_id: Option<u64>,
}

impl Row {
    pub fn new(cols: usize) -> Self {
        Self {
            cells: vec![Cell::blank(); cols],
            wrapped: false,
            block_id: None,
        }
    }

    pub fn resize(&mut self, cols: usize) {
        self.cells.resize(cols, Cell::blank());
    }

    pub fn text(&self) -> String {
        self.cells.iter().map(|cell| cell.text.as_str()).collect()
    }
}
