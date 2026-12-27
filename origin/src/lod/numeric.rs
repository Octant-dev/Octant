//! # Level of Detail: Numbers
//!
//! A channel's values as numbers, with the indexes that answer a range of them,
//! in chunks that line up with the channel's own.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/lod/numeric.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Numeric`] | struct | the values as `f64`, the indexes of each chunk, and a pyramid over the chunks' summaries; a full chunk's sums close when the next sample arrives |
//! | [`NumericIndex`] | struct | the minimum and maximum of a range |
//! | [`NumericSums`] | struct | the sums of a range of blocks |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Column`], [`Samples`]; [`MinMaxIndex`], [`SumIndex`]; [`crate::pyramid`] |
//! | Used by | [`Channel::numeric`] holds it; [`super::visible_points`], [`crate::kept`], [`crate::compute`], [`crate::watch`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::min_max::{extremes_in, scan_over, MinMaxIndex};
use super::{gallop, BLOCK};
use crate::channel::StoredData;
use crate::column::{Column, Samples, CHUNK};
use crate::pyramid::{Merge, Pyramid};
use crate::sums::{SumIndex, Sums};
use crate::{Channel, DataView, Timestamp};
use std::ops::Range;
use std::sync::Arc;

/// The blocks of one chunk of the numeric view.
pub(super) const BLOCKS_PER_CHUNK: usize = CHUNK / BLOCK;

/// What the numeric view holds of one chunk of the channel: the time of the
/// first sample of each block, and the min/max and sums indexes over the
/// chunk's blocks. A chunk that is full never changes again once its sums
/// are closed.
#[derive(Clone, Debug, Default)]
pub(super) struct NumChunk {
    /// How many samples of the chunk the indexes were made from.
    pub(super) covered: usize,
    /// The time of the first sample of each block of the chunk.
    pub(super) block_starts: Vec<Timestamp>,
    /// The minima and maxima of the chunk's complete blocks.
    pub(super) index: MinMaxIndex,
    /// The sums of the chunk's complete blocks. The last block of a full
    /// chunk is complete only when the next chunk's first sample exists.
    sums: SumIndex,
}

impl NumChunk {
    /// Brings the chunk up to date with its `values` and `times`, which are
    /// the chunk as it is now.
    fn extend(&mut self, values: &[f64], times: &[Timestamp]) {
        self.index.extend(values);
        self.sums.extend(values, times);
        let wanted = times.len().div_ceil(BLOCK);
        self.block_starts
            .extend((self.block_starts.len()..wanted).map(|block| times[block * BLOCK]));
        self.covered = times.len();
    }

    /// Returns whether every block's min/max is in: the chunk is full.
    fn full(&self) -> bool {
        self.index.blocks() == BLOCKS_PER_CHUNK
    }

    /// Returns whether every block's sums are in: the chunk is full and the
    /// sample after it exists.
    fn closed(&self) -> bool {
        self.sums.blocks() == BLOCKS_PER_CHUNK
    }
}

/// A channel's values as `f64`, with their indexes, in chunks that line up
/// with the channel's own. Built once, on the first query that needs it.
///
/// A float channel's values are read from its own column; the values of the
/// other types are converted once, into a column of their own with the same
/// chunks. Each chunk holds the indexes over its blocks; over the chunks a
/// small pyramid holds their summaries, so a range that spans chunks costs
/// the two partial chunks and `O(log chunks)`. A full chunk's last block has
/// the interval to the next chunk's first sample in its sums, so until that
/// sample exists the chunk is not closed, its last block is scanned when
/// queried, and its summary is not in the pyramid of the sums.
#[derive(Clone, Debug)]
pub struct Numeric {
    /// Converted values for non-float channels; `None` for float channels,
    /// whose own column is used.
    converted: Option<Column<f64>>,
    /// The indexes of each chunk of the channel, oldest first.
    pub(super) chunks: Vec<Arc<NumChunk>>,
    /// The samples of the first chunk that the channel dropped, as in its
    /// columns: a multiple of [`BLOCK`], so the blocks stay aligned.
    pub(super) head: usize,
    /// The samples the view covers.
    pub(super) len: usize,
    /// The min/max of each full chunk.
    full: Pyramid<(f64, f64)>,
    /// The sums of each closed chunk.
    closed: Pyramid<Sums>,
}

