//! Tests for mouse modes (feature 4) and OSC 52 (feature 13).

use poocha_core::terminal::{
    Mods, MouseButton, MouseEventKind, MouseTracking, Terminal, TerminalEvent,
};

fn terminal() -> Terminal {
    Terminal::new(24, 80, 100)
}

fn enable(terminal: &mut Terminal, sequence: &str) {
    terminal.feed(sequence.as_bytes(), 0);
}

#[test]
fn mode_1000_sets_normal_tracking() {
    let mut term = terminal();
    enable(&mut term, "\x1b[?1000h");
    assert_eq!(term.modes().mouse_tracking, MouseTracking::Normal);
    enable(&mut term, "\x1b[?1000l");
    assert_eq!(term.modes().mouse_tracking, MouseTracking::Off);
}

#[test]
fn modes_1002_and_1003_set_their_tracking() {
    let mut term = terminal();
    enable(&mut term, "\x1b[?1002h");
    assert_eq!(term.modes().mouse_tracking, MouseTracking::ButtonEvent);
    enable(&mut term, "\x1b[?1003h");
    assert_eq!(term.modes().mouse_tracking, MouseTracking::AnyEvent);
}

#[test]
fn mode_1006_sets_sgr_encoding() {
    let mut term = terminal();
    assert!(!term.modes().mouse_sgr);
    enable(&mut term, "\x1b[?1006h");
    assert!(term.modes().mouse_sgr);
}

#[test]
fn no_event_is_encoded_when_tracking_is_off() {
    let term = terminal();
    assert!(
        term.mouse_event(
            MouseEventKind::Press,
            MouseButton::Left,
            10,
            5,
            Mods::default()
        )
        .is_none()
    );
}

#[test]
fn sgr_press_and_release_encoding() {
    let mut term = terminal();
    enable(&mut term, "\x1b[?1000h\x1b[?1006h");
    let press = term
        .mouse_event(
            MouseEventKind::Press,
            MouseButton::Left,
            10,
            5,
            Mods::default(),
        )
        .unwrap();
    assert_eq!(press, b"\x1b[<0;10;5M");
    let release = term
        .mouse_event(
            MouseEventKind::Release,
            MouseButton::Left,
            10,
            5,
            Mods::default(),
        )
        .unwrap();
    assert_eq!(release, b"\x1b[<0;10;5m");
}

#[test]
fn sgr_encoding_adds_modifiers_and_motion() {
    let mut term = terminal();
    enable(&mut term, "\x1b[?1003h\x1b[?1006h");
    let mods = Mods {
        shift: true,
        alt: false,
        ctrl: true,
    };
    // cb = 3 (no button) + 32 (motion) + 4 (shift) + 16 (ctrl) = 55.
    let event = term
        .mouse_event(MouseEventKind::Move, MouseButton::None, 20, 8, mods)
        .unwrap();
    assert_eq!(event, b"\x1b[<55;20;8M");
    // cb = 64 (wheel up) + 8 (alt).
    let mods = Mods {
        shift: false,
        alt: true,
        ctrl: false,
    };
    let event = term
        .mouse_event(MouseEventKind::Press, MouseButton::WheelUp, 1, 1, mods)
        .unwrap();
    assert_eq!(event, b"\x1b[<72;1;1M");
}

#[test]
fn motion_rules_follow_the_tracking_mode() {
    let mut term = terminal();
    enable(&mut term, "\x1b[?1006h\x1b[?1000h");
    // Normal mode: no motion events.
    assert!(
        term.mouse_event(
            MouseEventKind::Move,
            MouseButton::Left,
            5,
            5,
            Mods::default()
        )
        .is_none()
    );
    // Button-event mode: motion only with a button held.
    enable(&mut term, "\x1b[?1000l\x1b[?1002h");
    assert!(
        term.mouse_event(
            MouseEventKind::Move,
            MouseButton::None,
            5,
            5,
            Mods::default()
        )
        .is_none()
    );
    assert!(
        term.mouse_event(
            MouseEventKind::Move,
            MouseButton::Left,
            5,
            5,
            Mods::default()
        )
        .is_some()
    );
}

#[test]
fn the_wheel_has_no_release_event() {
    let mut term = terminal();
    enable(&mut term, "\x1b[?1000h\x1b[?1006h");
    assert!(
        term.mouse_event(
            MouseEventKind::Release,
            MouseButton::WheelDown,
            5,
            5,
            Mods::default()
        )
        .is_none()
    );
}

#[test]
fn legacy_encoding_without_1006() {
    let mut term = terminal();
    enable(&mut term, "\x1b[?1000h");
    let press = term
        .mouse_event(
            MouseEventKind::Press,
            MouseButton::Right,
            10,
            5,
            Mods::default(),
        )
        .unwrap();
    // ESC [ M then cb=34 (button 2 + 32), x=42, y=37.
    assert_eq!(press, [0x1b, b'[', b'M', 34, 42, 37]);
    let _ = press;
}

#[test]
fn legacy_encoding_limits_positions() {
    let mut term = terminal();
    enable(&mut term, "\x1b[?1000h");
    assert!(
        term.mouse_event(
            MouseEventKind::Press,
            MouseButton::Left,
            300,
            5,
            Mods::default()
        )
        .is_none()
    );
}

#[test]
fn legacy_release_uses_button_code_3() {
    let mut term = terminal();
    enable(&mut term, "\x1b[?1000h");
    let release = term
        .mouse_event(
            MouseEventKind::Release,
            MouseButton::Left,
            10,
            5,
            Mods::default(),
        )
        .unwrap();
    // ESC [ M then cb=35, x=42, y=37.
    assert_eq!(release, [0x1b, b'[', b'M', 35, 42, 37]);
}

#[test]
fn osc_52_set_emits_a_clipboard_event() {
    let mut term = terminal();
    let events = term.feed(b"\x1b]52;c;aGVsbG8=\x07", 0);
    assert_eq!(
        events,
        [TerminalEvent::ClipboardSet {
            target: "c".into(),
            data: "aGVsbG8=".into(),
        }]
    );
}

#[test]
fn osc_52_query_emits_a_query_event() {
    let mut term = terminal();
    let events = term.feed(b"\x1b]52;p;?\x1b\\", 0);
    assert_eq!(
        events,
        [TerminalEvent::ClipboardQuery { target: "p".into() }]
    );
}

#[test]
fn clipboard_reply_builds_the_osc_52_response() {
    assert_eq!(
        Terminal::clipboard_reply("c", "aGVsbG8="),
        b"\x1b]52;c;aGVsbG8=\x1b\\".to_vec()
    );
}
