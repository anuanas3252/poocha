use super::cell::{Cell, CellWidth, Row};
use super::scrollback::Scrollback;
use super::style::Style;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Cursor {
    pub row: usize,
    pub col: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PrintOptions<'a> {
    pub style: &'a Style,
    pub hyperlink: Option<u32>,
    pub block_id: Option<u64>,
    pub insert: bool,
    pub wraparound: bool,
}

impl<'a> PrintOptions<'a> {
    pub fn new(style: &'a Style) -> Self {
        Self {
            style,
            hyperlink: None,
            block_id: None,
            insert: false,
            wraparound: true,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Grid {
    rows: Vec<Row>,
    cols: usize,
    cursor: Cursor,
    saved_cursor: Option<Cursor>,
    scroll_top: usize,
    scroll_bottom: usize,
    pending_wrap: bool,
    tab_stops: Vec<bool>,
}

impl Grid {
    pub fn new(rows: usize, cols: usize) -> Self {
        let rows = rows.max(1);
        let cols = cols.max(1);
        let mut tab_stops = vec![false; cols];
        for index in (8..cols).step_by(8) {
            tab_stops[index] = true;
        }
        Self {
            rows: vec![Row::new(cols); rows],
            cols,
            cursor: Cursor::default(),
            saved_cursor: None,
            scroll_top: 0,
            scroll_bottom: rows - 1,
            pending_wrap: false,
            tab_stops,
        }
    }

    pub fn rows(&self) -> usize {
        self.rows.len()
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn cells(&self) -> &[Row] {
        &self.rows
    }

    pub fn row(&self, row: usize) -> Option<&Row> {
        self.rows.get(row)
    }

    pub fn row_mut(&mut self, row: usize) -> Option<&mut Row> {
        self.rows.get_mut(row)
    }

    pub fn cell(&self, row: usize, col: usize) -> Option<&Cell> {
        self.rows.get(row)?.cells.get(col)
    }

    pub fn cell_mut(&mut self, row: usize, col: usize) -> Option<&mut Cell> {
        self.rows.get_mut(row)?.cells.get_mut(col)
    }

    pub fn cursor(&self) -> Cursor {
        self.cursor
    }

    pub fn set_cursor(&mut self, row: usize, col: usize) {
        self.cursor = Cursor {
            row: row.min(self.rows.len() - 1),
            col: col.min(self.cols - 1),
        };
        self.pending_wrap = false;
    }

    pub fn save_cursor(&mut self) {
        self.saved_cursor = Some(self.cursor);
    }

    pub fn restore_cursor(&mut self) {
        self.cursor = self.saved_cursor.unwrap_or_default();
        self.pending_wrap = false;
    }

    pub fn move_up(&mut self, count: usize) {
        self.cursor.row = self.cursor.row.saturating_sub(count).max(self.scroll_top);
        self.pending_wrap = false;
    }

    pub fn move_down(&mut self, count: usize) {
        self.cursor.row = (self.cursor.row + count).min(self.scroll_bottom);
        self.pending_wrap = false;
    }

    pub fn move_left(&mut self, count: usize) {
        self.cursor.col = self.cursor.col.saturating_sub(count);
        self.pending_wrap = false;
    }

    pub fn move_right(&mut self, count: usize) {
        self.cursor.col = (self.cursor.col + count).min(self.cols - 1);
        self.pending_wrap = false;
    }

    pub fn carriage_return(&mut self) {
        self.cursor.col = 0;
        self.pending_wrap = false;
    }

    pub fn line_feed(&mut self, scrollback: Option<&mut Scrollback>) {
        self.pending_wrap = false;
        if self.cursor.row == self.scroll_bottom {
            self.scroll_up(1, scrollback);
        } else {
            self.cursor.row = (self.cursor.row + 1).min(self.rows.len() - 1);
        }
    }

    pub fn reverse_index(&mut self) {
        self.pending_wrap = false;
        if self.cursor.row == self.scroll_top {
            self.scroll_down(1);
        } else {
            self.cursor.row = self.cursor.row.saturating_sub(1);
        }
    }

    pub fn tab(&mut self) {
        let next = (self.cursor.col + 1..self.cols)
            .find(|&index| self.tab_stops[index])
            .unwrap_or(self.cols - 1);
        self.cursor.col = next;
        self.pending_wrap = false;
    }

    pub fn set_tab_stop(&mut self) {
        self.tab_stops[self.cursor.col] = true;
    }

    pub fn clear_tab_stop(&mut self, all: bool) {
        if all {
            self.tab_stops.fill(false);
        } else {
            self.tab_stops[self.cursor.col] = false;
        }
    }

    pub fn scroll_top(&self) -> usize {
        self.scroll_top
    }

    pub fn scroll_bottom(&self) -> usize {
        self.scroll_bottom
    }

    pub fn set_scroll_region(&mut self, top: usize, bottom: usize) {
        let bottom = bottom.min(self.rows.len() - 1);
        if top < bottom {
            self.scroll_top = top;
            self.scroll_bottom = bottom;
        } else {
            self.scroll_top = 0;
            self.scroll_bottom = self.rows.len() - 1;
        }
        self.set_cursor(0, 0);
    }

    pub fn put_char(
        &mut self,
        character: char,
        options: PrintOptions<'_>,
        scrollback: Option<&mut Scrollback>,
    ) {
        let width = char_width(character);
        if width == 0 {
            if let Some(cell) = self.previous_text_cell() {
                cell.text.push(character);
            }
            return;
        }

        if self.pending_wrap {
            self.rows[self.cursor.row].wrapped = true;
            self.cursor.col = 0;
            if self.cursor.row == self.scroll_bottom {
                self.scroll_up(1, scrollback);
            } else {
                self.cursor.row = (self.cursor.row + 1).min(self.rows.len() - 1);
            }
            self.pending_wrap = false;
        }

        let row = self.cursor.row;
        let col = self.cursor.col;
        if let Some(block_id) = options.block_id {
            self.rows[row].block_id = Some(block_id);
        }
        if options.insert {
            self.insert_cells(row, col, width.min(self.cols));
        }

        self.rows[row].cells[col].text = character.to_string();
        self.rows[row].cells[col].style = options.style.clone();
        self.rows[row].cells[col].hyperlink = options.hyperlink;
        self.rows[row].cells[col].width = if width == 2 {
            CellWidth::WideStart
        } else {
            CellWidth::Single
        };
        if width == 2 && col + 1 < self.cols {
            self.rows[row].cells[col + 1].clear();
            self.rows[row].cells[col + 1].width = CellWidth::WideContinuation;
        }

        if self.cursor.col + width >= self.cols {
            if options.wraparound {
                self.pending_wrap = true;
            } else {
                self.cursor.col = self.cols - 1;
            }
        } else {
            self.cursor.col += width;
        }
    }

    fn previous_text_cell(&mut self) -> Option<&mut Cell> {
        let row = self.cursor.row;
        let col = if self.cursor.col == 0 {
            0
        } else {
            self.cursor.col - 1
        };
        self.rows.get_mut(row)?.cells.get_mut(col)
    }

    pub fn insert_chars(&mut self, count: usize) {
        self.insert_cells(self.cursor.row, self.cursor.col, count);
    }

    fn insert_cells(&mut self, row: usize, col: usize, count: usize) {
        if count == 0 || col >= self.cols {
            return;
        }
        let count = count.min(self.cols - col);
        for _ in 0..count {
            self.rows[row].cells.insert(col, Cell::blank());
            self.rows[row].cells.truncate(self.cols);
        }
    }

    pub fn delete_chars(&mut self, count: usize) {
        let row = self.cursor.row;
        let col = self.cursor.col;
        for _ in 0..count.min(self.cols - col) {
            self.rows[row].cells.remove(col);
            self.rows[row].cells.push(Cell::blank());
        }
    }

    pub fn erase_chars(&mut self, count: usize, protected_only: bool) {
        let row = self.cursor.row;
        let end = (self.cursor.col + count.max(1)).min(self.cols);
        for cell in &mut self.rows[row].cells[self.cursor.col..end] {
            if !protected_only || !cell.protected {
                cell.clear();
            }
        }
    }

    pub fn erase_line(&mut self, mode: u16, protected_only: bool) {
        let row = self.cursor.row;
        let range = match mode {
            0 => self.cursor.col..self.cols,
            1 => 0..self.cursor.col + 1,
            _ => 0..self.cols,
        };
        for cell in &mut self.rows[row].cells[range] {
            erase_cell(cell, protected_only);
        }
    }

    pub fn erase_display(&mut self, mode: u16, protected_only: bool) {
        match mode {
            0 => {
                self.erase_line(0, protected_only);
                for row in self.cursor.row + 1..self.rows.len() {
                    self.erase_row(row, protected_only);
                }
            }
            1 => {
                for row in 0..self.cursor.row {
                    self.erase_row(row, protected_only);
                }
                self.erase_line(1, protected_only);
            }
            _ => {
                for row in 0..self.rows.len() {
                    self.erase_row(row, protected_only);
                }
            }
        }
    }

    fn erase_row(&mut self, row: usize, protected_only: bool) {
        for cell in &mut self.rows[row].cells {
            erase_cell(cell, protected_only);
        }
    }

    pub fn insert_lines(&mut self, count: usize) {
        if !(self.scroll_top..=self.scroll_bottom).contains(&self.cursor.row) {
            return;
        }
        for _ in 0..count.min(self.scroll_bottom - self.cursor.row + 1) {
            self.rows.remove(self.scroll_bottom);
            self.rows.insert(self.cursor.row, Row::new(self.cols));
        }
    }

    pub fn delete_lines(&mut self, count: usize, scrollback: Option<&mut Scrollback>) {
        if !(self.scroll_top..=self.scroll_bottom).contains(&self.cursor.row) {
            return;
        }
        let mut scrollback = scrollback;
        for _ in 0..count.min(self.scroll_bottom - self.cursor.row + 1) {
            let removed = self.rows.remove(self.cursor.row);
            if self.scroll_top == 0
                && self.scroll_bottom == self.rows.len() - 1
                && let Some(scrollback) = scrollback.as_deref_mut()
            {
                scrollback.push(removed);
            }
            self.rows.insert(self.scroll_bottom, Row::new(self.cols));
        }
    }

    pub fn scroll_up(&mut self, count: usize, scrollback: Option<&mut Scrollback>) {
        let mut scrollback = scrollback;
        let full_region = self.scroll_top == 0 && self.scroll_bottom == self.rows.len() - 1;
        for _ in 0..count.min(self.scroll_bottom - self.scroll_top + 1) {
            let removed = self.rows.remove(self.scroll_top);
            if full_region && let Some(scrollback) = scrollback.as_deref_mut() {
                scrollback.push(removed);
            }
            self.rows.insert(self.scroll_bottom, Row::new(self.cols));
        }
    }

    pub fn scroll_down(&mut self, count: usize) {
        for _ in 0..count.min(self.scroll_bottom - self.scroll_top + 1) {
            self.rows.remove(self.scroll_bottom);
            self.rows.insert(self.scroll_top, Row::new(self.cols));
        }
    }

    pub fn resize(&mut self, rows: usize, cols: usize) -> Vec<Row> {
        let rows = rows.max(1);
        let cols = cols.max(1);
        let mut groups: Vec<Vec<Cell>> = Vec::new();
        let mut group_block_ids: Vec<Option<u64>> = Vec::new();
        for old_row in &self.rows {
            if !old_row.wrapped || groups.is_empty() {
                groups.push(Vec::new());
                group_block_ids.push(old_row.block_id);
            }
            let group = groups.last_mut().expect("a row group exists");
            group.extend(old_row.cells.iter().cloned());
            if group_block_ids.last().is_some_and(|id| id.is_none()) {
                *group_block_ids.last_mut().expect("a block group exists") = old_row.block_id;
            }
        }

        let mut new_rows = Vec::new();
        for (mut cells, block_id) in groups.into_iter().zip(group_block_ids) {
            while cells.last().is_some_and(Cell::is_blank) {
                cells.pop();
            }
            let logical_len = cells.len().max(cols);
            let mut start = 0;
            loop {
                let end = (start + cols).min(logical_len);
                if cells.len() < end {
                    cells.resize(end, Cell::blank());
                }
                let mut row = Row::new(cols);
                row.cells[..end - start].clone_from_slice(&cells[start..end]);
                row.wrapped = start != 0;
                row.block_id = block_id;
                new_rows.push(row);
                start = end;
                if start >= logical_len {
                    break;
                }
            }
        }

        let mut overflow = Vec::new();
        while new_rows.len() > rows {
            overflow.push(new_rows.remove(0));
        }
        while new_rows.len() < rows {
            new_rows.push(Row::new(cols));
        }
        self.rows = new_rows;
        self.cols = cols;
        self.tab_stops.resize(cols, false);
        self.scroll_top = 0;
        self.scroll_bottom = rows - 1;
        self.cursor.row = self.cursor.row.min(rows - 1);
        self.cursor.col = self.cursor.col.min(cols - 1);
        self.pending_wrap = false;
        overflow
    }

    pub fn set_block_id(&mut self, block_id: Option<u64>) {
        self.rows[self.cursor.row].block_id = block_id;
    }
}

fn erase_cell(cell: &mut Cell, protected_only: bool) {
    if !protected_only || !cell.protected {
        cell.clear();
    }
}

fn char_width(character: char) -> usize {
    let code = character as u32;
    if (0x0300..=0x036F).contains(&code) || (0x200B..=0x200F).contains(&code) {
        0
    } else if (0x1100..=0x115F).contains(&code)
        || (0x2E80..=0xA4CF).contains(&code)
        || (0xAC00..=0xD7A3).contains(&code)
        || (0xF900..=0xFAFF).contains(&code)
        || (0xFE30..=0xFE4F).contains(&code)
        || (0xFF00..=0xFF60).contains(&code)
        || (0x1F300..=0x1FAFF).contains(&code)
    {
        2
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style() -> Style {
        Style::default()
    }

    #[test]
    fn prints_and_wraps_text() {
        let mut grid = Grid::new(2, 3);
        for character in "abcd".chars() {
            grid.put_char(character, PrintOptions::new(&style()), None);
        }
        assert_eq!(grid.row(0).unwrap().text(), "abc");
        assert!(grid.row(0).unwrap().wrapped);
        assert_eq!(grid.row(1).unwrap().text(), "d  ");
    }

    #[test]
    fn moves_full_lines_to_scrollback() {
        let mut grid = Grid::new(2, 3);
        let mut scrollback = Scrollback::new(10);
        for character in "abcdefg".chars() {
            grid.put_char(
                character,
                PrintOptions::new(&style()),
                Some(&mut scrollback),
            );
        }
        assert_eq!(scrollback.len(), 1);
        assert_eq!(scrollback.rows()[0].text(), "abc");
    }

    #[test]
    fn erases_display() {
        let mut grid = Grid::new(2, 3);
        for character in "abcdef".chars() {
            grid.put_char(character, PrintOptions::new(&style()), None);
        }
        grid.set_cursor(0, 1);
        grid.erase_display(0, false);
        assert_eq!(grid.row(0).unwrap().text(), "a  ");
        assert_eq!(grid.row(1).unwrap().text(), "   ");
    }

    #[test]
    fn inserts_and_deletes_characters() {
        let mut grid = Grid::new(1, 5);
        for character in "abcde".chars() {
            grid.put_char(character, PrintOptions::new(&style()), None);
        }
        grid.set_cursor(0, 1);
        grid.insert_chars(2);
        assert_eq!(grid.row(0).unwrap().text(), "a  bc");
        grid.delete_chars(2);
        assert_eq!(grid.row(0).unwrap().text(), "abc  ");
    }

    #[test]
    fn reflow_preserves_block_ids() {
        let mut grid = Grid::new(1, 4);
        for character in "abcd".chars() {
            let style = style();
            let mut options = PrintOptions::new(&style);
            options.block_id = Some(7);
            grid.put_char(character, options, None);
        }
        let overflow = grid.resize(2, 2);
        assert!(overflow.is_empty());
        assert_eq!(grid.row(0).unwrap().block_id, Some(7));
        assert_eq!(grid.row(1).unwrap().block_id, Some(7));
        assert!(grid.row(1).unwrap().wrapped);
    }

    #[test]
    fn wide_characters_use_two_cells() {
        let mut grid = Grid::new(1, 4);
        grid.put_char('猫', PrintOptions::new(&style()), None);
        assert_eq!(grid.cell(0, 0).unwrap().width, CellWidth::WideStart);
        assert_eq!(grid.cell(0, 1).unwrap().width, CellWidth::WideContinuation);
        assert_eq!(grid.cursor().col, 2);
    }
}
