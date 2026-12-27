//! # Clocks
//!
//! What the times of a live source are made with: the host clock, which stamps
//! the arrival of data, and beside it what makes better times of the arrivals
//! and of the times a device sends.
//!
//! The host clock reads the wall clock once, when it is made, and pairs it with
//! a monotonic [`Instant`]; every later stamp is that wall time plus the time
//! elapsed on the monotonic clock. So the stamps never decrease, even if the
//! system's wall clock is stepped back by a time service or the user, and a
//! decoder never reads a clock: the caller passes the [`Instant`] in.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/clock.rs` | Core | Arturo de los Rios | 2026-11-21 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`HostClock`] | struct | anchors a wall time to an instant; [`HostClock::stamp`] turns an instant into a [`Timestamp`] |
//! | [`HostClock::new`], [`HostClock::anchored`] | fn | anchored now, or at a given wall time and instant (for tests) |
//! | [`ArrivalSpread`], [`SPREAD_ESTIMATES`], [`SPREAD_PAUSE_INTERVALS`], [`SPREAD_RELEARN`] | struct, const | gives each line of one read its own time, at the interval learned from the reads (host time only) |
//! | `DeviceTime`, [`RESTART_BACKSTEP`], [`JUMP_CONFIRM`] | struct, const | maps the times a device sends onto the host clock, through its restarts and corrupted times |
//! | `spread`, `timeline`, `device_time`, `diagnostics` | modules | a file for each of these |
//! | [`ClockDiagnostics`], [`ClockReport`], [`DRIFT_WINDOW`], [`DRIFT_WINDOWS`], [`DRIFT_MIN_WINDOWS`], [`DRIFT_WARNING_PPM`], [`FORWARD_RESTARTS_WARNING`] | struct, const | how far a clock drifts from the arrivals (the slope of the smallest offset of each 10 s window over 10 minutes) and the jitter of the arrivals (the 99th percentile above that smallest), in fixed memory; the restarts by a forward jump, of which 3 in a window say the time unit is wrong; diagnostics only |
//! | [`HostTimeline`], [`SMOOTHING_GAIN_DIVISOR`], [`MAX_LAG`], [`INTERVAL_WINDOW`] | struct, const | smooths those times to the lower envelope of the arrivals: predicted one interval (the average step of the last 128 lines) after the line before, pulled to an early arrival at once and to a late one by a 512th, never after its arrival nor more than 100 ms before it, never before the line before (host time only) |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Timestamp`]; `std::time` |
//! | Used by | the reader threads, which stamp each read and spread its lines (host time), and [`crate::ingest::LineDecoder`] callers |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod device_time;
mod diagnostics;
mod spread;
#[cfg(test)]
mod tests;
mod timeline;

pub(super) use device_time::DeviceTime;
pub use device_time::{JUMP_CONFIRM, RESTART_BACKSTEP};
pub use diagnostics::{
    ClockDiagnostics, ClockReport, DRIFT_MIN_WINDOWS, DRIFT_WARNING_PPM, DRIFT_WINDOW,
    DRIFT_WINDOWS, FORWARD_RESTARTS_WARNING,
};
pub use spread::{ArrivalSpread, SPREAD_ESTIMATES, SPREAD_PAUSE_INTERVALS, SPREAD_RELEARN};
pub use timeline::{HostTimeline, INTERVAL_WINDOW, MAX_LAG, SMOOTHING_GAIN_DIVISOR};

use crate::Timestamp;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// A wall time paired with the instant it was read at; see the
/// [module documentation](self).
///
/// # Examples
///
/// ```
/// use octant_origin::ingest::HostClock;
/// use std::time::{Duration, Instant, SystemTime};
///
/// let now = Instant::now();
/// let clock = HostClock::anchored(SystemTime::UNIX_EPOCH + Duration::from_secs(10), now);
/// assert_eq!(clock.stamp(now + Duration::from_secs(2)).as_nanos(), 12_000_000_000);
/// ```
#[derive(Clone, Copy, Debug)]
pub struct HostClock {
    /// The wall time at the anchor.
    wall: Timestamp,
    /// The monotonic instant at the anchor.
    anchor: Instant,
}

impl HostClock {
    /// Anchors the clock at the current wall time and instant.
    #[must_use]
    pub fn new() -> Self {
        Self::anchored(SystemTime::now(), Instant::now())
    }

    /// Anchors the clock at `wall`, which was the wall time at `anchor`.
    #[must_use]
    pub fn anchored(wall: SystemTime, anchor: Instant) -> Self {
        let wall = match wall.duration_since(UNIX_EPOCH) {
            Ok(after) => Timestamp::UNIX_EPOCH + after,
            Err(before) => Timestamp::UNIX_EPOCH - before.duration(),
        };
        Self { wall, anchor }
    }

    /// Returns the timestamp of `at`: the anchor's wall time plus the time
    /// elapsed since the anchor. An instant before the anchor gives the
    /// anchor's wall time. Never decreases as `at` increases.
    #[must_use]
    pub fn stamp(&self, at: Instant) -> Timestamp {
        self.wall + at.saturating_duration_since(self.anchor)
    }
}

impl Default for HostClock {
    /// A clock anchored now.
    fn default() -> Self {
        Self::new()
    }
}
