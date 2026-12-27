//! # Outbox
//!
//! What waits for room in the queue to the consumer, so that the reader never
//! does.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/outbox.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`MAX_BATCH_SAMPLES`], [`MAX_PENDING_SAMPLES`] | const | 4 096 samples a message; 262 144 samples held while the queue is full |
//! | `Outbox` | struct | holds messages, batches of samples and a silence, hands over what fits, and drops the oldest batches past the cap, counted |
//!
//! ## Design
//!
//! After each read the samples decoded go out at once, at most
//! [`MAX_BATCH_SAMPLES`] to a message, grouped per channel, none empty; nothing
//! waits for a timer, so no sample waits longer than the decoding of its own read
//! while the queue has room.
//!
//! When the queue is full, the samples stay here as batches. Every round (after
//! each read, and after each read timeout) they are offered first, oldest first,
//! and a new read's samples are merged into the newest batch until it holds
//! [`MAX_BATCH_SAMPLES`]; so a consumer that falls behind gets fewer, fuller
//! messages, and a burst of one-line datagrams does not cost one message each.
//! Only when more than [`MAX_PENDING_SAMPLES`] are held is the oldest batch
//! dropped and counted, so the memory stays bounded. At the end, whatever is
//! still held after a last try is dropped and counted.
//!
//! The messages that are not samples (the layout, a relabel, a header that is not
//! the device's, the result of a send) are never dropped and go before every
//! sample that waits, in the order they came: none is said of a channel the
//! consumer does not know yet.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `Batch`; [`LiveMessage`] |
//! | Used by | `reader.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::batch::Batch;
use super::{LiveMessage, LiveStats};
use crate::ingest::line_decoder::Decoded;
use crate::Timestamp;
use std::collections::VecDeque;
use std::sync::mpsc::{SyncSender, TrySendError};

/// A message holds at most this many samples.
pub const MAX_BATCH_SAMPLES: usize = 4_096;

/// While the queue is full, the reader holds at most this many samples (64
/// full messages, 4 MiB of times and values); past it the oldest pending batch
/// is dropped and counted.
pub const MAX_PENDING_SAMPLES: usize = 262_144;

/// What waits for room in the queue to the consumer.
pub(super) struct Outbox {
    /// The queue.
    sender: SyncSender<LiveMessage>,
    /// Messages that are never dropped, oldest first; nothing goes past them.
    pub(super) waiting: VecDeque<LiveMessage>,
    /// Batches of samples, oldest first; each holds at most
    /// [`MAX_BATCH_SAMPLES`] samples, none is empty.
    pub(super) batches: VecDeque<Batch>,
    /// Samples in `batches`.
    held: usize,
    /// The most samples `batches` may hold after a round:
    /// [`MAX_PENDING_SAMPLES`], smaller in tests.
    pub(super) cap: usize,
    /// By when no sample had come, if that is still to be said.
    quiet: Option<Timestamp>,
    /// Batches dropped.
    pub(super) dropped_messages: u64,
    /// Samples in them.
    pub(super) dropped_samples: u64,
}

impl Outbox {
    /// Returns an empty outbox in front of the queue `sender`.
    pub(super) fn new(sender: SyncSender<LiveMessage>) -> Self {
        Self {
            sender,
            waiting: VecDeque::new(),
            batches: VecDeque::new(),
            held: 0,
            cap: MAX_PENDING_SAMPLES,
            quiet: None,
            dropped_messages: 0,
            dropped_samples: 0,
        }
    }

    /// Adds a message that is not samples: it is never dropped.
    pub(super) fn push(&mut self, message: LiveMessage) {
        self.waiting.push_back(message);
    }

    /// Adds `sample` to the newest batch, or to a new one when that is full.
    pub(super) fn push_sample(&mut self, sample: &Decoded) {
        match self.batches.back_mut() {
            Some(batch) if batch.samples < MAX_BATCH_SAMPLES => batch.push(sample),
            _ => {
                let mut batch = Batch::default();
                batch.push(sample);
                self.batches.push_back(batch);
            }
        }
        self.held += 1;
    }

    /// Has it said, after the samples, that none had come by `until`; only the
    /// last such time matters.
    pub(super) fn push_quiet(&mut self, until: Timestamp) {
        self.quiet = Some(until);
    }

    /// Hands the queue what it has room for, oldest first, the samples with
    /// the counters `stats`; then drops the oldest batches past the cap.
    pub(super) fn send(&mut self, stats: &LiveStats) {
        self.fill_queue(stats);
        while self.held > self.cap {
            let Some(oldest) = self.batches.pop_front() else {
                break;
            };
            self.drop_samples(oldest.samples);
        }
    }

    /// Hands over the messages, then the batches, then the silence, until the
    /// queue is full; what did not fit stays first in line.
    fn fill_queue(&mut self, stats: &LiveStats) {
        while let Some(message) = self.waiting.pop_front() {
            if let Err(TrySendError::Full(message)) = self.sender.try_send(message) {
                self.waiting.push_front(message);
                return;
            }
        }
        while let Some(Batch { channels, samples }) = self.batches.pop_front() {
            let stats = *stats;
            match self
                .sender
                .try_send(LiveMessage::Samples { channels, stats })
            {
                Ok(()) => self.held -= samples,
                Err(TrySendError::Full(LiveMessage::Samples { channels, .. })) => {
                    self.batches.push_front(Batch { channels, samples });
                    return;
                }
                // The consumer is gone.
                Err(_) => self.drop_samples(samples),
            }
        }
        if let Some(until) = self.quiet.take() {
            if let Err(TrySendError::Full(_)) = self.sender.try_send(LiveMessage::Quiet(until)) {
                self.quiet = Some(until);
            }
        }
    }

    /// Drops the batches the queue never had room for, when the thread ends,
    /// so that the final counters account for every sample decoded.
    pub(super) fn close(&mut self) {
        while let Some(batch) = self.batches.pop_front() {
            self.drop_samples(batch.samples);
        }
    }

    /// Counts a batch of `samples` samples, already taken out, as dropped.
    fn drop_samples(&mut self, samples: usize) {
        self.held -= samples;
        self.dropped_messages += 1;
        self.dropped_samples += samples as u64;
    }
}
