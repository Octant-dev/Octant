//! # Frames That Start With a Marker
//!
//! Cuts a stream into frames whose length is known from their start on.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/framer/marked.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `Marked` | struct | the marker (none for frames that only have a length) and the length |
//! | `Length` | enum | the same for all, or what the id byte says |
//!
//! ## Design
//!
//! What is held is nothing, or bytes a frame may start with: `Marked::next`
//! says from them what comes next, the marker, the id or the end, and the framer
//! fills the buffer up to there. When that turns out not to be a frame, the bytes
//! up to the next place where one may start are skipped, so a marker inside what
//! looked like a frame is found.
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

/// How long a marked frame is, the marker included.
#[derive(Clone, Debug)]
pub(super) enum Length {
    /// As long as every other.
    Fixed(usize),
    /// What `table` says of the byte at `offset` from the start of the frame.
    ById {
        /// Where the id byte is: not inside the marker.
        offset: usize,
        /// Each id with the length of its frames, more than `offset`.
        table: Vec<(u8, usize)>,
    },
}

/// Cuts frames that start with a marker and whose length is known from it on.
/// Frames that only have a length are frames with an empty marker.
#[derive(Clone, Debug)]
pub(super) struct Marked {
    /// What every frame starts with.
    pub(super) marker: Vec<u8>,
    /// How long each is.
    pub(super) length: Length,
}

/// What of a frame comes after the bytes that are held.
enum Next {
    /// The rest of its marker.
    Marker,
    /// Its id, the byte this far from its start.
    Id(usize),
    /// Its end, when it is this long.
    End(usize),
    /// Nothing: no frame has the id that is there.
    UnknownId,
}

impl Marked {
    /// Reads the next `bytes`, giving `on_frame` each frame they end and
    /// skipping what is between frames.
    pub(super) fn push(&self, held: &mut Held, mut bytes: &[u8], on_frame: &mut impl FnMut(&[u8])) {
        loop {
            match self.next(&held.buffer) {
                Next::Marker => {
                    let filled = held.fill(&mut bytes, self.marker.len());
                    self.skip_to_a_start(held, 0);
                    if !filled {
                        return;
                    }
                }
                Next::Id(offset) => {
                    if !held.fill(&mut bytes, offset + 1) {
                        return;
                    }
                }
                Next::End(length) => {
                    if !held.fill(&mut bytes, length) {
                        return;
                    }
                    on_frame(&held.buffer);
                    held.stats.frames_out += 1;
                    held.buffer.clear();
                }
                Next::UnknownId => {
                    held.stats.unknown_ids += 1;
                    self.skip_to_a_start(held, 1);
                }
            }
        }
    }

    /// Returns what comes after `held`, which is nothing or starts with the
    /// marker, or as much of it as there is.
    fn next(&self, held: &[u8]) -> Next {
        if held.len() < self.marker.len() {
            return Next::Marker;
        }
        match &self.length {
            Length::Fixed(length) => Next::End(*length),
            Length::ById { offset, table } => match held.get(*offset) {
                None => Next::Id(*offset),
                Some(id) => table
                    .iter()
                    .find(|(listed, _)| listed == id)
                    .map_or(Next::UnknownId, |(_, length)| Next::End(*length)),
            },
        }
    }

    /// Skips the bytes held before the first, `from` or after it, where a
    /// frame may start: where the marker is, or as much of it as there is.
    fn skip_to_a_start(&self, held: &mut Held, from: usize) {
        let may_start = |at: usize| {
            let rest = &held.buffer[at..];
            let known = rest.len().min(self.marker.len());
            rest[..known] == self.marker[..known]
        };
        let length = held.buffer.len();
        let start = (from..length).find(|&at| may_start(at)).unwrap_or(length);
        held.stats.skipped += start as u64;
        held.buffer.drain(..start);
    }
}
