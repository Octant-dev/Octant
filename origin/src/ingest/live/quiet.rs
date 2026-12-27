//! # Silence of a Source
//!
//! Notices that no sample comes, and by when none had.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/quiet.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`QUIET_AFTER`], [`QUIET_EVERY`] | const | from when on, and how often, it is said: 1 s, 500 ms |
//! | `QuietWatch` | struct | told of every round and every sample, says when a silence is to be said |
//!
//! ## Design
//!
//! A silence is said after [`QUIET_AFTER`], every [`QUIET_EVERY`], and at the
//! end. The time it gives is that of the last sample and as much more as has
//! passed since it arrived, so that it is right for a device with a clock of its
//! own.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Timestamp`] |
//! | Used by | `reader.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::Timestamp;
use std::time::Duration;

/// When no sample came for this long the reader says so...
pub const QUIET_AFTER: Duration = Duration::from_secs(1);

/// ...and again each time this has passed, while none comes.
pub const QUIET_EVERY: Duration = Duration::from_millis(500);

/// Watches for the silence of a source.
pub(super) struct QuietWatch {
    /// When the current round read, or waited in vain for something to read.
    round: Timestamp,
    /// The time of the newest sample, and the round it came in.
    newest: Option<(Timestamp, Timestamp)>,
    /// The round it was last said in that no sample came.
    said: Option<Timestamp>,
}

impl QuietWatch {
    /// Returns a watch that has heard nothing yet.
    pub(super) fn new() -> Self {
        Self {
            round: Timestamp::UNIX_EPOCH,
            newest: None,
            said: None,
        }
    }

    /// Begins the round at `now`, by this computer's clock.
    pub(super) fn begin_round(&mut self, now: Timestamp) {
        self.round = now;
    }

    /// Notes a sample of this round with the time `time`.
    pub(super) fn heard(&mut self, time: Timestamp) {
        let newest = self.newest.map_or(time, |(newest, _)| newest.max(time));
        self.newest = Some((newest, self.round));
        self.said = None;
    }

    /// Lets a silence be said this round, however short ago it was last said:
    /// before what listens to it ends.
    pub(super) fn say_again(&mut self) {
        self.said = None;
    }

    /// Returns by when no sample had come, in the time of the samples, when
    /// that is long enough and was not said a moment ago; the caller says it.
    pub(super) fn due(&mut self) -> Option<Timestamp> {
        let (newest, came) = self.newest?;
        let quiet = self.round.duration_since(came);
        let said_lately = self
            .said
            .is_some_and(|said| self.round.duration_since(said) < QUIET_EVERY);
        if quiet < QUIET_AFTER || said_lately {
            return None;
        }
        self.said = Some(self.round);
        Some(newest.saturating_add(quiet))
    }
}
