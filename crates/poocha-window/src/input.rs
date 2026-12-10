//! Input mapping: winit events to poocha key and mouse encodings.
//!
//! This crate has no poocha dependencies (the PRD crate rules). The
//! binary maps `Mods` and `MouseButtonKind` to the core types.

use winit::event::{KeyEvent, MouseButton};
use winit::keyboard::{Key, NamedKey};

/// The modifier state during an input event.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
    /// The logo key (Super on Linux and Windows, Command on macOS).
    /// The key encoder ignores it: the encoded bytes use shift, alt,
    /// and ctrl only.
    pub logo: bool,
}

impl Mods {
    /// Maps the winit modifier state.
    pub fn from_winit(modifiers: winit::keyboard::ModifiersState) -> Mods {
        Mods {
            shift: modifiers.shift_key(),
            alt: modifiers.alt_key(),
            ctrl: modifiers.control_key(),
            logo: modifiers.super_key(),
        }
    }
}

/// A simplified mouse button. The binary maps this to the core type.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MouseButtonKind {
    Left,
    Middle,
    Right,
    Other,
}

/// Maps a winit mouse button to a poocha button kind.
pub fn mouse_button(button: MouseButton) -> MouseButtonKind {
    match button {
        MouseButton::Left => MouseButtonKind::Left,
        MouseButton::Middle => MouseButtonKind::Middle,
        MouseButton::Right => MouseButtonKind::Right,
        _ => MouseButtonKind::Other,
    }
}

/// Encodes a key press for the program, legacy encoding. Returns the
/// bytes to write to the PTY. `application_cursor` enables the SS3
/// arrow and Home/End sequences.
///
/// The Kitty keyboard protocol encoding is minimal in M2: the core
/// tracks the flags, and the legacy encoding still applies for the
/// common keys.
pub fn encode_key(event: &KeyEvent, mods: Mods, application_cursor: bool) -> Option<Vec<u8>> {
    encode_logical_key(&event.logical_key, mods, application_cursor)
}

/// Encodes a logical key. This function is separate from `encode_key`
/// so tests can build a `Key` without a full `KeyEvent`.
pub fn encode_logical_key<S: AsRef<str>>(
    key: &Key<S>,
    mods: Mods,
    application_cursor: bool,
) -> Option<Vec<u8>> {
    match key {
        Key::Character(text) => encode_character(text.as_ref(), mods),
        Key::Named(named) => encode_named(named, mods, application_cursor),
        _ => None,
    }
}

fn encode_character(text: &str, mods: Mods) -> Option<Vec<u8>> {
    let character = text.chars().next()?;
    // Ctrl with a letter sends the control byte.
    if mods.ctrl && character.is_ascii_lowercase() {
        let byte = character as u8 - b'a' + 1;
        return Some(vec![byte]);
    }
    if mods.ctrl && character.is_ascii() && (' '..'?').contains(&character) {
        // Ctrl+space is NUL, ctrl+[ is ESC, and so on.
        return Some(vec![character as u8 - b' ']);
    }
    // Alt (Option on macOS, feature 24) sends ESC before the bytes.
    let mut bytes = Vec::with_capacity(5);
    if mods.alt {
        bytes.push(0x1b);
    }
    bytes.extend_from_slice(text.as_bytes());
    Some(bytes)
}

fn encode_named(named: &NamedKey, mods: Mods, application_cursor: bool) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(8);
    if mods.alt {
        bytes.push(0x1b);
    }
    match named {
        NamedKey::Enter => bytes.push(b'\r'),
        NamedKey::Tab => bytes.push(b'\t'),
        NamedKey::Backspace => bytes.push(0x7f),
        NamedKey::Escape => bytes.push(0x1b),
        NamedKey::Space => bytes.push(b' '),
        NamedKey::ArrowDown => csi(&mut bytes, application_cursor, "B"),
        NamedKey::ArrowUp => csi(&mut bytes, application_cursor, "A"),
        NamedKey::ArrowRight => csi(&mut bytes, application_cursor, "C"),
        NamedKey::ArrowLeft => csi(&mut bytes, application_cursor, "D"),
        NamedKey::Home => csi(&mut bytes, application_cursor, "H"),
        NamedKey::End => csi(&mut bytes, application_cursor, "F"),
        NamedKey::PageUp => bytes.extend_from_slice(b"\x1b[5~".as_slice()),
        NamedKey::PageDown => bytes.extend_from_slice(b"\x1b[6~".as_slice()),
        NamedKey::Insert => bytes.extend_from_slice(b"\x1b[2~".as_slice()),
        NamedKey::Delete => bytes.extend_from_slice(b"\x1b[3~".as_slice()),
        NamedKey::F1 => bytes.extend_from_slice(b"\x1bOP".as_slice()),
        NamedKey::F2 => bytes.extend_from_slice(b"\x1bOQ".as_slice()),
        NamedKey::F3 => bytes.extend_from_slice(b"\x1bOR".as_slice()),
        NamedKey::F4 => bytes.extend_from_slice(b"\x1bOS".as_slice()),
        NamedKey::F5 => bytes.extend_from_slice(b"\x1b[15~".as_slice()),
        NamedKey::F6 => bytes.extend_from_slice(b"\x1b[17~".as_slice()),
        NamedKey::F7 => bytes.extend_from_slice(b"\x1b[18~".as_slice()),
        NamedKey::F8 => bytes.extend_from_slice(b"\x1b[19~".as_slice()),
        NamedKey::F9 => bytes.extend_from_slice(b"\x1b[20~".as_slice()),
        NamedKey::F10 => bytes.extend_from_slice(b"\x1b[21~".as_slice()),
        NamedKey::F11 => bytes.extend_from_slice(b"\x1b[23~".as_slice()),
        NamedKey::F12 => bytes.extend_from_slice(b"\x1b[24~".as_slice()),
        _ => return None,
    }
    Some(bytes)
}

/// CSI in the normal mode, SS3 in application cursor mode.
fn csi(bytes: &mut Vec<u8>, application_cursor: bool, sequence: &str) {
    if application_cursor {
        bytes.extend_from_slice(b"\x1bO".as_slice());
    } else {
        bytes.extend_from_slice(b"\x1b[".as_slice());
    }
    bytes.extend_from_slice(sequence.as_bytes());
}
