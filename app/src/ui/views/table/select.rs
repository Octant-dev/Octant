//! # Table Selection
//!
//! The rows the user chose, and what copying them gives.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/table/select.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`select`] | fn | selects the row clicked, or the rows up to it |
//! | [`copy_selection`] | fn | copies the selected rows when Ctrl C is pressed |
//! | [`copy_text`] | fn | rows as tab-separated text, header first |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::grid`], [`super::scroll`] ([`Look`]); [`crate::ui::shortcuts`] |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::geometry::ROW_HEIGHT;
use super::grid::{Column, Grid, TIME_HEADER};
use super::rows::cell_text;
use super::scroll::Look;
use crate::ui::shortcuts;
use crate::ui::views::plot::text::time_text;
use eframe::egui;
use octant_origin::table::{Row, RowKey};
use octant_origin::Timestamp;

/// Most rows Ctrl C copies.
pub(super) const MAX_COPY_ROWS: usize = 100_000;

/// `text` with a space for each tab and line break, which would move the cells
/// after it.
fn in_a_cell(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

/// Returns `rows` as tab-separated text under the headers of `columns`: the time
/// from `origin` and a cell for each column, empty where a row has none.
pub(super) fn copy_text(rows: &[Row], columns: &[Column<'_>], origin: Timestamp) -> String {
    let mut text = String::from(TIME_HEADER);
    for column in columns {
        text.push('\t');
        text.push_str(&in_a_cell(&column.name()));
    }
    for row in rows {
        text.push('\n');
        text.push_str(&time_text(row.key.time, origin));
        for column in columns {
            text.push('\t');
            if let Some((channel, sample)) = column.sample(row) {
                text.push_str(&in_a_cell(&cell_text(channel, sample)));
            }
        }
    }
    text
}

/// Selects the row clicked in `body`: a click selects it, a shift-click
/// extends the selection from the last click.
pub(super) fn select(
    ui: &egui::Ui,
    response: &egui::Response,
    body: egui::Rect,
    rows: &[Row],
    look: &mut Look,
) {
    let Some(pointer) = response
        .interact_pointer_pos()
        .filter(|_| response.clicked())
    else {
        return;
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let index = ((pointer.y - body.top()) / ROW_HEIGHT).max(0.0) as usize;
    let Some(row) = rows.get(index) else {
        return;
    };
    let extend = ui.input(|input| {
        input.modifiers.shift
            || input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::PointerButton { modifiers, .. } if modifiers.shift
                )
            })
    });
    if !extend || look.anchor.is_none() {
        look.anchor = Some(row.key);
    }
    look.focus = Some(row.key);
}

/// Copies the selected rows when Ctrl C is pressed with the pointer over the
/// table.
pub(super) fn copy_selection(ui: &egui::Ui, grid: &Grid<'_>, selection: Option<(RowKey, RowKey)>) {
    let Some((from, to)) = selection.filter(|_| shortcuts::copies(ui.ctx())) else {
        return;
    };
    let mut chosen = grid.merge.rows(from, MAX_COPY_ROWS);
    chosen.retain(|row| row.key <= to);
    ui.ctx()
        .copy_text(copy_text(&chosen, &grid.columns, grid.origin));
}
