//! # Tap Feed
//!
//! What a reader hands a recorder, or keeps for one that may come.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/tap.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `TapFeed` | struct | holds the messages and samples of a recording, hands over what fits, and counts and notes what does not |
//!
//! ## Design
//!
//! A recorder gets every sample that passes the order check in the round it was
//! decoded, before the samples go to the queue of the consumer or any is dropped,
//! so a recording holds what that queue may have lost. The reader never waits for
//! room in the tap: what does not fit is counted in [`LiveStats::record_lost`]
//! and noted to the recorder in an atomic it writes as a `Loss` frame (see
//! [`crate::ingest::recorder`]). The tap also gets the connection, the layout, a
//! relabel, a silence, and the counters about once a second.
//!
//! A reader with [`LiveConfig::hold_for_tap`](super::LiveConfig::hold_for_tap)
//! keeps all of that from its start instead, at most [`MAX_PENDING_SAMPLES`]
//! samples (the oldest past that are counted lost), until a recorder comes and
//! gets it, first, or none will and it is dropped. The app uses it for a
//! connection that may continue a recorded source, which cannot be given the tap
//! until its layout is checked.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `Batch`; [`RecordTap`], [`RecordMessage`], [`FLUSH_INTERVAL`] |
//! | Used by | `reader.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::batch::Batch;
use super::{Layout, LiveStats, MAX_PENDING_SAMPLES};
use crate::ingest::line_decoder::Decoded;
use crate::ingest::recorder::{wall_now, RecordMessage, RecordTap, FLUSH_INTERVAL};
use crate::Timestamp;
use std::collections::VecDeque;
use std::sync::mpsc::TrySendError;
use std::time::Instant;

/// Who gets what a recording is made of.
enum Target {
    /// No one: nothing is kept.
    Nobody,
    /// A recorder that may come: it is kept from the reader's start.
    Later,
    /// This recorder.
    Recorder(RecordTap),
}

/// What the reader hands a recorder.
pub(super) struct TapFeed {
    /// Who gets it.
    target: Target,
    /// Messages still to be handed over, oldest first: the connection, the
    /// layout, a relabel, a silence; and, while there is no recorder yet, the
    /// samples of each round.
    pub(super) waiting: VecDeque<RecordMessage>,
    /// The samples of the current round.
    round: Batch,
    /// Whether the target has been given the layout.
    layout_given: bool,
    /// Samples in `waiting`, while there is no recorder yet.
    held: usize,
    /// The most samples `waiting` may hold: [`MAX_PENDING_SAMPLES`], smaller
    /// in tests.
    pub(super) cap: usize,
    /// Samples dropped from `waiting` for the cap, to be noted to the recorder
    /// that takes the rest.
    held_lost: u64,
    /// Samples a recorder had no room for, total.
    lost: u64,
    /// When the counters were last handed over; `None` when they are due now.
    counters_at: Option<Instant>,
}

impl TapFeed {
    /// Returns a feed with no recorder, which keeps everything for one that
    /// may come when `hold` is set.
    pub(super) fn new(hold: bool) -> Self {
        let mut feed = Self {
            target: Target::Nobody,
            waiting: VecDeque::new(),
            round: Batch::default(),
            layout_given: false,
            held: 0,
            cap: MAX_PENDING_SAMPLES,
            held_lost: 0,
            lost: 0,
            counters_at: None,
        };
        if hold {
            feed.target = Target::Later;
            feed.connected();
        }
        feed
    }

    /// Returns whether anything is kept or handed over.
    pub(super) fn is_on(&self) -> bool {
        !matches!(self.target, Target::Nobody)
    }

    /// Returns how many samples a recorder had no room for.
    pub(super) fn lost(&self) -> u64 {
        self.lost
    }

    /// Notes that a connection begins now.
    fn connected(&mut self) {
        let now = RecordMessage::Connection(wall_now());
        self.waiting.push_back(now);
    }

    /// Starts handing over to `tap`: what was held, from the connection's
    /// start, or a new connection.
    pub(super) fn attach(&mut self, tap: RecordTap) {
        if matches!(self.target, Target::Later) {
            if self.held_lost > 0 {
                self.lost += self.held_lost;
                tap.note_lost(self.held_lost);
            }
            (self.held, self.held_lost) = (0, 0);
        } else {
            self.detach();
            self.connected();
        }
        self.target = Target::Recorder(tap);
        self.counters_at = Some(Instant::now());
    }

