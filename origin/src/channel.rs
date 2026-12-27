//! # Channels
//!
//! Defines [`Channel`]: an identified, typed series of timestamped values,
//! stored as columns (one time column, one value column) and queried by time
//! in `O(log n)`.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/channel.rs` | Core | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Channel`] | struct | id, label, metadata, time column, typed value column |
//! | [`Channel::new`] | fn | builds from columns; validates lengths and state codes; sorts by time (stable) |
//! | [`Channel::with_shared_times`] | fn | builds on a time column shared with other channels, such as the columns of one recording |
//! | [`Channel::float`], [`Channel::integer`], [`Channel::boolean`], [`Channel::text`], [`Channel::state`] | fn | build from `(time, value)` pairs of one type |
//! | [`Channel::with_label`], [`Channel::with_id`], [`Channel::with_meta`], [`Channel::with_unit`] | fn | builder setters |
//! | [`Channel::set_label`], [`Channel::set_unit`] | fn | change the label or the unit in place |
//! | [`Channel::id`], [`Channel::label`], [`Channel::meta`], [`Channel::unit`], [`Channel::value_type`] | fn | accessors |
//! | [`Channel::times`], [`Channel::data`], [`DataView`], [`Channel::value`] | fn, enum | the columns as [`Samples`] views, and one value by index |
//! | [`Channel::used_bytes`] | fn | the bytes a channel holds, counted from the lengths of its columns and built caches (not what the allocator reserved) |
//! | [`Channel::numeric`] | fn | the values as `f64` with their min/max index, built once ([`crate::lod`]) |
//! | [`Channel::is_numeric`] | fn | whether the values can be read as numbers (every type but text), without building the numeric view |
//! | [`Channel::numeric_built`] | fn | whether the numeric view has been built yet |
//! | [`Channel::gaps`], [`find_gaps`], [`GAP_FACTOR`] | fn, const | the stretches with no samples (longer than 5 times the median sample interval), found once |
//! | [`Channel::append`], [`Channel::refresh_gaps`] | fn | grows the channel at its end in place, caches that are built following; recomputes the gaps exactly |
//! | [`Channel::drop_front`], [`Channel::trim_to`] | fn | drops the oldest samples, in whole blocks, with the caches that are built following; `trim_to` lets go of whole chunks and moves nothing, keeping a live channel under its length and a chunk |
//! | [`Channel::reserve_open_chunk`], [`Channel::allocated_bytes`] | fn | reserves the open chunk of every column whole, for a channel that is fed live; the bytes the channel has allocated, from the capacities its columns report |
//! | [`Channel::len`], [`Channel::is_empty`], [`Channel::time_span`] | fn | size and first..=last time |
//! | [`Channel::range_in`] | fn | index range of samples inside a time range, `O(log n)` |
//! | [`Channel::samples_in`] | fn | `(time, value)` pairs inside a time range |
//! | [`Channel::value_at_or_before`] | fn | latest sample at or before a time, `O(log n)` |
//! | [`Channel::has_value_at`] | fn | whether the channel has a value at a time as the plot draws it: inside its samples and not inside a gap, `O(log n)` |
//! | [`Channel::transitions`], [`Channel::runs_in`], [`Transition`], [`StateRun`] | fn, struct | where an on/off or state channel changes, found once; the runs of one value overlapping a time range, exact at every zoom |
//! | [`Channel::transitions_to`] | fn | the exact time of each change into one value of an on/off or state channel; the first sample is never a change |
//! | [`Channel::code_index`] | fn | the index of the states among the transitions, for [`crate::lod::visible_runs`], built once |
//! | [`Channel::state_labels`], [`Channel::grow_state_labels`] | fn | a state channel's labels, in code order; a longer list of them |
//! | [`ChannelData`] | enum | the typed value column |
//! | [`ChannelError`] | enum | why columns, an appended batch or new labels were rejected |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ChannelId`], [`ChannelMeta`], [`Value`], [`ValueType`], [`Timestamp`], [`TimeRange`], [`crate::column`] (the views `times` and `data` return) |
//! | Used by | [`crate::csv`] (builds channels), [`crate::lod`] (queries them), [`crate::channel_set`] (collects them); in the app: `state::source` (owns them), the Sources panel and the plot lanes |
//!
//! ## Design
//!
//! A channel is stored as **columns**: one [`Column`] of times and one of
//! values of the same length, each in chunks of [`CHUNK`](crate::column::CHUNK) samples (see
//! [`crate::column`]). Columns are sorted by time once, on construction; every
//! query then uses binary search ([`Samples::partition_point`]) on the time
//! column.
//!
//! The chunks are reference-counted, so channels sampled together (the columns
//! of one CSV file) can share their time column instead of each holding a
//! copy: for a file with ten columns that is a tenth of the time memory. A
//! clone of a channel is a snapshot: it shares every chunk, and a later write
//! to either copies at most the open chunk.
//!
//! The derived data (the numeric view with its min/max index, the transitions,
//! the state-mask index, the gaps) is built lazily, once, and follows a channel
//! that grows or loses its front; `grow.rs` says how, and `gaps.rs` in which
//! one case the answer may be late.
//!
//! | File | Holds |
//! |---|---|
//! | `channel.rs` | the channel itself, and every question about its samples |
//! | `channel/build.rs` | making one |
//! | `channel/data.rs` | the value column: handed over, stored, read |
//! | `channel/grow.rs` | appending and trimming |
//! | `channel/gaps.rs` | the stretches with no samples |
//! | `channel/transitions.rs` | the changes of an on/off or state channel |
//! | `channel/bytes.rs` | what it costs in memory |
//! | `channel/error.rs` | why something was refused |
//!
//! ```mermaid
//! classDiagram
//!     class Channel {
//!         -ChannelId id
//!         -String label
//!         -ChannelMeta meta
//!         -Column~Timestamp~ times
//!         -StoredData data
//!         +range_in(range) Range~usize~
//!         +samples_in(range) iterator of (Timestamp, Value)
//!         +value_at_or_before(time) Option
//!     }
//!     class ChannelData {
//!         <<enum>>
//!         Float(Vec~f64~)
//!         Integer(Vec~i64~)
//!         Boolean(Vec~bool~)
//!         State(codes, labels)
//!         Text(Vec~String~)
//!     }
//!     Channel *-- ChannelData : same length as times
//!     Channel --> ChannelId : identity
//!     Channel --> ChannelMeta : unit · description · limits
//! ```
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod build;
mod bytes;
mod data;
mod error;
mod gaps;
mod grow;
#[cfg(test)]
mod tests;
mod transitions;

