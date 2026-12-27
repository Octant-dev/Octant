//! # Channel Gaps
//!
//! The stretches of a channel with no samples: what counts as one, and the list
//! that a channel keeps while it grows and loses its front.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/channel/gaps.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`GAP_FACTOR`] | const | a gap is longer than this many times the median interval between samples |
//! | [`find_gaps`] | fn | the gaps of a time column, exactly |
//! | `is_gap` | fn | whether two neighbouring samples are the two sides of a gap |
//! | [`Channel::gaps`], [`Channel::refresh_gaps`] | fn | the gaps of a channel, found once and kept up to date; computed again exactly |
//! | `Counts` | struct | intervals counted against a median, which says without sorting whether theirs is far from it |
//! | `GapList` | struct | the gaps with the median they were judged against |
//!
//! ## Design
//!
//! The median interval is a statistic of the whole channel, so a list kept exact
//! would cost the length of the channel at every append. New intervals are judged
//! against the median found earlier instead. Once the samples appended since reach
//! 25 % of the length (a trim does not lower the count), and the newest intervals,
//! counted against the stored median as they came, say that theirs is another, the
//! median of the newest 65 536 is taken. The whole list is judged again only when
//! it is more than twice or less than half the stored one, so an append never costs the
//! length of a live channel at a steady rate. The list can be stale by that until
//! [`Channel::refresh_gaps`].
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::column::Samples`]; [`Timestamp`] |
//! | Used by | [`Channel::append`], [`Channel::drop_front`], [`Channel::has_value_at`]; [`crate::compute`]; the plots and the cards through [`Channel::gaps`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::Channel;
use crate::column::Samples;
use crate::Timestamp;
use std::sync::Arc;

/// How many times the median sample interval a gap between two samples must
/// exceed to count as missing data.
pub const GAP_FACTOR: i64 = 5;

/// Returns the median of the positive intervals between consecutive `times`,
/// in nanoseconds, or `None` when there is none.
pub(super) fn median_interval<'a>(times: impl Into<Samples<'a, Timestamp>>) -> Option<i64> {
    let mut intervals: Vec<i64> = times
        .into()
        .pairs()
        .map(|(from, to)| to.as_nanos().saturating_sub(from.as_nanos()))
        .filter(|interval| *interval > 0)
        .collect();
    if intervals.is_empty() {
        return None;
    }
    let middle = intervals.len() / 2;
    Some(*intervals.select_nth_unstable(middle).1)
}

/// Returns the gaps between consecutive `times` longer than [`GAP_FACTOR`]
/// times their median interval, as the `(from, to)` sample times.
#[must_use]
pub fn find_gaps<'a>(times: impl Into<Samples<'a, Timestamp>>) -> Vec<(Timestamp, Timestamp)> {
    let times = times.into();
    gaps_over(times, median_interval(times))
}

/// Returns the gaps between consecutive `times` longer than [`GAP_FACTOR`]
/// times `median` (none when there is no median).
pub(super) fn gaps_over(
    times: Samples<'_, Timestamp>,
    median: Option<i64>,
) -> Vec<(Timestamp, Timestamp)> {
    let Some(median) = median else {
        return Vec::new();
    };
    let limit = median.saturating_mul(GAP_FACTOR);
    times
        .pairs()
        .filter(|(from, to)| to.as_nanos().saturating_sub(from.as_nanos()) > limit)
        .map(|(from, to)| (*from, *to))
        .collect()
}

/// Returns whether the neighbouring samples at `from` and `to` are the two
/// sides of one of `gaps`, which are in time order.
pub(crate) fn is_gap(gaps: &[(Timestamp, Timestamp)], from: Timestamp, to: Timestamp) -> bool {
    gaps.binary_search_by_key(&from, |gap| gap.0)
        .is_ok_and(|found| gaps[found].1 == to)
}

/// How many samples must have been appended since the median was last
/// considered, in percent of the channel's length, before [`Channel::append`]
/// considers it again. Trims do not lower the count, so a live channel that
/// cycles between its window and a little more does not trigger it at every
/// append.
const MEDIAN_GROWTH_PERCENT: usize = 25;

/// The fewest samples at which [`Channel::append`] considers the median again.
const MEDIAN_MIN_SAMPLES: usize = 64;

/// How many of the newest intervals the median is taken over when it is
/// considered again. A live channel can hold tens of millions of samples;
/// the median of the newest 65 536 is as good an estimate of the current rate
/// and costs about a millisecond, with an allocation of half a megabyte
/// instead of one the size of the channel.
pub(super) const MEDIAN_WINDOW: usize = 65_536;

/// How far, as a factor either way, the median of the newest intervals must
/// be from the one the list was judged against before the whole list is
/// judged again: a change of rate, not noise. Smaller changes judge only the
/// intervals that are appended.
const MEDIAN_REJUDGE_FACTOR: i64 = 2;

/// Positive intervals counted against a stored median. The median of the
/// intervals is far from the stored one exactly when half of them are, so
/// counting them as they come says whether it is worth finding. Finding it reads
/// samples the processor's cache has long let go of, and the channels of a live
/// source are all due in the same frame: 64 of them held it up for 30 to 50 ms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Counts {
    /// All of them.
    pub(super) all: usize,
    /// Those shorter than the median by more than [`MEDIAN_REJUDGE_FACTOR`].
    pub(super) shorter: usize,
    /// Those longer than the median by more than [`MEDIAN_REJUDGE_FACTOR`].
    pub(super) longer: usize,
}

impl Counts {
    /// Counts the positive intervals between the samples at `times` against
    /// `median`.
    pub(super) fn of(times: Samples<'_, Timestamp>, median: i64) -> Self {
        let above = median.saturating_mul(MEDIAN_REJUDGE_FACTOR);
        times.pairs().fold(Self::default(), |counts, (from, to)| {
            let interval = to.as_nanos().saturating_sub(from.as_nanos());
            let below = interval.saturating_mul(MEDIAN_REJUDGE_FACTOR) < median;
            Self {
                all: counts.all + usize::from(interval > 0),
                shorter: counts.shorter + usize::from(interval > 0 && below),
                longer: counts.longer + usize::from(interval > above),
            }
        })
    }

    /// Returns these and `other` together.
    fn merged(self, other: Self) -> Self {
        Self {
            all: self.all + other.all,
            shorter: self.shorter + other.shorter,
            longer: self.longer + other.longer,
        }
    }

    /// Returns whether the median of the intervals is further from the one they
    /// were counted against than [`MEDIAN_REJUDGE_FACTOR`] either way.
    pub(super) fn contradict(self) -> bool {
        // In order, the median has `middle` intervals before it.
        let middle = self.all / 2;
        self.all > 0 && (self.shorter > middle || self.longer >= self.all - middle)
    }
}

/// A channel's gaps with the median interval they were judged against.
#[derive(Clone, Debug)]
pub(super) struct GapList {
    /// The gaps, in time order.
    pub(super) gaps: Vec<(Timestamp, Timestamp)>,
    /// The median positive interval every gap was judged against, or `None`
    /// with fewer than two distinct times.
    pub(super) median: Option<i64>,
    /// The newest intervals, counted against the median as they came: at most
    /// [`MEDIAN_WINDOW`] of them.
    newest: Counts,
    /// Those that were the newest before them.
    before: Counts,
    /// How many samples were appended since the median was last considered.
    /// A trim does not lower it.
    appended: usize,
    /// How many times the whole list was judged again after the first build;
    /// the tests count them.
    pub(super) rebuilds: usize,
}

impl GapList {
    /// Computes the median and every gap of `times`, as [`find_gaps`] does.
    pub(super) fn build(times: Samples<'_, Timestamp>) -> Self {
        let median = median_interval(times);
        let start = times.len().saturating_sub(MEDIAN_WINDOW + 1);
        Self {
            gaps: gaps_over(times, median),
            median,
            newest: Counts::default(),
            before: median.map_or_else(Counts::default, |median| {
                Counts::of(times.range(start..), median)
            }),
            appended: 0,
            rebuilds: 0,
        }
    }

    /// Brings the list up to date after the first samples were removed,
    /// `first` being the time of the first that remains: the gaps that start
    /// before it go. The median is kept.
    pub(super) fn drop_front(&mut self, first: Option<Timestamp>) {
        match first {
            Some(first) => self.gaps.retain(|(from, _)| *from >= first),
            None => self.gaps.clear(),
        }
    }

    /// Brings the list up to date after samples were appended to `times`,
    /// which held `old_len` before. The new intervals are judged against the
    /// stored median, in `O(appended)`. Once the samples appended since the
    /// median was last considered reach [`MEDIAN_GROWTH_PERCENT`] of the
    /// length (and there are [`MEDIAN_MIN_SAMPLES`]), and the newest intervals,
    /// counted as they came, say that their median is another, the median of the
    /// newest [`MEDIAN_WINDOW`] is taken; the whole list is judged
    /// again against it only when it differs from the stored one by more than
    /// [`MEDIAN_REJUDGE_FACTOR`]. With no median yet, nothing is computed
    /// until an appended interval is positive, and then the list is built
    /// once.
    pub(super) fn extend(&mut self, times: Samples<'_, Timestamp>, old_len: usize) {
        self.appended = self.appended.saturating_add(times.len() - old_len);
        let Some(stored) = self.median else {
            // No positive interval anywhere so far: one can only be in what
            // was appended, or between it and the sample before it.
            let from = old_len.saturating_sub(1);
            if times
                .range(from..)
                .pairs()
                .any(|(before, after)| after.as_nanos() > before.as_nanos())
            {
                let rebuilds = self.rebuilds + 1;
                *self = Self::build(times);
                self.rebuilds = rebuilds;
            }
            return;
        };
        let due = times.len() >= MEDIAN_MIN_SAMPLES
            && self.appended.saturating_mul(100)
                >= times.len().saturating_mul(MEDIAN_GROWTH_PERCENT);
        let arrived = times.range(old_len.saturating_sub(1)..);
        self.count(Counts::of(arrived, stored), times.len());
        if due {
            self.appended = 0;
        }
        if due && self.newest_counted(times.len()).contradict() {
            let start = times.len().saturating_sub(MEDIAN_WINDOW + 1);
            if let Some(recent) = median_interval(times.range(start..)) {
                let changed = recent.saturating_mul(MEDIAN_REJUDGE_FACTOR) < stored
                    || recent > stored.saturating_mul(MEDIAN_REJUDGE_FACTOR);
                if changed {
                    self.gaps = gaps_over(times, Some(recent));
                    self.median = Some(recent);
                    self.newest = Counts::default();
                    self.before = Counts::of(times.range(start..), recent);
                    self.rebuilds += 1;
                    return;
                }
            }
        }
        self.gaps.extend(gaps_over(arrived, Some(stored)));
    }

    /// Adds the `arrived` intervals to the newest ones counted, of a channel
    /// that holds `len` samples. Once these are [`MEDIAN_WINDOW`], or as many as
    /// the channel holds, they become the ones before and the count starts over,
    /// so what is counted is never much older than what is held.
    fn count(&mut self, arrived: Counts, len: usize) {
        self.newest = self.newest.merged(arrived);
        if self.newest.all >= MEDIAN_WINDOW.min(len) {
            self.before = std::mem::take(&mut self.newest);
        }
    }

    /// Returns the newest intervals counted, of a channel that holds `len`
    /// samples: with those before them until there are enough of them.
    fn newest_counted(&self, len: usize) -> Counts {
        if self.newest.all >= MEDIAN_WINDOW.min(len) / 2 {
            self.newest
        } else {
            self.newest.merged(self.before)
        }
    }
}

impl Channel {
    /// Returns the stretches with no samples inside the recording: each
    /// between two consecutive samples further apart than
    /// [`GAP_FACTOR`] times the median sample interval, as `(from, to)` (the
    /// two sample times). Found on the first call, in `O(n)` (sorting the
    /// intervals for their median), and kept; a loader can build it off the UI
    /// thread. A channel with fewer than two distinct times has none.
    ///
    /// After [`Channel::append`] the list may be stale by a bounded amount:
    /// the new intervals are judged against the median found earlier; once
    /// the samples appended since reach 25 % of the length (at least 64
    /// samples), the list is judged again only if the median of the newest
    /// intervals differs from it by more than a factor of 2. With no
    /// median yet (all times equal) an append costs only its own samples.
    /// [`Channel::refresh_gaps`] makes it exact at once. A channel never
    /// appended to is always exact.
    pub fn gaps(&self) -> &[(Timestamp, Timestamp)] {
        &self
            .gaps
            .get_or_init(|| Arc::new(GapList::build(self.times())))
            .gaps
    }

    /// Computes the gaps again over the whole channel now, so that
    /// [`Channel::gaps`] equals [`find_gaps`] of its times even after
    /// [`Channel::append`] left the list judged against an older median.
    /// Costs `O(n)` when the gaps were built; otherwise nothing, because the
    /// first call to [`Channel::gaps`] is exact.
    pub fn refresh_gaps(&mut self) {
        if let Some(list) = self.gaps.get_mut() {
            *list = Arc::new(GapList::build(self.times.view()));
        }
    }
}
