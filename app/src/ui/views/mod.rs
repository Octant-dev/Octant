//! # Views
//!
//! How each kind of view is drawn. The dock owns the layout of the panels (tab
//! bars, splits, dividers); this module draws one view's panel content, by
//! matching on the view's kind. Each kind has a module here.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/mod.rs` | UI views | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws a view's content in an area, by its kind |
//! | [`selection`] | fn | draws what the Selection panel shows for a view: a header and its kind's sections |
//! | [`plot`], [`readouts`], [`table`], [`xy`], [`terminal`], [`scene`], [`map`] | module | the plot kind (lanes of channels over time), the readouts kind (one card per channel), the table kind (a row for each distinct time), the XY kind (one channel against others) the terminal (the raw lines of a live source, with its bar and send row), the 3D view (a model whose parts follow the data) and the map (the Earth, with where the vehicles are and have been) |
//! | [`moment`] | module | which moment the 3D view and the map show, and the values then |
//!
//! ## Adding a kind of view
//!
//! A module here for the kind, and one arm in [`show`]. The state side and
//! the saved form are described in [`crate::state::views`].
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`View`], [`ViewKind`], [`AppState`] from `crate::state`; [`plot`], [`readouts`], [`table`], [`xy`], [`terminal`], [`scene`], [`map`] |
//! | Used by | [`crate::ui::dock`] (the dock calls [`show`] once per panel) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod alerts;
pub(crate) mod limits_editor;
pub(crate) mod map;
mod moment;
pub(crate) mod plot;
pub(crate) mod readouts;
pub(crate) mod scene;
pub(crate) mod table;
pub(crate) mod terminal;
pub(crate) mod track;
pub(crate) mod tracks;
pub(crate) mod xy;

use crate::requests::Requests;
use crate::state::views::{ReadoutsLook, View, ViewKind};
use crate::state::{AppState, Intent};
use eframe::egui;

/// Draws the content of `view`'s panel in `area`, by its kind.
pub(crate) fn show(
    ui: &mut egui::Ui,
    area: egui::Rect,
    view: &View,
    state: &AppState,
    requests: &mut Requests,
) {
    match &view.kind {
        ViewKind::Plot(plot) => plot::panel::show(ui, area, view.id, plot, state, requests),
        ViewKind::Readouts(cards) => readouts::show(ui, area, view.id, cards, state, requests),
        ViewKind::Table(table) => table::show(ui, area, view.id, table, state, requests),
        ViewKind::Xy(xy) => xy::show(ui, area, view.id, xy, state),
        ViewKind::Scene(scene) => scene::show(ui, area, view.id, scene, state, requests),
        ViewKind::Map(map) => map::show(ui, area, view.id, map, state, requests),
        ViewKind::Alerts(list) => alerts::show(ui, area, view.id, *list, state, requests),
        ViewKind::Terminal(_) => terminal::show(
            ui,
            area,
            view.id,
            state,
            requests,
            terminal::Placement::Dock,
        ),
    }
}

/// Draws what the Selection panel shows for `view`: its header (the title
/// and what kind it is) and the sections its kind has. A kind without
/// channels would show only the header.
pub(crate) fn selection(ui: &mut egui::Ui, view: &View, state: &AppState, requests: &mut Requests) {
    let palette = crate::theme::active_palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(&view.title)
                .family(crate::theme::medium())
                .size(crate::theme::TEXT_BODY)
                .color(palette.text_primary),
        );
        ui.label(
            egui::RichText::new(view.kind.kind_label())
                .size(crate::theme::TEXT_LABEL)
                .color(palette.text_muted),
        );
    });
    ui.add_space(4.0);
    match &view.kind {
        ViewKind::Plot(plot) => plot::selection::sections(ui, view.id, plot, state, requests),
        // A card's style is in its menu; its limits are set here.
        ViewKind::Readouts(readouts) => {
            let looks = [
                (ReadoutsLook::Cards, "Cards"),
                (ReadoutsLook::Chart, "Bar chart"),
            ];
            let chosen = plot::settings::choice_row(ui, "Show as", readouts.look, &looks);
            if let Some(look) = chosen {
                let view = view.id;
                requests
                    .intents
                    .push(Intent::SetReadoutsLook { view, look });
            }
            limits_editor::section(ui, view.id, &readouts.channels, state, requests);
        }
        // The table's values are coloured by the same limits.
        ViewKind::Table(table) => {
            limits_editor::section(ui, view.id, &table.channels, state, requests);
        }
        ViewKind::Xy(xy) => xy::selection::show(ui, view.id, xy, state, requests),
        ViewKind::Scene(scene) => scene::selection::show(ui, view.id, scene, state, requests),
        ViewKind::Map(map) => map::selection(ui, view.id, map, state, requests),
        ViewKind::Alerts(_) | ViewKind::Terminal(_) => {}
    }
}