pub(crate) use data::StoredData;
pub use data::{ChannelData, DataView};
pub use error::ChannelError;
pub(crate) use gaps::is_gap;
pub use gaps::{find_gaps, GAP_FACTOR};
pub use transitions::{StateRun, Transition};

use crate::column::{Column, Samples};
use crate::lod::{CodeIndex, Numeric};
use crate::{ChannelId, ChannelKind, ChannelMeta, TimeRange, Timestamp, Value, ValueType};
use gaps::GapList;
use std::ops::Range;
use std::sync::{Arc, OnceLock};

/// An identified, typed series of timestamped values, ordered by time.
///
/// # Invariants
///
/// - `times` and the value column have the same length.
/// - `times` is sorted ascending; equal times keep their original relative
///   order (the sort is stable).
/// - Every state code indexes the channel's state labels.
///
/// # Examples
///
/// ```
/// use octant_origin::{Channel, ChannelId, Timestamp, Value};
/// use std::time::Duration;
///
/// let at = |millis| Timestamp::UNIX_EPOCH + Duration::from_millis(millis);
/// let channel = Channel::float(
///     ChannelId::parse("cabin/temperature").unwrap(),
///     [(at(2_000), 21.5), (at(1_000), 21.0)],
/// )
/// .with_unit("°C");
///
/// assert_eq!(channel.label(), "temperature");
/// assert_eq!(channel.times()[0], at(1_000), "sorted on construction");
/// assert_eq!(channel.value_at_or_before(at(1_500)), Some((at(1_000), Value::Float(21.0))));
/// ```
#[derive(Clone, Debug)]
pub struct Channel {
    /// Stable identity.
    id: ChannelId,
    /// Human-readable name shown in the interface.
    label: String,
    /// Unit, description and limits.
    meta: ChannelMeta,
    /// Sample times, ascending; its chunks are shared with other channels
    /// sampled together, and with snapshots.
    times: Column<Timestamp>,
    /// Sample values, aligned with `times`, in chunks that line up with its.
    data: StoredData,
    /// Values as `f64` with their min/max index; built on first use.
    numeric: OnceLock<Option<Arc<Numeric>>>,
    /// The stretches with no samples, and the median they were judged
    /// against; found on first use.
    gaps: OnceLock<Arc<GapList>>,
    /// Where an on/off or state channel's value changes, in chunks of its own;
    /// found on first use.
    transitions: OnceLock<Column<Transition>>,
    /// The states among the transitions; built on first use.
    code_index: OnceLock<CodeIndex>,
}

/// Two channels are equal when their identity, label, metadata and columns
/// are; the numeric view is a cache derived from them.
impl PartialEq for Channel {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.label == other.label
            && self.meta == other.meta
            && self.times.view() == other.times.view()
            && self.data.view() == other.data.view()
    }
}

impl Channel {
    /// Returns the channel's identity.
    #[must_use]
    pub fn id(&self) -> &ChannelId {
        &self.id
    }

    /// Returns the display label.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Replaces the display label in place: for a channel that is being
    /// appended to, which must not be rebuilt or copied.
    pub fn set_label(&mut self, label: impl Into<String>) {
        self.label = label.into();
    }

    /// Returns the metadata.
    #[must_use]
    pub fn meta(&self) -> &ChannelMeta {
        &self.meta
    }

    /// Returns the display unit, if known.
    #[must_use]
    pub fn unit(&self) -> Option<&str> {
        self.meta.unit.as_deref()
    }

    /// Replaces the display unit in place (`None` clears it).
    pub fn set_unit(&mut self, unit: Option<String>) {
        self.meta.unit = unit;
    }

