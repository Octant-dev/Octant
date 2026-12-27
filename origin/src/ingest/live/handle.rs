//! # Handle of a Live Source
//!
//! Starts a reader thread, and is the only hold on it: its queue, its requests,
//! its stop and its report.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/handle.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`LiveSource::spawn`] | fn | starts a reader thread and returns a [`LiveHandle`] at once |
//! | [`LiveHandle`] | struct | [`receiver`](LiveHandle::receiver), [`control`](LiveHandle::control), [`stop`](LiveHandle::stop), [`is_finished`](LiveHandle::is_finished), [`join`](LiveHandle::join); dropping stops and joins |
//! | [`Control`], [`ControlFull`] | enum, struct | a request to the running thread, taken at the top of its next round; that it could not be delivered |
//! | [`QUEUE_CAPACITY`], [`CONTROL_QUEUE`] | const | 256 messages to the consumer; 16 requests to the thread |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `read_source` (what the thread runs); `std::thread`, `std::sync` |
//! | Used by | the app (one handle per live connection) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::reader::read_source;
use super::{LiveConfig, LiveEnd, LiveMessage, LiveReport, RawFeed};
use crate::ingest::recorder::RecordTap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::Arc;
use std::thread::JoinHandle;

/// The queue to the consumer holds this many messages.
pub const QUEUE_CAPACITY: usize = 256;

/// The control queue holds this many requests.
pub const CONTROL_QUEUE: usize = 16;

/// A request to a running reader thread, handled at the top of its next
/// round: within [`READ_TIMEOUT`](crate::ingest::source::READ_TIMEOUT).
#[derive(Clone, Debug)]
pub enum Control {
    /// Start sending every decoded sample to this recorder (first its
    /// connection, and the layout if it is known), instead of the tap it had.
    Record(RecordTap),
    /// Stop sending to the recorder, after a last counters message.
    StopRecording,
    /// End holding ([`LiveConfig::hold_for_tap`]) and drop what was held: the
    /// connection does not continue a recorded source.
    Release,
    /// Open (`Some`) or close (`None`) a best-effort feed of the lines the
    /// framer cuts, with their arrival, for a terminal: a line that does not
    /// fit is counted and dropped, and nothing is sent while it is closed.
    Raw(Option<RawFeed>),
    /// Write these bytes to the transport between reads; the result comes
    /// back as a [`LiveMessage::Sent`].
    Send(Vec<u8>),
}

/// A [`Control`] could not be delivered: the queue is full, or the thread has
/// ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlFull;

/// Starts reader threads.
#[derive(Clone, Copy, Debug)]
pub struct LiveSource;

impl LiveSource {
    /// Starts a reader thread for `config` and returns at once; the source is
    /// opened on the thread, and a failure to open ends it with
    /// [`LiveEnd::Failed`].
    ///
    /// # Examples
    ///
    /// ```
    /// use octant_origin::ingest::simulator::SimulatorConfig;
    /// use octant_origin::ingest::{LiveConfig, LiveEnd, LiveMessage, LiveSource, Transport};
    ///
    /// let config = LiveConfig::new(Transport::Simulator(SimulatorConfig {
    ///     rate_hz: 20_000,
    ///     line_limit: Some(100),
    ///     ..SimulatorConfig::default()
    /// }));
    /// let handle = LiveSource::spawn(config);
    /// let mut samples = 0;
    /// while let Ok(message) = handle.receiver().recv() {
    ///     if let LiveMessage::Samples { channels, .. } = message {
    ///         samples += channels.iter().map(|c| c.values.len()).sum::<usize>();
    ///     }
    /// }
    /// let report = handle.join();
    /// assert_eq!(report.end, LiveEnd::Finished);
    /// assert_eq!(samples, 400, "100 lines of 4 channels");
    /// ```
    #[must_use]
    pub fn spawn(config: LiveConfig) -> LiveHandle {
        LiveHandle::start(QUEUE_CAPACITY, move |sender, controls, stop| {
            read_source(&config, sender, controls, stop)
        })
    }
}

/// A running reader thread: its queue, its stop flag and its join handle.
/// Dropping it stops the thread and joins it, which takes at most about
/// [`READ_TIMEOUT`](crate::ingest::source::READ_TIMEOUT).
#[derive(Debug)]
pub struct LiveHandle {
    /// The queue's consumer end.
    receiver: Receiver<LiveMessage>,
    /// Requests to the thread.
    control: SyncSender<Control>,
    /// Set to ask the thread to end.
    stop: Arc<AtomicBool>,
    /// The thread, or why there is none: it could not be started, or it has
    /// been joined.
    thread: Result<JoinHandle<LiveReport>, String>,
}

impl LiveHandle {
    /// Runs `read` on a new reader thread, with the sending end of a queue of
    /// `capacity` messages, the requests and the stop flag, and returns its
    /// handle.
    pub(super) fn start(
        capacity: usize,
        read: impl FnOnce(SyncSender<LiveMessage>, Receiver<Control>, &AtomicBool) -> LiveReport
            + Send
            + 'static,
    ) -> Self {
        let (sender, receiver) = sync_channel(capacity);
        let (control, controls) = sync_channel(CONTROL_QUEUE);
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("octant-live-reader".to_owned())
            .spawn(move || read(sender, controls, &flag))
            .map_err(|error| format!("cannot start the reader thread: {error}"));
        Self {
            receiver,
            control,
            stop,
            thread,
        }
    }

    /// Returns the queue's consumer end. It disconnects when the thread ends.
    #[must_use]
    pub fn receiver(&self) -> &Receiver<LiveMessage> {
        &self.receiver
    }

    /// Sends `control` to the thread and returns at once; the thread handles
    /// it at the top of its next round.
    ///
    /// # Errors
    ///
    /// [`ControlFull`] when the queue of [`CONTROL_QUEUE`] requests is full
    /// or the thread has ended.
    pub fn control(&self, control: Control) -> Result<(), ControlFull> {
        self.control.try_send(control).map_err(|_| ControlFull)
    }

    /// Asks the thread to end and returns at once; it never joins.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Returns whether the thread has ended.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().map_or(true, JoinHandle::is_finished)
    }

    /// Waits for the thread and returns its report. Call it after
    /// [`is_finished`](Self::is_finished) or after [`stop`](Self::stop); it
    /// waits for a thread that is still running.
    #[must_use]
    pub fn join(mut self) -> LiveReport {
        self.join_thread()
    }

    /// Joins the thread, once; later calls report a failure. A thread that
    /// panicked, or was never started, has no counters to report.
    fn join_thread(&mut self) -> LiveReport {
        let joined = Err("the reader thread was already joined".to_owned());
        std::mem::replace(&mut self.thread, joined)
            .and_then(|thread| {
                thread
                    .join()
                    .map_err(|_| "the reader thread panicked".to_owned())
            })
            .unwrap_or_else(|message| LiveReport {
                end: LiveEnd::Failed(message),
                stats: None,
            })
    }
}

impl Drop for LiveHandle {
    /// Stops the thread and waits for it.
    fn drop(&mut self) {
        self.stop();
        if self.thread.is_ok() {
            let _ = self.join_thread();
        }
    }
}
