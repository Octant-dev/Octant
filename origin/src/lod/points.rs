//! # Level of Detail: Points
//!
//! What to draw of a channel of numbers over a range of time at a width in
//! pixels: at most a few points for each pixel column.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/lod/points.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`visible_points`] | fn | the drawable form of a channel over a range at a pixel width |
//! | [`TracePoint`] | struct | one pixel column (or one raw sample): time, first, last, min, max |
//! | [`VisibleTrace`] | struct | the points, whether they were decimated, and where the line breaks |
//! | `trace_breaks` | fn | the last of these |
//!
//! ## Design
//!
//! A pixel column can only show the lowest and highest value that falls in it, plus
//! where the line enters and leaves. So for a decimated range each column needs
//! `first`, `last`, `min` and `max`; drawing a vertical bar from min to max and
//! joining `last` to the next column's `first` is pixel-identical to drawing every
//! sample.
//!
//! `first` and `last` are two lookups. `min` and `max` come from the index
//! ([`super::MinMaxIndex`]).
//!
//! ```mermaid
//! flowchart LR
//!     query["visible_points(range, width)"] --> count{"samples in range<br/>≤ 2 · width?"}
//!     count -- yes --> raw["raw samples<br/>+ one neighbour each side"]
//!     count -- no --> columns["per pixel column:<br/>2 binary searches"]
//!     columns --> minmax["MinMaxIndex::range<br/>edge scan + tree"]
//! ```
//!
//! A column of only `NaN` has no extremes and is skipped.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`]; the cursor and the reader of its columns |
//! | Used by | the app's plots and the lines of its Sources panel, through `app/src/state/align.rs`; [`crate::kept`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::column_boundary;
use super::cursor::Cursor;
use super::reader::Reader;
use crate::{Channel, TimeRange, Timestamp};
use std::ops::Range;

/// One drawable point: a raw sample (all four values equal) or the summary of
/// one pixel column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TracePoint {
    /// Time of the sample, or the start of the pixel column.
    pub time: Timestamp,
    /// Value where the line enters the column.
    pub first: f64,
    /// Value where the line leaves the column.
    pub last: f64,
    /// Lowest value in the column.
    pub min: f64,
    /// Highest value in the column.
    pub max: f64,
}

impl TracePoint {
    /// A raw sample.
    pub(super) fn sample(time: Timestamp, value: f64) -> Self {
        Self {
            time,
            first: value,
            last: value,
            min: value,
            max: value,
        }
    }
}

/// The drawable form of a channel over a time range.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VisibleTrace {
    /// Points in time order.
    pub points: Vec<TracePoint>,
    /// `true` when the points summarize pixel columns rather than samples.
    pub decimated: bool,
    /// How many samples lie inside the range.
    pub samples: usize,
    /// Where the line must break: each index `i` (ascending, at least 1)
    /// means the line is not drawn between `points[i - 1]` and `points[i]`,
    /// because a gap of the channel (see [`Channel::gaps`]) wide enough to be
    /// seen lies between them. A list of indices, not a flag on every
    /// [`TracePoint`], so the point stays small and a channel with no gaps in
    /// view costs nothing; and not a NaN value, which already means a missing
    /// cell.
    pub breaks: Vec<usize>,
}

