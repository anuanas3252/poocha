//! Tests for the key encoder.

use poocha_window::{Mods, encode_logical_key};
use winit::keyboard::{Key, NamedKey};

fn character(c: char) -> Key<&'static str> {
    let text: &'static str = Box::leak(c.to_string().into_boxed_str());
    Key::Character(text)
}

#[test]
fn plain_character() {
    let bytes = encode_logical_key(&character('a'), Mods::default(), false).unwrap();
    assert_eq!(bytes, b"a");
}

#[test]
fn unicode_character() {
    let bytes = encode_logical_key(&character('ä'), Mods::default(), false).unwrap();
    assert_eq!(bytes, "ä".as_bytes());
}

#[test]
fn ctrl_c_sends_control_byte() {
    let mods = Mods {
        ctrl: true,
        ..Mods::default()
    };
    let bytes = encode_logical_key(&character('c'), mods, false).unwrap();
    assert_eq!(bytes, vec![3]);
}

#[test]
fn alt_a_sends_escape_prefix() {
    let mods = Mods {
        alt: true,
        ..Mods::default()
    };
    let bytes = encode_logical_key(&character('a'), mods, false).unwrap();
    assert_eq!(bytes, vec![0x1b, b'a']);
}

#[test]
fn logo_does_not_change_encoding() {
    // The encoded bytes use shift, alt, and ctrl only.
    let mods = Mods {
        logo: true,
        ..Mods::default()
    };
    let bytes = encode_logical_key(&character('a'), mods, false).unwrap();
    assert_eq!(bytes, b"a");
}

#[test]
fn enter_and_tab() {
    let enter = Key::<&'static str>::Named(NamedKey::Enter);
    assert_eq!(
        encode_logical_key(&enter, Mods::default(), false).unwrap(),
        b"\r".to_vec()
    );
    let tab = Key::<&'static str>::Named(NamedKey::Tab);
    assert_eq!(
        encode_logical_key(&tab, Mods::default(), false).unwrap(),
        b"\t".to_vec()
    );
}

#[test]
fn arrow_normal_mode() {
    let up = Key::<&'static str>::Named(NamedKey::ArrowUp);
    assert_eq!(
        encode_logical_key(&up, Mods::default(), false).unwrap(),
        b"\x1b[A".to_vec()
    );
}

#[test]
fn arrow_application_cursor_mode() {
    let up = Key::<&'static str>::Named(NamedKey::ArrowUp);
    assert_eq!(
        encode_logical_key(&up, Mods::default(), true).unwrap(),
        b"\x1bOA".to_vec()
    );
}

#[test]
fn f1_and_delete() {
    let f1 = Key::<&'static str>::Named(NamedKey::F1);
    assert_eq!(
        encode_logical_key(&f1, Mods::default(), false).unwrap(),
        b"\x1bOP".to_vec()
    );
    let delete = Key::<&'static str>::Named(NamedKey::Delete);
    assert_eq!(
        encode_logical_key(&delete, Mods::default(), false).unwrap(),
        b"\x1b[3~".to_vec()
    );
}
