//! # Statistics of a Number Channel
//!
//! The count, extremes, mean, RMS and standard deviation of a float or integer
//! channel over any time range.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/compute/statistics.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`statistics()`] | fn | the [`Statistics`] of a channel over a range |
//! | [`Statistics`], [`Moments`] | struct | the numbers, their extremes, and the mean, RMS and standard deviation by sample and by time |
//!
//! ## Design
//!
//! **Two kinds of mean.** The mean by sample counts every sample once. It is
//! biased wherever sampling is uneven: a channel read at 1 kHz for a second
//! and at 1 Hz for the next ten seconds is, by sample, nearly all the first
//! second. The mean by time weights each value by how long it held, as the
//! plot draws it (linear between samples), and equals the mean by sample on
//! evenly spaced data. The app shows the time-weighted figures by default for
//! this reason; both are returned.
//!
//! **What counts.** Both figures ignore `NaN` samples. By time, an interval
//! with a `NaN` at either end adds nothing, on either side of the `NaN`. An
//! interval the plot breaks at (a [gap](Channel::gaps)) adds no time. A range
//! end inside a gap cuts nothing: the range simply holds no time there. A
//! range end inside an ordinary interval cuts the trapezoid by linear
//! interpolation.
//!
//! **How it is answered.** The whole blocks inside the range come from the
//! [`SumIndex`](crate::sums::SumIndex) tree; the edges are scanned exactly. A
//! block that holds a gap interval is scanned too, so the sums never have to
//! subtract a gap (which would cancel badly): the cost is one block for each
//! gap in the range.
//!
//! **Spread.** The standard deviation is the population one (divided by the
//! count, by sample, or by the duration, by time), since the range is the
//! whole of what is being described. By time it is
//! `sqrt(mean of squares − mean²)`, with the integral of the square taken by
//! the trapezoid rule like that of the value.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`] (samples, gaps, numeric view), [`crate::sums`], [`BLOCK`] |
//! | Used by | [`crate::compute`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::channel::is_gap;
use crate::column::Samples;
use crate::lod::{NumericSums, BLOCK};
use crate::sums::{clip, Sums};
use crate::{Channel, DataView, TimeRange, Timestamp};
use std::ops::Range;

/// The mean, RMS and standard deviation of a stretch of a channel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moments {
    /// The mean.
    pub mean: f64,
    /// The root of the mean of the squares.
    pub rms: f64,
    /// The population standard deviation.
    pub std_dev: f64,
}

/// What a float or integer channel holds over a time range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Statistics {
    /// The samples in the range that are numbers.
    pub samples: u64,
    /// The least of them.
    pub min: f64,
    /// The greatest of them.
    pub max: f64,
    /// Every sample counted once.
    pub by_sample: Moments,
    /// Every value weighted by how long it held; `None` when the range holds
    /// no time (one sample, or all of it in gaps).
    pub by_time: Option<Moments>,
}

/// The samples, times and gaps of a channel as the queries read them.
struct View<'a> {
    /// The values as numbers.
    values: Samples<'a, f64>,
    /// The sample times.
    times: Samples<'a, Timestamp>,
    /// The gaps, as the plot breaks at them.
    gaps: &'a [(Timestamp, Timestamp)],
}

