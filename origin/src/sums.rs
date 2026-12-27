//! # Mergeable Sums
//!
//! The sums that [`crate::compute`] answers range statistics from: for a
//! block of samples, how many numbers it holds with their mean and sum of
//! squared deviations (the by-sample figures), and the trapezoid integrals of
//! the value and of its square with the duration they cover (the by-time
//! figures). A [`SumIndex`] keeps them for every block and, over the blocks,
//! in a mipmap like the min/max index's, so any run of whole blocks is
//! answered in `O(log n)`.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/sums.rs` | Core | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Sums`] | struct | the count, mean and M2 of the numbers, and the integrals and duration of the intervals, that a stretch of samples holds; two merge exactly |
//! | [`SumIndex`] | struct | the sums of every complete block of one slice, in a mipmap; grows with it, and closes its last block when the sample after it exists |
//! | [`clip`] | fn | the integrals of one interval between two samples, cut to part of it by linear interpolation |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::lod::BLOCK`], [`crate::Timestamp`], [`crate::pyramid`] (the levels) |
//! | Used by | [`crate::lod::Numeric`] (holds the index), [`crate::compute`] |
//!
//! ## Design
//!
//! **By sample** the numbers are combined with the pairwise formula of Chan,
//! Golub and `LeVeque`: two groups with counts `a` and `b`, means `x` and `y`
//! and deviation sums `p` and `q` make a group of `a + b` with mean
//! `x + (y - x) · b / (a + b)` and deviation sum
//! `p + q + (y - x)² · a · b / (a + b)`. It does not lose precision the way
//! a sum of squares does, and it does not depend on the order of merging.
//!
//! **By time** each interval between two consecutive samples adds its
//! duration `dt` (seconds), `dt · (v₀ + v₁) / 2` to the integral of the value
//! and `dt · (v₀² + v₁²) / 2` to that of its square (the trapezoid rule for
//! both). An interval with a `NaN` at either end adds nothing, on either
//! side of the `NaN`.
//!
//! **A block** summarizes its samples and the intervals that start in them,
//! so the last interval of a block reaches the first sample of the next. A
//! block is therefore complete when a sample follows it: a column of `n`
//! samples has `(n - 1) / BLOCK` complete blocks, and the rest is scanned
//! when queried.
//!
//! **Gaps** are not in the sums. A gap is a property of the whole channel (it
//! depends on its median interval, which moves as data arrives), so a stored
//! sum that left one out could go stale; instead [`crate::compute`] reads the
//! blocks that hold a gap interval sample by sample and the others from the
//! index.
//!
//! The index costs [`LEAF_BYTES`] bytes a block, and as much again for the
//! levels above, that is about two [`Sums`] a block.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::lod::BLOCK;
use crate::pyramid::{Merge, Pyramid};
use crate::Timestamp;
use std::ops::Range;

/// What a stretch of samples holds, by sample and by time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sums {
    /// The numbers (not `NaN`) among the samples.
    pub count: u64,
    /// Their mean; 0 when there are none.
    pub mean: f64,
    /// The sum of their squared deviations from the mean.
    pub m2: f64,
    /// The integral of the value over the intervals, in value · seconds.
    pub area: f64,
    /// The integral of the square of the value, in value² · seconds.
    pub area_squared: f64,
    /// The duration of the intervals, in seconds.
    pub duration: f64,
}

/// The size of one [`Sums`], which is what a block of a [`SumIndex`] costs.
pub const LEAF_BYTES: usize = std::mem::size_of::<Sums>();

impl Sums {
    /// Adds one sample, which counts when it is a number.
    pub fn add_sample(&mut self, value: f64) {
        if value.is_nan() {
            return;
        }
        let count = self.count + 1;
        let delta = value - self.mean;
        self.mean += delta / count as f64;
        self.m2 += delta * (value - self.mean);
        self.count = count;
    }

    /// Adds the integrals and duration of one interval.
    pub fn add_interval(&mut self, (duration, area, area_squared): (f64, f64, f64)) {
        self.duration += duration;
        self.area += area;
        self.area_squared += area_squared;
    }

    /// Returns `self` and `other` taken together.
    #[must_use]
    pub fn merged(self, other: Self) -> Self {
        let count = self.count + other.count;
        let (mean, m2) = if self.count == 0 {
            (other.mean, other.m2)
        } else if other.count == 0 {
            (self.mean, self.m2)
        } else {
            let (a, b, n) = (self.count as f64, other.count as f64, count as f64);
            let delta = other.mean - self.mean;
            (
                self.mean + delta * b / n,
                self.m2 + other.m2 + delta * delta * a * b / n,
            )
        };
        Self {
            count,
            mean,
            m2,
            area: self.area + other.area,
            area_squared: self.area_squared + other.area_squared,
            duration: self.duration + other.duration,
        }
    }
}

/// Returns the length in seconds of `from` to `to`.
fn seconds(from: Timestamp, to: Timestamp) -> f64 {
    // Every interval of every channel comes through here, and 128 bits cost
    // several times as much: they are for a difference that 64 cannot hold.
    let (from, to) = (from.as_nanos(), to.as_nanos());
    let nanos = to.checked_sub(from).map_or_else(
        || (i128::from(to) - i128::from(from)) as f64,
        |nanos| nanos as f64,
    );
    nanos / 1e9
}

