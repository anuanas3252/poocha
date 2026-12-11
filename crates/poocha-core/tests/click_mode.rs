//! Tests for the click-to-move state (OSC 133 `cl=line`).

use poocha_core::terminal::{ClickMode, Terminal};

#[test]
fn cl_line_sets_the_click_mode() {
    let mut terminal = Terminal::new(24, 80, 100);
    terminal.feed(b"\x1b]133;A;cl=line\x07", 0);
    assert_eq!(terminal.blocks().click_mode(), ClickMode::Line);
}

#[test]
fn a_plain_prompt_clears_the_click_mode() {
    let mut terminal = Terminal::new(24, 80, 100);
    terminal.feed(b"\x1b]133;A;cl=line\x07", 0);
    assert_eq!(terminal.blocks().click_mode(), ClickMode::Line);
    terminal.feed(b"\x1b]133;D;0\x07\x1b]133;A\x07", 1);
    assert_eq!(terminal.blocks().click_mode(), ClickMode::None);
}

#[test]
fn the_open_block_stores_prompt_row_input_row_and_column() {
    let mut terminal = Terminal::new(24, 80, 100);
    terminal.feed(b"\x1b]133;A;cl=line\x07$ \x1b]133;B\x07", 0);
    assert_eq!(terminal.blocks().open_prompt_row(), Some(0));
    assert_eq!(terminal.blocks().open_input_row(), Some(0));
    assert_eq!(terminal.blocks().open_input_col(), Some(2));
}

#[test]
fn the_input_row_follows_a_wrapped_prompt() {
    let mut terminal = Terminal::new(24, 10, 100);
    // A 12-column prompt on a 10-column grid wraps to row 1.
    terminal.feed(b"\x1b]133;A;cl=line\x07", 0);
    terminal.feed(b"abcdefghijkl", 1);
    terminal.feed(b"\x1b]133;B\x07", 2);
    assert_eq!(terminal.blocks().open_prompt_row(), Some(0));
    assert_eq!(terminal.blocks().open_input_row(), Some(1));
    assert_eq!(terminal.blocks().open_input_col(), Some(2));
}

#[test]
fn a_closed_block_has_no_open_rows() {
    let mut terminal = Terminal::new(24, 80, 100);
    terminal.feed(
        b"\x1b]133;A;cl=line\x07$ \x1b]133;B\x07ls\x1b]133;C\x07\r\n",
        0,
    );
    terminal.feed(b"\x1b]133;D;0\x07", 1);
    assert_eq!(terminal.blocks().open_input_row(), None);
    assert_eq!(terminal.blocks().open_prompt_row(), None);
    assert_eq!(terminal.blocks().open_input_col(), None);
}
