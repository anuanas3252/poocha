//! Overlay state and the egui drawing for it.
//!
//! The state is plain data. The render code only reads it. This keeps
//! the door open for a screen-reader design later.

use crate::text::{TextKey, text};
use egui::Context;

/// A clipboard consent request from an OSC 52 query.
#[derive(Clone, Debug)]
pub struct ClipboardConsent {
    /// The clipboard target character (for example `c`).
    pub target: char,
}

/// The user answer to the consent dialog.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConsentAnswer {
    /// No answer yet.
    None,
    /// The user allows the read.
    Allow,
    /// The user denies the read.
    Deny,
}

/// The overlay state for one window.
#[derive(Default)]
pub struct Overlay {
    /// The config error to show (feature 28), if any.
    pub config_error: Option<String>,
    /// A pending clipboard consent request, if any.
    pub clipboard_consent: Option<ClipboardConsent>,
    /// The IME preedit text to show, if any.
    pub ime_preedit: String,
}

impl Overlay {
    /// True when the overlay has something to draw.
    pub fn is_visible(&self) -> bool {
        self.config_error.is_some()
            || self.clipboard_consent.is_some()
            || !self.ime_preedit.is_empty()
    }

    /// Draws the overlay. Returns the consent answer when the user
    /// clicks a button in the consent dialog.
    pub fn show(&mut self, ctx: &Context) -> ConsentAnswer {
        let mut answer = ConsentAnswer::None;

        if let Some(error) = &self.config_error {
            let mut close = false;
            egui::Window::new(text(TextKey::ConfigErrorTitle))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(error);
                    ui.label(text(TextKey::ConfigErrorHint));
                    if ui.button(text(TextKey::Close)).clicked() {
                        close = true;
                    }
                });
            if close {
                self.config_error = None;
            }
        }

        if self.clipboard_consent.is_some() {
            egui::Window::new(text(TextKey::ClipboardConsentTitle))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(text(TextKey::ClipboardConsentQuestion));
                    ui.horizontal(|ui| {
                        if ui.button(text(TextKey::ClipboardAllow)).clicked() {
                            answer = ConsentAnswer::Allow;
                        }
                        if ui.button(text(TextKey::ClipboardDeny)).clicked() {
                            answer = ConsentAnswer::Deny;
                        }
                    });
                });
            if answer != ConsentAnswer::None {
                self.clipboard_consent = None;
            }
        }

        if !self.ime_preedit.is_empty() {
            egui::Area::new(egui::Id::unique("ime_preedit"))
                .anchor(egui::Align2::LEFT_BOTTOM, egui::Vec2::new(8.0, -8.0))
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.label(&self.ime_preedit);
                    });
                });
        }

        answer
    }
}
