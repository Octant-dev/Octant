//! # Sends
//!
//! The bytes the consumer wants written to the source, a few at a time between
//! the reads.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/sends.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`MAX_SEND_PER_ROUND`] | const | 4 096 bytes a round, of all sends together |
//! | `Sends` | struct | the sends not finished, oldest first; each ends in one [`LiveMessage::Sent`] |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ByteSource::write`] |
//! | Used by | `reader.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::LiveMessage;
use crate::ingest::source::ByteSource;
use std::collections::VecDeque;
use std::io;

/// A reader writes at most this many bytes of a [`Control::Send`] in one round,
/// so that a long send never keeps it from reading or from stopping.
///
/// [`Control::Send`]: super::Control::Send
pub const MAX_SEND_PER_ROUND: usize = 4_096;

/// The sends asked for and not finished, oldest first.
#[derive(Default)]
pub(super) struct Sends {
    /// The sends; only the first has been begun.
    waiting: VecDeque<Outgoing>,
}

/// One send.
struct Outgoing {
    /// All its bytes.
    bytes: Vec<u8>,
    /// How many of them have gone out.
    written: usize,
}

impl Outgoing {
    /// Returns the message that tells the send has ended, by `error` if one
    /// ended it.
    fn ended(&self, error: Option<io::Error>) -> LiveMessage {
        let (written, total) = (self.written, self.bytes.len());
        LiveMessage::Sent {
            bytes: total,
            error: error.map(|error| match error.kind() {
                io::ErrorKind::WriteZero => format!("{written} of {total} bytes went out"),
                _ => format!("{error} ({written} of {total} bytes went out)"),
            }),
        }
    }
}

impl Sends {
    /// Adds a send of `bytes`.
    pub(super) fn push(&mut self, bytes: Vec<u8>) {
        self.waiting.push_back(Outgoing { bytes, written: 0 });
    }

    /// Writes to `source`, oldest send first, at most [`MAX_SEND_PER_ROUND`]
    /// bytes in all, and returns the one message of each send that ended,
    /// whole or by an error.
    pub(super) fn write(&mut self, source: &mut dyn ByteSource) -> Vec<LiveMessage> {
        let mut ended = Vec::new();
        let mut room = MAX_SEND_PER_ROUND;
        while room > 0 {
            let Some(send) = self.waiting.front_mut() else {
                break;
            };
            let end = send.bytes.len().min(send.written + room);
            let (count, error) = write_chunk(source, &send.bytes[send.written..end]);
            send.written += count;
            room -= count;
            if error.is_some() || send.written == send.bytes.len() {
                ended.push(send.ended(error));
                self.waiting.pop_front();
            }
        }
        ended
    }

    /// Gives up what is left, since the source has stopped, and returns the
    /// message of each send.
    pub(super) fn give_up(&mut self) -> impl Iterator<Item = LiveMessage> + '_ {
        self.waiting
            .drain(..)
            .map(|send| send.ended(Some(io::Error::other("the source stopped"))))
    }
}

/// Writes `chunk` to `source`, a write at a time, until all of it went out or
/// a write fails or writes nothing (a timeout included). Returns how many
/// bytes went out and the error that ended it, if one did.
fn write_chunk(source: &mut dyn ByteSource, chunk: &[u8]) -> (usize, Option<io::Error>) {
    let mut written = 0;
    while written < chunk.len() {
        match source.write(&chunk[written..]) {
            Ok(0) => return (written, Some(io::ErrorKind::WriteZero.into())),
            Ok(count) => written += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return (written, Some(error)),
        }
    }
    (written, None)
}
