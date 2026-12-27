//! # Chunked Column
//!
//! A column of samples held in chunks of [`CHUNK`] samples, and [`Samples`],
//! the borrowed view that readers use to look at a column without caring how
//! it is stored. A column grows by appending to its last chunk, loses its
//! oldest samples by letting go of whole chunks (no sample moves), and is
//! copied as a snapshot that shares every chunk it does not write.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/column.rs` | Core | Arturo de los Rios | 2026-12-14 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`CHUNK`] | const | the samples in a full chunk, 8 192, a power of two and a multiple of [`crate::lod::BLOCK`] |
//! | [`Column`] | struct | the chunks and the count of dropped samples in the first one; push, extend, drop the front (keeping a freed chunk for the next when fed live), snapshot by `clone` |
//! | [`Samples`] | struct | a borrowed, copyable view of a range of a column, or of one slice: `get`, `range`, `partition_point`, `partition_point_back`, `iter`, `slices`, `pairs`, `to_vec` |
//! | [`Slices`] | struct | the contiguous pieces of a view, in order, from either end |
//! | [`Iter`] | struct | the items of a view, in order, from either end |
//! | `SharedColumns` | struct | columns given out by their values, equal ones once |
//! | `samples`, `iter`, `shared` | modules | [`Samples`]; [`Slices`] and [`Iter`]; `SharedColumns` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::lod::BLOCK`], `std` |
//! | Used by | [`crate::channel`] (the time and value columns, and the transitions; its readers receive [`Samples`]), [`crate::lod`] (the converted values and the chunks of the numeric view) |
//!
//! ## Design
//!
//! **Shape.** Every chunk but the last holds exactly [`CHUNK`] samples and is
//! never written again. The last chunk grows like a `Vec`, but never reserves
//! past [`CHUNK`]. [`Column::reserve_open_chunk`] reserves it whole at once,
//! for a column that is being fed live; a column built from a file keeps an
//! exact-sized last chunk. A column of `n` samples is then a position
//! `head + i` in `chunks[(head + i) / CHUNK][(head + i) % CHUNK]`, which is a
//! shift and a mask.
//!
//! **Snapshots.** Chunks are `Arc`s, so `clone` copies a handful of
//! pointers, and a clone and its original share every chunk. A write goes
//! through `Arc::make_mut` on the last chunk only, so a snapshot that shares
//! it costs the writer one chunk's copy, never the column's. The copy of a
//! reserved open chunk is reserved again.
//!
//! **Dropping the front.** [`Column::drop_front`] only advances `head` and
//! frees the chunks that `head` has passed: `O(chunks freed)`. A column that is
//! fed live ([`Column::reserve_open_chunk`]) keeps one freed chunk that nothing
//! shares, emptied, and opens its next chunk in it, so a column that is fed and
//! trimmed all the time asks the allocator for no memory and gives none back;
//! the spare counts in [`Column::capacity`], and a clone does not take it.
//!
//! **Views.** A [`Samples`] is either one slice (what a column of one chunk,
//! or a `Vec`, is) or a run of chunks with the offset of its first sample.
//! Hot loops take [`Samples::slices`] and work on plain slices; a loop that
//! needs a sample with its neighbour takes [`Samples::pairs`], which includes
//! the pair that straddles two chunks, which `windows(2)` on each slice would
//! lose.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod iter;
mod samples;
mod shared;
#[cfg(test)]
#[allow(
    clippy::cast_possible_truncation,
    reason = "the test sizes are a few chunks, far below u32::MAX"
)]
mod tests;

pub use iter::{Iter, Slices};
pub use samples::Samples;
pub(crate) use shared::SharedColumns;

use crate::lod::BLOCK;
use std::sync::Arc;

/// The samples in a full chunk. A power of two, so that a position splits
/// into a chunk and an offset by a shift and a mask, and a multiple of
/// [`BLOCK`], so that no block of an index straddles two chunks.
pub const CHUNK: usize = 8_192;

