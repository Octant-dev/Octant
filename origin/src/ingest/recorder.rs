//! # Recorder
//!
//! Writes a live source to an Octant recording while it is viewed. The
//! recorder owns a thread that opens the file, writes the `Source` frame and
//! then what the reader thread hands it through a bounded tap
//! ([`RecordTap`]), flushes at least once a second, and on stop writes `End`
//! and makes the file durable. A disk stall must never block a device read, a
//! frame, or the reader's queue to the interface, so the reader only
//! `try_send`s to the tap and counts what does not fit; the recorder then
//! writes a `Loss` frame, so a recording never loses data silently. The count
//! of what was lost is an atomic shared with the recorder, not a message, so
//! that the note of a loss cannot be lost to the full queue that caused it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recorder.rs` | Core | Arturo de los Rios | 2026-11-28 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Recorder`] | struct | [`Recorder::start`] a file, [`Recorder::start_file`] a file already open, or [`Recorder::start_writer`] any sink, each with the [`RunInfo`] its `Run` frame holds; [`Recorder::mark`] an event; [`Recorder::progress`], [`Recorder::is_finished`]; [`Recorder::ask_to_stop`] returns at once, [`Recorder::stop`] waits; dropping stops and joins |
//! | [`RecordTap`], [`RecordMessage`] | struct, enum | the reader's end of the tap, and what crosses it |
//! | [`RecorderProgress`], [`RecorderReport`] | struct | what the recorder has written so far, and how it ended |
//! | [`Durable`] | trait | a sink that can make what it holds durable at the end (`sync_all` for a file) |
//! | `tap`, `writing` | modules | what the reader hands over and how; the thread that writes it |
//! | [`RECORD_QUEUE`], [`FLUSH_INTERVAL`] | const | 1 024 messages in the tap; a flush at least every second |
//!
//! ## Design
//!
//! ```mermaid
//! flowchart LR
//!     reader["reader thread"] -- "try_send, never waits" --> tap["RecordTap (1 024 messages)"]
//!     tap --> recorder["recorder thread"] --> writer["RecordingWriter"] --> file[("file")]
//!     reader -. "full: counts the samples (atomic)" .-> loss["Loss frame"]
//!     loss --> recorder
//! ```
//!
//! - The recorder keeps a tap of its own, so the queue does not disconnect when
//!   a reader thread ends: the recording follows its source across reconnects,
//!   and each new reader is handed the same tap ([`Recorder::tap`]).
//! - A reader learns of a stop at its next round, and only then hands over its
//!   last samples and its counters. So the recorder, asked to stop, lets go of
//!   its own tap and ends once the reader has let go of the other: it has
//!   everything by then. It waits for that no longer than [`LAST_ROUND`].
//! - A message that the writer refuses, a write that fails, or a layout that
//!   is not the recording's (a reconnect that found other channels) ends the
//!   recorder with the error, which [`RecorderReport`] holds; the file stays
//!   readable as far as it goes.
//! - A second layout with the same channels is not written again; if its
//!   labels differ it is written as a relabel.
//! - A mark ([`Recorder::mark`]) is an `Event` frame sent down the queue the
//!   recorder already holds: it never waits, and a mark that finds the queue
//!   full is counted in [`RecorderReport::marks_lost`] and refused (`false`).
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::recording`], [`super::live`] (the messages' types); `std::thread`, `std::sync` |
//! | Used by | [`super::live`] (the reader sends to the tap) and the app's recording control |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod tap;
#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::float_cmp,
    reason = "test data is small and compared exactly"
)]
mod tests;
mod writing;

pub use tap::{RecordMessage, RecordTap};

use super::recording::SourceInfo;
use crate::run::{Event, RunInfo};
use crate::Timestamp;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::sync_channel;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use writing::record;

/// The tap holds this many messages; the reader never waits for room in it.
pub const RECORD_QUEUE: usize = 1_024;

/// The file is flushed at least this often while anything was written, so a
/// crash loses at most about this much.
pub const FLUSH_INTERVAL: Duration = Duration::from_secs(1);

/// A recorder that was asked to stop waits this long at most for the reader to
/// let go of its tap: several of a reader's rounds.
pub(crate) const LAST_ROUND: Duration = Duration::from_secs(1);

/// A channel's samples are held until it has this many, then written as one
/// `Samples` frame (and at each flush, before any other frame, and at stop),
/// so a frame of a board's one-line messages is not 17 bytes around 16.
pub const RECORD_BATCH: usize = 4_096;

/// The buffer in front of the file.
const FILE_BUFFER: usize = 64 * 1024;

/// A sink that can make what it holds durable when a recording ends.
pub trait Durable: Write {
    /// Flushes and makes the content durable (`sync_all` for a file).
    ///
    /// # Errors
    ///
    /// Returns the sink's error.
    fn make_durable(&mut self) -> io::Result<()> {
        self.flush()
    }
}

impl Durable for BufWriter<File> {
    fn make_durable(&mut self) -> io::Result<()> {
        self.flush()?;
        self.get_ref().sync_all()
    }
}

impl Durable for Vec<u8> {}

/// What a recorder has written so far; read from any thread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecorderProgress {
    /// Bytes written to the sink, header included.
    pub bytes: u64,
    /// Samples written.
    pub samples: u64,
    /// Samples noted as lost in `Loss` frames.
    pub lost: u64,
}

/// How a recorder ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecorderReport {
    /// `Ok` for a clean stop (`End` written and the file made durable), else
    /// what went wrong.
    pub result: Result<(), String>,
    /// What was written.
    pub progress: RecorderProgress,
    /// Marks that were not recorded: the queue was full, or the recorder had
    /// ended, or the event broke the rules of an event.
    pub marks_lost: u64,
}

/// What the recorder thread shares with the reader and with its owner.
#[derive(Debug, Default)]
struct Shared {
    /// Set to ask the thread to finish the file and end.
    stop: AtomicBool,
    /// Samples the reader had no room for since the thread last looked.
    unnoted: AtomicU64,
    /// Bytes written.
    bytes: AtomicU64,
    /// Samples written.
    samples: AtomicU64,
    /// Samples noted lost.
    lost: AtomicU64,
    /// Marks that were not recorded.
    marks_lost: AtomicU64,
}

/// A running recorder: its thread and what it shares with it.
#[derive(Debug)]
pub struct Recorder {
    /// The thread; `None` once joined.
    thread: Option<JoinHandle<RecorderReport>>,
    /// What the thread has written, and whether it is to end.
    shared: Arc<Shared>,
    /// Keeps the queue connected while no reader holds a tap, and is the way a
    /// mark gets in; `None` once asked to stop.
    tap: Option<RecordTap>,
}

impl Recorder {
    /// Starts recording to the file at `path`, which the recorder thread
    /// creates (a failure to is the report's error), and returns the
    /// recorder and the tap to hand to a reader.
    #[must_use]
    pub fn start(path: &Path, source: SourceInfo, run: RunInfo) -> (Self, RecordTap) {
        let path: PathBuf = path.to_path_buf();
        Self::start_writer(
            move || File::create(&path).map(|file| BufWriter::with_capacity(FILE_BUFFER, file)),
            source,
            run,
        )
    }

    /// Starts recording to `file`, already opened by the caller (so that the
    /// caller chose a name that replaces nothing).
    #[must_use]
    pub fn start_file(file: File, source: SourceInfo, run: RunInfo) -> (Self, RecordTap) {
        Self::start_writer(
            move || Ok(BufWriter::with_capacity(FILE_BUFFER, file)),
            source,
            run,
        )
    }

    /// Starts recording to the sink `open` makes on the recorder thread.
    #[must_use]
    pub fn start_writer<W: Durable + Send + 'static>(
        open: impl FnOnce() -> io::Result<W> + Send + 'static,
        source: SourceInfo,
        run: RunInfo,
    ) -> (Self, RecordTap) {
        Self::start_sized(open, source, run, RECORD_QUEUE)
    }

    /// [`start_writer`](Self::start_writer) with a tap of `capacity`
    /// messages: a test makes it small to fill it.
    pub(crate) fn start_sized<W: Durable + Send + 'static>(
        open: impl FnOnce() -> io::Result<W> + Send + 'static,
        source: SourceInfo,
        run: RunInfo,
        capacity: usize,
    ) -> (Self, RecordTap) {
        let (sender, receiver) = sync_channel(capacity);
        let shared = Arc::new(Shared::default());
        let thread = {
            let shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name("octant-recorder".to_owned())
                .spawn(move || record(open, &source, &run, &receiver, &shared))
                .ok()
        };
        let tap = RecordTap {
            sender,
            shared: Arc::clone(&shared),
        };
        let recorder = Self {
            thread,
            shared,
            tap: Some(tap.clone()),
        };
        (recorder, tap)
    }

    /// Returns the tap for another reader, which continues the source; `None`
    /// once asked to stop.
    #[must_use]
    pub fn tap(&self) -> Option<RecordTap> {
        self.tap.clone()
    }

    /// Marks the run's timeline with `event`: it is written as an `Event`
    /// frame, in order with the samples taken before it. Never waits. Returns
    /// `false`, and counts the mark in [`RecorderReport::marks_lost`], when the
    /// queue is full, the recorder has ended or was asked to, or the event
    /// breaks the rules of an event ([`Event::validate`]).
    #[must_use]
    pub fn mark(&self, event: Event) -> bool {
        let sent = event.validate().is_ok()
            && self
                .tap
                .as_ref()
                .is_some_and(|tap| tap.try_send(RecordMessage::Event(event)).is_ok());
        if !sent {
            self.shared.marks_lost.fetch_add(1, Ordering::Relaxed);
        }
        sent
    }

    /// Returns what has been written so far.
    #[must_use]
    pub fn progress(&self) -> RecorderProgress {
        self.shared.progress()
    }

    /// Returns whether the thread has ended: stopped, or failed.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Asks for the file to be finished (everything the reader hands over
    /// until it lets go of its tap, then `End`) and returns at once: once
    /// [`is_finished`](Self::is_finished), [`stop`](Self::stop) reports
    /// without waiting for the disk.
    pub fn ask_to_stop(&mut self) {
        self.tap = None;
        self.shared.stop.store(true, Ordering::Relaxed);
    }

    /// Finishes the file as [`ask_to_stop`](Self::ask_to_stop) says, waits for
    /// the thread and reports.
    #[must_use]
    pub fn stop(mut self) -> RecorderReport {
        self.finish()
    }

    /// Stops and joins, once.
    fn finish(&mut self) -> RecorderReport {
        self.ask_to_stop();
        match self.thread.take() {
            Some(thread) => thread.join().unwrap_or_else(|_| {
                self.shared
                    .report(Err("the recorder thread panicked".to_owned()))
            }),
            None => self
                .shared
                .report(Err("the recorder thread did not start".to_owned())),
        }
    }
}

impl Drop for Recorder {
    /// Finishes the file: a recording ends cleanly even when the app closes.
    fn drop(&mut self) {
        if self.thread.is_some() {
            let _ = self.finish();
        }
    }
}

impl Shared {
    /// Builds the report of an ended recorder.
    fn report(&self, result: Result<(), String>) -> RecorderReport {
        RecorderReport {
            result,
            progress: self.progress(),
            marks_lost: self.marks_lost.load(Ordering::Relaxed),
        }
    }

    /// Reads the counters.
    fn progress(&self) -> RecorderProgress {
        RecorderProgress {
            bytes: self.bytes.load(Ordering::Relaxed),
            samples: self.samples.load(Ordering::Relaxed),
            lost: self.lost.load(Ordering::Relaxed),
        }
    }
}

/// Returns the wall time now.
#[must_use]
pub fn wall_now() -> Timestamp {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_nanos()).unwrap_or(i64::MAX)
        });
    Timestamp::from_nanos(nanos)
}
