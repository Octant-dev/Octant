//! # Table Grid
//!
//! What a table holds in a frame: its columns, and their merge into rows.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/table/grid.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Grid`] | struct | the columns, the merge of the loaded ones, and the time the first column counts from |
//! | [`Column`] | struct | one column: its channel, its name and unit, and its sample in a row |
//! | [`TIME_HEADER`] | const | the name of the first column |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`TableView`], [`AppState`] (channels, offsets); [`octant_origin::table`] |
//! | Used by | [`super`] and its parts |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::views::TableView;
use crate::state::AppState;
use octant_origin::table::{Merge, Row, RowKey};
use octant_origin::{Channel, ChannelId, TimeRange, Timestamp};

/// The first column's header.
pub(super) const TIME_HEADER: &str = "Time (s)";

/// One column of the table.
pub(super) struct Column<'a> {
    /// The channel's id.
    pub(super) id: &'a ChannelId,
    /// The channel, when it is loaded.
    pub(super) channel: Option<&'a Channel>,
    /// What its header says first: its channel's label.
    pub(super) label: String,
    /// The unit under that.
    pub(super) unit: Option<String>,
    /// Its place among the merged columns, when it is loaded.
    pub(super) merged: Option<usize>,
}

impl Column<'_> {
    /// Returns the sample it has in `row`, with its channel.
    pub(super) fn sample(&self, row: &Row) -> Option<(&Channel, usize)> {
        Some((self.channel?, row.sample(self.merged?)?))
    }

    /// Its name and unit in one line, as it is copied and read aloud.
    pub(super) fn name(&self) -> String {
        match &self.unit {
            Some(unit) => format!("{} [{unit}]", self.label),
            None => self.label.clone(),
        }
    }
}

/// What the table holds this frame: its columns, their merge and the time the
/// first column counts from.
pub(super) struct Grid<'a> {
    /// The columns, in order.
    pub(super) columns: Vec<Column<'a>>,
    /// The rows of the loaded ones.
    pub(super) merge: Merge<'a>,
    /// The start of the extent.
    pub(super) origin: Timestamp,
    /// The whole extent.
    pub(super) extent: TimeRange,
}

impl<'a> Grid<'a> {
    /// Returns the grid of `table`.
    pub(super) fn new(table: &'a TableView, state: &'a AppState, extent: TimeRange) -> Self {
        let names = state.names_among(&table.channels);
        let mut columns: Vec<Column<'_>> = Vec::new();
        let mut loaded: Vec<(&Channel, i64)> = Vec::new();
        for id in &table.channels {
            let channel = state.channel(id);
            let merged = channel.map(|channel| {
                loaded.push((channel, state.offset_of(id)));
                loaded.len() - 1
            });
            columns.push(Column {
                id,
                channel,
                label: channel.map_or_else(
                    || format!("{} \u{2014} {}", id.as_str(), state.missing_text(id)),
                    |channel| names.name(channel),
                ),
                unit: channel
                    .and_then(Channel::unit)
                    .filter(|unit| !unit.trim().is_empty())
                    .map(ToOwned::to_owned),
                merged,
            });
        }
        Self {
            columns,
            merge: Merge::new(loaded),
            origin: *extent.start(),
            extent,
        }
    }

    /// Returns the key of the top row that puts the last row at the bottom.
    pub(super) fn max_top(&self, fit: usize) -> Option<RowKey> {
        self.merge.last().map(|last| self.merge.back(last, fit - 1))
    }
}