const _: () = assert!(
    CHUNK.is_power_of_two() && CHUNK.is_multiple_of(BLOCK),
    "a chunk is a power of two and a whole number of blocks"
);

/// The least a growing open chunk reserves at once.
const FIRST_RESERVE: usize = 4;

/// A column of samples in chunks of [`CHUNK`]. See the module documentation.
///
/// `Clone` is a snapshot: the clone and the original share their chunks, and
/// a later write to either copies at most the open chunk.
///
/// # Examples
///
/// ```
/// use octant_origin::column::{Column, CHUNK};
///
/// let mut column = Column::from_vec((0..CHUNK as u32 + 1).collect());
/// let snapshot = column.clone();
/// column.push(7);
/// assert_eq!(snapshot.len(), CHUNK + 1);
/// assert_eq!(column.len(), CHUNK + 2);
/// assert_eq!(column.view().last(), Some(&7));
/// ```
#[derive(Debug)]
pub struct Column<T> {
    /// The chunks, oldest first. All but the last hold exactly [`CHUNK`].
    chunks: Vec<Arc<Vec<T>>>,
    /// The samples of the first chunk that were dropped; less than
    /// [`CHUNK`], and at most the first chunk's length.
    head: usize,
    /// Whether a chunk that [`Column::drop_front`] lets go of, and nothing
    /// shares, is kept as the next open chunk: see [`Column::keep_freed_chunk`].
    recycling: bool,
    /// The chunk that was let go of, emptied and still holding its room, for
    /// the next chunk to be opened in; never shared, never cloned.
    spare: Option<Vec<T>>,
}

impl<T> Clone for Column<T> {
    fn clone(&self) -> Self {
        Self {
            chunks: self.chunks.clone(),
            head: self.head,
            recycling: self.recycling,
            spare: None,
        }
    }
}