/// Returns what to draw of `channel` over `range` at `pixel_width` columns.
///
/// When the range holds at most two samples per column, the samples are
/// returned as they are, with the nearest sample outside each end so the line
/// reaches the edges. Otherwise the range is cut into `pixel_width` equal time
/// columns and each non-empty column becomes one [`TracePoint`].
/// Non-numeric channels (text) return an empty trace.
///
/// # Examples
///
/// ```
/// use octant_origin::{lod, Channel, ChannelId, Timestamp};
/// use std::time::Duration;
///
/// let at = |ms| Timestamp::UNIX_EPOCH + Duration::from_millis(ms);
/// let channel = Channel::float(
///     ChannelId::parse("a/b").unwrap(),
///     (0..100_000).map(|i| (at(i), (i % 10) as f64)),
/// );
/// let trace = lod::visible_points(&channel, &(at(0)..=at(99_999)), 500);
/// assert!(trace.decimated);
/// assert!(trace.points.len() <= 500);
/// assert_eq!(trace.points[0].min, 0.0);
/// assert_eq!(trace.points[0].max, 9.0);
/// ```
#[must_use]
pub fn visible_points(channel: &Channel, range: &TimeRange, pixel_width: usize) -> VisibleTrace {
    let inside = channel.range_in(range);
    let samples = inside.len();
    let columns = pixel_width.max(1);
    let Some(reader) = Reader::new(channel, samples, columns) else {
        return VisibleTrace::default();
    };
    let (start, end) = (range.start().as_nanos(), range.end().as_nanos());
    let decimated = samples > 2 * columns;
    let points = if decimated {
        column_points(reader, inside, (start, end), columns)
    } else {
        // The samples, with the nearest one outside each end.
        let first = inside.start.saturating_sub(1);
        let last = (inside.end + 1).min(reader.times.len());
        (first..last).map(|index| reader.sample(index)).collect()
    };
    let breaks = trace_breaks(channel, &points, start, end, columns);
    VisibleTrace {
        points,
        decimated,
        samples,
        breaks,
    }
}

/// Returns the points of the samples `inside` the range `start..=end`
/// (nanoseconds) cut into `columns`, with the sample before them and the one
/// after.
fn column_points(
    reader: Reader<'_>,
    inside: Range<usize>,
    (start, end): (i64, i64),
    columns: usize,
) -> Vec<TracePoint> {
    let mut points = Vec::with_capacity(columns + 2);
    if let Some(before) = inside.start.checked_sub(1) {
        points.push(reader.sample(before));
    }
    // From the first column the cursor cannot tell on, the reader reads them.
    let mut cursor = Cursor::new(reader);
    let mut lower = inside.start;
    for column in 0..columns {
        // The last one ends with the range.
        let edge = (column + 1 < columns).then(|| column_boundary(start, end, column, columns));
        let told = cursor
            .as_mut()
            .and_then(|cursor| cursor.column(lower, inside.end, edge));
        let (upper, point) = told.unwrap_or_else(|| {
            cursor = None;
            let upper = edge.map_or(inside.end, |edge| reader.position(lower, inside.end, edge));
            (upper, reader.point(lower, upper))
        });
        if let Some(point) = point {
            points.push(point);
        }
        lower = upper;
    }
    if inside.end < reader.times.len() {
        points.push(reader.sample(inside.end));
    }
    points
}

/// Returns where the line through `points` must break: the indices `i` such
/// that a gap of `channel` at least one pixel column wide lies between
/// `points[i - 1]` and `points[i]`, that is, the gap's earlier sample time is
/// not before the first point's time and its later one not after the
/// second's. (A column's point stands at its first sample, and a column
/// whose edge was snapped to a block can hold samples past a gap, so the
/// gap's later sample is not always a point's own time.) A gap narrower than
/// a column is left alone: there is nothing to see in it.
pub(crate) fn trace_breaks(
    channel: &Channel,
    points: &[TracePoint],
    start: i64,
    end: i64,
    columns: usize,
) -> Vec<usize> {
    let gaps = channel.gaps();
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return Vec::new();
    };
    if gaps.is_empty() {
        return Vec::new();
    }
    let column = ((i128::from(end) - i128::from(start)) / columns as i128).max(1);
    let from = gaps.partition_point(|gap| gap.1 < first.time);
    let mut breaks = Vec::new();
    for gap in &gaps[from..] {
        if gap.0 > last.time {
            break;
        }
        let width = i128::from(gap.1.as_nanos()) - i128::from(gap.0.as_nanos());
        if width < column {
            continue;
        }
        let at = points.partition_point(|point| point.time < gap.1);
        if at > 0 && at < points.len() && points[at - 1].time <= gap.0 {
            breaks.push(at);
        }
    }
    breaks.dedup();
    breaks
}
