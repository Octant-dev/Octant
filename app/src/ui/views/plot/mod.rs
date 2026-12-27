//! # Plot
//!
//! The plot kind of view: channels over the shared (or the plot's own) time
//! range, drawn overlaid on one axis or in grouped lanes. The [`panel`] module
//! takes a plot's panel and hands it to [`overlay`] or [`grouped`] by its
//! stacking; this file holds what the plot kind has in common: its tab title
//! and the hint an empty plot shows.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/mod.rs` | UI views | Arturo de los Rios | 2026-11-14 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`tab_title`] | fn | a plot's tab title: its first two channels, then `+n` |
//! | [`PLOT_LABEL`] | const | the plot panels' accessible name (the gesture area of each) |
//! | [`GESTURE_HINT`], [`EMPTY_HINT`] | const | what an empty plot says: how to fill it, and how to move around |
//! | [`panel`], [`overlay`], [`grouped`] | modules | the panel, and the two ways of drawing |
//! | [`prepared`], [`role`], [`scale`], [`frame`], [`axes`] | modules | the channels made ready; whose a trace is when two flights are compared; time over an area, an area with both its scales, and the grid and labels drawn from them |
//! | [`trace`], [`area`], [`rows`], [`gaps`], [`marks`], [`events`], [`limits`], [`alert_marks`], [`paint`], [`text`] | modules | what is drawn: the traces, the area between a difference and zero, on/off and state rows, the stretches without data, the cursors, the event marks, the limit lines and the alerts; the strokes they share, and how numbers read |
//! | [`legend`], [`legend_grid`], [`measure`] | modules | legend markers, cut text and the hover box; the legend's columns; the table of what lies between the cursors |
//! | [`menu`], [`settings`], [`selection`] | modules | the right-click menu, the menus' parts, and the Selection sections |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`] (channels); [`crate::theme`] |
//! | Used by | [`super::show`], for a view of the plot kind |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod alert_marks;
pub(crate) mod area;
pub(crate) mod axes;
pub(crate) mod events;
pub(crate) mod frame;
pub(crate) mod gaps;
pub(crate) mod grouped;
pub(crate) mod legend;
mod legend_grid;
pub(crate) mod limits;
pub(crate) mod marks;
pub(crate) mod measure;
pub(crate) mod menu;
pub(crate) mod overlay;
pub(crate) mod paint;
pub(crate) mod panel;
pub(crate) mod prepared;
pub(crate) mod role;
pub(crate) mod rows;
pub(crate) mod scale;
pub(crate) mod selection;
pub(crate) mod settings;
pub(crate) mod strip;
#[cfg(test)]
mod testing;
pub(crate) mod text;
pub(crate) mod trace;

use crate::state::AppState;
use crate::theme;
use eframe::egui;

/// The plots' accessible name.
pub(crate) const PLOT_LABEL: &str = "Plot";
/// What an empty plot says.
pub(crate) const EMPTY_HINT: &str = "Click a channel's swatch in Sources to add it here.";
/// How to move around a plot, shown in an empty one.
pub(crate) const GESTURE_HINT: &str =
    "Click to place A · Shift click for B · scroll to zoom · drag to pan · double-click to show all";

/// Returns the title a view's tab shows: the name it was given. A plot without
/// one is called by the first two labels of its channels joined with `, `, then
/// `+n` for the others, once it shows a loaded channel. A label that several
/// channels have, as those of two runs, is said once.
pub(crate) fn tab_title(view: &crate::state::views::View, state: &AppState) -> String {
    let channels = view.kind.plot().map(|plot| &plot.channels);
    let Some(channels) = channels.filter(|_| view.name().is_none()) else {
        return view.title.clone();
    };
    let mut labels: Vec<&str> = Vec::new();
    for channel in channels.iter().filter_map(|id| state.channel(id)) {
        if !labels.contains(&channel.label()) {
            labels.push(channel.label());
        }
    }
    let (shown, rest) = labels.split_at(labels.len().min(2));
    match (shown, rest.len()) {
        ([], _) => view.title.clone(),
        (shown, 0) => shown.join(", "),
        (shown, more) => format!("{} +{more}", shown.join(", ")),
    }
}

/// Says in `area` what an empty plot needs: a channel, and how to move around.
pub(super) fn empty_hint(ui: &mut egui::Ui, area: egui::Rect) {
    let palette = theme::active_palette(ui.ctx());
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space((area.height() / 2.0 - 2.0 * theme::TEXT_BODY).max(0.0));
            // Not selectable, so the text does not take the pointer from
            // the panel's gestures beneath it.
            for (text, size) in [
                (EMPTY_HINT, theme::TEXT_BODY),
                (GESTURE_HINT, theme::TEXT_LABEL),
            ] {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(text)
                            .size(size)
                            .color(palette.text_muted),
                    )
                    .selectable(false),
                );
            }
        });
    });
}