impl<T> Default for Column<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Column<T> {
    /// Returns an empty column.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            chunks: Vec::new(),
            head: 0,
            recycling: false,
            spare: None,
        }
    }

    /// Returns the number of samples.
    #[must_use]
    pub fn len(&self) -> usize {
        self.chunks.last().map_or(0, |last| {
            (self.chunks.len() - 1) * CHUNK + last.len() - self.head
        })
    }

    /// Returns `true` when the column has no samples.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns a view of the whole column.
    #[must_use]
    pub fn view(&self) -> Samples<'_, T> {
        Samples::of_chunks(&self.chunks, self.head, self.len())
    }

    /// Returns the chunks, oldest first. The first one starts [`Column::head`]
    /// samples in.
    #[must_use]
    pub fn chunks(&self) -> &[Arc<Vec<T>>] {
        &self.chunks
    }

    /// Returns how many samples of the first chunk were dropped.
    #[must_use]
    pub fn head(&self) -> usize {
        self.head
    }

    /// Returns the samples the chunks have room for: what the column has
    /// allocated, as the allocator was asked for it (not a count of the
    /// samples it holds).
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.chunks
            .iter()
            .map(|chunk| chunk.capacity())
            .chain(self.spare.as_ref().map(Vec::capacity))
            .sum()
    }

    /// Returns the bytes the column has allocated: [`Column::capacity`] in
    /// bytes. A text counts its handle, not its letters.
    #[must_use]
    pub fn capacity_bytes(&self) -> usize {
        self.capacity() * size_of::<T>()
    }

    /// Returns the bytes of the largest chunk: no single allocation of the
    /// column is larger.
    #[must_use]
    pub fn largest_chunk_bytes(&self) -> usize {
        let largest = self.chunks.iter().map(|chunk| chunk.capacity()).max();
        largest.unwrap_or(0) * size_of::<T>()
    }

    /// Returns the bytes the samples take, whatever was allocated for them.
    #[must_use]
    pub fn used_bytes(&self) -> usize {
        self.len() * size_of::<T>()
    }

    /// Returns the column that has each chunk of this one mapped by `convert`
    /// and the same head, so its chunks line up with this column's. The
    /// samples already dropped from the first chunk are mapped too.
    pub(crate) fn map<U>(&self, convert: impl Fn(&T) -> U) -> Column<U> {
        Column {
            chunks: self
                .chunks
                .iter()
                .map(|chunk| Arc::new(chunk.iter().map(&convert).collect()))
                .collect(),
            head: self.head,
            recycling: false,
            spare: None,
        }
    }

    /// Drops the first `count` samples, or all of them if there are fewer,
    /// and returns how many were dropped. Frees each chunk that was passed
    /// whole (a column that [keeps a freed chunk](Column::keep_freed_chunk)
    /// keeps one that nothing shares); no sample moves.
    pub fn drop_front(&mut self, count: usize) -> usize {
        let count = count.min(self.len());
        self.head += count;
        // A chunk is freed once passed whole. The last chunk, when it is not
        // full, is the open one: it stays, even with every sample dropped.
        let freed = self.head / CHUNK;
        if freed > 0 {
            for chunk in self.chunks.drain(..freed) {
                if !self.recycling || self.spare.is_some() {
                    continue;
                }
                // A full chunk has the room of a whole one; one a snapshot
                // still reads is not ours to write.
                if let Ok(mut chunk) = Arc::try_unwrap(chunk) {
                    if chunk.capacity() == CHUNK {
                        chunk.clear();
                        self.spare = Some(chunk);
                    }
                }
            }
            self.head -= freed * CHUNK;
        }
        count
    }

    /// Makes the column keep a chunk that [`Column::drop_front`] lets go of
    /// and nothing shares, emptied, and open the next chunk in it, so a
    /// column that is fed and trimmed all the time takes no new memory for a
    /// chunk and gives none back: what the allocator is asked for stays the
    /// same, and one chunk of room (counted by [`Column::capacity`]) is kept
    /// between a trim and the chunk that fills. For a live column; a column
    /// read from a file never calls it.
    pub fn keep_freed_chunk(&mut self) {
        self.recycling = true;
    }
}

impl<T: Clone> Column<T> {
    /// Returns a column of `values`. A vector of at most [`CHUNK`] items
    /// becomes the one chunk, with no copy unless it has room to spare (then
    /// it is shrunk, so a file's last chunk is exact-sized); a longer one is
    /// split, copying one chunk at a time.
    #[must_use]
    pub fn from_vec(values: Vec<T>) -> Self {
        let chunks = if values.is_empty() {
            Vec::new()
        } else if values.len() <= CHUNK {
            // A column built whole is exact-sized, whatever the vector held.
            let mut values = values;
            values.shrink_to_fit();
            vec![Arc::new(values)]
        } else {
            values
                .chunks(CHUNK)
                .map(|piece| Arc::new(piece.to_vec()))
                .collect()
        };
        Self {
            chunks,
            head: 0,
            recycling: false,
            spare: None,
        }
    }

    /// Returns a column of `values` laid out as a column whose first `head`
    /// samples were dropped: its chunks line up with that column's, the
    /// dropped places holding a default nobody reads. It is how the values of
    /// a channel that shares the trimmed time column of another are stored.
    #[must_use]
    pub fn with_head(head: usize, values: Vec<T>) -> Self
    where
        T: Default,
    {
        let mut column = Self::new();
        column.extend_iter(std::iter::repeat_with(T::default).take(head).chain(values));
        column.head = head % CHUNK;
        let freed = head / CHUNK;
        column.chunks.drain(..freed.min(column.chunks.len()));
        column
    }

    /// Appends one sample.
    pub fn push(&mut self, value: T) {
        let chunk = self.open_chunk();
        reserve_in(chunk, 1);
        chunk.push(value);
    }

