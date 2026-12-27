//! # The Lines of a Read, Spread
//!
//! Gives each line of one read its own time, at the interval learned from the
//! reads.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/clock/spread.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ArrivalSpread`] | struct | the learned interval and the times of the lines of a read |
//! | [`SPREAD_ESTIMATES`], [`SPREAD_PAUSE_INTERVALS`], [`SPREAD_RELEARN`] | const | how many reads it learns from, what a pause is, and how many of them are a new rate |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Timestamp`] |
//! | Used by | `timeline.rs`; the live reader, for host time |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::Timestamp;
use std::collections::VecDeque;

/// How many reads' interval estimates [`ArrivalSpread`] keeps; the median of
/// them is the interval.
pub const SPREAD_ESTIMATES: usize = 32;

/// A read whose per-line estimate is more than this many intervals is a pause,
/// not a slow read: it does not count as an estimate of the interval (unless
/// it is the [`SPREAD_RELEARN`]th in a row).
pub const SPREAD_PAUSE_INTERVALS: i64 = 10;

/// How many pauses in a row mean the rate changed for good: the estimates are
/// cleared and learned again from the read that made the last one. A single
/// pause (a stall, the device restarting) does not count.
pub const SPREAD_RELEARN: u32 = 3;

/// Gives each line of a read its own time. A serial port or USB hands a
/// device's lines over in bursts (five lines of a 100 Hz device every 50 ms),
/// so stamping every line of a read with the read's arrival draws steps and
/// makes the pauses between bursts look like gaps. The spread learns the
/// interval between lines from the reads themselves and puts the lines of a
/// read that far apart, ending at the read's arrival. It is used for host
/// time only; the clock is the caller's.
///
/// - **Learned interval.** Each read that completed `n >= 1` lines, after the
///   first, estimates the interval as the time since the previous such read
///   divided by `n`; the interval is the median of the last
///   [`SPREAD_ESTIMATES`] estimates. A read whose estimate is more than
///   [`SPREAD_PAUSE_INTERVALS`] intervals (a pause) is not counted; after
///   [`SPREAD_RELEARN`] pauses in a row the estimates start again from the
///   last one (a lasting change of rate). Until one estimate
///   exists every line of a read gets the arrival, as without the spread.
/// - **Spacing.** Line `i` of `n` gets `arrival - (n - 1 - i) * interval`, so
///   the last line has the arrival and none is later. When the first of them
///   would not be after the previous line's time (the reads came faster than
///   the interval), the lines are spaced evenly between the previous line's
///   time and the arrival instead. Times therefore never decrease and, when
///   the arrivals differ, increase from line to line.
///
/// # Examples
///
/// ```
/// use octant_origin::ingest::ArrivalSpread;
/// use octant_origin::Timestamp;
///
/// let mut spread = ArrivalSpread::default();
/// let ms = |n: i64| Timestamp::from_nanos(n * 1_000_000);
/// let mut times = Vec::new();
/// spread.times(ms(0), 5, &mut times); // no interval yet: all at the arrival
/// spread.times(ms(50), 5, &mut times); // 50 ms for 5 lines: 10 ms apart
/// assert_eq!(times, [ms(0), ms(0), ms(0), ms(0), ms(0), ms(10), ms(20), ms(30), ms(40), ms(50)]);
/// ```
#[derive(Clone, Debug, Default)]
pub struct ArrivalSpread {
    /// The arrival of the previous read that completed lines.
    last_arrival: Option<Timestamp>,
    /// The time given to the previous line.
    last_time: Option<Timestamp>,
    /// The interval estimates, oldest first, at most [`SPREAD_ESTIMATES`].
    estimates: VecDeque<i64>,
    /// The median of `estimates` in nanoseconds, once there is one.
    interval: Option<i64>,
    /// Reads in a row that were a pause, for [`SPREAD_RELEARN`].
    pauses: u32,
    /// How many times the estimates were cleared and learned again.
    generation: u32,
}

impl ArrivalSpread {
    /// Returns the interval between lines learned so far, in nanoseconds, once
    /// there is one.
    #[must_use]
    pub fn interval(&self) -> Option<i64> {
        self.interval
    }

    /// Returns how many times the interval was learned again after a lasting
    /// change of rate; a [`HostTimeline`](super::HostTimeline) starts over when it changes.
    #[must_use]
    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// Appends to `out` the times of the `lines` lines that a read arriving at
    /// `arrival` completed, oldest first. A read with no line gives none.
    pub fn times(&mut self, arrival: Timestamp, lines: usize, out: &mut Vec<Timestamp>) {
        if lines == 0 {
            return;
        }
        let count = i64::try_from(lines).unwrap_or(i64::MAX);
        if let Some(previous) = self.last_arrival {
            let silence = arrival.as_nanos().saturating_sub(previous.as_nanos());
            if silence > 0 {
                // What one line took, this read: judged against the interval a
                // line, not the whole read (a read of many lines comes many
                // intervals after the last).
                self.learn((silence / count).max(1));
            }
        }
        self.last_arrival = Some(arrival);
        let now = arrival.as_nanos();
        let floor = self.last_time.map(Timestamp::as_nanos);
        let start = out.len();
        match self.interval {
            None => out.extend(std::iter::repeat_n(arrival, lines)),
            Some(interval) => {
                let first = now.saturating_sub((count - 1).saturating_mul(interval));
                if floor.is_none_or(|floor| first > floor) {
                    for index in 0..count {
                        let back = (count - 1 - index).saturating_mul(interval);
                        out.push(Timestamp::from_nanos(now.saturating_sub(back)));
                    }
                } else if let Some(floor) = floor.filter(|floor| *floor < now) {
                    let span = now - floor;
                    for index in 1..=count {
                        let share = i128::from(span) * i128::from(index) / i128::from(count);
                        out.push(Timestamp::from_nanos(
                            floor + i64::try_from(share).unwrap_or(span),
                        ));
                    }
                } else {
                    // Arrivals that did not advance: no room to spread.
                    out.extend(std::iter::repeat_n(
                        Timestamp::from_nanos(floor.unwrap_or(now)),
                        lines,
                    ));
                }
            }
        }
        self.last_time = out[start..].last().copied();
    }

    /// Learns the interval from a read whose lines took `estimate` nanoseconds
    /// each, unless it is a pause.
    fn learn(&mut self, estimate: i64) {
        let paused = self
            .interval
            .is_some_and(|interval| estimate > interval.saturating_mul(SPREAD_PAUSE_INTERVALS));
        self.pauses = if paused { self.pauses + 1 } else { 0 };
        if paused {
            if self.pauses < SPREAD_RELEARN {
                return;
            }
            // The rate changed for good: start learning again.
            self.estimates.clear();
            self.pauses = 0;
            self.generation = self.generation.wrapping_add(1);
        }
        if self.estimates.len() == SPREAD_ESTIMATES {
            self.estimates.pop_front();
        }
        self.estimates.push_back(estimate);
        let mut sorted: Vec<i64> = self.estimates.iter().copied().collect();
        sorted.sort_unstable();
        self.interval = sorted.get(sorted.len() / 2).copied();
    }
}
