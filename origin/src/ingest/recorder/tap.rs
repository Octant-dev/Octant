//! # The Tap of a Recorder
//!
//! What the reader thread hands the recorder, and the end of the queue it hands
//! it through.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recorder/tap.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`RecordMessage`] | enum | what crosses the tap |
//! | [`RecordTap`] | struct | sends without ever waiting, and notes what did not fit |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Shared`], the messages of [`crate::ingest::live`]; `std::sync::mpsc` |
//! | Used by | the live reader (`live/tap.rs`), [`super::Recorder`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::Shared;
use crate::ingest::decoded::ChannelNames;
use crate::ingest::live::{ChannelSamples, Layout, LiveStats};
use crate::run::Event;
use crate::Timestamp;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{SyncSender, TrySendError};
use std::sync::Arc;

/// What the reader hands the recorder.
#[derive(Clone, Debug, PartialEq)]
pub enum RecordMessage {
    /// A reader started (or restarted) on the source's transport, at this
    /// wall time.
    Connection(Timestamp),
    /// The channels, as the decoder learned them.
    Layout(Layout),
    /// A late header named channels that were named from data.
    Relabel(ChannelNames),
    /// Decoded samples, per channel, in ascending time.
    Samples(Vec<ChannelSamples>),
    /// No sample had come by this time, in the time of the samples.
    Quiet(Timestamp),
    /// The reader's counters so far.
    Counters(LiveStats),
    /// A mark on the run's timeline.
    Event(Event),
}

/// The reader's end of a recorder: cheap to clone, and non-blocking.
#[derive(Clone, Debug)]
pub struct RecordTap {
    /// Into the recorder thread's queue.
    pub(super) sender: SyncSender<RecordMessage>,
    /// Where a loss is noted: a counter and not a message, so that the note
    /// cannot itself be lost to a full queue.
    pub(super) shared: Arc<Shared>,
}

impl RecordTap {
    /// Notes that `samples` could not be handed over, for want of room.
    pub(crate) fn note_lost(&self, samples: u64) {
        self.shared.unnoted.fetch_add(samples, Ordering::Relaxed);
    }

    /// Hands `message` over if there is room: never waits. A message that
    /// does not fit comes back in the error.
    #[allow(
        clippy::result_large_err,
        reason = "the message must come back when it does not fit"
    )]
    pub(crate) fn try_send(
        &self,
        message: RecordMessage,
    ) -> Result<(), TrySendError<RecordMessage>> {
        self.sender.try_send(message)
    }
}