    /// Appends `items`, filling the open chunk and starting new ones.
    pub fn extend_from_slice(&mut self, mut items: &[T]) {
        while !items.is_empty() {
            let chunk = self.open_chunk();
            let (now, rest) = items.split_at((CHUNK - chunk.len()).min(items.len()));
            reserve_in(chunk, now.len());
            chunk.extend_from_slice(now);
            items = rest;
        }
    }

    /// Appends the items of `items`, filling the open chunk and starting new
    /// ones, without collecting them first.
    pub fn extend_iter(&mut self, items: impl IntoIterator<Item = T>) {
        let mut items = items.into_iter().peekable();
        while items.peek().is_some() {
            let chunk = self.open_chunk();
            let room = CHUNK - chunk.len();
            reserve_in(chunk, items.size_hint().0.clamp(1, room));
            chunk.extend(items.by_ref().take(room));
        }
    }

    /// Returns the last sample for writing, taking a private copy of its
    /// chunk when a snapshot shares it.
    pub fn last_mut(&mut self) -> Option<&mut T> {
        if self.is_empty() {
            return None;
        }
        Arc::make_mut(self.chunks.last_mut()?).last_mut()
    }

    /// Returns the first sample for writing, taking a private copy of its
    /// chunk when a snapshot shares it.
    pub fn first_mut(&mut self) -> Option<&mut T> {
        if self.is_empty() {
            return None;
        }
        let head = self.head;
        Arc::make_mut(self.chunks.first_mut()?).get_mut(head)
    }

    /// Removes and returns the last sample. A chunk this empties goes, unless
    /// it is the only one.
    pub fn pop(&mut self) -> Option<T> {
        if self.is_empty() {
            return None;
        }
        let last = self.chunks.last_mut()?;
        let item = Arc::make_mut(last).pop();
        if self.chunks.len() > 1 && self.chunks.last().is_some_and(|last| last.is_empty()) {
            self.chunks.pop();
        }
        item
    }

    /// Reserves the open chunk to [`CHUNK`] at once, opening one when the
    /// last is full or there is none: for a column that is fed live, so its
    /// appends never reallocate. It also makes the column
    /// [keep a chunk it lets go of](Column::keep_freed_chunk).
    pub fn reserve_open_chunk(&mut self) {
        self.recycling = true;
        let chunk = self.open_chunk();
        if chunk.capacity() < CHUNK {
            chunk.reserve_exact(CHUNK - chunk.len());
        }
    }

    /// Returns the last chunk for writing, after opening a new one when there
    /// is none or it is full, and after taking a private copy of it when a
    /// snapshot shares it. The copy keeps the capacity of what it copies, so a
    /// reserved open chunk is reserved again.
    fn open_chunk(&mut self) -> &mut Vec<T> {
        if self.chunks.last().is_none_or(|last| last.len() >= CHUNK) {
            let chunk = self.spare.take().unwrap_or_default();
            self.chunks.push(Arc::new(chunk));
        }
        let index = self.chunks.len() - 1;
        let chunk = &mut self.chunks[index];
        if Arc::get_mut(chunk).is_none() {
            let mut copy = Vec::with_capacity(chunk.capacity().min(CHUNK));
            copy.extend_from_slice(chunk);
            *chunk = Arc::new(copy);
        }
        // Unique now, so this never clones.
        Arc::make_mut(chunk)
    }
}

/// Makes room in an open chunk for `extra` more samples without ever
/// reserving beyond [`CHUNK`]: doubling, as a `Vec` does, but capped.
/// The chunk's length plus `extra` must not exceed [`CHUNK`].
fn reserve_in<T>(chunk: &mut Vec<T>, extra: usize) {
    if chunk.capacity() - chunk.len() < extra {
        let wanted = (chunk.len() + extra)
            .max(chunk.capacity() * 2)
            .clamp(FIRST_RESERVE, CHUNK);
        chunk.reserve_exact(wanted - chunk.len());
    }
}
