//! # Byte sources
//!
//! What a live transport looks like to the reader thread: something that can
//! be read with a time limit. A source gives bytes of a stream (a serial port,
//! the simulator) or one datagram at a time (UDP); everything else (framing,
//! decoding, batching, back-pressure) is the same for every source and lives
//! in [`super::live`].
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/source.rs` | Core | Arturo de los Rios | 2026-11-21 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ByteSource`] | trait | `read` into a buffer; never blocks longer than [`READ_TIMEOUT`]; `write` (unsupported unless a source says so: a serial port and a TCP connection do) |
//! | [`Read`] | enum | what a read gave: stream bytes, a datagram with its sender's address, a timeout or the end |
//! | [`READ_TIMEOUT`] | const | the longest a read may block (100 ms) |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std::io`, `std::time` |
//! | Used by | [`super::live`] (the reader thread), [`super::simulator`], [`super::udp`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::io;
use std::net::SocketAddr;
use std::time::Duration;

/// The longest a [`ByteSource::read`] may block, so that a reader thread sees
/// a stop request within this time whatever the source does.
pub const READ_TIMEOUT: Duration = Duration::from_millis(100);

/// What one [`ByteSource::read`] gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    /// This many bytes of a stream were put in the buffer.
    Bytes(usize),
    /// A datagram was put in the buffer: a whole message, never part of one.
    Datagram {
        /// How many bytes it has.
        count: usize,
        /// The address that sent it.
        from: SocketAddr,
    },
    /// Nothing arrived within the time limit.
    Timeout,
    /// The source has nothing more to give and never will.
    End,
}

/// Something bytes are read from, with a time limit.
pub trait ByteSource: Send {
    /// Reads into `buffer` (which is not empty), waiting at most
    /// [`READ_TIMEOUT`].
    ///
    /// # Errors
    ///
    /// Returns the I/O error when the source fails; the reader thread then
    /// ends. A timeout is not an error: it is [`Read::Timeout`].
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<Read>;

    /// Writes `bytes` to the transport, waiting at most [`READ_TIMEOUT`], and
    /// returns how many it took (a short write is the caller's to continue).
    /// Called between reads, on the reader thread that owns the transport.
    ///
    /// # Errors
    ///
    /// [`io::ErrorKind::Unsupported`] by default: a source that is only read
    /// (UDP, the simulator) cannot send. Else the transport's own error, a
    /// timeout included.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let _ = bytes;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "this source cannot send",
        ))
    }
}