    /// Stops handing over; what has not been handed over yet is forgotten.
    pub(super) fn detach(&mut self) {
        self.target = Target::Nobody;
        self.waiting.clear();
        self.round = Batch::default();
        self.layout_given = false;
        (self.held, self.held_lost) = (0, 0);
    }

    /// Stops holding for a recorder that will not come; one that has come
    /// stays.
    pub(super) fn release(&mut self) {
        if matches!(self.target, Target::Later) {
            self.detach();
        }
    }

    /// Returns whether the target still has to be given the layout.
    pub(super) fn wants_layout(&self) -> bool {
        self.is_on() && !self.layout_given
    }

    /// Adds the layout.
    pub(super) fn push_layout(&mut self, layout: Layout) {
        self.layout_given = true;
        self.waiting.push_back(RecordMessage::Layout(layout));
    }

    /// Adds `message`, when there is a target for it.
    pub(super) fn push(&mut self, message: impl FnOnce() -> RecordMessage) {
        if self.is_on() {
            self.waiting.push_back(message());
        }
    }

    /// Adds that no sample had come by `until`. Of several in a row that wait
    /// only the last matters.
    pub(super) fn push_quiet(&mut self, until: Timestamp) {
        if matches!(self.waiting.back(), Some(RecordMessage::Quiet(_))) {
            self.waiting.pop_back();
        }
        self.push(|| RecordMessage::Quiet(until));
    }

    /// Adds `sample` to this round's.
    pub(super) fn push_sample(&mut self, sample: &Decoded) {
        if self.is_on() {
            self.round.push(sample);
        }
    }

    /// Hands the recorder the waiting messages, then this round's samples,
    /// without ever waiting for room. Samples that do not fit are counted, and
    /// noted to the recorder in its atomic, which a full queue cannot refuse,
    /// so a recording says what it lacks. A recorder that is gone is let go of.
    pub(super) fn send(&mut self) {
        let round = std::mem::take(&mut self.round);
        let Target::Recorder(tap) = &self.target else {
            self.hold(round);
            return;
        };
        let mut full = false;
        while let Some(message) = self.waiting.pop_front() {
            match tap.try_send(message) {
                Ok(()) => {}
                Err(TrySendError::Full(message)) => {
                    self.waiting.push_front(message);
                    full = true;
                    break;
                }
                Err(TrySendError::Disconnected(_)) => return self.detach(),
            }
        }
        if round.samples == 0 {
            return;
        }
        let samples = round.samples as u64;
        if !full {
            match tap.try_send(RecordMessage::Samples(round.channels)) {
                Ok(()) => return,
                Err(TrySendError::Full(_)) => {}
                Err(TrySendError::Disconnected(_)) => return self.detach(),
            }
        }
        self.lost += samples;
        tap.note_lost(samples);
    }

    /// Keeps the samples of `round` for a recorder that may come, after the
    /// messages already held, and drops the oldest past the cap.
    fn hold(&mut self, round: Batch) {
        if round.samples > 0 {
            self.held += round.samples;
            self.waiting
                .push_back(RecordMessage::Samples(round.channels));
        }
        while self.held > self.cap {
            let samples = |message: &RecordMessage| matches!(message, RecordMessage::Samples(_));
            let oldest = self.waiting.iter().position(samples);
            let Some(RecordMessage::Samples(channels)) =
                oldest.and_then(|at| self.waiting.remove(at))
            else {
                break;
            };
            let count: usize = channels.iter().map(|group| group.times.len()).sum();
            self.held -= count;
            self.held_lost += count as u64;
        }
    }

    /// Makes the counters due now, before the recorder is let go of.
    pub(super) fn want_counters(&mut self) {
        self.counters_at = None;
    }

    /// Returns whether a recorder should be handed the counters: about once a
    /// second.
    pub(super) fn counters_due(&self) -> bool {
        matches!(self.target, Target::Recorder(_))
            && self
                .counters_at
                .is_none_or(|at| at.elapsed() >= FLUSH_INTERVAL)
    }

    /// Hands over the counters; they stay due when there is no room.
    pub(super) fn send_counters(&mut self, stats: &LiveStats) {
        let Target::Recorder(tap) = &self.target else {
            return;
        };
        match tap.try_send(RecordMessage::Counters(*stats)) {
            Ok(()) => self.counters_at = Some(Instant::now()),
            Err(TrySendError::Full(_)) => {}
            Err(TrySendError::Disconnected(_)) => self.detach(),
        }
    }
}
