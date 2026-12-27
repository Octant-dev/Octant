//! # Framer
//!
//! Cuts a byte stream into frames, whatever the sizes of the chunks the bytes
//! arrive in. A serial port hands over arbitrary chunks, a UDP socket one
//! datagram at a time; both push what they read into a [`Framer`], which calls
//! back once per complete frame. It does no I/O, starts no thread and reads no
//! clock.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/framer.rs` | Core | Arturo de los Rios | 2026-11-21 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Framer`] | struct | stateful cutter: [`Framer::push`] bytes, get frames; [`Framer::stats`], [`Framer::buffered`], [`Framer::buffer_capacity`] |
//! | [`FramerConfig`], [`FrameMode`] | struct, enum | how frames end: a delimiter (default `\n`), a fixed length, a start marker with a length, or a start marker with an id byte that gives the length; the longest frame; and whether the partial first line of a stream is skipped (`skip_first_partial`, for a serial port) |
//! | [`FramerStats`] | struct | bytes in, frames out, oversize drops, bytes skipped (including a skipped partial first line and its delimiter), marked frames with an unknown id |
//! | [`FramerError`] | enum | why a configuration was refused |
//! | [`DEFAULT_MAX_FRAME`] | const | 64 KiB |
//! | `config`, `delimited`, `marked` | modules | the settings; the two ways to cut |
//!
//! ## Design
//!
//! What the framer holds between two pushes is only the frame in progress, so any
//! split of a stream into chunks gives the same frames and the same statistics (a
//! property test proves it). A frame in progress is kept in one reusable buffer that never
//! grows past the longest frame (plus the delimiter); a stretch with no end
//! within that length is dropped, counted once as an oversize drop, and the
//! framer resynchronizes at the next delimiter. With a start marker it scans
//! for the marker instead: bytes before and between marked frames are skipped
//! and counted, and a frame is the marker and the bytes after it up to the
//! given total length. With a start marker and an id ([`FrameMode::MarkerById`])
//! the byte at the id's offset says which of several kinds of frame it is, and
//! so its length; an id the table lacks is counted and the framer starts again
//! from the byte after the marker's first, so a marker inside what looked like
//! a frame is not lost. When the delimiter is a lone `\n`, a `\r` just before
//! it is not part of the frame.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std` only |
//! | Used by | [`crate::ingest`] and, for transports, the reader threads of the app |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod config;
mod delimited;
mod marked;
#[cfg(test)]
#[allow(
    clippy::similar_names,
    reason = "a framer and the frames it gives read clearly side by side in these tests"
)]
mod tests;

pub use config::{FrameMode, FramerConfig, FramerError, DEFAULT_MAX_FRAME};

use delimited::Delimited;
use marked::{Length, Marked};

/// What a framer has done so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FramerStats {
    /// Bytes pushed.
    pub bytes_in: u64,
    /// Frames handed out.
    pub frames_out: u64,
    /// Stretches dropped for being longer than the longest frame.
    pub oversize: u64,
    /// Bytes dropped: those of oversize stretches (not their delimiter), those
    /// of the partial first line with its delimiter, and those skipped looking
    /// for a start marker.
    pub skipped: u64,
    /// Marked frames whose id the id table does not hold.
    pub unknown_ids: u64,
}

/// Cuts a byte stream into frames; see the [module documentation](self).
///
/// # Examples
///
/// ```
/// use octant_origin::ingest::Framer;
///
/// let mut framer = Framer::default();
/// let mut lines = Vec::new();
/// framer.push(b"1,2\r\n3,", |frame| lines.push(frame.to_vec()));
/// framer.push(b"4\n", |frame| lines.push(frame.to_vec()));
/// assert_eq!(lines, [b"1,2".to_vec(), b"3,4".to_vec()]);
/// ```
#[derive(Clone, Debug)]
pub struct Framer {
    /// How the stream is cut.
    cutter: Cutter,
    /// The frame in progress, and the counters.
    held: Held,
}

/// How a stream is cut.
#[derive(Clone, Debug)]
enum Cutter {
    /// At a delimiter.
    Delimited(Delimited),
    /// From a marker, by length.
    Marked(Marked),
}

/// The frame in progress and what was counted.
#[derive(Clone, Debug)]
struct Held {
    /// The bytes of the frame that have come, with those of a partial marker
    /// or delimiter.
    buffer: Vec<u8>,
    /// The longest frame.
    max_frame: usize,
    /// The counters.
    stats: FramerStats,
}

