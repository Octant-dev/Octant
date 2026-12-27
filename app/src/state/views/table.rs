//! # Table View
//!
//! Defines [`TableView`], the state of one table view: the channels it holds
//! as columns, in column order. Nothing else is saved: where the table is
//! scrolled, which rows are selected and whether it follows live data are the
//! look of the moment, kept by the drawing code (see `ui::views::table`).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/views/table.rs` | State | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`TableView`] | struct | the channels of a table view, by [`ChannelId`], one column each, in list order |
//! | [`TableView::set_member`] | fn | adds a channel (held once, at the end, never past [`MAX_VIEW_CHANNELS`]) or removes it; called by the reducer only |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ChannelId`] from `octant_origin`; [`MAX_VIEW_CHANNELS`]; `serde` |
//! | Used by | [`super::ViewKind`] (its `Table` variant); the drawing code reads the channels through [`super::ViewKind::channels`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{hold, MAX_VIEW_CHANNELS};
use octant_origin::ChannelId;
use serde::{Deserialize, Serialize};

/// The state of a table view: one column per channel.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TableView {
    /// The channels shown, in column order, each once. A channel that is not
    /// loaded keeps its column, drawn as missing.
    #[serde(default)]
    pub(crate) channels: Vec<ChannelId>,
}

impl TableView {
    /// Adds `channel` at the end, or removes it. A channel is held once.
    /// Returns `false`, changing nothing, for an add when the view already
    /// holds [`MAX_VIEW_CHANNELS`] other channels; `true` otherwise.
    pub(crate) fn set_member(&mut self, channel: &ChannelId, shown: bool) -> bool {
        hold(&mut self.channels, channel, shown, MAX_VIEW_CHANNELS)
    }
}
