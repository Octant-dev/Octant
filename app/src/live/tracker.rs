//! # Link Tracker
//!
//! Measures one link from what arrived on it: whether it is connecting,
//! receiving or stale, and its rate. It reads no clock: the time is an
//! argument, so a test controls it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/live/tracker.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Tracker`] | struct | when samples last arrived, how many in the last second, and how far apart they are |
//! | [`STALE_AFTER`], [`STALE_CAP`] | const | a link is stale after 2 s without samples, or 5 times the median interval when longer, never more than 10 s |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ChannelSamples`]; [`LinkHealth`] |
//! | Used by | [`super::Live`], `link` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::{LinkHealth, LinkState};
use octant_origin::ingest::ChannelSamples;
use octant_origin::Timestamp;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// A link is stale after this long without samples...
pub(super) const STALE_AFTER: Duration = Duration::from_secs(2);

/// ...or after this many times the median interval between its samples, when
/// that is longer...
const STALE_INTERVALS: u32 = 5;

/// ...but never after more than this.
pub(super) const STALE_CAP: Duration = Duration::from_secs(10);

/// The rate is the samples of this much time.
const RATE_WINDOW: Duration = Duration::from_secs(1);

/// How many intervals the median is taken over.
const INTERVALS_KEPT: usize = 64;

/// Measures one link from what arrived: when, how many, and how far apart.
/// Time is an argument (an [`Instant`] from the caller), so a test controls
/// it; a clock that goes backwards counts as no time passing.
#[derive(Debug, Default)]
pub(super) struct Tracker {
    /// When samples last arrived.
    last: Option<Instant>,
    /// When the samples of the last second arrived, and how many lines each
    /// batch held.
    recent: VecDeque<(Instant, u64)>,
    /// The time of the newest sample seen.
    newest: Option<Timestamp>,
    /// The latest gaps between samples, in nanoseconds, none zero or
    /// negative.
    intervals: VecDeque<i64>,
}

impl Tracker {
    /// Notes that `batches` arrived at `now`. A batch with no samples is
    /// not an arrival.
    pub(super) fn on_samples(&mut self, now: Instant, batches: &[ChannelSamples]) {
        let lines = batches
            .iter()
            .map(|batch| batch.times.len().min(batch.values.len()))
            .max()
            .unwrap_or(0);
        if lines == 0 {
            return;
        }
        self.last = Some(now);
        self.recent.push_back((now, lines as u64));
        let Some(batch) = batches.iter().find(|batch| !batch.times.is_empty()) else {
            return;
        };
        let mut previous = self.newest;
        for &time in &batch.times {
            if let Some(before) = previous {
                let gap = time.as_nanos().saturating_sub(before.as_nanos());
                if gap > 0 {
                    self.intervals.push_back(gap);
                }
            }
            previous = Some(time);
        }
        self.newest = previous;
        while self.intervals.len() > INTERVALS_KEPT {
            self.intervals.pop_front();
        }
    }

    /// Returns the median gap between samples, if two have been seen apart.
    fn median(&self) -> Option<i64> {
        let mut gaps: Vec<i64> = self.intervals.iter().copied().collect();
        gaps.sort_unstable();
        gaps.get(gaps.len() / 2).copied()
    }

    /// Returns how long without samples makes the link stale.
    fn stale_after(&self) -> Duration {
        self.median()
            .map_or(STALE_AFTER, |gap| {
                let gap = Duration::from_nanos(gap.unsigned_abs());
                STALE_AFTER.max(gap.saturating_mul(STALE_INTERVALS))
            })
            .min(STALE_CAP)
    }

    /// Returns whether samples arrived in the last second.
    pub(super) fn receiving(&self, now: Instant) -> bool {
        self.last
            .is_some_and(|last| now.saturating_duration_since(last) <= RATE_WINDOW)
    }

    /// Returns the link's state and estimated rate at `now`.
    pub(super) fn health(&mut self, now: Instant) -> LinkHealth {
        self.recent
            .retain(|(at, _)| now.saturating_duration_since(*at) <= RATE_WINDOW);
        let lines: u64 = self.recent.iter().map(|(_, lines)| lines).sum();
        let rate = lines as f64 / RATE_WINDOW.as_secs_f64();
        let state = match self.last {
            None => LinkState::Connecting,
            Some(last) if now.saturating_duration_since(last) > self.stale_after() => {
                LinkState::Stale
            }
            Some(_) => LinkState::Receiving,
        };
        LinkHealth { state, rate }
    }
}

#[cfg(test)]
mod tests;
