/// How the shell wants clicks in the input region to work (the `cl`
/// option of the OSC 133 A mark). `click_events` is a follow-up.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ClickMode {
    /// The shell declared no click support (plain `OSC 133 A`).
    #[default]
    None,
    /// `cl=line`: the readline cursor moves with arrow keys, so the
    /// app can send them on a click in the input region.
    Line,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandBlock {
    pub id: u64,
    pub command: String,
    pub start_time_ms: Option<u64>,
    pub run_time_ms: Option<u64>,
    pub exit_status: Option<i32>,
    pub collapsed: bool,
    /// The row of the command line, as an absolute history row: the
    /// scrollback `total_pushed` count at the time, plus the screen
    /// row. It stays correct when the row scrolls off the screen.
    pub command_row: usize,
    /// The row of the A mark (the first prompt row), as an absolute
    /// history row like `command_row`.
    pub prompt_row: usize,
    /// The column where the input starts: the cursor column at the B
    /// mark. `None` when the shell sent no B mark.
    pub input_col: Option<usize>,
}

impl CommandBlock {
    pub fn is_complete(&self) -> bool {
        self.run_time_ms.is_some()
    }
}

#[derive(Clone, Debug, Default)]
pub struct BlockTracker {
    blocks: Vec<CommandBlock>,
    next_id: u64,
    open_block: Option<usize>,
    output_started: bool,
    click_mode: ClickMode,
}

impl BlockTracker {
    pub fn blocks(&self) -> &[CommandBlock] {
        &self.blocks
    }

    pub fn get(&self, id: u64) -> Option<&CommandBlock> {
        self.blocks.iter().find(|block| block.id == id)
    }

    pub fn open_id(&self) -> Option<u64> {
        self.open_block.map(|index| self.blocks[index].id)
    }

    /// How the shell wants clicks in the input region to work (the
    /// `cl` option of the last A mark).
    pub fn click_mode(&self) -> ClickMode {
        self.click_mode
    }

    /// The prompt row of the open block, as an absolute history row
    /// (see `CommandBlock::command_row`).
    pub fn open_prompt_row(&self) -> Option<usize> {
        self.open_block.map(|index| self.blocks[index].prompt_row)
    }

    /// The input row of the open block, as an absolute history row:
    /// the B mark row, or the prompt row when the shell sent no B
    /// mark.
    pub fn open_input_row(&self) -> Option<usize> {
        self.open_block.map(|index| self.blocks[index].command_row)
    }

    /// The column where the input of the open block starts (the
    /// cursor column at the B mark). `None` without a B mark.
    pub fn open_input_col(&self) -> Option<usize> {
        self.open_block
            .and_then(|index| self.blocks[index].input_col)
    }

    pub fn prompt_start(&mut self, row: usize, click_mode: ClickMode) -> u64 {
        self.close_interrupted();
        self.click_mode = click_mode;
        self.next_id += 1;
        let id = self.next_id;
        self.blocks.push(CommandBlock {
            id,
            command: String::new(),
            start_time_ms: None,
            run_time_ms: None,
            exit_status: None,
            collapsed: false,
            command_row: row,
            prompt_row: row,
            input_col: None,
        });
        self.open_block = Some(self.blocks.len() - 1);
        self.output_started = false;
        id
    }

    pub fn input_start(&mut self, row: usize, col: usize) {
        if let Some(block) = self.open_block_mut() {
            block.command_row = row;
            block.input_col = Some(col);
        }
    }

    /// Records the output start. `row` is the row of the C mark; it
    /// is not stored: the command row stays the input row (the B
    /// mark, or the prompt row without a B mark). Some shells send
    /// the C mark one row below the command line (bash sends it from
    /// PS0, after the input echo's newline), so storing `row` here
    /// would move the command row off the command line.
    pub fn output_start(&mut self, _row: usize, time_ms: u64, command: String) {
        if let Some(block) = self.open_block_mut() {
            block.command = command;
            block.start_time_ms = Some(time_ms);
            self.output_started = true;
        }
    }

    pub fn command_end(&mut self, time_ms: u64, exit_status: Option<i32>) {
        let Some(index) = self.open_block.take() else {
            return;
        };
        let block = &mut self.blocks[index];
        if self.output_started {
            block.run_time_ms = block
                .start_time_ms
                .map(|start| time_ms.saturating_sub(start));
            block.exit_status = exit_status;
        }
        self.output_started = false;
    }

    pub fn collapse(&mut self, id: u64, collapsed: bool) -> bool {
        if let Some(block) = self.blocks.iter_mut().find(|block| block.id == id) {
            block.collapsed = collapsed;
            true
        } else {
            false
        }
    }

    fn close_interrupted(&mut self) {
        if self.open_block.take().is_some() {
            self.output_started = false;
        }
    }

    fn open_block_mut(&mut self) -> Option<&mut CommandBlock> {
        self.open_block.map(|index| &mut self.blocks[index])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_timing_and_status() {
        let mut tracker = BlockTracker::default();
        let id = tracker.prompt_start(0, ClickMode::None);
        tracker.input_start(0, 0);
        tracker.output_start(0, 10, "make".into());
        tracker.command_end(25, Some(2));
        let block = tracker.get(id).unwrap();
        assert_eq!(block.command, "make");
        assert_eq!(block.start_time_ms, Some(10));
        assert_eq!(block.run_time_ms, Some(15));
        assert_eq!(block.exit_status, Some(2));
        assert!(block.is_complete());
    }

    #[test]
    fn a_new_prompt_interrupts_an_open_block() {
        let mut tracker = BlockTracker::default();
        let first = tracker.prompt_start(0, ClickMode::None);
        tracker.prompt_start(2, ClickMode::None);
        assert!(tracker.get(first).unwrap().run_time_ms.is_none());
        assert!(tracker.get(first).unwrap().exit_status.is_none());
    }

    #[test]
    fn stores_the_prompt_row_and_input_start() {
        let mut tracker = BlockTracker::default();
        let id = tracker.prompt_start(3, ClickMode::Line);
        tracker.input_start(4, 2);
        assert_eq!(tracker.click_mode(), ClickMode::Line);
        assert_eq!(tracker.open_prompt_row(), Some(3));
        assert_eq!(tracker.open_input_row(), Some(4));
        assert_eq!(tracker.open_input_col(), Some(2));
        let block = tracker.get(id).unwrap();
        assert_eq!(block.prompt_row, 3);
        assert_eq!(block.command_row, 4);
        assert_eq!(block.input_col, Some(2));
    }

    #[test]
    fn a_plain_prompt_has_no_click_mode() {
        let mut tracker = BlockTracker::default();
        tracker.prompt_start(0, ClickMode::Line);
        assert_eq!(tracker.click_mode(), ClickMode::Line);
        tracker.prompt_start(2, ClickMode::None);
        assert_eq!(tracker.click_mode(), ClickMode::None);
        // Without a B mark the input column is unknown.
        assert_eq!(tracker.open_input_col(), None);
    }
}
