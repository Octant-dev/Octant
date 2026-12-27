//! # Plot Rows: Menu
//!
//! The part of a channel's legend menu that chooses which of its states a row
//! highlights, in which colors, and how the others show.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/rows/menu.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`highlight_menu`] | fn | per state a highlight checkbox and a color square, and the Shown or Only choice |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Highlight`]; [`Intent::SetHighlight`], [`Intent::SetStateColor`]; [`color_button`] |
//! | Used by | [`crate::ui::views::plot::settings`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::level_labels;
use crate::requests::Requests;
use crate::state::views::Highlight;
use crate::state::{ChannelDisplay, Intent, ViewId};
use crate::theme;
use crate::ui::views::plot::settings::SQUARE_GAP;
use crate::ui::widgets::button;
use crate::ui::widgets::color::{color_button, ColorPick};
use crate::ui::widgets::line::text_width;
use eframe::egui;
use octant_origin::Channel;

/// Adds the highlight and color choices for `channel` to a menu: per state a
/// checkbox (highlight it) and, at the row's right, its color; then, with a
/// state highlighted, whether the others show muted or only as a hairline.
/// Each change pushes [`Intent::SetHighlight`] or [`Intent::SetStateColor`].
pub(in crate::ui::views::plot) fn highlight_menu(
    ui: &mut egui::Ui,
    view: ViewId,
    (channel, display): (&Channel, &ChannelDisplay),
    current: &Highlight,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    let channel_color = palette.channel(display);
    ui.separator();
    ui.label(theme::small("Highlight", palette.text_muted));
    let push = |states: Vec<String>, only: bool, requests: &mut Requests| {
        requests.intents.push(Intent::SetHighlight {
            view,
            channel: channel.id().clone(),
            states,
            only,
        });
    };
    let labels = level_labels(channel);
    // The squares line up after the longest label; a layout that fills the
    // row would stretch the menu to the window.
    let font = egui::TextStyle::Body.resolve(ui.style());
    let painter = ui.painter().clone();
    let width = |label: &str| text_width(&painter, label, &font);
    let widest = labels
        .iter()
        .map(|label| width(label))
        .fold(0.0_f32, f32::max);
    for label in labels.iter().rev() {
        let picked = current.color_of(label);
        let color = picked.map_or(channel_color, |color| palette.picked(color));
        ui.horizontal(|ui| {
            let mut lit = current.states.contains(label);
            if highlight_box(ui, &mut lit, label) {
                let mut states = current.states.clone();
                if lit {
                    states.insert(label.clone());
                } else {
                    states.remove(label);
                }
                push(states.into_iter().collect(), current.only, requests);
            }
            ui.add_space(widest - width(label) + SQUARE_GAP);
            let name = format!("Color of {label}");
            if let Some(pick) = color_button(ui, color, &name, picked.is_some()) {
                requests.intents.push(Intent::SetStateColor {
                    view,
                    channel: channel.id().clone(),
                    state: label.clone(),
                    color: match pick {
                        ColorPick::Set(color) => Some(color),
                        ColorPick::Reset => None,
                    },
                });
            }
        });
    }
    if !current.states.is_empty() {
        ui.label(theme::small("Others", palette.text_muted));
        for (only, name) in [(false, "Shown"), (true, "Only")] {
            let item = ui.selectable_label(current.only == only, name);
            let full = format!("Others: {name}");
            item.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Button,
                    true,
                    current.only == only,
                    &full,
                )
            });
            if item.clicked() && current.only != only {
                push(current.states.iter().cloned().collect(), only, requests);
                ui.close();
            }
        }
    }
}

/// Shows the checkbox that highlights the state `label`; returns whether `lit`
/// changed.
fn highlight_box(ui: &mut egui::Ui, lit: &mut bool, label: &str) -> bool {
    let response = button::checkbox(ui, lit, label);
    let name = format!("Highlight: {label}");
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *lit, &name));
    response.changed()
}
