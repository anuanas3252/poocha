//! Mouse tracking modes and event encoding (feature 4).
//!
//! Supported modes: 1000 (normal), 1002 (button event), 1003 (any
//! event), and 1006 (SGR encoding). X10 and urxvt encodings are not
//! supported.

/// How much the program wants to know about the mouse.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MouseTracking {
    /// The program gets no mouse events.
    #[default]
    Off,
    /// Mode 1000: button presses and releases.
    Normal,
    /// Mode 1002: also motion with a button held.
    ButtonEvent,
    /// Mode 1003: all motion.
    AnyEvent,
}

/// A mouse button.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    /// No button. Used for motion with no button held.
    None,
    WheelUp,
    WheelDown,
    WheelLeft,
    WheelRight,
}

/// The kind of mouse event.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MouseEventKind {
    Press,
    Release,
    Move,
}

/// The modifier keys that are held during the event.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

impl Mods {
    fn bits(self) -> u8 {
        (u8::from(self.shift) << 2) | (u8::from(self.alt) << 3) | (u8::from(self.ctrl) << 4)
    }
}

/// Encodes one mouse event for the program. `col` and `row` are
/// 1-based cell positions. Returns `None` when the tracking mode does
/// not report this event.
pub fn encode(
    tracking: MouseTracking,
    sgr: bool,
    kind: MouseEventKind,
    button: MouseButton,
    col: usize,
    row: usize,
    mods: Mods,
) -> Option<Vec<u8>> {
    if tracking == MouseTracking::Off {
        return None;
    }
    let wheel = matches!(
        button,
        MouseButton::WheelUp
            | MouseButton::WheelDown
            | MouseButton::WheelLeft
            | MouseButton::WheelRight
    );
    match kind {
        // The wheel has no release event.
        MouseEventKind::Release if wheel => return None,
        MouseEventKind::Press | MouseEventKind::Release => {}
        MouseEventKind::Move => match tracking {
            MouseTracking::AnyEvent => {}
            MouseTracking::ButtonEvent if button != MouseButton::None => {}
            _ => return None,
        },
    }

    let base = match button {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
        MouseButton::None => 3,
        MouseButton::WheelUp => 64,
        MouseButton::WheelDown => 65,
        MouseButton::WheelLeft => 66,
        MouseButton::WheelRight => 67,
    };
    let motion = u8::from(kind == MouseEventKind::Move) << 5;
    let cb = base + motion + mods.bits();

    let x = col.max(1);
    let y = row.max(1);
    if sgr {
        let end = if kind == MouseEventKind::Release {
            'm'
        } else {
            'M'
        };
        Some(format!("\x1b[<{cb};{x};{y}{end}").into_bytes())
    } else if kind == MouseEventKind::Release {
        // The legacy encoding has no button in a release event.
        legacy(3, x, y)
    } else {
        legacy(cb, x, y)
    }
}

/// The legacy X11 encoding: `ESC [ M` plus three bytes. Positions over
/// 223 do not fit and are dropped.
fn legacy(cb: u8, x: usize, y: usize) -> Option<Vec<u8>> {
    if x > 223 || y > 223 {
        return None;
    }
    Some(vec![
        0x1b,
        b'[',
        b'M',
        cb + 32,
        (x as u8) + 32,
        (y as u8) + 32,
    ])
}
