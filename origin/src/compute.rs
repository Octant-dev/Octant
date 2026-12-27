//! # Compute
//!
//! Statistics of a channel over any time range, read from the indexes the
//! channel already keeps: [`statistics()`] for a number channel (count, extremes,
//! mean, RMS and standard deviation, by sample and by time),
//! [`boolean_statistics`] for an on/off channel (the share of time true and
//! the rising edges) and [`state_statistics`] for a state channel (the time in
//! each state and how often it was entered), and [`difference`], one number
//! channel minus another read at its times.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/compute.rs` | Core | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`statistics()`] | fn | the [`Statistics`] of a float or integer channel over a time range, in `O(log n + 2 · BLOCK + gaps in the range · BLOCK)` |
//! | [`Statistics`], [`Moments`] | struct | the numbers, their extremes, and the mean, RMS and standard deviation by sample and by time |
//! | [`boolean_statistics`] | fn | the [`BooleanStatistics`] of an on/off channel over a time range, from its transitions |
//! | [`state_statistics`] | fn | the [`StateStatistics`] of a state channel over a time range, from its transitions |
//! | [`PairCursor`] | struct | walks the pairs of two number channels at the sample times of the first over a range: the second read between its samples after an offset, and no pair where it cannot be read; the one pairing [`difference`] and an XY plot share; it can stop and go on, so a caller can spend a few milliseconds a frame |
//! | [`difference`] | fn | `a − b` of each pair of `a` and `b`, at the times of `a`, and `NaN` where there is none |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::Channel`] (samples, gaps, transitions, numeric view), [`crate::sums`], [`crate::lod::BLOCK`], [`crate::column::Samples`] (the views it reads) |
//! | Used by | the app's measurement table and readouts, its selection, its differences and its XY plots |
//!
//! ## Design
//!
//! | File | Answers |
//! |---|---|
//! | `compute/statistics.rs` | a number channel over a range, from its sums and extremes |
//! | `compute/states.rs` | an on/off or state channel over a range, from its transitions |
//! | `compute/pairs.rs` | two number channels read at the times of the first |
//!
//! Nothing is kept between two questions: each is answered from what the
//! channels hold, so an answer is never out of date.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod pairs;
mod states;
mod statistics;
#[cfg(test)]
#[allow(
    clippy::float_cmp,
    clippy::cast_possible_wrap,
    reason = "tests compare exact hand-worked values and build small data"
)]
mod tests;

pub use pairs::{difference, PairCursor};
pub use states::{
    boolean_statistics, state_statistics, BooleanStatistics, StateShare, StateStatistics,
};
pub use statistics::{statistics, Moments, Statistics};