/// Returns the duration, area and area of the square of the part of the
/// interval `t0..t1` (values `v0` and `v1`, linear between) that lies in
/// `from..to`, which must be inside `t0..t1`. `None` when either value is
/// `NaN` or the part has no length.
#[must_use]
pub fn clip(
    (t0, v0): (Timestamp, f64),
    (t1, v1): (Timestamp, f64),
    (from, to): (Timestamp, Timestamp),
) -> Option<(f64, f64, f64)> {
    if v0.is_nan() || v1.is_nan() || to <= from || t1 <= t0 {
        return None;
    }
    let at = |time: Timestamp| {
        if time <= t0 {
            v0
        } else if time >= t1 {
            v1
        } else {
            v0 + (v1 - v0) * (seconds(t0, time) / seconds(t0, t1))
        }
    };
    let (a, b) = (at(from), at(to));
    let duration = seconds(from, to);
    Some((
        duration,
        duration * (a + b) / 2.0,
        duration * (a * a + b * b) / 2.0,
    ))
}

/// Returns the sums of the samples `block * BLOCK..(block + 1) * BLOCK` and of
/// the intervals that start in them. The sample after the block is the next of
/// the slices, or `after` when the block ends them.
fn leaf(
    values: &[f64],
    times: &[Timestamp],
    block: usize,
    after: Option<(Timestamp, f64)>,
) -> Sums {
    let start = block * BLOCK;
    let end = (start + BLOCK).min(values.len());
    let mut sums = Sums::default();
    if end <= start {
        return sums;
    }
    let last = end - 1;
    for index in start..last {
        sums.add_sample(values[index]);
        if let Some(part) = clip(
            (times[index], values[index]),
            (times[index + 1], values[index + 1]),
            (times[index], times[index + 1]),
        ) {
            sums.add_interval(part);
        }
    }
    sums.add_sample(values[last]);
    // The last interval of the block reaches the sample after it.
    let next = if end < values.len() {
        Some((times[end], values[end]))
    } else {
        after
    };
    if let Some((t1, v1)) = next {
        let (t0, v0) = (times[last], values[last]);
        if let Some(part) = clip((t0, v0), (t1, v1), (t0, t1)) {
            sums.add_interval(part);
        }
    }
    sums
}

impl Merge for Sums {
    const EMPTY: Self = Self {
        count: 0,
        mean: 0.0,
        m2: 0.0,
        area: 0.0,
        area_squared: 0.0,
        duration: 0.0,
    };

    fn merge(self, other: Self) -> Self {
        self.merged(other)
    }
}

/// The sums of every complete block of a column, with a mipmap over them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SumIndex {
    /// The blocks and the levels above them.
    pyramid: Pyramid<Sums>,
}

impl SumIndex {
    /// Builds the index over `values`, sampled at `times`.
    #[must_use]
    pub fn build(values: &[f64], times: &[Timestamp]) -> Self {
        let mut index = Self::default();
        index.extend(values, times);
        index
    }

    /// Returns how many blocks a column of `len` samples has complete.
    #[must_use]
    pub fn complete_blocks(len: usize) -> usize {
        len.saturating_sub(1) / BLOCK
    }

    /// Returns how many complete blocks the index holds.
    #[must_use]
    pub fn blocks(&self) -> usize {
        self.pyramid.leaves()
    }

    /// Returns the bytes the sums take, from their count.
    #[must_use]
    pub fn used_bytes(&self) -> usize {
        self.pyramid.entries() * LEAF_BYTES
    }

    /// Returns the bytes the sums have room for.
    pub(crate) fn capacity_bytes(&self) -> usize {
        self.pyramid.capacity() * LEAF_BYTES
    }

    /// Brings the index up to date with `values` and `times`, which must be
    /// the columns it was built from with samples appended. Costs
    /// `O(appended)` amortized.
    pub fn extend(&mut self, values: &[f64], times: &[Timestamp]) {
        for block in self.pyramid.leaves()..Self::complete_blocks(values.len()) {
            self.pyramid.push(leaf(values, times, block, None));
        }
    }

    /// Completes the last block of `values` and `times`, a whole number of
    /// blocks long, now that `after`, the sample that follows them, exists:
    /// the interval from the last sample to it belongs to that block. Nothing
    /// happens when the block is already in.
    pub(crate) fn close(&mut self, values: &[f64], times: &[Timestamp], after: (Timestamp, f64)) {
        let blocks = values.len() / BLOCK;
        if blocks > 0 && self.pyramid.leaves() == blocks - 1 {
            self.pyramid
                .push(leaf(values, times, blocks - 1, Some(after)));
        }
    }

    /// Returns the sums of the complete blocks in `range`, taking the largest
    /// aligned group available at each step.
    #[must_use]
    pub fn blocks_sums(&self, range: Range<usize>) -> Sums {
        self.pyramid.range(range)
    }
}
