//! # Readouts
//!
//! The readouts view: one card per channel of the view, in a flat grid of
//! hairline-divided cells, each showing one value of its channel in large
//! monospace. While the pointer is over a linked plot, a card shows its
//! channel's value at the time under the pointer; while a recording is replayed,
//! its value at the playhead; otherwise its last sample.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/readouts.rs` | UI views | Arturo de los Rios | 2026-11-20 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws the cards of a readouts view in an area |
//!
//! | Part | What it does |
//! |---|---|
//! | [`card`] | what a card says, read from a channel |
//! | [`headline()`](headline::headline) | a value as a short number |
//! | [`hold`] | holds the digits so that they can be read |
//! | [`sheet`] | the layout all cards of a view share |
//! | [`figure`] | how large the values are and where they go |
//! | [`gauge`] | the arc and the bar |
//! | [`draw`] | draws the cards |
//! | [`header`] | the title of a card, and its menu |
//! | [`chart`] | the channels as one bar chart in place of the cards |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | its parts; [`ReadoutsView`], [`CardStyle`], [`AppState`] (channels, limits, shared time window); [`plot::panel::hover_now`] (the time under a linked plot's pointer) |
//! | Used by | [`super::show`] |
//!
//! ## Card anatomy
//!
//! ```text
//! ┌───────────────────────────┐
//! │ ∿ CHAMBER PRESSURE     ⋯  │  header (menu on hover), pinned to the top
//! │                           │  ┐
//! │ 22.2 BAR                  │  │ value (headline) + unit, with its ring
//! │                           │  ┘ or its bar
//! │ chamber/pressure          │  channel path    ┐ at the bottom, single
//! │ 27.500 s                  │  sample time     ┘ lines, cut with `…`
//! └───────────────────────────┘
//! ```
//!
//! The cards of a view are read first, then laid out all at once: [`Sheet`] says
//! how many stand side by side, how large they are and where their parts go, and
//! [`figure::Figures`] how large the numbers are. So all cards of a view are the same
//! size, their numbers are the same size and at the same height, and no part has
//! a place that another one has too. In a low card the path, and then the time,
//! give way; the pointer over the card still says them. Cards for which there is
//! no room at the least size scroll.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::plot;
use crate::requests::Requests;
use crate::state::align::to_view;
use crate::state::views::{CardStyle, ReadoutsLook, ReadoutsView};
use crate::state::{AppState, ViewId};
use crate::theme;
use crate::ui::widgets::note;
use crate::ui::widgets::scroll;
use card::Card;
use draw::Table;
use eframe::egui;
use egui::emath::GuiRounding as _;
use hold::Hold;
use octant_origin::{Channel, ChannelId, Timestamp};
use sheet::Sheet;
use std::time::Duration;

pub(crate) mod card;
pub(crate) mod chart;
pub(crate) mod draw;
pub(crate) mod figure;
pub(crate) mod gauge;
pub(crate) mod header;
pub(crate) mod headline;
pub(crate) mod hold;
#[cfg(test)]
pub(crate) mod seen;
pub(crate) mod sheet;
#[cfg(test)]
mod tests;

/// Draws the cards of the readouts view `view` in `area`.
pub(crate) fn show(
    ui: &mut egui::Ui,
    area: egui::Rect,
    view: ViewId,
    readouts: &ReadoutsView,
    state: &AppState,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    ui.painter_at(area)
        .rect_filled(area, 0.0, palette.panel_background_alt);
    if readouts.channels.is_empty() {
        note::hint(ui, area, plot::EMPTY_HINT);
        return;
    }
    let cards = read_cards(ui, view, readouts, state);
    if readouts.look == ReadoutsLook::Chart {
        chart::show(ui, area, (view, readouts), (&cards, state), requests);
        return;
    }
    let bars = cards.iter().any(|card| card.style == CardStyle::Bar);
    let pixels = ui.pixels_per_point();
    let table = Table {
        view,
        channels: &readouts.channels,
        cards: &cards,
        sheet: Sheet::new(cards.len(), area.size(), bars, pixels),
        id: ui.id(),
        area,
    };
    let high = table.sheet.height();
    if high <= area.height() {
        table.draw(ui, area.min.round_to_pixels(pixels), requests);
        return;
    }
    let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(area));
    let shown = egui::ScrollArea::vertical()
        .id_salt(("readouts", view))
        .auto_shrink(false)
        .show(&mut inside, |ui| {
            let (_, all) = ui.allocate_space(egui::vec2(area.width(), high));
            table.draw(ui, all.min.round_to_pixels(pixels), requests);
        });
    scroll::name(ui.ctx(), &shown, "the cards");
}

/// Reads the card of each channel of `readouts`, with its digits held.
fn read_cards(ui: &egui::Ui, view: ViewId, readouts: &ReadoutsView, state: &AppState) -> Vec<Card> {
    let origin = state
        .time()
        .map_or(Timestamp::UNIX_EPOCH, |time| *time.extent().start());
    let hover = plot::panel::hover_now(ui.ctx());
    let now = ui.ctx().input(|input| input.time);
    let names = state.names_among(&readouts.channels);
    let read = |id: &ChannelId| {
        let mut card = state.channel(id).map_or_else(
            || Card::missing(id, &state.missing_text(id)),
            |channel| {
                let asked = readouts.styles.get(id).copied().unwrap_or_default();
                let offset = state.offset_of(id);
                let at = hover.or_else(|| replayed(channel, offset, state));
                let card = Card::read((channel, offset), at, origin).named(id).looked(
                    &state.limits_of(id),
                    || seen_by(channel),
                    asked,
                );
                // The same channel of two sources: tell the cards apart.
                if names.is_twin(channel) {
                    card.with_source(id.source())
                } else {
                    card
                }
            },
        );
        let key = ui.id().with(("readout_digits", view, id));
        let held = ui.ctx().data_mut(|data| {
            let hold = data.get_temp_mut_or_default::<Hold>(key);
            hold.apply(now, &mut card, hover.is_some())
        });
        if let Some(wait) = held {
            // Nothing else wakes a quiet card when its hold ends.
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(wait));
        }
        card
    };
    readouts.channels.iter().map(read).collect()
}

/// Returns the moment a card reads in a replay: that of the playhead, and after
/// the last sample of `channel` that sample's.
fn replayed(channel: &Channel, offset: i64, state: &AppState) -> Option<Timestamp> {
    let playhead = state.playhead().filter(|_| state.replaying())?;
    let last = to_view(*channel.time_span()?.end(), offset);
    Some(playhead.time.min(last))
}

/// Returns the least and greatest value `channel` has held.
fn seen_by(channel: &Channel) -> Option<(f64, f64)> {
    let span = channel.time_span()?;
    octant_origin::compute::statistics(channel, &span).map(|stats| (stats.min, stats.max))
}
