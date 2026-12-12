use poocha_core::terminal::Terminal;

fn complete_block(terminal: &mut Terminal, output: &str) -> u64 {
    terminal.feed(b"\x1b]133;A\x07$ ", 0);
    terminal.feed(b"\x1b]133;B\x07make", 1);
    terminal.feed(b"\x1b]133;C;cmdline=make\x07\r\n", 10);
    terminal.feed(output.as_bytes(), 11);
    terminal.feed(b"\x1b]133;D;2\x07", 30);
    terminal.blocks().blocks()[0].id
}

#[test]
fn creates_block_with_status_and_execution_time() {
    let mut terminal = Terminal::new(6, 30, 20);
    let id = complete_block(&mut terminal, "ok\r\nerror\r\n");
    let block = terminal.blocks().get(id).unwrap();
    assert_eq!(block.command, "make");
    assert_eq!(block.start_time_ms, Some(10));
    assert_eq!(block.run_time_ms, Some(20));
    assert_eq!(block.exit_status, Some(2));
}

#[test]
fn collapse_keeps_the_command_row_visible() {
    let mut terminal = Terminal::new(6, 30, 20);
    let id = complete_block(&mut terminal, "one\r\ntwo\r\nthree\r\n");
    assert!(terminal.blocks_mut().collapse(id, true));
    let snapshot = terminal.snapshot();
    assert!(snapshot.rows[0].text().contains("make"));
    assert!(!snapshot.rows.iter().any(|row| {
        let text = row.text();
        text.contains("one") || text.contains("two") || text.contains("three")
    }));
}

#[test]
fn snapshot_lists_the_visible_command_rows() {
    let mut terminal = Terminal::new(6, 30, 20);
    let first = complete_block(&mut terminal, "one\r\ntwo\r\n");
    complete_block(&mut terminal, "three\r\n");
    let snapshot = terminal.snapshot();
    // Each block marks its command row: row 0 holds "make" (block 1)
    // and row 3 holds the second "make" (block 2).
    assert_eq!(snapshot.command_rows, vec![0, 3]);
    assert!(snapshot.rows[0].text().contains("make"));
    assert!(snapshot.rows[3].text().contains("make"));
    // A collapsed block keeps its command row in the list.
    assert!(terminal.blocks_mut().collapse(first, true));
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.command_rows, vec![0, 1]);
    assert!(snapshot.rows[1].text().contains("make"));
}

#[test]
fn block_command_row_reads_the_screen_row() {
    let mut terminal = Terminal::new(6, 30, 20);
    let id = complete_block(&mut terminal, "ok\r\n");
    let row = terminal.block_command_row(id).expect("command row");
    assert!(row.text().contains("make"));
    assert_eq!(row.block_id, Some(id));
}

#[test]
fn block_command_row_reads_the_scrollback_row() {
    // 10 output lines on a 6-row screen push the command row into
    // the scrollback.
    let mut terminal = Terminal::new(6, 30, 20);
    let id = complete_block(
        &mut terminal,
        "1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\n9\r\n10\r\n",
    );
    assert!(!terminal.scrollback().is_empty());
    let row = terminal.block_command_row(id).expect("command row");
    assert!(row.text().contains("make"));
}

#[test]
fn block_command_row_is_none_for_unknown_and_dropped_rows() {
    let mut terminal = Terminal::new(6, 30, 5);
    assert!(terminal.block_command_row(99).is_none());
    // The 5-row scrollback cannot hold the command row after this
    // output.
    let id = complete_block(
        &mut terminal,
        "1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\n9\r\n10\r\n",
    );
    assert!(terminal.block_command_row(id).is_none());
}

#[test]
fn resize_preserves_block_boundaries() {
    let mut terminal = Terminal::new(6, 30, 20);
    let id = complete_block(&mut terminal, "abcdefghijklmno\r\n");
    terminal.resize(6, 10, 100, 60);
    assert!(
        terminal
            .screens()
            .primary()
            .cells()
            .iter()
            .any(|row| row.block_id == Some(id))
    );
    assert!(
        terminal
            .screens()
            .primary()
            .cells()
            .iter()
            .filter(|row| row.block_id == Some(id))
            .any(|row| row.wrapped)
    );
}

#[test]
fn scrollback_keeps_block_ids() {
    let mut terminal = Terminal::new(3, 30, 20);
    let id = complete_block(&mut terminal, "one\r\ntwo\r\nthree\r\nfour\r\nfive\r\n");
    assert!(!terminal.scrollback().is_empty());
    assert!(
        terminal
            .scrollback()
            .rows()
            .iter()
            .any(|row| row.block_id == Some(id))
    );
}

#[test]
fn a_new_prompt_interrupts_an_open_block() {
    let mut terminal = Terminal::new(6, 30, 20);
    terminal.feed(b"\x1b]133;A\x07$ ", 0);
    terminal.feed(b"\x1b]133;B\x07make", 1);
    terminal.feed(b"\x1b]133;C;cmdline=make\x07\r\npartial\r\n", 10);
    terminal.feed(b"\x1b]133;A\x07$ ", 20);
    let block = &terminal.blocks().blocks()[0];
    assert!(block.run_time_ms.is_none());
    assert!(block.exit_status.is_none());
}

#[test]
fn status_without_output_start_is_ignored() {
    let mut terminal = Terminal::new(6, 30, 20);
    terminal.feed(b"\x1b]133;A\x07\x1b]133;D;9\x07", 0);
    let block = &terminal.blocks().blocks()[0];
    assert!(block.exit_status.is_none());
    assert!(block.run_time_ms.is_none());
}

#[test]
fn alternate_screen_does_not_create_blocks() {
    let mut terminal = Terminal::new(6, 30, 20);
    // A block is open on the primary screen.
    terminal.feed(
        b"\x1b]133;A\x07$ \x1b]133;B\x07make\x1b]133;C;cmdline=make\x07\r\n",
        0,
    );
    terminal.screens_mut().enter_alternate(true);
    terminal.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07make", 0);
    assert_eq!(terminal.blocks().blocks().len(), 1);
    // The alternate screen rows carry no block id: a collapsed block
    // must not hide them, and the app draws no stripes there.
    assert!(
        terminal
            .screens()
            .active()
            .cells()
            .iter()
            .all(|row| row.block_id.is_none())
    );
}

#[test]
fn output_without_markers_creates_no_blocks() {
    let mut terminal = Terminal::new(6, 30, 20);
    terminal.feed(b"$ make\r\nok\r\n", 0);
    assert!(terminal.blocks().blocks().is_empty());
}