    /// Returns the type of every value.
    #[must_use]
    pub fn value_type(&self) -> ValueType {
        self.data.value_type()
    }

    /// Returns what the channel's values are: numbers, on or off, or states
    /// with the labels it holds now. An integer or a text channel reports
    /// [`ChannelKind::Number`]: the kind says how a
    /// device describes a channel, which has no integers or text; use
    /// [`Channel::data`] to tell them apart.
    #[must_use]
    pub fn kind(&self) -> ChannelKind {
        match &self.data {
            StoredData::Boolean(_) => ChannelKind::Boolean,
            StoredData::State { labels, .. } => ChannelKind::State(Arc::clone(labels)),
            _ => ChannelKind::Number,
        }
    }

    /// Returns the state labels of a state channel, in code order.
    #[must_use]
    pub fn state_labels(&self) -> Option<&[String]> {
        match &self.data {
            StoredData::State { labels, .. } => Some(labels),
            _ => None,
        }
    }

    /// Returns `true` when the values can be read as numbers: every type but
    /// text. Unlike [`Channel::numeric`] it does not build the numeric view,
    /// so asking whether a channel can be plotted costs nothing.
    #[must_use]
    pub fn is_numeric(&self) -> bool {
        !matches!(self.data, StoredData::Text(_))
    }

    /// Returns the values as `f64` with their min/max index, or `None` for
    /// text. Built on the first call, in `O(n)`; later calls are free, so
    /// a loader can build it off the UI thread.
    pub fn numeric(&self) -> Option<&Numeric> {
        self.numeric
            .get_or_init(|| Numeric::build(&self.data, &self.times).map(Arc::new))
            .as_deref()
    }

    /// Returns `true` once [`Channel::numeric`] has built the numeric view,
    /// so a loader's work and a test can tell whether it was paid for.
    #[must_use]
    pub fn numeric_built(&self) -> bool {
        self.numeric.get().is_some()
    }

    /// Returns the time column, ascending, as a view.
    #[must_use]
    pub fn times(&self) -> Samples<'_, Timestamp> {
        self.times.view()
    }

    /// Returns the time column as it is shared, for a channel that keeps
    /// the times of another: a snapshot, which shares every chunk.
    pub(crate) fn shared_times(&self) -> Column<Timestamp> {
        self.times.clone()
    }

    /// Returns the value column as a view.
    #[must_use]
    pub fn data(&self) -> DataView<'_> {
        self.data.view()
    }

    /// Returns the value at `index`, if in bounds.
    #[must_use]
    pub fn value(&self, index: usize) -> Option<Value<'_>> {
        self.data.get(index)
    }

    /// Returns the number of samples.
    #[must_use]
    pub fn len(&self) -> usize {
        self.times.len()
    }

    /// Returns `true` when the channel has no samples.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.times.is_empty()
    }

    /// Returns the time of the first and last sample, or `None` when empty.
    #[must_use]
    pub fn time_span(&self) -> Option<TimeRange> {
        let times = self.times.view();
        Some(*times.first()?..=*times.last()?)
    }

    /// Returns the indices of the samples whose time lies within `range`,
    /// both ends included. Runs in `O(log n)`; an inverted range is empty.
    #[must_use]
    pub fn range_in(&self, range: &TimeRange) -> Range<usize> {
        let times = self.times.view();
        let start = times.partition_point(|time| time < range.start());
        let end = times.partition_point(|time| time <= range.end());
        start..end.max(start)
    }

    /// Returns the `(time, value)` pairs whose time lies within `range`.
    pub fn samples_in(&self, range: &TimeRange) -> impl Iterator<Item = (Timestamp, Value<'_>)> {
        let times = self.times.view();
        self.range_in(range)
            .filter_map(move |index| Some((*times.get(index)?, self.value(index)?)))
    }

    /// Returns the latest sample at or before `time`, if any.
    ///
    /// This is what a cursor placed at `time` should display: the most recent
    /// reading, held until the next one arrives. Runs in `O(log n)`.
    #[must_use]
    pub fn value_at_or_before(&self, time: Timestamp) -> Option<(Timestamp, Value<'_>)> {
        let times = self.times.view();
        let index = times
            .partition_point(|sample| *sample <= time)
            .checked_sub(1)?;
        Some((*times.get(index)?, self.value(index)?))
    }

    /// Returns whether the channel has a value at `time`, as the plot draws
    /// it: not before its first sample, not after its last, and not strictly
    /// inside one of its [gaps](Channel::gaps) (a sample at a gap's edge has
    /// its value). The one rule the hover and the readout cards use to say
    /// `no data`. Runs in `O(log n)`.
    #[must_use]
    pub fn has_value_at(&self, time: Timestamp) -> bool {
        let times = self.times.view();
        let (Some(first), Some(last)) = (times.first(), times.last()) else {
            return false;
        };
        if time < *first || time > *last {
            return false;
        }
        let gaps = self.gaps();
        let next = gaps.partition_point(|(_, after)| *after <= time);
        gaps.get(next).is_none_or(|(before, _)| *before >= time)
    }
}
