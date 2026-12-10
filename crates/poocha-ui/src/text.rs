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
    /// The exit code part of the block menu status line.
    BlockMenuExitCode,
    /// The status of a running block in the block menu.
    BlockMenuRunning,
    /// The collapse item of the block menu.
    BlockMenuCollapse,
    /// The expand item of the block menu.
    BlockMenuExpand,
    /// The copy-command item of the block menu.
    BlockMenuCopyCommand,
    /// The copy-output item of the block menu.
    BlockMenuCopyOutput,
    /// The copy-block item of the block menu.
    BlockMenuCopyBlock,
    /// The re-run item of the block menu.
    BlockMenuRerun,
    /// The copy-error item of the block menu (failed blocks).
    BlockMenuCopyError,
    /// The web-search item of the block menu (failed blocks).
    BlockMenuSearchWeb,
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
        TextKey::BlockMenuExitCode => "exit code",
        TextKey::BlockMenuRunning => "running",
        TextKey::BlockMenuCollapse => "Collapse",
        TextKey::BlockMenuExpand => "Expand",
        TextKey::BlockMenuCopyCommand => "Copy command",
        TextKey::BlockMenuCopyOutput => "Copy output",
        TextKey::BlockMenuCopyBlock => "Copy block",
        TextKey::BlockMenuRerun => "Re-run command",
        TextKey::BlockMenuCopyError => "Copy error",
        TextKey::BlockMenuSearchWeb => "Search the web for the error",
    }
}
