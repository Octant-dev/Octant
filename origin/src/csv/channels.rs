//! # The Channels of a CSV File
//!
//! Makes a channel of each column that was read.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/csv/channels.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `channels` | fn | one channel a value column, named and with its unit |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::naming`], [`SharedColumns`], [`Channel`] |
//! | Used by | [`super::import`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::layout::ValueColumn;
use super::parse::Parsed;
use crate::column::{Column, SharedColumns};
use crate::naming::{name_and_unit, names};
use crate::{Channel, ChannelId, ChannelMeta};

/// Makes a channel of each value column, with the id `<source>/<segment>`, the
/// label and the unit its header gives. Channels whose samples are at the same
/// times share one time column.
pub(super) fn channels(
    source: &str,
    headers: &[String],
    columns: &[ValueColumn],
    parsed: Parsed,
) -> Vec<Channel> {
    let headers = columns.iter().map(|column| &headers[column.position]);
    let (labels, units): (Vec<_>, Vec<_>) = headers.map(|header| name_and_unit(header)).unzip();
    let sorted = parsed.times.is_sorted();
    let every_row = Column::from_vec(parsed.times);
    let mut shared = SharedColumns::default();
    let mut channels = Vec::with_capacity(columns.len());
    for ((named, unit), column) in names(labels).into_iter().zip(units).zip(parsed.columns) {
        let Ok(id) = ChannelId::parse(&format!("{source}/{}", named.segment)) else {
            continue;
        };
        let data = column.values.into_data();
        let times = every_row.view();
        let own = column.rows;
        let own = own.map(|rows| rows.into_iter().map(|row| times[row]).collect());
        let channel = match own {
            None if sorted => Channel::with_shared_times(id, every_row.clone(), data),
            Some(own) if sorted => Channel::with_shared_times(id, shared.column(own), data),
            own => Channel::new(id, own.unwrap_or_else(|| times.to_vec()), data),
        };
        if let Ok(channel) = channel {
            channels.push(channel.with_label(named.label).with_meta(ChannelMeta {
                unit: unit.map(str::to_owned),
                ..ChannelMeta::default()
            }));
        }
    }
    channels
}
