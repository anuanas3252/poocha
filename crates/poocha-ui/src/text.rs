//! All user-visible UI text goes through this module (feature 29).
//! A translation can replace these strings later.

/// A key for a piece of UI text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextKey {
    /// The title of the config error overlay.
    ConfigErrorTitle,
    /// The hint under the config error text.
    ConfigErrorHint,
    /// The close button of the config error overlay.
    Close,
    /// The title of the clipboard consent dialog.
    ClipboardConsentTitle,
    /// The question of the clipboard consent dialog.
    ClipboardConsentQuestion,
    /// The allow button of the clipboard consent dialog.
    ClipboardAllow,
    /// The deny button of the clipboard consent dialog.
    ClipboardDeny,
    /// The new-tab button of the tab bar.
    TabBarNew,
    /// The close button of one tab in the tab bar.
    TabBarClose,
}

/// Returns the English text for a key. This is the only place with
/// user-visible strings, so a translation can replace them later.
pub fn text(key: TextKey) -> &'static str {
    match key {
        TextKey::ConfigErrorTitle => "Config error",
        TextKey::ConfigErrorHint => "Fix the config file, then close this message.",
        TextKey::Close => "Close",
        TextKey::ClipboardConsentTitle => "Clipboard access",
        TextKey::ClipboardConsentQuestion => "A program wants to read the clipboard. Allow it?",
        TextKey::ClipboardAllow => "Allow",
        TextKey::ClipboardDeny => "Deny",
        TextKey::TabBarNew => "+",
        TextKey::TabBarClose => "×",
    }
}
