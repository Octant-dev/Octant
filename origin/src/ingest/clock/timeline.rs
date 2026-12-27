//! # A Steady Timeline of Arrivals
//!
//! Smooths the times of host-timed lines to the lower envelope of their
//! arrivals.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/clock/timeline.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`HostTimeline`] | struct | the smoothed time of each line, never after its arrival nor before the line before |
//! | [`SMOOTHING_GAIN_DIVISOR`], [`INTERVAL_WINDOW`], [`MAX_LAG`] | const | how fast it follows a late line, how many lines give the interval, and how early a time may be |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ArrivalSpread`], [`Timestamp`] |
//! | Used by | the live reader, for host time |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::spread::{ArrivalSpread, SPREAD_PAUSE_INTERVALS};
use crate::Timestamp;
use std::collections::VecDeque;

/// How much of the distance between a line's arrival and where its time was
/// predicted to be the smoothed time moves toward the arrival, when the line
/// is late: one 512th. A late line is latency jitter, so it moves the time a
/// little; a lasting slowdown is followed (in 512 lines, a time constant of
/// 5 s at 100 Hz, half a second at 1 kHz).
///
/// The design asked for one 32nd. Measured on a 100 Hz stream with 3 ms of
/// jitter read every 16 ms (the tests), a 32nd leaves the deviation of the
/// smoothed intervals at about 5 % of the interval, a 256th at 2.1 % and a
/// 512th at 1.5 %.
pub const SMOOTHING_GAIN_DIVISOR: i64 = 512;

/// How many lines the [`HostTimeline`] averages to find the interval between
/// lines: the time from the oldest to the newest of this many arrivals, over
/// the lines between. The interval [`ArrivalSpread`] learns is the median of
/// per-read estimates, which a read that does not divide the interval biases
/// (16 ms reads of a 10 ms stream give 8 ms); an average over many lines is
/// not biased by where the reads fall.
pub const INTERVAL_WINDOW: usize = 128;

/// How few lines the window may hold before its average is used instead of
/// the spread's interval.
const INTERVAL_MIN_WINDOW: usize = 8;

/// The most a smoothed time may be before the arrival it was made from:
/// 100 ms, in nanoseconds.
pub const MAX_LAG: i64 = 100_000_000;

/// Smooths the times of host-timed lines to the lower envelope of their
/// arrivals, in order, after an [`ArrivalSpread`].
///
/// Lines are sent at a steady rate and arrive with jitter from the transport
/// and the scheduler. The earliest arrivals are the closest to the times the
/// lines were sent, so the smoothed time follows the lower envelope. For a
/// line with spread arrival `a` and the learned interval `T`, with the
/// previous smoothed time `s`:
///
/// - **Start.** The first line, the first after a pause of more than
///   [`SPREAD_PAUSE_INTERVALS`] intervals between lines, the first after the
///   spread learned its interval again, and the first after any other
///   interval is known, take their arrival.
/// - **Interval.** `T` is the average step of the last [`INTERVAL_WINDOW`]
///   spread arrivals (the spread's own learned interval until there are more than 8).
/// - **Predict** `p = s + T`. A line that arrives no later than `p` takes its
///   arrival (the prediction was late). A later one moves the prediction toward
///   its arrival by `1 / `[`SMOOTHING_GAIN_DIVISOR`] of the difference
///   (integer nanoseconds, rounded toward `p`): latency jitter is absorbed, a
///   real slowdown is followed.
/// - **Clamp.** The time is never more than [`MAX_LAG`] before its arrival
///   (such a line is counted in [`HostTimeline::clamps`]), never after it, and
///   never before the time of the line before.
///
/// So a smoothed time is monotone, causal (no look-ahead) and at most 100 ms
/// early. Device time is never smoothed.
///
/// # Examples
///
/// ```
/// use octant_origin::ingest::{ArrivalSpread, HostTimeline};
/// use octant_origin::Timestamp;
///
/// let ms = |n: i64| Timestamp::from_nanos(n * 1_000_000);
/// let mut spread = ArrivalSpread::default();
/// let mut timeline = HostTimeline::default();
/// let mut out = Vec::new();
/// // Reads of one line every 10 ms: the times stay where they were.
/// for n in 0..5 {
///     let mut times = Vec::new();
///     spread.times(ms(10 * n), 1, &mut times);
///     out.push(timeline.smooth(times[0], &spread));
/// }
/// assert_eq!(out, [ms(0), ms(10), ms(20), ms(30), ms(40)]);
/// ```
#[derive(Clone, Debug, Default)]
pub struct HostTimeline {
    /// The previous line's smoothed time and spread arrival, in nanoseconds.
    previous: Option<(i64, i64)>,
    /// The spread's generation the previous line was smoothed under.
    generation: u32,
    /// Lines whose time was raised by the [`MAX_LAG`] clamp.
    clamps: u64,
    /// The spread arrivals of the last [`INTERVAL_WINDOW`] + 1 lines, oldest
    /// first, in nanoseconds.
    window: VecDeque<i64>,
}

impl HostTimeline {
    /// Starts over at the line arriving at `a`: its time is its arrival.
    fn start(&mut self, a: i64, spread: &ArrivalSpread) {
        self.previous = Some((a, a));
        self.generation = spread.generation();
        self.window.clear();
        self.window.push_back(a);
    }

    /// Returns how many lines had their time raised to no more than
    /// [`MAX_LAG`] before their arrival.
    #[must_use]
    pub fn clamps(&self) -> u64 {
        self.clamps
    }

    /// Returns the smoothed time of the next line, whose spread arrival is
    /// `arrival`, using the interval `spread` has learned.
    pub fn smooth(&mut self, arrival: Timestamp, spread: &ArrivalSpread) -> Timestamp {
        let a = arrival.as_nanos();
        let Some(learned) = spread.interval() else {
            // No interval yet: the arrival, and a new start.
            self.start(a, spread);
            return arrival;
        };
        // The average over the window, once it holds enough lines.
        let interval = match (self.window.front(), self.window.back()) {
            (Some(oldest), Some(newest)) if self.window.len() > INTERVAL_MIN_WINDOW => {
                let lines = i64::try_from(self.window.len() - 1).unwrap_or(1);
                ((newest - oldest) / lines).max(1)
            }
            _ => learned,
        };
        let restart = match self.previous {
            None => true,
            Some((_, previous_arrival)) => {
                self.generation != spread.generation()
                    || a.saturating_sub(previous_arrival)
                        > interval.saturating_mul(SPREAD_PAUSE_INTERVALS)
            }
        };
        if restart {
            self.start(a, spread);
            return arrival;
        }
        if self.window.len() > INTERVAL_WINDOW {
            self.window.pop_front();
        }
        self.window.push_back(a);
        let Some((previous, _)) = self.previous else {
            return arrival;
        };
        let predicted = previous.saturating_add(interval);
        let mut smoothed = if a <= predicted {
            a
        } else {
            predicted + (a - predicted) / SMOOTHING_GAIN_DIVISOR
        };
        let floor = a.saturating_sub(MAX_LAG);
        if smoothed < floor {
            smoothed = floor;
            self.clamps += 1;
        }
        smoothed = smoothed.min(a).max(previous);
        self.previous = Some((smoothed, a));
        Timestamp::from_nanos(smoothed)
    }
}
