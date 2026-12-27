//! # Frames That End With a Delimiter
//!
//! Cuts a stream at a delimiter of one byte or more, a chunk at a time.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/framer/delimited.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `Delimited` | struct | the delimiter, and whether the bytes up to the next one are dropped |
//!
//! ## Design
//!
//! A frame can only end where the last byte of the delimiter is, so the stream is
//! read in pieces that end there; each either ends the frame or goes on with it.
//! While a stretch is dropped, only as much is held as may be the beginning of the
//! delimiter.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Held`] |
//! | Used by | [`super::Framer`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::Held;

/// Why the bytes up to the next delimiter are dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dropped {
    /// They are the end of a line whose start was not read.
    FirstPartial,
    /// They are longer than the longest frame.
    TooLong,
}

/// Cuts a stream at a delimiter.
#[derive(Clone, Debug)]
pub(super) struct Delimited {
    /// What ends a frame: one byte at least.
    delimiter: Vec<u8>,
    /// Set while the bytes up to the next delimiter are dropped.
    dropping: Option<Dropped>,
}

impl Delimited {
    /// Returns a cutter at `delimiter`, which drops the bytes before the first
    /// one when `skip_first` is set.
    pub(super) fn new(delimiter: Vec<u8>, skip_first: bool) -> Self {
        Self {
            delimiter,
            dropping: skip_first.then_some(Dropped::FirstPartial),
        }
    }

    /// Takes what comes next for the start of a frame.
    pub(super) fn restart(&mut self) {
        self.dropping = None;
    }

    /// Reads the next `bytes`, giving `on_frame` each frame they end.
    pub(super) fn push(
        &mut self,
        held: &mut Held,
        mut bytes: &[u8],
        on_frame: &mut impl FnMut(&[u8]),
    ) {
        let Some(&last) = self.delimiter.last() else {
            return;
        };
        while !bytes.is_empty() {
            // Only where the delimiter's last byte is can a frame end.
            let end = bytes.iter().position(|&byte| byte == last);
            let (piece, rest) = bytes.split_at(end.map_or(bytes.len(), |end| end + 1));
            bytes = rest;
            if self.is_ended_by(held, piece) {
                self.end(held, piece, on_frame);
            } else {
                self.go_on(held, piece);
            }
        }
    }

    /// Returns whether what is held and `piece` after it end with the
    /// delimiter.
    fn is_ended_by(&self, held: &Held, piece: &[u8]) -> bool {
        match self.delimiter.len().checked_sub(piece.len()) {
            Some(before) if before > 0 => {
                let (first, rest) = self.delimiter.split_at(before);
                rest == piece && held.buffer.ends_with(first)
            }
            _ => piece.ends_with(&self.delimiter),
        }
    }

    /// Ends the frame of what is held and `piece`, whose end is the delimiter.
    fn end(&mut self, held: &mut Held, piece: &[u8], on_frame: &mut impl FnMut(&[u8])) {
        let length = held.buffer.len() + piece.len() - self.delimiter.len();
        if let Some(dropped) = self.dropping.take() {
            held.stats.skipped += length as u64;
            if dropped == Dropped::FirstPartial {
                held.stats.skipped += self.delimiter.len() as u64;
            }
        } else if length > held.max_frame {
            held.stats.oversize += 1;
            held.stats.skipped += length as u64;
        } else {
            let frame = if held.buffer.is_empty() {
                &piece[..length]
            } else if let Some(more) = length.checked_sub(held.buffer.len()) {
                held.keep(&piece[..more], held.max_frame);
                &held.buffer
            } else {
                // The delimiter began in what was held.
                &held.buffer[..length]
            };
            on_frame(self.trimmed(frame));
            held.stats.frames_out += 1;
        }
        held.buffer.clear();
    }

    /// Returns `frame` without a carriage return at its end when the delimiter
    /// is a lone newline.
    fn trimmed<'a>(&self, frame: &'a [u8]) -> &'a [u8] {
        match frame.split_last() {
            Some((b'\r', rest)) if self.delimiter == b"\n" => rest,
            _ => frame,
        }
    }

    /// Holds `piece`, which does not end the frame, unless that is longer than
    /// a frame may be: then all is dropped but what may begin the delimiter.
    fn go_on(&mut self, held: &mut Held, piece: &[u8]) {
        let length = held.buffer.len() + piece.len();
        let limit = held.max_frame + self.delimiter.len();
        if self.dropping.is_none() {
            if length < limit {
                return held.keep(piece, limit);
            }
            held.stats.oversize += 1;
            self.dropping = Some(Dropped::TooLong);
        }
        let kept = length.min(self.delimiter.len() - 1);
        held.stats.skipped += (length - kept) as u64;
        let of_piece = kept.min(piece.len());
        let of_buffer = kept - of_piece;
        held.buffer.drain(..held.buffer.len() - of_buffer);
        held.keep(&piece[piece.len() - of_piece..], limit);
    }
}
