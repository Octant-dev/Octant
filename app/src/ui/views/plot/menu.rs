//! # Plot Menu
//!
//! A plot's right-click menu, the same for both ways of drawing it: cursor A or
//! B where it was opened, Clear cursors, the event marks, the items of the way
//! it is drawn, Show samples, Limit lines, Legend and hover, Remove channel and
//! Close plot. A right-click on an entry of the legend opens that entry's own
//! menu instead.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/menu.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`plot_menu`] | fn | the menu, over a plot's area |
//! | [`Menu`] | struct | what it needs to know of the plot |
//! | [`CLOSE_LABEL`] | const | its last entry |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`PlotView`], [`AppState`]; [`super::settings`]; [`super::events`]; [`TimeScale`] |
//! | Used by | [`super::overlay`], [`super::grouped`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::scale::TimeScale;
use super::settings;
use crate::requests::Requests;
use crate::state::views::PlotView;
use crate::state::{AppState, CursorId, Cursors, Intent, ViewId};
use eframe::egui;
use octant_origin::Timestamp;

/// The accessible name of the plot's "Close plot" entry.
pub(super) const CLOSE_LABEL: &str = "Close plot";

/// What the plot's menu needs to know.
pub(super) struct Menu<'a> {
    /// The plot's view.
    pub(super) view: ViewId,
    /// The plot.
    pub(super) plot: &'a PlotView,
    /// The application state, for the channels' labels.
    pub(super) state: &'a AppState,
    /// The plot's cursors.
    pub(super) cursors: &'a Cursors,
    /// Time over the area, for the time under the right-click.
    pub(super) time: &'a TimeScale,
}

/// The plot's right-click menu. A right-click on a legend entry opens that
/// entry's menu instead (`legend_rects`).
pub(super) fn plot_menu(
    ui: &egui::Ui,
    response: &egui::Response,
    legend_rects: &[egui::Rect],
    menu: &Menu<'_>,
    requests: &mut Requests,
    on_open: impl FnOnce(&egui::Context),
    value_items: impl FnOnce(&mut egui::Ui, &mut Requests),
) {
    let Menu {
        view,
        plot,
        state,
        cursors,
        time,
    } = *menu;
    // Where the menu was opened, kept while it is open.
    let opened_at = response.id.with("opened_at");
    let clip = ui.clip_rect();
    settings::context_menu_outside(
        response,
        clip,
        legend_rects,
        |ctx| {
            if let Some(pos) = ctx.input(|input| input.pointer.interact_pos()) {
                ctx.data_mut(|data| data.insert_temp(opened_at, time.time_of(pos.x)));
            }
            on_open(ctx);
        },
        |ui| {
            let at = ui.ctx().data(|data| data.get_temp::<Timestamp>(opened_at));
            for (which, name) in [(CursorId::A, "A"), (CursorId::B, "B")] {
                let label = format!("Place cursor {name} here");
                if ui
                    .add_enabled(at.is_some(), egui::Button::new(&label))
                    .clicked()
                {
                    if let Some(at) = at {
                        requests.intents.push(Intent::SetCursor { view, which, at });
                    }
                    ui.close();
                }
            }
            let placed = cursors.get(CursorId::A).is_some() || cursors.get(CursorId::B).is_some();
            if ui
                .add_enabled(placed, egui::Button::new("Clear cursors"))
                .clicked()
            {
                requests.intents.push(Intent::ClearCursors { view });
                ui.close();
            }
            super::events::add_items(ui, state, &plot.channels, at, requests);
            ui.separator();
            value_items(ui, requests);
            let mut samples = plot.show_samples;
            if ui
                .checkbox(&mut samples, super::selection::SHOW_SAMPLES_LABEL)
                .changed()
            {
                requests.intents.push(Intent::SetShowSamples {
                    view,
                    shown: samples,
                });
                ui.close();
            }
            let mut filled = plot.fill;
            if ui.checkbox(&mut filled, super::area::FILL_LABEL).changed() {
                requests.intents.push(Intent::SetPlotFill { view, filled });
                ui.close();
            }
            let mut lines = !plot.hide_limit_lines;
            if ui
                .checkbox(&mut lines, super::limits::LIMIT_LINES_LABEL)
                .changed()
            {
                requests
                    .intents
                    .push(Intent::SetLimitLines { view, shown: lines });
                ui.close();
            }
            ui.menu_button("Legend and hover", |ui| {
                settings::display_controls(ui, view, plot, requests);
            });
            ui.menu_button("Remove channel", |ui| {
                let names = state.names_among(&plot.channels);
                for id in &plot.channels {
                    if ui.button(state.name_of(id, &names)).clicked() {
                        requests.intents.push(Intent::SetChannelInView {
                            view,
                            channel: id.clone(),
                            shown: false,
                        });
                        ui.close();
                    }
                }
            });
            ui.separator();
            let last = state.views().iter().count() <= 1;
            if ui
                .add_enabled(!last, egui::Button::new(CLOSE_LABEL))
                .clicked()
            {
                requests.intents.push(Intent::RemoveView(view));
                ui.close();
            }
        },
    );
}