impl Held {
    /// Holds nothing yet, of frames of `max_frame` bytes at most.
    fn new(max_frame: usize) -> Self {
        Self {
            buffer: Vec::new(),
            max_frame,
            stats: FramerStats::default(),
        }
    }

    /// Adds `bytes`. The buffer doubles when it must grow, but never past
    /// `limit`, so a long stretch never holds more than the longest frame.
    fn keep(&mut self, bytes: &[u8], limit: usize) {
        let (held, capacity) = (self.buffer.len(), self.buffer.capacity());
        let needed = held + bytes.len();
        if needed > capacity {
            let target = (capacity * 2).min(limit).max(needed);
            self.buffer.reserve_exact(target - held);
        }
        self.buffer.extend_from_slice(bytes);
    }

    /// Takes from the front of `bytes` until `length` are held; returns whether
    /// they are.
    fn fill(&mut self, bytes: &mut &[u8], length: usize) -> bool {
        let missing = length.saturating_sub(self.buffer.len());
        let (taken, rest) = bytes.split_at(missing.min(bytes.len()));
        *bytes = rest;
        self.keep(taken, self.max_frame);
        taken.len() == missing
    }
}

impl Default for Framer {
    /// A framer of lines ending in `\n`, at most [`DEFAULT_MAX_FRAME`] bytes.
    fn default() -> Self {
        Self::of_valid(&FramerConfig::default())
    }
}

impl Framer {
    /// Creates a framer.
    ///
    /// # Errors
    ///
    /// Returns a [`FramerError`] when `config` cannot frame anything
    /// ([`FramerConfig::validate`]).
    pub fn new(config: &FramerConfig) -> Result<Self, FramerError> {
        config.validate()?;
        Ok(Self::of_valid(config))
    }

    /// Creates a framer of settings known to be valid.
    fn of_valid(config: &FramerConfig) -> Self {
        let marked = |marker: &[u8], length| {
            Cutter::Marked(Marked {
                marker: marker.to_vec(),
                length,
            })
        };
        let cutter = match &config.mode {
            FrameMode::Delimiter(delimiter) => {
                Cutter::Delimited(Delimited::new(delimiter.clone(), config.skip_first_partial))
            }
            FrameMode::FixedLength(length) => marked(&[], Length::Fixed(*length)),
            FrameMode::StartMarker { marker, length } => marked(marker, Length::Fixed(*length)),
            FrameMode::MarkerById {
                marker,
                id_offset,
                lengths,
            } => {
                let table = lengths.clone();
                let offset = *id_offset;
                marked(marker, Length::ById { offset, table })
            }
        };
        Self {
            cutter,
            held: Held::new(config.max_frame),
        }
    }

    /// Returns what the framer has done so far.
    #[must_use]
    pub fn stats(&self) -> FramerStats {
        self.held.stats
    }

    /// Returns how many bytes of an unfinished frame the framer holds.
    #[must_use]
    pub fn buffered(&self) -> usize {
        self.held.buffer.len()
    }

    /// Returns the capacity of the frame buffer, which never exceeds the
    /// longest frame plus the delimiter's length.
    #[must_use]
    pub fn buffer_capacity(&self) -> usize {
        self.held.buffer.capacity()
    }

    /// Drops the unfinished frame the framer holds, counting its bytes as
    /// skipped, and takes what comes next for the start of a frame: for a
    /// source whose reads never share a frame, such as UDP, where the rest of
    /// a cut frame is not in the next datagram.
    pub fn drop_unfinished(&mut self) {
        self.held.stats.skipped += self.held.buffer.len() as u64;
        self.held.buffer.clear();
        if let Cutter::Delimited(cutter) = &mut self.cutter {
            cutter.restart();
        }
    }

    /// Pushes the next `bytes` of the stream, calling `on_frame` with each
    /// frame they complete, in order. The frame is only valid during the call.
    pub fn push(&mut self, bytes: &[u8], mut on_frame: impl FnMut(&[u8])) {
        self.held.stats.bytes_in += bytes.len() as u64;
        match &mut self.cutter {
            Cutter::Delimited(cutter) => cutter.push(&mut self.held, bytes, &mut on_frame),
            Cutter::Marked(cutter) => cutter.push(&mut self.held, bytes, &mut on_frame),
        }
    }
}
