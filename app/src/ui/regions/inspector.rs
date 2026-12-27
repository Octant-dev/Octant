//! # Selection
//!
//! The Selection panel on the right: shows and edits the active view. A
//! header (the view's title and what kind it is), the sections its kind has
//! (for a plot: Channels, Value axis, Display; a readouts view has none; see
//! [`crate::ui::views`]), and, for a view with cursors, Measurement: the cursors' times, their difference and a "Clear cursors"
//! command. The lane and legend menus stay as shortcuts to the same sections.
//! Resizable; hidden and shown from the top bar.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/inspector.rs` | UI regions | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`render`] | fn | shows the panel for the active view; pushes the intents its sections make |
//! | [`CLEAR_CURSORS_LABEL`] | const | the Measurement command's accessible name |
//! | [`NO_CURSOR_HINT`] | const | what Measurement says before cursor A is placed |
//!
//! There is no Time section: following the timeline and time groups do not
//! work yet, and a control that does nothing is not drawn.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`sheet_frame`]; [`chrome::panel_title_bar`]; [`crate::ui::views::selection`]; [`AppState`] (the active view, the cursors, the time window); [`Requests`]; [`crate::theme`] |
//! | Used by | [`crate::app::OctantApp`], while [`PanelVisibility::selection`](crate::ui::PanelVisibility::selection) is set |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::sheet_frame;
use crate::requests::Requests;
use crate::state::{AppState, CursorId, Intent};
use crate::theme;
use crate::ui::views;
use crate::ui::views::plot::text;
use crate::ui::widgets::chrome;
use crate::ui::widgets::scroll;
use eframe::egui;

/// The Measurement command's accessible name.
pub(crate) const CLEAR_CURSORS_LABEL: &str = "Clear cursors";
/// What Measurement says before cursor A is placed.
pub(crate) const NO_CURSOR_HINT: &str = "Click a plot to place cursor A";

/// Shows the Selection panel for the active view of `state`.
pub(crate) fn render(ui: &mut egui::Ui, state: &AppState, requests: &mut Requests) {
    egui::Panel::right("context_inspector")
        .show_separator_line(false)
        .default_size(theme::SELECTION_WIDTH)
        .min_size(theme::SELECTION_MIN_WIDTH)
        .max_size(theme::SELECTION_MAX_WIDTH)
        .resizable(true)
        .frame(
            sheet_frame(theme::active_palette(ui.ctx())).outer_margin(egui::Margin {
                left: theme::SHEET_GAP_MARGIN,
                ..egui::Margin::ZERO
            }),
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            chrome::panel_title_bar(ui, "Selection");
            // Before a recording is open there is nothing to select.
            // What shows channels has nothing to set yet; a 3D view has its camera.
            let of_channels = state.views().active().kind.channels().is_some();
            if state.sources().is_empty() && of_channels {
                ui.allocate_space(ui.available_size());
                return;
            }
            let shown = egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    chrome::panel_content(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        views::selection(ui, state.views().active(), state, requests);
                        // A kind without cursors has nothing to measure.
                        if state.views().active().kind.cursors().is_some() {
                            measurement(ui, state, requests);
                        }
                    });
                });
            scroll::name(ui.ctx(), &shown, "the selection");
        });
}

/// The Measurement section: the cursors' times, their difference, and a
/// command that clears them.
fn measurement(ui: &mut egui::Ui, state: &AppState, requests: &mut Requests) {
    let palette = theme::active_palette(ui.ctx());
    chrome::section(ui, "Measurement", "selection_measurement", true, |ui| {
        let active = state.views().active().id;
        let cursors = state.cursors_for(active);
        let Some(window) = state.time() else {
            muted(ui, NO_CURSOR_HINT);
            return;
        };
        let origin = *window.extent().start();
        let visible = window.visible();
        let decimals = text::header_decimals(visible.end().duration_since(*visible.start()));
        // An unlinked plot has its own range, which Measurement names.
        if let Some(crate::state::views::PlotTime::Own(start, end)) = state
            .views()
            .get(active)
            .and_then(|view| view.kind.plot_time())
        {
            muted(
                ui,
                &format!(
                    "Own range  {} \u{2013} {}",
                    text::header_seconds(start.duration_since(origin), decimals),
                    text::header_seconds(end.duration_since(origin), decimals)
                ),
            );
        }
        let mut any = false;
        for (name, at, color) in [
            ("A", cursors.get(CursorId::A), palette.measure[0]),
            ("B", cursors.get(CursorId::B), palette.measure[1]),
        ] {
            if let Some(at) = at {
                any = true;
                let seconds = text::header_seconds(at.duration_since(origin), decimals);
                chrome::value_row(ui, name, color, &seconds);
            }
        }
        if let Some(delta) = cursors.delta() {
            let delta = text::delta_seconds(delta, decimals);
            chrome::value_row(ui, "B \u{2212} A", palette.text_muted, &delta);
        }
        if any {
            let clear = ui.button(CLEAR_CURSORS_LABEL);
            if clear.clicked() {
                requests.intents.push(Intent::ClearCursors {
                    view: state.views().active().id,
                });
            }
        } else {
            muted(ui, NO_CURSOR_HINT);
        }
    });
}

/// Shows `text` in the muted caption style.
fn muted(ui: &mut egui::Ui, text: &str) {
    let palette = theme::active_palette(ui.ctx());
    ui.label(theme::small(text, palette.text_muted));
}