impl Numeric {
    /// Builds the numeric view of a channel's columns, or `None` for text.
    pub(crate) fn build(data: &StoredData, times: &Column<Timestamp>) -> Option<Self> {
        let converted = match data {
            StoredData::Float(_) => None,
            StoredData::Integer(values) => Some(values.map(|&v| v as f64)),
            StoredData::Boolean(values) => Some(values.map(|&v| f64::from(u8::from(v)))),
            StoredData::State { codes, .. } => Some(codes.map(|&v| f64::from(v))),
            StoredData::Text(_) => return None,
        };
        let mut numeric = Self {
            converted: None,
            chunks: Vec::new(),
            head: times.head(),
            len: times.len(),
            full: Pyramid::default(),
            closed: Pyramid::default(),
        };
        numeric.sync(numbers(converted.as_ref(), data)?, times);
        numeric.converted = converted;
        Some(numeric)
    }

    /// Brings the view up to date after samples were appended to a channel,
    /// whose columns held `old_len` samples before. Costs `O(appended)`;
    /// nothing already built is recomputed, and a chunk is copied only when a
    /// snapshot shares it and it is the open one.
    pub(crate) fn extend(&mut self, data: &StoredData, times: &Column<Timestamp>, old_len: usize) {
        if let Some(converted) = &mut self.converted {
            match data {
                StoredData::Integer(values) => append(converted, values, old_len, |v| v as f64),
                StoredData::Boolean(values) => {
                    append(converted, values, old_len, |v| f64::from(u8::from(v)));
                }
                StoredData::State { codes, .. } => append(converted, codes, old_len, f64::from),
                StoredData::Float(_) | StoredData::Text(_) => {}
            }
        }
        let converted = self.converted.take();
        if let Some(values) = numbers(converted.as_ref(), data) {
            self.sync(values, times);
        }
        self.converted = converted;
    }

    /// Reserves the open chunk of the converted values, if there are any.
    pub(crate) fn reserve_open_chunk(&mut self) {
        if let Some(converted) = &mut self.converted {
            converted.reserve_open_chunk();
        }
    }

    /// Brings the chunks up to date with the columns: the indexes of the
    /// chunks that grew or came, the sums of a chunk that the first sample
    /// of the next closes, and the summaries over the chunks.
    fn sync(&mut self, values: &Column<f64>, times: &Column<Timestamp>) {
        self.head = times.head();
        self.len = times.len();
        let wanted = (self.head + self.len).div_ceil(CHUNK);
        let (value_chunks, time_chunks) = (values.chunks(), times.chunks());
        for at in self.chunks.len().saturating_sub(1)..wanted {
            if at >= self.chunks.len() {
                self.chunks.push(Arc::default());
            }
            let (chunk_values, chunk_times) = (&value_chunks[at][..], &time_chunks[at][..]);
            if self.chunks[at].covered != chunk_times.len() {
                Arc::make_mut(&mut self.chunks[at]).extend(chunk_values, chunk_times);
            }
            if at > 0 && !chunk_times.is_empty() && !self.chunks[at - 1].closed() {
                let after = (chunk_times[0], chunk_values[0]);
                Arc::make_mut(&mut self.chunks[at - 1]).sums.close(
                    &value_chunks[at - 1][..],
                    &time_chunks[at - 1][..],
                    after,
                );
            }
        }
        // The summaries go on from the last chunk they hold: the chunks before
        // it are full, and closed, for good, so only the chunks after are
        // looked at.
        while let Some(chunk) = self
            .chunks
            .get(self.full.leaves())
            .filter(|chunk| chunk.full())
        {
            self.full
                .push(chunk.index.blocks_range(0..BLOCKS_PER_CHUNK));
        }
        while let Some(chunk) = self
            .chunks
            .get(self.closed.leaves())
            .filter(|chunk| chunk.closed())
        {
            self.closed
                .push(chunk.sums.blocks_sums(0..BLOCKS_PER_CHUNK));
        }
    }

    /// Brings the view up to date after the first `count` samples of a
    /// channel were removed, `count` being a multiple of [`BLOCK`] so the
    /// blocks stay aligned. The chunks the head passes are let go of, and the
    /// summaries over the chunks that remain are grouped again from their
    /// leaves: `O(chunks)`, none of them read. Nothing is recomputed from
    /// samples and no sample moves.
    pub(crate) fn drop_front(&mut self, count: usize) {
        if let Some(converted) = &mut self.converted {
            converted.drop_front(count);
        }
        self.len = self.len.saturating_sub(count);
        self.head += count;
        let freed = self.head / CHUNK;
        if freed > 0 {
            self.head %= CHUNK;
            self.chunks.drain(..freed.min(self.chunks.len()));
            // The chunks that remain keep their place in the summaries, which
            // lose the leaves of the chunks let go of and are grouped again
            // from the leaves that are left: no chunk is read.
            self.full.drop_front(freed);
            self.closed.drop_front(freed);
        }
    }

