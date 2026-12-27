//! # Level of Detail: Runs
//!
//! What to draw of an on/off or state channel over a range of time at a width
//! in pixels: its runs, and stretches too crowded for runs.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/lod/runs.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`visible_runs`] | fn | the drawable form of an on/off or state channel at a pixel width |
//! | [`VisibleRuns`], [`RunPiece`] | struct, enum | runs, and dense pieces where columns hold two or more transitions, with the gaps cut out |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`] (its transitions and gaps); [`super::CodeIndex`] |
//! | Used by | the app's on/off and state rows |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::column_boundary;
use crate::{Channel, StateRun, TimeRange, Timestamp};

/// One piece of a state channel's drawable form: see [`visible_runs`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunPiece {
    /// A stretch of one value, as [`Channel::runs_in`] gives it.
    Run(StateRun),
    /// Pixel columns that each hold two or more transitions, merged while
    /// they hold the same states; no run is wide enough to draw there.
    Dense {
        /// Where the stretch starts.
        from: Timestamp,
        /// Where it ends: the next change after it, or the last sample.
        to: Timestamp,
        /// Every state present in it, sorted.
        codes: Vec<u32>,
    },
}

impl RunPiece {
    /// Returns where the piece starts.
    #[must_use]
    pub fn from(&self) -> Timestamp {
        match self {
            Self::Run(run) => run.from,
            Self::Dense { from, .. } => *from,
        }
    }

    /// Returns where the piece ends.
    #[must_use]
    pub fn to(&self) -> Timestamp {
        match self {
            Self::Run(run) => run.to,
            Self::Dense { to, .. } => *to,
        }
    }

    /// Returns the piece cut to `from..to`.
    fn cut(&self, from: Timestamp, to: Timestamp) -> Self {
        match self {
            Self::Run(run) => Self::Run(StateRun { from, to, ..*run }),
            Self::Dense { codes, .. } => Self::Dense {
                from,
                to,
                codes: codes.clone(),
            },
        }
    }
}

/// The drawable form of an on/off or state channel over a time range.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VisibleRuns {
    /// The pieces in time order, not overlapping, with the channel's gaps cut out.
    pub pieces: Vec<RunPiece>,
}

/// Cuts `gaps` (sorted, as [`Channel::gaps`] gives them) out of `pieces`
/// (sorted, not overlapping) in one sweep.
fn cut_gaps(pieces: Vec<RunPiece>, gaps: &[(Timestamp, Timestamp)]) -> Vec<RunPiece> {
    if gaps.is_empty() {
        return pieces;
    }
    let mut out = Vec::with_capacity(pieces.len());
    let mut first = pieces.first().map_or(0, |piece| {
        gaps.partition_point(|(_, end)| *end <= piece.from())
    });
    for piece in &pieces {
        while first < gaps.len() && gaps[first].1 <= piece.from() {
            first += 1;
        }
        let mut from = piece.from();
        for (start, end) in gaps[first..].iter().take_while(|(s, _)| *s < piece.to()) {
            if *start > from {
                out.push(piece.cut(from, *start));
            }
            from = from.max(*end);
        }
        if from < piece.to() {
            out.push(piece.cut(from, piece.to()));
        }
    }
    out
}

/// A stretch of adjacent columns each holding two or more transitions.
struct Crowded {
    /// The first transition in it.
    low: usize,
    /// One past the last.
    high: usize,
    /// Where its first column starts, in nanoseconds.
    start: i64,
    /// Where its last column ends.
    end: i64,
    /// The states in it, with the one holding at its start.
    codes: Vec<u32>,
}

