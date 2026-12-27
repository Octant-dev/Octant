//! # Terminal Capture
//!
//! Writes every line a terminal receives to a file until stopped, so a long
//! session loses nothing to the view's limit of 10 000 lines. The runtime
//! ([`crate::live`]) offers each line to a [`Capture`] as it hands it to the
//! terminal; a thread of its own does the writing, fed by a bounded queue, so
//! the interface never writes and never waits on the file: a line the queue
//! has no room for is counted as not captured. The file holds the lines as
//! Save… does (arrival in nanoseconds, a tab, `refused` or nothing, a tab, the
//! text), and a comment line `# <k> lines dropped by the feed` where the raw
//! feed itself dropped lines, so the file says what it lacks. It is buffered
//! and flushed at least once a second, and when the capture ends.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/terminal_capture.rs` | Runtime | Arturo de los Rios | 2026-11-30 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Capture`] | struct | a running capture: `start`, `offer` a line, `note_dropped`, `status`, `failure`, `finish` (flushes, closes, joins); dropping it finishes it |
//! | [`QUEUE_LINES`], [`FLUSH_EVERY`] | const | 16 384 lines waiting; a flush at least every second |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::state::terminal`] (`file_line`, `escape`, `CaptureStatus`); `std::thread`, `std::sync` |
//! | Used by | [`crate::live`] (one capture while a terminal is open and the user asked) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::terminal::{escape, file_line, CaptureStatus};
use octant_origin::Timestamp;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The most lines waiting for the writer; a line past it is not captured.
pub(crate) const QUEUE_LINES: usize = 16_384;

/// The file is flushed at least this often while lines arrive.
pub(crate) const FLUSH_EVERY: Duration = Duration::from_secs(1);

/// What the interface sends the writer.
enum Message {
    /// A line: its arrival, its bytes and whether the decoder refused it.
    Line(Timestamp, Vec<u8>, bool),
    /// The raw feed dropped this many more lines.
    Dropped(u64),
}

/// What the writer tells the interface.
#[derive(Default)]
struct Shared {
    /// Lines written or being written.
    lines: AtomicU64,
    /// Bytes of them.
    bytes: AtomicU64,
    /// The write error that ended the writer, if one did.
    error: Mutex<Option<String>>,
}

/// A capture to a file that runs.
pub(crate) struct Capture {
    /// The file's name, for the bar and the notices.
    file: String,
    /// The queue to the writer; `None` once finished.
    sender: Option<SyncSender<Message>>,
    /// The writer; `None` once joined.
    thread: Option<JoinHandle<()>>,
    /// What the writer has done.
    shared: Arc<Shared>,
    /// Lines offered that the queue had no room for.
    not_captured: u64,
    /// The feed's dropped count already noted in the file.
    dropped_noted: u64,
}

impl Capture {
    /// Starts writing to `writer`, a file called `file`, on a thread of its
    /// own.
    pub(crate) fn start(writer: Box<dyn Write + Send>, file: String) -> Self {
        let (sender, receiver) = sync_channel(QUEUE_LINES);
        let shared = Arc::new(Shared::default());
        let theirs = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("octant-terminal-capture".to_owned())
            .spawn(move || write_until_closed(writer, &receiver, &theirs))
            .ok();
        if thread.is_none() {
            if let Ok(mut error) = shared.error.lock() {
                *error = Some("the writer thread could not start".to_owned());
            }
        }
        Self {
            file,
            sender: Some(sender),
            thread,
            shared,
            not_captured: 0,
            dropped_noted: 0,
        }
    }

    /// Offers a line to the writer. Never waits: a line the queue has no room
    /// for is counted as not captured.
    pub(crate) fn offer(&mut self, time: Timestamp, bytes: &[u8], refused: bool) {
        let Some(sender) = &self.sender else {
            return;
        };
        match sender.try_send(Message::Line(time, bytes.to_vec(), refused)) {
            Ok(()) => {}
            Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => self.not_captured += 1,
        }
    }

    /// Tells the file the raw feed has dropped `total` lines in all, when that
    /// is more than it was told. A note the queue has no room for is sent
    /// with the next call.
    pub(crate) fn note_dropped(&mut self, total: u64) {
        let Some(sender) = &self.sender else {
            return;
        };
        if total > self.dropped_noted
            && sender
                .try_send(Message::Dropped(total - self.dropped_noted))
                .is_ok()
        {
            self.dropped_noted = total;
        }
    }

    /// Returns what the capture has done so far.
    pub(crate) fn status(&self) -> CaptureStatus {
        CaptureStatus {
            file: self.file.clone(),
            lines: self.shared.lines.load(Ordering::Relaxed),
            bytes: self.shared.bytes.load(Ordering::Relaxed),
            not_captured: self.not_captured,
        }
    }

    /// Returns the write error that stopped the writer, if one did.
    pub(crate) fn failure(&self) -> Option<String> {
        self.shared
            .error
            .lock()
            .ok()
            .and_then(|error| error.clone())
    }

    /// Closes the queue and returns at once: the writer writes what is queued
    /// and closes the file, and [`is_finished`](Self::is_finished) says when it
    /// has.
    pub(crate) fn end(&mut self) {
        self.sender = None;
    }

    /// Returns `true` once the writer has ended: [`finish`](Self::finish) then
    /// waits for nothing.
    pub(crate) fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Ends the capture: what is queued is written, the file is flushed and
    /// closed, and the writer is joined. Returns the write error, if there
    /// was one.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be written.
    pub(crate) fn finish(mut self) -> Result<(), String> {
        self.close();
        self.failure().map_or(Ok(()), Err)
    }

