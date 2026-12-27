//! # Level of Detail: Cursor
//!
//! Reads the columns of a trace from the chunks they lie in, going forward: the
//! fast way, for the columns it can tell.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/lod/cursor.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `Cursor` | struct | the chunks being read: `Cursor::column` gives where a column ends, and its point |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::numeric`] (the chunks' indexes); the reader, which reads what the cursor cannot |
//! | Used by | [`super::visible_points`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::min_max::{extremes_in, scan, scan_over};
use super::numeric::{NumChunk, BLOCKS_PER_CHUNK};
use super::reader::Reader;
use super::{gallop, gallop_over, TracePoint, BLOCK};
use crate::column::CHUNK;
use crate::Timestamp;
use std::ops::Range;

/// One chunk of a channel as a [`Cursor`] reads it.
#[derive(Clone, Copy)]
struct Window<'a> {
    /// The chunk's place among the channel's.
    piece: usize,
    /// The first position the chunk holds, as the views number them.
    start: usize,
    /// One past the last.
    end: usize,
    /// The values of the chunk, from the first one the channel still has.
    values: &'a [f64],
    /// The times of the chunk, likewise.
    times: &'a [Timestamp],
    /// The indexes of the chunk.
    chunk: &'a NumChunk,
    /// How many samples of the chunk the channel dropped, which the indexes
    /// still count.
    skipped: usize,
}

impl Window<'_> {
    /// Returns whether the window holds `position`.
    #[inline]
    fn holds(&self, position: usize) -> bool {
        self.start <= position && position < self.end
    }
}

/// The chunks of a channel that the columns of a decimated trace are being
/// read from. The columns go forward, so the chunk changes about once in
/// [`CHUNK`] samples; a column that lies wholly in the one the cursor is at is
/// answered from its value and time slices and its indexes, as a flat column
/// would be, with no lookup of a chunk by position. One that ends in a later
/// chunk reads its two ends from the chunks they are in and the part between
/// from the chunks' summaries. Where the cursor cannot tell, the [`Reader`]
/// reads the column; it gives the same points.
pub(super) struct Cursor<'a> {
    /// The channel's values, times and indexes, as a whole.
    reader: Reader<'a>,
    /// The chunk of the column being read.
    current: Option<Window<'a>>,
    /// The chunk the last column that crossed ended in, which is the next
    /// column's.
    ahead: Option<Window<'a>>,
}

impl<'a> Cursor<'a> {
    /// Returns the cursor over what `reader` reads, or `None` when its values
    /// and times are not laid out in chunks that line up.
    pub(super) fn new(reader: Reader<'a>) -> Option<Self> {
        let numeric = reader.numeric;
        let aligned = numeric.head.is_multiple_of(BLOCK)
            && reader.values.len() == numeric.len
            && reader.times.len() == numeric.len;
        aligned.then_some(Self {
            reader,
            current: None,
            ahead: None,
        })
    }

