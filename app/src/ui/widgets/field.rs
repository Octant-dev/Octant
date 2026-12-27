//! # Named Fields
//!
//! Text fields and list boxes that say what they are called to who cannot see
//! the words beside them. egui names a button by its text; a field has none of
//! its own, so one that is added by hand is easily left without a name.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/widgets/field.rs` | UI | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`text`] | fn | adds a text field with a name |
//! | [`list`] | fn | draws a box that opens a list, its words cut to the room there is, and returns what was clicked in it |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::line`], `eframe::egui` |
//! | Used by | the forms, the settings and the terminal |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::line;
use eframe::egui;

/// The least room for the words of a box.
const LEAST_ROOM: f32 = 40.0;

/// Adds the text field `edit`, called `name`.
pub(crate) fn text(ui: &mut egui::Ui, name: &str, edit: egui::TextEdit<'_>) -> egui::Response {
    let field = ui.add(edit);
    field.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, ui.is_enabled(), name)
    });
    field
}

/// Draws the box called `name`, which says `shown` and opens a list of
/// `choices`: each a value, its words, and whether it is the one in use. Returns
/// the value clicked, be it the one in use or another.
pub(crate) fn list<T, W: Into<egui::WidgetText>>(
    ui: &mut egui::Ui,
    (id, name): (impl egui::AsIdSalt, &str),
    shown: &str,
    choices: impl IntoIterator<Item = (T, W, bool)>,
) -> Option<T> {
    // Cut to the room there is: a long name would push the panel wider.
    let spacing = ui.spacing();
    let taken = 2.0 * spacing.button_padding.x + spacing.icon_spacing + spacing.icon_width;
    let room = (ui.available_width() - taken).max(LEAST_ROOM);
    let font = egui::TextStyle::Button.resolve(ui.style());
    let kept = line::shortened(ui.painter(), shown, &font, room);
    let mut clicked = None;
    let opened = egui::ComboBox::from_id_salt(id)
        .selected_text(kept.as_deref().unwrap_or(shown))
        .show_ui(ui, |ui| {
            for (value, words, in_use) in choices {
                if ui.selectable_label(in_use, words).clicked() {
                    clicked = Some(value);
                }
            }
        });
    opened.response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, ui.is_enabled(), name);
        info.current_text_value = Some(shown.to_owned());
        info
    });
    if kept.is_some() {
        opened.response.on_hover_text(shown);
    }
    clicked
}
