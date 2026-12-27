//! # Pairs of Two Channels
//!
//! Two number channels read at the sample times of the first: the one pairing a
//! difference and an XY plot share.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/compute/pairs.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`PairCursor`] | struct | walks the pairs of two channels over a range, all at once or in parts: made in `O(log m)`, the whole walk in `O(n + m)` |
//! | [`difference`] | fn | `a − b` of each pair of `a` and `b`, at the times of `a`, and `NaN` where there is none |
//!
//! ## Design
//!
//! **What makes a pair.** Every sample of the first channel, `x`, has at most
//! one: `y` is read at its time minus the offset, which is its own value when
//! it has a sample there, else the line between the two samples that surround
//! it. There is no pair where `y` has no sample on one side, where the two
//! samples straddle a gap of `y`, or where either value is `NaN`: nothing is
//! extrapolated, and nothing is drawn across a gap. A channel that is not a
//! number makes no pair.
//!
//! **One walk forward.** The times of `x` ascend, so the times `y` is wanted
//! at do too, and the place in `y` only moves on: the walk is one pass over
//! both channels, and the cursor is all it needs to stop and go on.
//!
//! **Difference.** It keeps the sample times of `a` exactly (it shares the
//! time column), with `NaN`, which a plot breaks at and a statistic skips,
//! never a 0, where there is no pair.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`] (samples, gaps), [`Iter`] |
//! | Used by | [`crate::compute`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::channel::is_gap;
use crate::column::Iter;
use crate::{Channel, ChannelData, DataView, TimeRange, Timestamp};

/// The numbers of a float or integer channel from a sample on, in order.
enum Numbers<'a> {
    /// A float channel's values.
    Float(Iter<'a, f64>),
    /// An integer channel's values.
    Integer(Iter<'a, i64>),
}

impl<'a> Numbers<'a> {
    /// Returns the numbers of `channel` from sample `first` on, or `None` for
    /// a channel that is not a number.
    fn of(channel: &'a Channel, first: usize) -> Option<Self> {
        match channel.data() {
            DataView::Float(values) => Some(Self::Float(values.range(first..).iter())),
            DataView::Integer(values) => Some(Self::Integer(values.range(first..).iter())),
            _ => None,
        }
    }
}

impl Iterator for Numbers<'_> {
    type Item = f64;

    fn next(&mut self) -> Option<f64> {
        match self {
            Self::Float(values) => values.next().copied(),
            Self::Integer(values) => values.next().map(|value| *value as f64),
        }
    }
}

/// Where a walk over the pairs of two channels has got to, so that it can be
/// done in parts: see [`PairCursor::run`].
#[derive(Clone, Debug)]
pub struct PairCursor {
    /// The next sample of `x` to look at.
    index: usize,
    /// One past the last sample of `x` in the range.
    end: usize,
    /// The first sample of `y` not before the wanted time of `index`.
    next: usize,
    /// How much later than it was recorded `y` is read, in nanoseconds.
    y_offset_ns: i64,
}

impl PairCursor {
    /// Returns the cursor at the start of the pairs of `x` and `y` over
    /// `range` (a range of `x`'s own times, both ends included), with `y` read
    /// `y_offset_ns` later than it was recorded. Costs `O(log m)`.
    #[must_use]
    pub fn new(x: &Channel, y: &Channel, y_offset_ns: i64, range: &TimeRange) -> Self {
        let inside = x.range_in(range);
        let next = x.times().get(inside.start).map_or(0, |first| {
            let wanted = i128::from(first.as_nanos()) - i128::from(y_offset_ns);
            y.times()
                .partition_point(|time| i128::from(time.as_nanos()) < wanted)
        });
        Self {
            index: inside.start,
            end: inside.end,
            next,
            y_offset_ns,
        }
    }

    /// Returns how many samples of `x` are left to look at: an upper bound of
    /// the pairs left.
    #[must_use]
    pub fn remaining(&self) -> usize {
        self.end - self.index
    }

    /// Looks at up to `samples` more samples of `x`, calling `visit(index, x,
    /// y)` for each pair among them, in order, and returns whether the walk is
    /// done. `x` and `y` must be those of [`PairCursor::new`], which may have
    /// grown at their ends since. A sample of `x` that is `NaN`, and a time
    /// where `y` cannot be read or reads `NaN`, make no pair, and there is none
    /// for a channel that is not a number. Allocates nothing.
    pub fn run(
        &mut self,
        (x, y): (&Channel, &Channel),
        samples: usize,
        mut visit: impl FnMut(usize, f64, f64),
    ) -> bool {
        // Both are read from the sample before `next`, the first that the line
        // to `next` needs, and only forward from there.
        let from = self.next.saturating_sub(1);
        let (Some(x_values), Some(y_values)) = (Numbers::of(x, self.index), Numbers::of(y, from))
        else {
            self.index = self.end;
            return true;
        };
        let gaps = y.gaps();
        let mut ys = y.times().range(from..).iter().zip(y_values);
        let mut before = if self.next > 0 { ys.next() } else { None };
        let mut after = ys.next();
        let stop = self.end.min(self.index.saturating_add(samples));
        let times = x.times().range(self.index..stop);
        for (time, x_value) in times.iter().zip(x_values) {
            let index = self.index;
            self.index += 1;
            if x_value.is_nan() {
                continue;
            }
            let wanted = i128::from(time.as_nanos()) - i128::from(self.y_offset_ns);
            while after.is_some_and(|(time, _)| i128::from(time.as_nanos()) < wanted) {
                before = std::mem::replace(&mut after, ys.next());
                self.next += 1;
            }
            let Some((&t1, v1)) = after else {
                continue;
            };
            let past = i128::from(t1.as_nanos()) - wanted;
            let y_value = if past == 0 {
                v1
            } else {
                let Some((&t0, v0)) = before.filter(|(t0, _)| !is_gap(gaps, **t0, t1)) else {
                    continue;
                };
                let whole = i128::from(t1.as_nanos()) - i128::from(t0.as_nanos());
                v0 + (v1 - v0) * ((whole - past) as f64 / whole as f64)
            };
            if !y_value.is_nan() {
                visit(index, x_value, y_value);
            }
        }
        self.index >= self.end
    }
}

/// Returns `a − b` at the sample times of the number channel `a`, where `b`
/// is read at the time minus `b_offset_ns` (that is, `b` is shown
/// `b_offset_ns` later than it was recorded). The result is a float channel
/// with the id and unit of `a` and its time column; a time where `b` cannot
/// be read holds `NaN` (see the module's Design). It is `a − b` of each
/// pair a [`PairCursor`] finds of `a` and `b` over all time, so a plot of one
/// against the other and the difference use the same pairs. Costs `O(n + m)`.
///
/// # Panics
///
/// Never: the result has one value for each time of a sorted column.
#[must_use]
#[allow(
    clippy::expect_used,
    reason = "the columns have one length and the times are already sorted"
)]
pub fn difference(a: &Channel, b: &Channel, b_offset_ns: i64) -> Channel {
    let mut values = vec![f64::NAN; a.len()];
    let all = Timestamp::MIN..=Timestamp::MAX;
    PairCursor::new(a, b, b_offset_ns, &all).run((a, b), usize::MAX, |index, a, b| {
        values[index] = a - b;
    });
    let mut result =
        Channel::with_shared_times(a.id().clone(), a.shared_times(), ChannelData::Float(values))
            .expect("one value for each time of a sorted column");
    if let Some(unit) = a.unit() {
        result.set_unit(Some(unit.to_owned()));
    }
    result
}
