//! # Level of Detail
//!
//! Answers "what does this channel look like over this time range at this many
//! pixels" without touching every sample: a min/max index over blocks of
//! samples, [`visible_points`], which turns a range query into at most a few
//! points per pixel column, and [`visible_runs`], which does it for states.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/lod.rs` | Core | Arturo de los Rios | 2026-11-08 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`visible_points`], [`VisibleTrace`], [`TracePoint`] | fn, struct | the drawable form of a channel over a range at a pixel width, in `lod/points.rs` |
//! | [`visible_runs`], [`VisibleRuns`], [`RunPiece`] | fn, struct, enum | the drawable form of an on/off or state channel, in `lod/runs.rs` |
//! | [`Numeric`], [`NumericIndex`], [`NumericSums`] | struct | a channel's values as `f64` with their indexes, in `lod/numeric.rs` |
//! | [`MinMaxIndex`] | struct | the minimum and maximum of any range of a slice, in `lod/min_max.rs` |
//! | [`CodeIndex`] | struct | the states among any stretch of transitions, in `lod/codes.rs` |
//! | [`BLOCK`] | const | samples per index leaf |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`](crate::Channel) (time column and its numeric view), [`Timestamp`], [`TimeRange`](crate::TimeRange), [`crate::column`] (chunks, and the views its queries read), [`crate::pyramid`], [`crate::sums`] |
//! | Used by | the app's plots, state rows and Sources panel; [`crate::kept`]; [`crate::compute`]; the app's loader, which builds the indexes off the interface thread |
//!
//! ## Design
//!
//! Each question about a range is answered from summaries of blocks of samples:
//! the whole blocks from a mipmap, the partial ones at the ends by reading them.
//! A channel's columns are in chunks, and so are its indexes: a chunk that is
//! full never changes again. Two ways read the columns of a trace: a cursor
//! (`lod/cursor.rs`) in the chunks themselves, and where it cannot tell a reader
//! (`lod/reader.rs`) through views that cross them. They give the same points,
//! bit for bit. The small functions of that loop
//! are marked `#[inline]`: without it they would be calls between the files, and a
//! trace of 1 920 columns would take a third longer.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod codes;
mod cursor;
mod min_max;
mod numeric;
mod points;
mod reader;
mod runs;
#[cfg(test)]
mod tests;

pub use codes::CodeIndex;
pub use min_max::MinMaxIndex;
pub use numeric::{Numeric, NumericIndex, NumericSums};
pub(crate) use points::trace_breaks;
pub use points::{visible_points, TracePoint, VisibleTrace};
pub(crate) use reader::Reader;
pub use runs::{visible_runs, RunPiece, VisibleRuns};

use crate::column::Samples;
use crate::Timestamp;

/// Samples summarized by one leaf of a [`MinMaxIndex`].
pub const BLOCK: usize = 32;

/// Returns the number of leading `times` before `boundary` (nanoseconds),
/// searching outward from the start: the next column edge is usually near,
/// so this stays in cache where a binary search over the whole slice would
/// not.
#[inline]
fn gallop(times: &[Timestamp], boundary: i64) -> usize {
    let mut step = 1;
    let mut low = 0;
    while low + step <= times.len() && times[low + step - 1].as_nanos() < boundary {
        low += step;
        step *= 2;
    }
    let high = (low + step).min(times.len());
    low + times[low..high].partition_point(|time| time.as_nanos() < boundary)
}

/// [`gallop`] over a view that can cross chunks: the pieces are passed over
/// until the one that holds the edge.
fn gallop_over(times: Samples<'_, Timestamp>, boundary: i64) -> usize {
    let mut before = 0;
    for piece in times.slices() {
        match piece.last() {
            Some(last) if last.as_nanos() < boundary => before += piece.len(),
            _ => return before + gallop(piece, boundary),
        }
    }
    before
}

/// The time, in nanoseconds, at the upper edge of `column` when `start..=end`
/// is cut into `columns` equal columns.
///
/// The span `end - start` can reach `2 * i64::MAX` and its product with the
/// column number is larger still, so the arithmetic is done in `i128`. The
/// result lies between `start` and `end`, so it converts back exactly.
#[inline]
fn column_boundary(start: i64, end: i64, column: usize, columns: usize) -> i64 {
    let span = i128::from(end) - i128::from(start);
    let offset = span * (column as i128 + 1) / columns as i128;
    i64::try_from(i128::from(start) + offset).unwrap_or(end)
}
