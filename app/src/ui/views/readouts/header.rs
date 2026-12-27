//! # Readouts: Header
//!
//! The first line of a card: its icon and title and, while the pointer is over
//! the card, the button of its menu, which removes the card and chooses how it
//! is drawn.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/readouts/header.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws the line and the open menu |
//! | [`Menu`] | struct | what the menu is of |
//! | [`REMOVE_LABEL`], [`STYLE_LABELS`], [`NO_RANGE_NOTE`], [`CARD_MENU_LABEL`] | const | the names of the menu, its entries and its note |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Card`], [`CardStyle`]; [`Intent::SetChannelInView`], [`Intent::SetCardStyle`]; [`button::icon`], [`Icon`] |
//! | Used by | [`super::draw`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::card::Card;
use crate::requests::Requests;
use crate::state::views::CardStyle;
use crate::state::{Intent, ViewId};
use crate::theme;
use crate::ui::widgets::{button, line, Icon};
use eframe::egui;
use octant_origin::ChannelId;

// What a test sees of the cards: the title and colour each card's value was
// last painted in.
#[cfg(test)]
thread_local! {
    pub(crate) static PAINTED: std::cell::RefCell<Vec<(String, egui::Color32)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Text of the menu entry that takes a card out of the view.
pub(crate) const REMOVE_LABEL: &str = "Remove from view";
/// Text of the menu entries that choose how a card is drawn.
pub(crate) const STYLE_LABELS: [&str; 3] = ["Show as number", "Show as gauge", "Show as bar"];
/// What the menu says under a gauge or bar it cannot offer.
pub(crate) const NO_RANGE_NOTE: &str = "No range to span: set limits or a range in Selection";
/// The accessible name of a card's `⋯` button.
pub(crate) const CARD_MENU_LABEL: &str = "Card menu";

/// The header's `⋯` menu.
#[derive(Clone, Copy)]
pub(super) struct Menu<'a> {
    /// The id the menu's popup is keyed by.
    pub(super) id: egui::Id,
    /// Whether the `⋯` button is drawn: while the card is hovered or the
    /// menu is open.
    pub(super) shown: bool,
    /// The view and channel the menu acts on.
    pub(super) target: (ViewId, &'a ChannelId),
    /// The card, for the style it has and whether it could have another.
    pub(super) card: &'a Card,
}

/// Shows the icon and title, plus the menu button while shown, at `scale`.
/// The title keeps room for the button, so showing it moves nothing.
pub(super) fn show(ui: &mut egui::Ui, menu: Menu<'_>, scale: f32, requests: &mut Requests) {
    let card = menu.card;
    let palette = theme::active_palette(ui.ctx());
    let icon_size = theme::ICON_SIZE * scale;
    let muted = palette.text_muted;
    ui.horizontal(|ui| {
        card.icon.show(ui, icon_size, muted);
        let room = ui.available_width() - icon_size - ui.spacing().item_spacing.x;
        ui.scope(|ui| {
            ui.set_max_width(room.max(0.0));
            let font = egui::FontId::proportional(theme::TEXT_CAPTION * scale);
            let color = if card.missing {
                muted
            } else {
                palette.text_secondary
            };
            line::name(ui, &card.label, &font, color, egui::Sense::hover());
        });
        if menu.shown {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let more = button::icon(ui, Icon::More, icon_size, icon_size, muted);
                more.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, CARD_MENU_LABEL)
                });
                let (view, channel) = menu.target;
                egui::Popup::menu(&more).id(menu.id).show(|ui| {
                    if ui.button(REMOVE_LABEL).clicked() {
                        requests.intents.push(Intent::SetChannelInView {
                            view,
                            channel: channel.clone(),
                            shown: false,
                        });
                    }
                    style_entries(ui, card, (view, channel), requests);
                });
            });
        }
    });
}

/// Shows the entries that choose how the card is drawn: the one it is drawn as
/// is selected, and a gauge or bar with no range to span is off, with the reason
/// under the entries.
fn style_entries(
    ui: &mut egui::Ui,
    card: &Card,
    (view, channel): (ViewId, &ChannelId),
    requests: &mut Requests,
) {
    ui.separator();
    for (style, label) in CardStyle::ALL.into_iter().zip(STYLE_LABELS) {
        let offered = style == CardStyle::Number || card.ranged;
        let entry = ui.add_enabled(
            offered,
            egui::Button::selectable(card.asked == style && offered, label),
        );
        if entry.clicked() {
            requests.intents.push(Intent::SetCardStyle {
                view,
                channel: channel.clone(),
                style,
            });
            ui.close();
        }
    }
    if !card.ranged && !card.missing {
        ui.label(
            egui::RichText::new(NO_RANGE_NOTE)
                .size(theme::TEXT_CAPTION)
                .color(theme::active_palette(ui.ctx()).text_muted),
        );
    }
}
