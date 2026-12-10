use poocha_core::terminal::Terminal;

// Feeds 30 numbered lines into a 24-row terminal. 7 rows scroll off
// into the scrollback: "line 0" to "line 6". The screen then shows
// "line 7" at row 0 up to "line 29" at row 22. Row 23 is blank and
// holds the cursor.
fn terminal_with_lines() -> Terminal {
    let mut terminal = Terminal::new(24, 40, 1000);
    for index in 0..30 {
        terminal.feed(format!("line {index}\r\n").as_bytes(), 0);
    }
    terminal
}

fn row_text(terminal: &Terminal, index: usize) -> String {
    terminal.snapshot().rows[index]
        .text()
        .trim_end()
        .to_string()
}

#[test]
fn view_starts_at_bottom() {
    let terminal = terminal_with_lines();
    assert_eq!(terminal.view_offset(), 0);
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.view_offset, 0);
    assert_eq!(snapshot.rows.len(), 24);
    assert_eq!(snapshot.rows[0].text().trim_end(), "line 7");
    assert!(snapshot.cursor_visible);
}

#[test]
fn scroll_view_moves_the_view_up_and_clamps() {
    let mut terminal = terminal_with_lines();
    terminal.scroll_view(-3);
    assert_eq!(terminal.view_offset(), 3);
    // The window moves 3 rows up: the top row is the scrollback row
    // 3 rows above the live view ("line 4").
    assert_eq!(row_text(&terminal, 0), "line 4");
    assert_eq!(row_text(&terminal, 3), "line 7");
    terminal.scroll_view(-10_000);
    assert_eq!(terminal.view_offset(), terminal.scrollback().len());
    assert_eq!(row_text(&terminal, 0), "line 0");
    terminal.scroll_view(isize::MAX);
    assert_eq!(terminal.view_offset(), 0);
    assert_eq!(row_text(&terminal, 0), "line 7");
}

#[test]
fn new_output_resets_the_view_to_bottom() {
    let mut terminal = terminal_with_lines();
    terminal.scroll_view(-5);
    assert_eq!(terminal.view_offset(), 5);
    terminal.feed(b"x", 1);
    assert_eq!(terminal.view_offset(), 0);
    assert_eq!(row_text(&terminal, 0), "line 7");
}

#[test]
fn top_visible_row_tracks_the_view() {
    let mut terminal = terminal_with_lines();
    let scrollback_len = terminal.scrollback().len();
    // Live view: the first visible row is screen row 0, absolute row
    // scrollback_len.
    assert_eq!(terminal.top_visible_row(), scrollback_len);
    terminal.scroll_view(-3);
    assert_eq!(terminal.top_visible_row(), scrollback_len - 3);
    // Clamped at the top of the scrollback.
    terminal.scroll_view(-10_000);
    assert_eq!(terminal.top_visible_row(), 0);
    terminal.scroll_view(isize::MAX);
    assert_eq!(terminal.top_visible_row(), scrollback_len);
}

#[test]
fn top_visible_row_on_the_alternate_screen() {
    // The alternate screen has no scroll view: the first visible row
    // is screen row 0 (absolute row = scrollback length).
    let mut terminal = terminal_with_lines();
    let scrollback_len = terminal.scrollback().len();
    terminal.feed(b"\x1b[?1049h", 0);
    assert_eq!(terminal.top_visible_row(), scrollback_len);
    terminal.feed(b"\x1b[?1049l", 0);
    assert_eq!(terminal.top_visible_row(), scrollback_len);
}

#[test]
fn deep_scroll_shows_a_full_scrollback_page() {
    // A 3-row screen with 20 lines: 18 rows in the scrollback. The
    // offset can be larger than the screen height. The window then
    // holds scrollback rows only.
    let mut terminal = Terminal::new(3, 40, 100);
    for index in 0..20 {
        terminal.feed(format!("line {index}\r\n").as_bytes(), 0);
    }
    assert_eq!(terminal.scrollback().len(), 18);
    terminal.scroll_view(-100);
    assert_eq!(terminal.view_offset(), 18);
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.rows.len(), 3);
    assert_eq!(snapshot.rows[0].text().trim_end(), "line 0");
    assert_eq!(snapshot.rows[2].text().trim_end(), "line 2");
    // The cursor is below the window, so the snapshot hides it.
    assert!(!snapshot.cursor_visible);
}

