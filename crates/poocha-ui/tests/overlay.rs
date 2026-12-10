//! Tests for the overlay state and the UI text.

use poocha_ui::text::{TextKey, text};
use poocha_ui::{ClipboardConsent, Overlay};

#[test]
fn every_text_key_has_text() {
    for key in [
        TextKey::ConfigErrorTitle,
        TextKey::ConfigErrorHint,
        TextKey::Close,
        TextKey::ClipboardConsentTitle,
        TextKey::ClipboardConsentQuestion,
        TextKey::ClipboardAllow,
        TextKey::ClipboardDeny,
        TextKey::TabBarNew,
        TextKey::TabBarClose,
    ] {
        assert!(!text(key).is_empty());
    }
}

#[test]
fn overlay_visibility() {
    let mut overlay = Overlay::default();
    assert!(!overlay.is_visible());
    overlay.config_error = Some("bad line".to_string());
    assert!(overlay.is_visible());
    overlay.config_error = None;
    overlay.clipboard_consent = Some(ClipboardConsent { target: 'c' });
    assert!(overlay.is_visible());
    overlay.clipboard_consent = None;
    overlay.ime_preedit = "pre".to_string();
    assert!(overlay.is_visible());
}
