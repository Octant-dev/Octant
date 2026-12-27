//! # Shortcuts dialog
//!
//! The list of what the keyboard does, in the middle of the window: F1 opens
//! and closes it, and Settings and the Find box lead to it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/shortcuts_dialog.rs` | UI regions | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ShortcutsDialog`] | struct | whether the list is open: widget state, kept in [`crate::ui::UiState`] |
//! | [`render`] | fn | draws the list while it is open |
//! | [`SHORTCUTS`] | const | the dialog's title, and the name of what opens it |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`shortcuts`] (the keys and their text); [`crate::theme`]; [`chrome`] |
//! | Used by | [`crate::app`] (draws it, F1), [`super::settings_dialog`] and [`super::find`] (open it) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::theme;
use crate::ui::shortcuts;
use crate::ui::widgets::chrome;
use eframe::egui;

/// The dialog's title, and the name of what opens it.
pub(crate) const SHORTCUTS: &str = "Keyboard shortcuts";
/// The dialog's content width, in points.
const WIDTH: f32 = 380.0;

/// Whether the list of shortcuts is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ShortcutsDialog {
    /// Whether it is shown.
    open: bool,
}

impl ShortcutsDialog {
    /// Opens the list.
    pub(crate) fn show(&mut self) {
        self.open = true;
    }

    /// Returns whether the list is open.
    pub(crate) fn is_open(self) -> bool {
        self.open
    }

    /// Closes it.
    pub(crate) fn close(&mut self) {
        self.open = false;
    }
}

/// Returns what each key does, and the key.
fn rows() -> Vec<(&'static str, String)> {
    let text = shortcuts::text;
    let either = |one, other| format!("{} or {}", text(one), text(other));
    vec![
        ("Open a recording", text(shortcuts::OPEN)),
        ("Connect a live source", text(shortcuts::CONNECT)),
        ("Save the workspace", text(shortcuts::SAVE)),
        ("Save it under a new name", text(shortcuts::SAVE_AS)),
        ("Find a channel, view or command", text(shortcuts::FIND)),
        (
            "Page before or after",
            either(shortcuts::PAGE_BEFORE, shortcuts::PAGE_AFTER),
        ),
        ("Mark this moment", text(shortcuts::MARK)),
        ("Play or pause a replay", text(shortcuts::PLAY)),
        (
            "Step a replay back or on",
            either(shortcuts::STEP_BACK, shortcuts::STEP_ON),
        ),
        (
            "Copy the measurements or the table rows",
            text(shortcuts::COPY),
        ),
        ("Close a dialog, or remove the cursors", "Escape".to_owned()),
        ("Show this list", text(shortcuts::KEYS)),
    ]
}

/// Draws the list while it is open.
pub(crate) fn render(context: &egui::Context, dialog: &mut ShortcutsDialog) {
    if !dialog.open {
        return;
    }
    let palette = theme::active_palette(context);
    let area = egui::Area::new(egui::Id::new("shortcuts_dialog"))
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO);
    let close = chrome::dialog(context, area, WIDTH, |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
        let mut close = false;
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(SHORTCUTS)
                    .family(theme::medium())
                    .size(theme::TEXT_LEAD)
                    .color(palette.text_primary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = ui.button(super::settings_dialog::CLOSE).clicked();
            });
        });
        chrome::dialog_line(ui);
        for (what, keys) in rows() {
            chrome::value_row(ui, what, palette.text_secondary, &keys);
        }
        close
    });
    if close {
        dialog.open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_listed_once() {
        let mut keys: Vec<String> = rows().into_iter().map(|(_, keys)| keys).collect();
        for shortcut in shortcuts::ALL {
            let text = shortcuts::text(shortcut);
            let listed = keys
                .iter()
                .any(|keys| keys.split(" or ").any(|key| key == text));
            assert!(listed, "{text}");
        }
        let count = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), count);
    }
}
