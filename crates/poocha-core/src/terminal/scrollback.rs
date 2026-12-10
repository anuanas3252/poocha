use std::collections::VecDeque;

use super::cell::Row;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Scrollback {
    rows: VecDeque<Row>,
    limit: usize,
    /// Total rows pushed since creation. It never resets. The
    /// terminal uses it to give rows and blocks an absolute row
    /// number that stays valid when rows scroll off the screen.
    total_pushed: usize,
}

impl Scrollback {
    pub fn new(limit: usize) -> Self {
        Self {
            rows: VecDeque::new(),
            limit,
            total_pushed: 0,
        }
    }

    pub fn push(&mut self, row: Row) {
        if self.limit == 0 {
            return;
        }
        if self.rows.len() == self.limit {
            self.rows.pop_front();
        }
        self.rows.push_back(row);
        self.total_pushed += 1;
    }

    pub fn pop(&mut self) -> Option<Row> {
        self.rows.pop_back()
    }

    pub fn clear(&mut self) {
        self.rows.clear();
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn rows(&self) -> &VecDeque<Row> {
        &self.rows
    }

    pub fn limit(&self) -> usize {
        self.limit
    }

    /// Total rows pushed since creation. See the field comment.
    pub fn total_pushed(&self) -> usize {
        self.total_pushed
    }

    pub fn set_limit(&mut self, limit: usize) {
        self.limit = limit;
        while self.rows.len() > limit {
            self.rows.pop_front();
        }
    }
}