    /// Closes the queue and joins the writer.
    fn close(&mut self) {
        self.end();
        let ended = self.thread.take().map(JoinHandle::join);
        if let (Some(Err(_)), Ok(mut error)) = (ended, self.shared.error.lock()) {
            *error = Some("the writer thread panicked".to_owned());
        }
    }
}

impl Drop for Capture {
    /// Finishes the capture: the file is whole when the app closes.
    fn drop(&mut self) {
        self.close();
    }
}

/// The writer thread: writes what arrives, flushes at least every
/// [`FLUSH_EVERY`], and on the queue's close writes what is left, flushes and
/// ends. A write error ends it with the error kept.
fn write_until_closed(
    writer: Box<dyn Write + Send>,
    receiver: &std::sync::mpsc::Receiver<Message>,
    shared: &Shared,
) {
    let mut writer = std::io::BufWriter::new(writer);
    let mut flushed = Instant::now();
    let outcome = loop {
        match receiver.recv_timeout(FLUSH_EVERY) {
            Ok(message) => {
                let text = match message {
                    Message::Line(time, bytes, refused) => {
                        file_line(time, refused, &escape(&bytes))
                    }
                    Message::Dropped(count) => format!("# {count} lines dropped by the feed\n"),
                };
                if let Err(error) = writer.write_all(text.as_bytes()) {
                    break Err(error);
                }
                shared.lines.fetch_add(1, Ordering::Relaxed);
                shared.bytes.fetch_add(text.len() as u64, Ordering::Relaxed);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break writer.flush(),
        }
        if flushed.elapsed() >= FLUSH_EVERY {
            if let Err(error) = writer.flush() {
                break Err(error);
            }
            flushed = Instant::now();
        }
    };
    if let Err(error) = outcome {
        if let Ok(mut slot) = shared.error.lock() {
            *slot = Some(error.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    /// A writer into memory, and whether it was dropped (the thread ended).
    struct Memory {
        bytes: Arc<Mutex<Vec<u8>>>,
        dropped: Arc<AtomicBool>,
    }

    impl Write for Memory {
        fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
            self.bytes.lock().unwrap().extend_from_slice(buffer);
            Ok(buffer.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Drop for Memory {
        fn drop(&mut self) {
            self.dropped.store(true, Ordering::SeqCst);
        }
    }

    /// A writer that fails after `room` bytes.
    struct Failing {
        room: usize,
    }

    impl Write for Failing {
        fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
            if buffer.len() > self.room {
                return Err(std::io::Error::other("the disk is full"));
            }
            self.room -= buffer.len();
            Ok(buffer.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn finish_writes_what_was_offered_closes_the_file_and_joins_the_thread() {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let dropped = Arc::new(AtomicBool::new(false));
        let mut capture = Capture::start(
            Box::new(Memory {
                bytes: Arc::clone(&bytes),
                dropped: Arc::clone(&dropped),
            }),
            "c.txt".to_owned(),
        );
        capture.offer(Timestamp::from_nanos(5), b"1,2", false);
        capture.offer(Timestamp::from_nanos(6), &[0xFF, b'?'], true);
        capture.note_dropped(3);
        capture.note_dropped(3);
        capture.note_dropped(5);
        assert_eq!(capture.finish(), Ok(()));
        assert!(
            dropped.load(Ordering::SeqCst),
            "the writer thread is gone and its file closed"
        );
        let text = String::from_utf8(bytes.lock().unwrap().clone()).unwrap();
        assert_eq!(
            text,
            "5\t\t1,2\n6\trefused\t\\xFF?\n# 3 lines dropped by the feed\n# 2 lines dropped by the feed\n"
        );
    }

    #[test]
    fn a_write_error_ends_the_writer_and_is_reported() {
        let mut capture = Capture::start(Box::new(Failing { room: 0 }), "c.txt".to_owned());
        capture.offer(Timestamp::from_nanos(1), b"x", false);
        crate::tests::wait_until("the writer to report its error", || {
            if capture.failure().is_some() {
                Ok(())
            } else {
                Err("no failure yet".to_owned())
            }
        });
        assert_eq!(capture.failure().as_deref(), Some("the disk is full"));
        // Offering after the writer has gone never blocks.
        for _ in 0..100 {
            capture.offer(Timestamp::from_nanos(2), b"y", false);
        }
        assert_eq!(capture.finish(), Err("the disk is full".to_owned()));
    }

    #[test]
    fn a_full_queue_counts_the_line_instead_of_waiting() {
        // A writer that blocks: the queue fills and the offer returns.
        struct Stuck(Arc<Mutex<()>>);
        impl Write for Stuck {
            fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
                let _wait = self.0.lock().unwrap();
                Ok(buffer.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                let _wait = self.0.lock().unwrap();
                Ok(())
            }
        }
        let gate = Arc::new(Mutex::new(()));
        let held = gate.lock().unwrap();
        let mut capture = Capture::start(Box::new(Stuck(Arc::clone(&gate))), "c.txt".to_owned());
        // A buffered writer takes the first lines into its buffer without
        // writing: push enough to make it write, and the queue to fill.
        let long = vec![b'x'; 8_192];
        // An offer that waited would never return: the guard ends the process.
        let guard = crate::tests::hang_guard("the offers to return");
        for n in 0..(QUEUE_LINES * 2) {
            capture.offer(
                Timestamp::from_nanos(i64::try_from(n).unwrap()),
                &long,
                false,
            );
        }
        drop(guard);
        assert!(capture.status().not_captured > 0, "{:?}", capture.status());
        drop(held);
        let _ = capture.finish();
    }
}