    /// Returns the chunk that holds `position`, or `None` when the chunk's
    /// slices and indexes do not agree on what it holds.
    fn load(&self, position: usize) -> Option<Window<'a>> {
        let piece = (position + self.reader.numeric.head) / CHUNK;
        if piece >= self.reader.values.piece_count() || piece >= self.reader.times.piece_count() {
            return None;
        }
        let (values, times) = (
            self.reader.values.piece(piece),
            self.reader.times.piece(piece),
        );
        let start = self.reader.values.piece_start(piece);
        let skipped = if piece == 0 {
            self.reader.numeric.head
        } else {
            0
        };
        let chunk = self.reader.numeric.chunks.get(piece)?;
        let consistent = start == self.reader.times.piece_start(piece)
            && times.len() == values.len()
            && position >= start
            && position < start + values.len()
            && chunk.covered == values.len() + skipped;
        consistent.then_some(Window {
            piece,
            start,
            end: start + values.len(),
            values,
            times,
            chunk,
            skipped,
        })
    }

    /// Makes the chunk that holds `position` the current one.
    #[inline]
    fn seek(&mut self, position: usize) -> bool {
        if self
            .current
            .as_ref()
            .is_some_and(|window| window.holds(position))
        {
            return true;
        }
        self.current = match self.ahead.take() {
            Some(window) if window.holds(position) => Some(window),
            _ => self.load(position),
        };
        self.current.is_some()
    }

    /// Returns where the column that starts at `lower` ends, and its point
    /// (none when it holds no number): `limit` is where the range's samples
    /// end and `edge` the time at the column's end, `None` for the last one,
    /// which ends with the range. Returns `None` when the cursor cannot tell,
    /// and the reader must.
    #[inline]
    pub(super) fn column(
        &mut self,
        lower: usize,
        limit: usize,
        edge: Option<i64>,
    ) -> Option<(usize, Option<TracePoint>)> {
        if !self.seek(lower) {
            return None;
        }
        let first = self.current.as_ref()?;
        let upper = match edge {
            None => limit,
            Some(edge) if self.reader.snapped => {
                self.block_at(first, lower, edge).clamp(lower, limit)
            }
            Some(edge) => self.sample_at(first, lower, limit, edge),
        };
        if upper == lower {
            return Some((upper, None));
        }
        if upper > first.end {
            return self.across(lower, upper);
        }
        // The column lies in the chunk: its indexes, numbered from the
        // chunk's first sample, answer.
        let offset = lower - first.start;
        let (from, to) = (first.skipped + offset, first.skipped + upper - first.start);
        let extremes = extremes_in(
            from..to,
            first.chunk.index.blocks(),
            |part| scan(&first.values[part.start - first.skipped..part.end - first.skipped]),
            |blocks| first.chunk.index.blocks_range(blocks),
        );
        let point = extremes.map(|(min, max)| TracePoint {
            time: first.times[offset],
            first: first.values[offset],
            last: first.values[upper - 1 - first.start],
            min,
            max,
        });
        Some((upper, point))
    }

    /// Returns the position of the first block from `lower` on, in the chunk
    /// `first` or a later one, that does not begin before `edge`.
    fn block_at(&self, first: &Window<'_>, lower: usize, edge: i64) -> usize {
        let numeric = self.reader.numeric;
        let shift = numeric.head / BLOCK;
        let block = lower.div_ceil(BLOCK) + shift;
        let starts = (block / BLOCKS_PER_CHUNK == first.piece)
            .then(|| first.chunk.block_starts.get(block % BLOCKS_PER_CHUNK..))
            .flatten()
            .filter(|starts| starts.last().is_some_and(|at| at.as_nanos() >= edge));
        let block = match starts {
            Some(starts) => block + gallop(starts, edge) - shift,
            // The edge is in a later chunk.
            None => numeric.block_gallop(lower.div_ceil(BLOCK), edge),
        };
        block * BLOCK
    }

    /// Returns the position of the first sample from `lower` on, in the chunk
    /// `first` or a later one and before `limit`, that is not before `edge`.
    #[inline]
    fn sample_at(&self, first: &Window<'_>, lower: usize, limit: usize, edge: i64) -> usize {
        let offset = lower - first.start;
        let room = (limit - first.start).min(first.times.len());
        let found = gallop(&first.times[offset..room], edge);
        if offset + found == room && lower + found < limit {
            // Every sample of the chunk is before the edge and the range goes
            // on: the edge is in a later chunk.
            gallop_over(self.reader.times.range(lower..limit), edge) + lower
        } else {
            lower + found
        }
    }

    /// Returns what [`Cursor::column`] does for a column `lower..upper` that ends in a later chunk than the current one: its two ends are scanned in
    /// the chunks they are in, and the blocks between come from the chunks'
    /// indexes and the summaries over the chunks.
    fn across(&mut self, lower: usize, upper: usize) -> Option<(usize, Option<TracePoint>)> {
        let first = self.current?;
        let last = match self.ahead {
            Some(window) if window.holds(upper - 1) => window,
            _ => self.load(upper - 1)?,
        };
        self.ahead = Some(last);
        let scanned = |part: Range<usize>| {
            if part.end <= first.end {
                scan(&first.values[part.start - first.start..part.end - first.start])
            } else if part.start >= last.start {
                scan(&last.values[part.start - last.start..part.end - last.start])
            } else {
                scan_over(self.reader.values.range(part))
            }
        };
        let extremes = extremes_in(
            lower..upper,
            self.reader.numeric.len / BLOCK,
            scanned,
            |blocks| self.reader.numeric.index_blocks(blocks),
        );
        let offset = lower - first.start;
        let point = extremes.map(|(min, max)| TracePoint {
            time: first.times[offset],
            first: first.values[offset],
            last: last.values[upper - 1 - last.start],
            min,
            max,
        });
        Some((upper, point))
    }
}