    /// Returns the values, borrowing the channel's own column when it is
    /// already `f64`.
    #[must_use]
    pub(crate) fn values<'a>(&'a self, channel: &'a Channel) -> Samples<'a, f64> {
        match (&self.converted, channel.data()) {
            (Some(values), _) => values.view(),
            (None, DataView::Float(values)) => values,
            (None, _) => Samples::from(&[][..]),
        }
    }

    /// Returns the position, counted in blocks from the first sample, of the
    /// first block at or after block `from` whose first sample is not before
    /// `boundary` (nanoseconds), or the number of blocks when there is none:
    /// the block starts are searched outward from `from`, the next column
    /// edge being usually near, one chunk's at a time.
    pub(crate) fn block_gallop(&self, from: usize, boundary: i64) -> usize {
        let shift = self.head / BLOCK;
        let total = self.len.div_ceil(BLOCK);
        let mut position = from.min(total) + shift;
        while let Some(chunk) = self.chunks.get(position / BLOCKS_PER_CHUNK) {
            let starts =
                &chunk.block_starts[(position % BLOCKS_PER_CHUNK).min(chunk.block_starts.len())..];
            match starts.last() {
                None => break,
                Some(last) if last.as_nanos() < boundary => position += starts.len(),
                Some(_) => {
                    position += gallop(starts, boundary);
                    break;
                }
            }
        }
        position - shift
    }

    /// Returns the time of the first sample of every block.
    #[cfg(test)]
    pub(crate) fn block_starts(&self) -> Vec<Timestamp> {
        self.chunks
            .iter()
            .flat_map(|chunk| chunk.block_starts.iter().copied())
            .skip(self.head / BLOCK)
            .collect()
    }

    /// Returns the bytes the view holds beyond the channel's own columns:
    /// converted values, the indexes and the block start times, from their
    /// lengths.
    pub(crate) fn used_bytes(&self) -> usize {
        self.converted.as_ref().map_or(0, Column::used_bytes)
            + self
                .chunks
                .iter()
                .map(|chunk| {
                    chunk.index.used_bytes()
                        + chunk.sums.used_bytes()
                        + chunk.block_starts.len() * std::mem::size_of::<Timestamp>()
                })
                .sum::<usize>()
            + self.full.entries() * std::mem::size_of::<(f64, f64)>()
            + self.closed.entries() * crate::sums::LEAF_BYTES
    }

    /// Returns the bytes the view has room for beyond the channel's own
    /// columns, as allocated: what the memory bound is checked against.
    pub(crate) fn capacity_bytes(&self) -> usize {
        self.converted.as_ref().map_or(0, Column::capacity_bytes)
            + self
                .chunks
                .iter()
                .map(|chunk| {
                    chunk.index.capacity_bytes()
                        + chunk.sums.capacity_bytes()
                        + chunk.block_starts.capacity() * std::mem::size_of::<Timestamp>()
                })
                .sum::<usize>()
            + self.full.capacity() * std::mem::size_of::<(f64, f64)>()
            + self.closed.capacity() * crate::sums::LEAF_BYTES
    }

    /// Returns the min/max index.
    #[must_use]
    pub fn index(&self) -> NumericIndex<'_> {
        NumericIndex { numeric: self }
    }

    /// Returns the sums that range statistics are read from.
    #[must_use]
    pub fn sums(&self) -> NumericSums<'_> {
        NumericSums { numeric: self }
    }

    /// Returns the `(min, max)` of the complete blocks in `blocks` (counted
    /// from the first sample).
    pub(super) fn index_blocks(&self, blocks: Range<usize>) -> (f64, f64) {
        self.merged_blocks(
            blocks,
            |chunk, within| chunk.index.blocks_range(within),
            &self.full,
        )
    }

    /// Returns the merge of the complete blocks in `blocks` (counted from the
    /// first sample), each partial chunk from its own index through `within`
    /// and the chunks wholly inside from `whole`.
    fn merged_blocks<T: Merge>(
        &self,
        blocks: Range<usize>,
        within: impl Fn(&NumChunk, Range<usize>) -> T,
        whole: &Pyramid<T>,
    ) -> T {
        let shift = self.head / BLOCK;
        let (start, end) = (blocks.start + shift, blocks.end + shift);
        if start >= end {
            return T::EMPTY;
        }
        let (first, last) = (start / BLOCKS_PER_CHUNK, (end - 1) / BLOCKS_PER_CHUNK);
        if first == last {
            let from = start % BLOCKS_PER_CHUNK;
            return within(&self.chunks[first], from..from + (end - start));
        }
        let mut total = T::EMPTY;
        let mut whole_from = first;
        if start % BLOCKS_PER_CHUNK != 0 {
            total = total.merge(within(
                &self.chunks[first],
                start % BLOCKS_PER_CHUNK..BLOCKS_PER_CHUNK,
            ));
            whole_from += 1;
        }
        let tail = end % BLOCKS_PER_CHUNK;
        let whole_to = if tail == 0 { last + 1 } else { last };
        if whole_from < whole_to {
            total = total.merge(whole.range(whole_from..whole_to));
        }
        if tail != 0 {
            total = total.merge(within(&self.chunks[last], 0..tail));
        }
        total
    }
}

