//! # Sources
//!
//! The Sources panel on the left: the open recordings and their channels.
//! With nothing open it says how to open one, and offers the Open dialog;
//! while files load each shows a spinner. Resizable; hidden and shown from
//! the top bar. A numeric channel has a swatch in its trace color: filled while
//! the active view shows it, outlined while not.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/source_explorer.rs` | UI regions | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`render`] | fn | shows the panel, and the forms it opens just below its title row. A channel row wholly outside the scroll area is replaced by an empty allocation of the height a row measured, so a wide file costs a fixed amount per frame outside the view |
//! | [`add_menu`](mod@add_menu) | mod | the title row's `+` button and its menu: open a file, connect a live source |
//! | [`header`] | mod | the name row of a file, of a live source, of a connection still waiting for data, and of the differences |
//! | [`menu`] | mod | the menu a right-click on a name opens |
//! | [`details`](mod@details) | mod | what a source's hover tells |
//! | [`channel_row`](mod@channel_row) | mod | the row of one channel: its swatch, name, value, small trace and unit |
//! | [`events`] | mod | the events list under a source: newest first, a click goes to the event, a right-click renames, notes or deletes it (Delete asks first) |
//! | [`transitions`] | mod | the Mark transitions form of an on/off or state channel (its menu entry opens it): one event for each change into a value |
//! | [`link_block`] | mod | how the link of one live source is doing, at the foot of the panel |
//!
//! ```text
//! Sources
//! ▤ hop_test.csv               1 000 000 rows   ← a source; hover for its details
//!     ■ pressure   bar                   float   ← the swatch adds it to or removes it from the active view
//!     ■ valve                            state
//! ▤ ● Receiving sim      [Disconnect]  ← a live source: link state, name, stop button; details on hover
//!      600 samples · 100 Hz              ← its count and rate, on a line under the name
//!     ■ temperature                      float
//! ◌ Opening bench.csv…                          ← a load in progress
//! ◌ Opening workspace day2.octant…              ← a workspace being read; the files asked for
//! ◌ run3.csv waits for the workspace…              meanwhile wait behind it
//! ```
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`] (sources, openings, pending connections and workspace), [`Source`]; [`Requests`]; [`chrome`] (the title bar and the content); [`run_details`], [`align_form`]; [`crate::theme`] |
//! | Used by | [`crate::app::OctantApp`], while [`PanelVisibility::sources`](crate::ui::PanelVisibility::sources) is set |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod add_menu;
pub(crate) mod channel_row;
pub(crate) mod details;
pub(crate) mod events;
pub(crate) mod header;
pub(crate) mod link_block;
pub(crate) mod menu;
pub(crate) mod transitions;

use add_menu::add_menu;
use channel_row::channel_row;
use details::details;
use header::{derived_header, file_header, live_header, pending_row};

use super::connect::form::ConnectForm;
use super::{align_form, panel_frame, run_details};
use crate::requests::Requests;
use crate::state::{AppState, Source};
use crate::theme;
use crate::ui::widgets::chrome;
use crate::ui::widgets::scroll;
use eframe::egui;
use octant_origin::ChannelId;
use std::collections::HashSet;

/// Gap between sources.
const SOURCE_GAP: f32 = 10.0;
/// How far in from the panel's left edge the panel's own forms sit.
const FORM_INSET: f32 = 10.0;
/// The space between the title row and those forms.
const FORM_GAP: f32 = 4.0;

/// Shows the Sources panel; its + menu opens the Connect form.
pub(crate) fn render(
    ui: &mut egui::Ui,
    state: &AppState,
    form: &mut ConnectForm,
    requests: &mut Requests,
) {
    egui::Panel::left("source_explorer")
        .show_separator_line(false)
        .default_size(theme::SOURCES_WIDTH)
        .min_size(theme::SOURCES_MIN_WIDTH)
        .max_size(theme::SOURCES_MAX_WIDTH)
        .resizable(true)
        .frame(panel_frame(theme::active_palette(ui.ctx())))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let title_row = chrome::panel_title_bar_with(ui, "Sources", |ui| {
                let any_open = !state.sources().is_empty();
                add_menu(ui, form, any_open, requests);
            });
            // The panel's own forms open below the title row.
            let form_at = egui::pos2(title_row.left() + FORM_INSET, title_row.bottom() + FORM_GAP);
            link_block::render(ui, state);
            let shown = egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    chrome::panel_content(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        // A connection that nothing has arrived on has no source
                        // yet, but it holds its port and must be seen and stopped.
                        for pending in state.pending_connections() {
                            pending_row(ui, pending, requests);
                            ui.add_space(SOURCE_GAP);
                        }
                        // The channels of the view the swatches act on (the
                        // active one, or the last that was while the terminal
                        // is), looked up once a frame.
                        let members: Option<HashSet<&ChannelId>> = state
                            .views()
                            .data_view()
                            .kind
                            .channels()
                            .map(|channels| channels.iter().collect());
                        for source in state.sources() {
                            source_rows(ui, source, (state, members.as_ref()), requests);
                            ui.add_space(SOURCE_GAP);
                        }
                        for opening in state.opening() {
                            opening_row(ui, &format!("Opening {}\u{2026}", opening.file));
                        }
                        // A workspace being read: what is open stays usable
                        // above it, and the files asked for meanwhile wait.
                        if let Some(pending) = state.pending_workspace() {
                            opening_row(ui, &format!("Opening workspace {}\u{2026}", pending.file));
                            for file in &pending.waiting {
                                opening_row(ui, &format!("{file} waits for the workspace\u{2026}"));
                            }
                        }
                    });
                });
            scroll::name(ui.ctx(), &shown, "the sources");
            run_details::render(ui.ctx(), form_at, state, requests);
            align_form::render(ui.ctx(), form_at, state, requests);
            transitions::render(ui.ctx(), form_at, state, requests);
        });
}

/// Shows a source's row and one row per channel under it.
fn source_rows(
    ui: &mut egui::Ui,
    source: &Source,
    (state, members): (&AppState, Option<&HashSet<&ChannelId>>),
    requests: &mut Requests,
) {
    if source.is_derived() {
        derived_header(ui, source, state, requests).on_hover_text(DERIVED_HOVER);
    } else {
        let header = match source.live_info() {
            Some(info) => live_header(ui, (source, info), state, requests),
            None => file_header(ui, source, state, requests),
        };
        header.on_hover_ui(|ui| details(ui, source, state.live_window()));
    }
    events::show(ui, source, state, requests);
    // A channel row wholly outside the visible part costs one allocation of
    // the height a row measured last time, so the scroll extent, the scroll bar
    // and every visible pixel stay the same however many channels there are.
    let measured_id = ui.id().with("channel_row_height");
    let measured = ui.data(|data| data.get_temp::<f32>(measured_id));
    for channel in &source.channels {
        if let Some(height) = measured {
            let rect = egui::Rect::from_min_size(
                ui.cursor().min,
                egui::vec2(ui.available_width(), height),
            );
            if !ui.is_rect_visible(rect) {
                ui.allocate_space(rect.size());
                continue;
            }
        }
        let height = channel_row(ui, (&source.name, channel), (state, members), requests);
        ui.data_mut(|data| data.insert_temp(measured_id, height));
    }
}

/// What the derived source's hover says.
const DERIVED_HOVER: &str = "Computed from the channels of the sources it names, and kept up to date with their offsets. It has no file: Remove takes it, and the differences, away.";

/// Shows a load in progress, or a file waiting for one: a spinner and `text`.
fn opening_row(ui: &mut egui::Ui, text: &str) {
    let palette = theme::active_palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.set_min_height(theme::PANEL_ROW_HEIGHT);
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.add(
            egui::Spinner::new()
                .size(theme::ICON_SIZE)
                .color(palette.text_secondary),
        );
        ui.add(egui::Label::new(theme::body(text, palette.text_secondary)).truncate());
    });
}
