use super::grid::Grid;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ScreenKind {
    #[default]
    Primary,
    Alternate,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Screens {
    primary: Grid,
    alternate: Grid,
    active: ScreenKind,
}

impl Screens {
    pub fn new(rows: usize, cols: usize) -> Self {
        Self {
            primary: Grid::new(rows, cols),
            alternate: Grid::new(rows, cols),
            active: ScreenKind::Primary,
        }
    }

    pub fn active_kind(&self) -> ScreenKind {
        self.active
    }

    pub fn active(&self) -> &Grid {
        match self.active {
            ScreenKind::Primary => &self.primary,
            ScreenKind::Alternate => &self.alternate,
        }
    }

    pub fn active_mut(&mut self) -> &mut Grid {
        match self.active {
            ScreenKind::Primary => &mut self.primary,
            ScreenKind::Alternate => &mut self.alternate,
        }
    }

    pub fn primary(&self) -> &Grid {
        &self.primary
    }

    pub fn primary_mut(&mut self) -> &mut Grid {
        &mut self.primary
    }

    pub fn enter_alternate(&mut self, clear: bool) {
        if clear {
            self.alternate = Grid::new(self.alternate.rows(), self.alternate.cols());
        }
        self.active = ScreenKind::Alternate;
    }

    pub fn leave_alternate(&mut self) {
        self.active = ScreenKind::Primary;
    }

    pub fn resize(
        &mut self,
        rows: usize,
        cols: usize,
    ) -> (Vec<super::cell::Row>, Vec<super::cell::Row>) {
        (
            self.primary.resize(rows, cols),
            self.alternate.resize(rows, cols),
        )
    }
}
