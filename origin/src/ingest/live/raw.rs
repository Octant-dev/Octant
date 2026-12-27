//! # Raw Feed
//!
//! The lines a reader cuts, as they came, for a terminal: best effort, and
//! nothing while no terminal is open.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/raw.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`RawFeed::open`] | fn | makes a feed: the end for the reader and the end for the terminal |
//! | [`RawFeed`], [`RawLines`] | struct | the two ends; a line that finds no room is counted and dropped |
//! | [`RawLine`], [`RAW_QUEUE`] | struct, const | a line with its arrival and whether the decoder refused it; 4 096 of them wait at most |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std::sync::mpsc` |
//! | Used by | [`super::Control::Raw`]; the reader; the app's terminal |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::Timestamp;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::Arc;

/// The raw feed's queue holds this many lines.
pub const RAW_QUEUE: usize = 4_096;

/// One line as the framer cut it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawLine {
    /// When it arrived (as the decoder was given it).
    pub time: Timestamp,
    /// Its bytes, without the line end.
    pub bytes: Vec<u8>,
    /// Whether the decoder refused it as a bad line.
    pub refused: bool,
}

/// The reader's end of a raw feed: cheap to clone, and non-blocking.
#[derive(Clone, Debug)]
pub struct RawFeed {
    /// Into the terminal's queue.
    sender: SyncSender<RawLine>,
    /// Lines that did not fit.
    dropped: Arc<AtomicU64>,
}

/// The terminal's end of a raw feed.
#[derive(Debug)]
pub struct RawLines {
    /// The lines.
    receiver: Receiver<RawLine>,
    /// Lines that did not fit, shared with the feed.
    dropped: Arc<AtomicU64>,
}

impl RawFeed {
    /// Makes a feed of [`RAW_QUEUE`] lines: the end for the reader and the end
    /// for the terminal.
    #[must_use]
    pub fn open() -> (Self, RawLines) {
        Self::open_sized(RAW_QUEUE)
    }

    /// [`open`](Self::open) with a queue of `capacity` lines.
    pub(super) fn open_sized(capacity: usize) -> (Self, RawLines) {
        let (sender, receiver) = sync_channel(capacity);
        let dropped = Arc::new(AtomicU64::new(0));
        (
            Self {
                sender,
                dropped: Arc::clone(&dropped),
            },
            RawLines { receiver, dropped },
        )
    }

    /// Hands `line` over if there is room, or counts it as dropped: never
    /// waits. Returns whether there is still a terminal at the other end.
    pub(super) fn offer(&self, line: RawLine) -> bool {
        match self.sender.try_send(line) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => {
                self.dropped.fetch_add(1, Ordering::Relaxed);
                true
            }
            Err(TrySendError::Disconnected(_)) => false,
        }
    }
}

impl RawLines {
    /// Takes at most `budget` of the lines that are waiting, without
    /// blocking.
    #[must_use]
    pub fn take(&self, budget: usize) -> Vec<RawLine> {
        self.receiver.try_iter().take(budget).collect()
    }

    /// Returns how many lines did not fit since the feed opened.
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}
