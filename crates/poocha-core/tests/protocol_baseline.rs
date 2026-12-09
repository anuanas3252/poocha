use poocha_core::terminal::{Color, Terminal, TerminalEvent, Underline};

fn replies(events: &[TerminalEvent]) -> Vec<Vec<u8>> {
    events
        .iter()
        .filter_map(|event| match event {
            TerminalEvent::Reply(bytes) => Some(bytes.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn handles_cursor_and_erase_sequences() {
    let mut terminal = Terminal::new(4, 10, 10);
    terminal.feed(b"abc\x1b[1DZ", 0);
    assert!(terminal.row_text(0).starts_with("abZ"));
    terminal.feed(b"\x1b[2;1H\x1b[K", 0);
    assert_eq!(terminal.screens().active().cursor().row, 1);
    assert_eq!(terminal.row_text(1), "          ");
}

#[test]
fn applies_sgr_true_color_with_semicolons() {
    let mut terminal = Terminal::new(2, 10, 10);
    terminal.feed(b"\x1b[38;2;1;2;3;48;5;9mX", 0);
    let cell = terminal.screens().active().cell(0, 0).unwrap();
    assert_eq!(cell.style.foreground, Color::Rgb(1, 2, 3));
    assert_eq!(cell.style.background, Color::Indexed(9));
}

#[test]
fn applies_sgr_true_color_and_underline_with_colons() {
    let mut terminal = Terminal::new(2, 10, 10);
    terminal.feed(b"\x1b[38:2:4:5:6;4:3;58:2:7:8:9mX", 0);
    let cell = terminal.screens().active().cell(0, 0).unwrap();
    assert_eq!(cell.style.foreground, Color::Rgb(4, 5, 6));
    assert_eq!(cell.style.underline, Underline::Curly);
    assert_eq!(cell.style.underline_color, Color::Rgb(7, 8, 9));
}

#[test]
fn stores_synchronized_mode_until_resize() {
    let mut terminal = Terminal::new(2, 10, 10);
    terminal.feed(b"\x1b[?2026h", 0);
    assert!(terminal.modes().synchronized_output);
    terminal.resize(2, 20, 200, 80);
    assert!(!terminal.modes().synchronized_output);
}

#[test]
fn switches_alternate_screen_with_mode_1049() {
    let mut terminal = Terminal::new(2, 10, 10);
    terminal.feed(b"main", 0);
    terminal.feed(b"\x1b[?1049halt", 0);
    assert_eq!(terminal.row_text(0), "alt       ");
    terminal.feed(b"\x1b[?1049l", 0);
    assert_eq!(terminal.row_text(0), "main      ");
}

#[test]
fn handles_kitty_keyboard_stack_and_query() {
    let mut terminal = Terminal::new(2, 10, 10);
    terminal.feed(b"\x1b[>5u", 0);
    terminal.feed(b"\x1b[=2;2u", 0);
    assert_eq!(terminal.keyboard().flags(), 7);
    let events = terminal.feed(b"\x1b[?u", 0);
    assert_eq!(replies(&events), vec![b"\x1b[?7u".to_vec()]);
    terminal.feed(b"\x1b[<1u", 0);
    assert_eq!(terminal.keyboard().flags(), 0);
}

#[test]
fn reports_sizes_and_device_attributes() {
    let mut terminal = Terminal::new(4, 10, 10);
    terminal.resize(4, 10, 200, 80);
    let events = terminal.feed(b"\x1b[14t\x1b[16t\x1b[18t\x1b[c", 0);
    let replies = replies(&events);
    assert!(replies.contains(&b"\x1b[4;80;200t".to_vec()));
    assert!(replies.contains(&b"\x1b[6;20;20t".to_vec()));
    assert!(replies.contains(&b"\x1b[8;4;10t".to_vec()));
    assert!(replies.iter().any(|reply| reply.starts_with(b"\x1b[?62;")));
}

#[test]
fn reports_version_without_program_text() {
    let mut terminal = Terminal::new(2, 10, 10);
    let events = terminal.feed(b"\x1b[>0q", 0);
    assert_eq!(
        replies(&events),
        vec![b"\x1bP>|poocha 0.0.0\x1b\\".to_vec()]
    );
}

#[test]
fn csi_22_j_clears_scrollback() {
    let mut terminal = Terminal::new(2, 5, 10);
    terminal.feed(b"onetwoabcxy", 0);
    assert!(!terminal.scrollback().is_empty());
    terminal.feed(b"\x1b[22J", 0);
    assert!(terminal.scrollback().is_empty());
}

#[test]
fn dec_special_graphics_maps_line_characters() {
    let mut terminal = Terminal::new(2, 10, 10);
    terminal.feed(b"\x1b(0lqk\x1b(B", 0);
    assert!(terminal.row_text(0).starts_with("┌─┐"));
}

#[test]
fn ris_resets_terminal_state() {
    let mut terminal = Terminal::new(2, 10, 10);
    terminal.feed(b"\x1b[31mred\x1bc", 0);
    assert_eq!(terminal.row_text(0), "          ");
    assert_eq!(terminal.current_style().foreground, Color::Default);
}

#[test]
fn sets_queries_and_resets_palette_colors() {
    let mut terminal = Terminal::new(2, 10, 10);
    terminal.feed(b"\x1b]4;9;#010203\x1b\\", 0);
    assert_eq!(terminal.palette_color(9), Color::Rgb(1, 2, 3));
    let events = terminal.feed(b"\x1b]4;9;?\x1b\\", 0);
    assert!(
        replies(&events)
            .iter()
            .any(|reply| reply.starts_with(b"\x1b]4;9;rgb:0101/0202/0303"))
    );
    terminal.feed(b"\x1b]104;9\x1b\\", 0);
    assert_ne!(terminal.palette_color(9), Color::Rgb(1, 2, 3));
}

#[test]
fn stores_dynamic_colors_and_answers_queries() {
    let mut terminal = Terminal::new(2, 10, 10);
    terminal.feed(b"\x1b]10;#a0b0c0\x1b\\", 0);
    assert_eq!(terminal.dynamic_color(10), Some(Color::Rgb(160, 176, 192)));
    let events = terminal.feed(b"\x1b]10;?\x1b\\", 0);
    assert!(
        replies(&events)
            .iter()
            .any(|reply| reply.starts_with(b"\x1b]10;rgb:a0a0/b0b0/c0c0"))
    );
}

#[test]
fn handles_kitty_color_protocol_keys() {
    let mut terminal = Terminal::new(2, 10, 10);
    terminal.feed(b"\x1b]21;background=#112233;color4=#445566\x1b\\", 0);
    assert_eq!(terminal.dynamic_color(11), Some(Color::Rgb(17, 34, 51)));
    assert_eq!(terminal.palette_color(4), Color::Rgb(68, 85, 102));
}

#[test]
fn answers_xtgettcap_from_known_values() {
    let mut terminal = Terminal::new(2, 10, 10);
    let events = terminal.feed(b"\x1bP+q544E\x1b\\", 0);
    assert_eq!(
        replies(&events),
        vec![b"\x1bP1+r544E=706F6F636861\x1b\\".to_vec()]
    );
}

#[test]
fn answers_decrqss_from_known_state() {
    let mut terminal = Terminal::new(2, 10, 10);
    let events = terminal.feed(b"\x1bP$qm\x1b\\", 0);
    assert_eq!(replies(&events), vec![b"\x1bP1$r0m\x1b\\".to_vec()]);
}

#[test]
fn malicious_title_is_not_echoed_in_replies() {
    let mut terminal = Terminal::new(2, 10, 10);
    terminal.feed(b"\x1b]2;$(touch /tmp/poocha-unsafe)\x07", 0);
    let events = terminal.feed(b"\x1b[>0q", 0);
    let replies = replies(&events);
    assert_eq!(replies.len(), 1);
    assert!(!replies[0].windows(12).any(|part| part == b"poocha-unsafe"));
}

#[test]
fn in_band_resize_returns_a_report_when_enabled() {
    let mut terminal = Terminal::new(2, 10, 10);
    terminal.feed(b"\x1b[?2048h", 0);
    let events = terminal.resize(3, 12, 240, 90);
    assert_eq!(replies(&events), vec![b"\x1b[48;3;12;240;90t".to_vec()]);
}