#[test]
fn snapshot_rows_mix_scrollback_and_screen() {
    let mut terminal = terminal_with_lines();
    terminal.scroll_view(-2);
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.view_offset, 2);
    assert_eq!(snapshot.rows.len(), 24);
    assert_eq!(snapshot.rows[0].text().trim_end(), "line 5");
    assert_eq!(snapshot.rows[1].text().trim_end(), "line 6");
    assert_eq!(snapshot.rows[2].text().trim_end(), "line 7");
    // The scrollback itself did not change.
    assert_eq!(snapshot.scrollback_rows, 7);
}

// Runs two small commands with OSC 133 markers in a 5-row terminal.
// Two rows scroll off. Returns the terminal and the two block ids.
fn terminal_with_two_blocks() -> (Terminal, u64, u64) {
    let mut terminal = Terminal::new(5, 40, 100);
    terminal.feed(b"\x1b]133;A\x07$ ", 0);
    terminal.feed(b"\x1b]133;B\x07one", 1);
    terminal.feed(b"\x1b]133;C;cmdline=one\x07\r\n", 2);
    terminal.feed(b"out1\r\nout2\r\n", 3);
    terminal.feed(b"\x1b]133;D;0\x07", 4);
    terminal.feed(b"\x1b]133;A\x07$ ", 5);
    terminal.feed(b"\x1b]133;B\x07two", 6);
    terminal.feed(b"\x1b]133;C;cmdline=two\x07\r\n", 7);
    terminal.feed(b"o3\r\no4\r\n", 8);
    terminal.feed(b"\x1b]133;D;0\x07", 9);
    let first = terminal.blocks().blocks()[0].id;
    let second = terminal.blocks().blocks()[1].id;
    (terminal, first, second)
}

#[test]
fn prompt_rows_are_absolute() {
    let (terminal, _, _) = terminal_with_two_blocks();
    assert_eq!(terminal.scrollback().len(), 2);
    assert_eq!(terminal.scrollback().rows()[0].text().trim_end(), "$ one");
    // Absolute rows: scrollback row 0 is 0; screen row r is
    // scrollback_len + r. Block 1 starts at scrollback row 0. Block 2
    // starts at screen row 1, so absolute row 2 + 1 = 3.
    assert_eq!(terminal.prompt_rows(), vec![0, 3]);
}

#[test]
fn scroll_to_top_row_places_the_row() {
    let (mut terminal, first, _) = terminal_with_two_blocks();
    let prompts = terminal.prompt_rows();
    terminal.scroll_to_top_row(prompts[0]);
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.rows[0].block_id, Some(first));
    assert_eq!(snapshot.rows[0].text().trim_end(), "$ one");
    // A row on the live screen clamps to the bottom.
    terminal.scroll_to_top_row(prompts[1]);
    assert_eq!(terminal.view_offset(), 0);
}

#[test]
fn collapsed_snapshot_remaps_the_cursor() {
    let mut terminal = Terminal::new(6, 40, 100);
    terminal.feed(b"\x1b]133;A\x07$ ", 0);
    terminal.feed(b"\x1b]133;B\x07one", 1);
    terminal.feed(b"\x1b]133;C;cmdline=one\x07\r\n", 2);
    terminal.feed(b"o1\r\no2\r\n", 3);
    terminal.feed(b"\x1b]133;D;0\x07", 4);
    terminal.feed(b"\x1b]133;A\x07$ ", 5);
    terminal.feed(b"\x1b]133;B\x07two", 6);
    terminal.feed(b"\x1b]133;C;cmdline=two\x07\r\n", 7);
    terminal.feed(b"done", 8);
    let blocks = terminal.blocks().blocks();
    let first = blocks[0].id;
    let second = blocks[1].id;
    // The cursor sits on the "done" row (screen row 4).
    assert_eq!(terminal.snapshot().cursor.row, 4);
    // Collapse block 1: rows 1 and 2 ("o1", "o2") are filtered out.
    // The cursor row must follow its logical row.
    assert!(terminal.blocks_mut().collapse(first, true));
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.rows[2].text().trim_end(), "done");
    assert_eq!(snapshot.cursor.row, 2);
    assert!(snapshot.cursor_visible);
    // Collapse block 2 too: the cursor row is inside a collapsed
    // block, so the snapshot hides the cursor.
    assert!(terminal.blocks_mut().collapse(second, true));
    let snapshot = terminal.snapshot();
    assert!(!snapshot.cursor_visible);
}