/// Finds the crowded columns of `channel` over `start..=end` (nanoseconds; `stop`
/// is one past the last transition inside), adjacent ones with equal states
/// merged.
fn crowded_columns(
    channel: &Channel,
    (start, end, stop): (i64, i64, usize),
    columns: usize,
) -> Vec<Crowded> {
    let transitions = channel.transitions();
    let index = channel.code_index();
    let mut crowded: Vec<Crowded> = Vec::new();
    let mut low = transitions.partition_point(|t| t.at.as_nanos() <= start);
    let mut column_start = start;
    for column in 0..columns {
        let last_column = column + 1 == columns;
        let boundary = if last_column {
            end
        } else {
            column_boundary(start, end, column, columns)
        };
        let high = if last_column {
            stop.max(low)
        } else {
            low + transitions
                .range(low.min(stop)..stop)
                .partition_point(|t| t.at.as_nanos() <= boundary)
        };
        if high - low >= 2 {
            let mut codes = index.codes(channel.transition_column(), low..high);
            if low > 0 {
                let held = transitions[low - 1].code;
                if let Err(place) = codes.binary_search(&held) {
                    codes.insert(place, held);
                }
            }
            match crowded.last_mut() {
                Some(previous)
                    if previous.high == low
                        && previous.end == column_start
                        && previous.codes == codes =>
                {
                    previous.high = high;
                    previous.end = boundary;
                }
                _ => crowded.push(Crowded {
                    low,
                    high,
                    start: column_start,
                    end: boundary,
                    codes,
                }),
            }
        }
        low = high;
        column_start = boundary;
    }
    crowded
}

/// Returns what to draw of the on/off or state `channel` over `range` at
/// `pixel_width` columns: the runs [`Channel::runs_in`] gives, except where a
/// column holds two or more transitions, which become [`RunPiece::Dense`]
/// pieces, and with the channel's gaps cut out. At most about
/// `2 · pixel_width + 2` pieces, found in `O(pixel_width · log n)` through an
/// index built once per channel (see [`super::CodeIndex`]). Empty for other channels.
///
/// # Examples
///
/// ```
/// use octant_origin::{lod, Channel, ChannelId, Timestamp};
///
/// let at = |n: i64| Timestamp::from_nanos(n * 1_000);
/// let flag = Channel::boolean(
///     ChannelId::parse("a/flag").unwrap(),
///     (0..10_000).map(|n| (at(n), n % 2 == 0)),
/// );
/// let runs = lod::visible_runs(&flag, &(at(0)..=at(9_999)), 100);
/// assert!(runs.pieces.len() <= 202);
/// ```
#[must_use]
pub fn visible_runs(channel: &Channel, range: &TimeRange, pixel_width: usize) -> VisibleRuns {
    let transitions = channel.transitions();
    let Some(last) = channel.times().last().copied() else {
        return VisibleRuns::default();
    };
    let count = transitions.len();
    let (start, end) = (range.start().as_nanos(), range.end().as_nanos());
    let first = transitions
        .partition_point(|t| t.at.as_nanos() <= start)
        .saturating_sub(1);
    let stop = transitions.partition_point(|t| t.at.as_nanos() <= end);
    let crowded = crowded_columns(channel, (start, end, stop), pixel_width.max(1));
    // Runs for the transitions no crowded column absorbed, and the dense
    // pieces in their places.
    let at = |position: usize| transitions[position].at;
    // Where what holds after the transition before `position` ends.
    let ends = |position: usize| if position < count { at(position) } else { last };
    let mut pieces = Vec::new();
    let (mut position, mut next) = (first, 0);
    while position < stop || next < crowded.len() {
        if let Some(dense) = crowded.get(next).filter(|dense| dense.low <= position) {
            let from = Timestamp::from_nanos(dense.start);
            // The busy stretch ends with its last crowded column; what the
            // channel holds after its last transition in it is a steady run.
            let end = Timestamp::from_nanos(dense.end).max(from);
            pieces.push(RunPiece::Dense {
                from,
                to: end,
                codes: dense.codes.clone(),
            });
            let mut to = ends(dense.high);
            // Not into the next dense piece, which starts at its own column.
            if let Some(after) = crowded.get(next + 1) {
                to = to.min(Timestamp::from_nanos(after.start));
            }
            if to > end && dense.high > 0 {
                pieces.push(RunPiece::Run(StateRun {
                    from: end,
                    to,
                    code: transitions[dense.high - 1].code,
                }));
            }
            position = dense.high;
            next += 1;
            continue;
        }
        if position >= stop {
            break;
        }
        let mut to = ends(position + 1);
        let mut empty = false;
        if let Some(dense) = crowded.get(next).filter(|dense| dense.low == position + 1) {
            to = to.min(Timestamp::from_nanos(dense.start));
            // A run that ends where its crowded column begins has no width left.
            empty = to <= at(position);
        }
        if to >= *range.start() && !empty {
            pieces.push(RunPiece::Run(StateRun {
                from: at(position),
                to,
                code: transitions[position].code,
            }));
        }
        position += 1;
    }
    VisibleRuns {
        pieces: cut_gaps(pieces, channel.gaps()),
    }
}
