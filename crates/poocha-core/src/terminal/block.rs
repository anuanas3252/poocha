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

    pub fn prompt_start(&mut self, row: usize) -> u64 {
        self.close_interrupted();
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
        });
        self.open_block = Some(self.blocks.len() - 1);
        self.output_started = false;
        id
    }

    pub fn input_start(&mut self, row: usize) {
        if let Some(block) = self.open_block_mut() {
            block.command_row = row;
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
        let id = tracker.prompt_start(0);
        tracker.input_start(0);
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
        let first = tracker.prompt_start(0);
        tracker.prompt_start(2);
        assert!(tracker.get(first).unwrap().run_time_ms.is_none());
        assert!(tracker.get(first).unwrap().exit_status.is_none());
    }
}