/// Appends to `converted` what `number` makes of the `values` from the one at
/// `from` on.
fn append<T: Copy>(
    converted: &mut Column<f64>,
    values: &Column<T>,
    from: usize,
    number: impl Fn(T) -> f64,
) {
    for piece in values.view().range(from..).slices() {
        converted.extend_iter(piece.iter().map(|&value| number(value)));
    }
}

/// Returns the numbers of a channel's columns: the converted values, or the
/// float column itself, or `None` for text.
fn numbers<'a>(
    converted: Option<&'a Column<f64>>,
    data: &'a StoredData,
) -> Option<&'a Column<f64>> {
    match (converted, data) {
        (Some(values), _) | (None, StoredData::Float(values)) => Some(values),
        _ => None,
    }
}

/// The min/max index of a [`Numeric`]: what [`MinMaxIndex`] is for a slice,
/// for the whole of a channel's chunks.
#[derive(Clone, Copy, Debug)]
pub struct NumericIndex<'a> {
    /// The view it reads.
    numeric: &'a Numeric,
}

impl NumericIndex<'_> {
    /// Returns the `(min, max)` of `values[range]`, ignoring `NaN`, or `None`
    /// when the range holds no number. `values` must be the channel's values
    /// as [`Numeric::values`] gives them.
    #[must_use]
    pub fn range<'v>(
        &self,
        values: impl Into<Samples<'v, f64>>,
        range: Range<usize>,
    ) -> Option<(f64, f64)> {
        let values = values.into();
        let end = range.end.min(values.len());
        let start = range.start.min(end);
        extremes_in(
            start..end,
            self.numeric.len / BLOCK,
            |part| scan_over(values.range(part)),
            |blocks| self.numeric.index_blocks(blocks),
        )
    }

    /// Returns how many complete blocks the index holds, counted from its
    /// chunks.
    #[cfg(test)]
    pub(crate) fn indexed_blocks(self) -> usize {
        self.numeric
            .chunks
            .iter()
            .map(|chunk| chunk.index.blocks())
            .sum::<usize>()
            .saturating_sub(self.numeric.head / BLOCK)
    }
}

/// The sums index of a [`Numeric`]: what [`SumIndex`] is for a slice, for the
/// whole of a channel's chunks.
#[derive(Clone, Copy, Debug)]
pub struct NumericSums<'a> {
    /// The view it reads.
    numeric: &'a Numeric,
}

impl NumericSums<'_> {
    /// Returns how many complete blocks a channel of this length has: the
    /// last block of a full chunk is complete when the next chunk's first
    /// sample exists, and so is every block that a sample follows.
    #[must_use]
    pub fn blocks(&self) -> usize {
        SumIndex::complete_blocks(self.numeric.len)
    }

    /// Returns the sums of the complete blocks in `range` (counted from the
    /// first sample), the largest aligned group at each step inside a chunk
    /// and over the chunks that lie wholly in it.
    #[must_use]
    pub fn blocks_sums(&self, range: Range<usize>) -> Sums {
        self.numeric.merged_blocks(
            range,
            |chunk, within| chunk.sums.blocks_sums(within),
            &self.numeric.closed,
        )
    }

    /// Returns how many complete blocks the sums hold, counted from the
    /// chunks, and whether it is what [`NumericSums::blocks`] says.
    #[cfg(test)]
    pub(crate) fn held_blocks(self) -> usize {
        self.numeric
            .chunks
            .iter()
            .map(|chunk| chunk.sums.blocks())
            .sum::<usize>()
            .saturating_sub(self.numeric.head / BLOCK)
    }
}