impl View<'_> {
    /// Returns the sums over the samples `samples` (not empty) and the
    /// intervals between them: the whole blocks from `index`, the rest scanned.
    fn sums(&self, index: NumericSums<'_>, samples: Range<usize>) -> Sums {
        let (low, high) = (samples.start, samples.end);
        let mut sums = Sums::default();
        let first = low.div_ceil(BLOCK);
        let last = ((high - 1) / BLOCK).min(index.blocks());
        if first >= last {
            self.scan(&mut sums, low..high, low..high - 1);
            return sums;
        }
        let start = first * BLOCK;
        self.scan(&mut sums, low..start, low..start);
        let mut next = first;
        for block in self.blocks_with_gaps(&(first..last)) {
            sums = sums.merged(index.blocks_sums(next..block));
            // The gap is no part of what the block's samples hold, only of its
            // time.
            let whole = index.blocks_sums(block..block + 1);
            let mut inside = Sums {
                area: 0.0,
                area_squared: 0.0,
                duration: 0.0,
                ..whole
            };
            let start = block * BLOCK;
            self.scan(&mut inside, start..start, start..start + BLOCK);
            sums = sums.merged(inside);
            next = block + 1;
        }
        sums = sums.merged(index.blocks_sums(next..last));
        let end = last * BLOCK;
        self.scan(&mut sums, end..high, end..high - 1);
        sums
    }

    /// Adds to `sums` the samples `samples` and the intervals that start at
    /// `intervals`, leaving out the gaps.
    fn scan(&self, sums: &mut Sums, samples: Range<usize>, intervals: Range<usize>) {
        for piece in self.values.range(samples).slices() {
            for &value in piece {
                sums.add_sample(value);
            }
        }
        if intervals.is_empty() {
            return;
        }
        // The intervals are the pairs of the samples they start at and the one
        // after the last, whichever chunk they lie in.
        let span = intervals.start..intervals.end + 1;
        let (times, values) = (self.times.range(span.clone()), self.values.range(span));
        // The gaps from here on, taken off as they are passed: looking each
        // interval up among all of them costs more than the sums.
        let start = times.first().copied();
        let mut gaps = &self.gaps[self.gaps.partition_point(|gap| Some(gap.0) < start)..];
        for ((t0, t1), (v0, v1)) in times.pairs().zip(values.pairs()) {
            while gaps.first().is_some_and(|gap| gap.0 < *t0) {
                gaps = &gaps[1..];
            }
            if gaps.first() == Some(&(*t0, *t1)) {
                continue;
            }
            if let Some(part) = clip((*t0, *v0), (*t1, *v1), (*t0, *t1)) {
                sums.add_interval(part);
            }
        }
    }

    /// Adds to `sums` the part of the interval from sample `index` to the
    /// next that lies in `from..to`, unless it is a gap.
    fn scan_part(&self, sums: &mut Sums, index: usize, (from, to): (Timestamp, Timestamp)) {
        let (t0, t1) = (self.times[index], self.times[index + 1]);
        if is_gap(self.gaps, t0, t1) {
            return;
        }
        let (v0, v1) = (self.values[index], self.values[index + 1]);
        if let Some(part) = clip((t0, v0), (t1, v1), (from, to)) {
            sums.add_interval(part);
        }
    }

    /// Returns the blocks of `blocks` that hold the start of a gap interval,
    /// in order.
    fn blocks_with_gaps(&self, blocks: &Range<usize>) -> Vec<usize> {
        let samples = blocks.start * BLOCK..blocks.end * BLOCK;
        let first = self
            .gaps
            .partition_point(|gap| gap.0 < self.times[samples.start]);
        let mut found: Vec<usize> = Vec::new();
        let mut next = samples.start;
        for gap in &self.gaps[first..] {
            if gap.0 > self.times[samples.end - 1] {
                break;
            }
            let index = self.last_at(gap.0, next);
            if samples.contains(&index) && found.last() != Some(&(index / BLOCK)) {
                found.push(index / BLOCK);
            }
            next = index;
        }
        found
    }

    /// Returns the last sample at or before `time`, which is not before the
    /// sample `from`. It looks near `from` first, twice as far each time, so
    /// going from one gap to the next does not search the whole channel.
    fn last_at(&self, time: Timestamp, from: usize) -> usize {
        let mut reach = BLOCK;
        while self
            .times
            .get(from + reach)
            .is_some_and(|later| *later <= time)
        {
            reach *= 2;
        }
        let low = if reach == BLOCK {
            from
        } else {
            from + reach / 2
        };
        let high = (from + reach).min(self.times.len());
        let near = self.times.range(low..high);
        low + near.partition_point(|at| *at <= time).saturating_sub(1)
    }
}

/// Returns the [`Moments`] of `sums` by sample.
fn by_sample(sums: &Sums) -> Moments {
    let count = sums.count as f64;
    let variance = (sums.m2 / count).max(0.0);
    Moments {
        mean: sums.mean,
        rms: (sums.mean * sums.mean + variance).sqrt(),
        std_dev: variance.sqrt(),
    }
}

/// Returns the time-weighted [`Moments`] of `sums`, or `None` for no time.
fn by_time(sums: &Sums) -> Option<Moments> {
    if sums.duration <= 0.0 {
        return None;
    }
    let mean = sums.area / sums.duration;
    let mean_square = sums.area_squared / sums.duration;
    Some(Moments {
        mean,
        rms: mean_square.max(0.0).sqrt(),
        std_dev: (mean_square - mean * mean).max(0.0).sqrt(),
    })
}

/// Returns the statistics of the float or integer channel `channel` over
/// `range` (both ends included), or `None` for a channel of another type, an
/// empty range or a range that holds no number.
///
/// Costs `O(log n)` for the whole blocks, two blocks of scanning at the ends
/// and one more for each gap in the range.
#[must_use]
pub fn statistics(channel: &Channel, range: &TimeRange) -> Option<Statistics> {
    if !matches!(channel.data(), DataView::Float(_) | DataView::Integer(_)) {
        return None;
    }
    let numeric = channel.numeric()?;
    let view = View {
        values: numeric.values(channel),
        times: channel.times(),
        gaps: channel.gaps(),
    };
    let (from, to) = (*range.start(), *range.end());
    if from > to {
        return None;
    }
    let low = view.times.partition_point(|time| *time < from);
    let high = view.times.partition_point(|time| *time <= to);
    let (min, max) = numeric.index().range(view.values, low..high)?;
    let mut sums = view.sums(numeric.sums(), low..high);
    // The intervals that the range's ends cut.
    if low > 0 {
        view.scan_part(&mut sums, low - 1, (from, view.times[low]));
    }
    if high < view.times.len() {
        view.scan_part(&mut sums, high - 1, (view.times[high - 1], to));
    }
    Some(Statistics {
        samples: sums.count,
        min,
        max,
        by_sample: by_sample(&sums),
        by_time: by_time(&sums),
    })
}
