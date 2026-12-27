//! # Table View
//!
//! Draws a table view: one row for each distinct time over its channels, the
//! time first and a column for each channel, with an empty cell where a channel
//! has no sample at that time. The table is scrolled by time, never by row
//! number: it keeps the key of its top row and builds only the rows that fit,
//! by a merge from where each channel is at that time
//! ([`octant_origin::table::Merge`]), so a table over ten million rows costs
//! what one over ten. The scrollbar maps its thumb to time over the extent.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/table.rs` | UI views | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws a table in an area; pushes [`SetChannelInView`](crate::state::Intent::SetChannelInView) for a column's menu |
//! | [`TABLE_LABEL`] | const | the table's accessible name |
//!
//! ```text
//! ┌──────────┬────────────────┬────────────────┐
//! │ Time     │       pressure │    temperature │  the whole name on hover, when cut
//! │ s        │            bar │              C │
//! ├──────────┼────────────────┼────────────────┤
//! │ 0.000    │          1.000 │         22.100 │
//! │ 0.100    │          1.200 │                │  an empty cell: no sample
//! │ 0.250    │ 83.000         │         22.400 │  amber: past a warning limit
//! └──────────┴────────────────┴────────────────┘
//! ```
//!
//! ## Interaction
//!
//! - **Scrolling** by the wheel (rows), `PageUp`, `PageDown`, `Home` and `End`, or by
//!   dragging the scrollbar (time). A shift-wheel or a sideways wheel scrolls
//!   the columns; the time column stays.
//! - **Marked row.** The row at the time a table marks (the playhead while a
//!   recording replays, else cursor A: see [`AppState::table_time`]) is
//!   highlighted, and the table scrolls to it when it moves out of sight.
//! - **Live.** While a live source is followed the table keeps its newest row
//!   in view. Scrolling away from the end stops that; scrolling back to the end,
//!   or Resume follow, starts it again.
//! - **Selecting.** A click selects a row, shift-click the rows from the
//!   last click to it; Ctrl C with the pointer over the table copies them
//!   as tab-separated text, header included (at most [`select::MAX_COPY_ROWS`]).
//! - **Colour.** A number past a channel's warning limit is amber and past its
//!   alarm limit red, by the one limit check.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`TableView`], [`AppState`] (the extent); [`grid`] (what the rows are), [`geometry`] and [`columns`] (where the parts are), [`scroll`], [`select`], [`header`], [`rows`] (what is drawn); [`crate::theme`] |
//! | Used by | [`super::show`] (the table kind's arm) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod columns;
pub(crate) mod geometry;
pub(crate) mod grid;
pub(crate) mod header;
pub(crate) mod rows;
pub(crate) mod scroll;
#[cfg(test)]
pub(crate) mod seen;
pub(crate) mod select;

use super::plot;
use crate::requests::Requests;
use crate::state::views::TableView;
use crate::state::{AppState, ViewId};
use crate::theme;
use crate::ui::widgets::note;
use eframe::egui;
use geometry::Geometry;
use grid::Grid;
use octant_origin::table::RowKey;
use rows::Picked;
use scroll::Look;

/// The table's accessible name.
pub(crate) const TABLE_LABEL: &str = "Table";

/// Draws the table `table` of the view `view` in `area`.
pub(crate) fn show(
    ui: &mut egui::Ui,
    area: egui::Rect,
    view: ViewId,
    table: &TableView,
    state: &AppState,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    ui.painter_at(area)
        .rect_filled(area, 0.0, palette.plot_background);
    #[cfg(test)]
    seen::clear();
    let Some(window) = state.time().filter(|_| !table.channels.is_empty()) else {
        note::hint(ui, area, plot::EMPTY_HINT);
        return;
    };
    let grid = Grid::new(table, state, window.extent().clone());
    let geo = Geometry::of(ui, area, view, &grid);
    let id = ui.id().with(("table_look", view));
    let mut look: Look = ui.ctx().data(|data| data.get_temp(id)).unwrap_or_default();
    // The columns may need less room than when they were scrolled.
    look.scroll_x = look.scroll_x.min(geo.max_x);

    let hovered = ui.rect_contains_pointer(area);
    let mut moved = hovered && scroll::scroll_by_input(ui, &geo, &grid, &mut look);
    moved |= scroll::scroll_by_bar(ui, id, &geo, &grid, &mut look);
    let marked = scroll::settle(&mut look, moved, state, &grid, geo.fit);
    let top = look
        .top
        .or_else(|| grid.merge.first())
        .unwrap_or(RowKey::at(grid.origin));
    look.top = Some(top);
    let rows = grid.merge.rows(top, geo.fit);
    #[cfg(test)]
    seen::BUILT.with(|built| built.borrow_mut().push(rows.len()));
    look.shown = rows.first().zip(rows.last()).map(|(a, b)| (a.key, b.key));

    let response = ui.interact(geo.body, id.with("body"), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, TABLE_LABEL));
    select::select(ui, &response, geo.body, &rows, &mut look);
    let selection = look
        .anchor
        .zip(look.focus)
        .map(|(a, b)| (a.min(b), a.max(b)));
    if hovered {
        select::copy_selection(ui, &grid, selection);
    }

    let picked = Picked { marked, selection };
    let at = (&geo, &grid);
    rows::draw(ui, at, (&rows, picked), look.scroll_x, (state, view));
    header::paint(ui, &geo, &grid, look.scroll_x, view, requests);
    let painter = ui.painter_at(area);
    scroll::paint_scrollbar(&painter, geo.track, (top, &grid.extent), palette);
    painter.vline(
        area.left() + geo.time,
        area.y_range(),
        egui::Stroke::new(1.0_f32, palette.separator),
    );
    ui.ctx().data_mut(|data| data.insert_temp(id, look));
}

#[cfg(test)]
mod tests;
