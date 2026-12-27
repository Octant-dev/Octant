//! # Level of Detail: Reader
//!
//! Reads any column of a trace through the views of a channel's values and
//! times, whatever chunks it lies in.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/lod/reader.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `Reader` | struct | the values, times and indexes: `Reader::position` of a time, `Reader::point` of a column, `Reader::sample` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Numeric`]; [`Samples`] |
//! | Used by | [`super::visible_points`]; [`crate::kept`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{gallop_over, Numeric, TracePoint, BLOCK};
use crate::column::Samples;
use crate::{Channel, Timestamp};

/// A decimated column must span at least this many blocks before its edges
/// are moved to block boundaries.
pub(super) const SNAP_BLOCKS: usize = 16;

/// What the columns of a trace are read from.
#[derive(Clone, Copy)]
pub(crate) struct Reader<'a> {
    /// The channel's times.
    pub(crate) times: Samples<'a, Timestamp>,
    /// Its values, as numbers.
    pub(super) values: Samples<'a, f64>,
    /// Their indexes.
    pub(super) numeric: &'a Numeric,
    /// Whether the edges between columns are moved to the nearest block, so
    /// that the index answers them without scanning samples.
    pub(crate) snapped: bool,
}

impl<'a> Reader<'a> {
    /// Returns the reader of `channel` for `columns` columns over `samples`
    /// samples, or `None` when its values are not numbers. The edges of columns
    /// that span many blocks are moved, by less than 1/16 of a column.
    pub(crate) fn new(channel: &'a Channel, samples: usize, columns: usize) -> Option<Self> {
        let numeric = channel.numeric()?;
        Some(Self {
            times: channel.times(),
            values: numeric.values(channel),
            numeric,
            snapped: samples / columns >= SNAP_BLOCKS * BLOCK,
        })
    }

    /// Returns the position of the first sample of the column that starts at
    /// `edge` (nanoseconds), searched outward from `from` and at most `limit`.
    pub(crate) fn position(&self, from: usize, limit: usize, edge: i64) -> usize {
        if self.snapped {
            // Block precision is all a moved edge needs: search the block start
            // times (1/32 of the data, mostly in cache).
            let block = self.numeric.block_gallop(from.div_ceil(BLOCK), edge);
            (block * BLOCK).clamp(from, limit)
        } else {
            from + gallop_over(self.times.range(from..limit), edge)
        }
    }

    /// Returns the point of the samples from `lower` up to `upper`, or `None`
    /// when there is no number among them.
    pub(crate) fn point(&self, lower: usize, upper: usize) -> Option<TracePoint> {
        if upper <= lower {
            return None;
        }
        let (min, max) = self.numeric.index().range(self.values, lower..upper)?;
        Some(TracePoint {
            time: self.times[lower],
            first: self.values[lower],
            last: self.values[upper - 1],
            min,
            max,
        })
    }

    /// Returns the sample at `index`, as a point.
    pub(crate) fn sample(&self, index: usize) -> TracePoint {
        TracePoint::sample(self.times[index], self.values[index])
    }
}
