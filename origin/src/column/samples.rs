//! # A View of a Column
//!
//! What readers use to look at samples without caring how they are stored.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/column/samples.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Samples`] | struct | a borrowed, copyable view of a range of a column, or of one slice |
//! | `Repr` | enum | where its samples are: one slice, or a run of chunks |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`CHUNK`], [`Iter`], [`Slices`] |
//! | Used by | [`super::Column`]; every reader of a channel |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{Iter, Slices, CHUNK};
use std::fmt;
use std::ops::{Bound, Index, RangeBounds};
use std::sync::Arc;

/// Where the samples of a view are.
enum Repr<'a, T> {
    /// One contiguous slice.
    Flat(&'a [T]),
    /// A run of chunks of a column.
    Chunked {
        /// The chunks from the one that holds the first sample; every one
        /// but the last of the column holds [`CHUNK`] samples.
        chunks: &'a [Arc<Vec<T>>],
        /// The position of the first sample in the first chunk, below
        /// [`CHUNK`].
        offset: usize,
        /// The number of samples in the view.
        len: usize,
    },
}

impl<T> Clone for Repr<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Repr<'_, T> {}

/// A borrowed view of a range of a [`Column`](super::Column), or of one slice. It is
/// `Copy`, and cutting it with [`Samples::range`] copies nothing.
///
/// It compares with slices, arrays and vectors by their items, and prints as
/// a list.
///
/// # Examples
///
/// ```
/// use octant_origin::column::Samples;
///
/// let view = Samples::from(&[1, 2, 4, 8][..]);
/// assert_eq!(view.len(), 4);
/// assert_eq!(view.partition_point(|&item| item < 3), 2);
/// assert_eq!(view.range(1..3), [2, 4]);
/// assert_eq!(view.pairs().map(|(a, b)| b - a).collect::<Vec<_>>(), [1, 2, 4]);
/// ```
pub struct Samples<'a, T> {
    /// Where the samples are.
    repr: Repr<'a, T>,
}

impl<T> Clone for Samples<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Samples<'_, T> {}

impl<'a, T> From<&'a [T]> for Samples<'a, T> {
    fn from(items: &'a [T]) -> Self {
        Self {
            repr: Repr::Flat(items),
        }
    }
}

impl<'a, T> From<&'a Vec<T>> for Samples<'a, T> {
    fn from(items: &'a Vec<T>) -> Self {
        Self::from(items.as_slice())
    }
}

impl<'a, T, const N: usize> From<&'a [T; N]> for Samples<'a, T> {
    fn from(items: &'a [T; N]) -> Self {
        Self::from(items.as_slice())
    }
}

impl<'a, T> Samples<'a, T> {
    /// Returns the view of `len` samples that start `offset` samples into
    /// the first of `chunks`.
    pub(super) fn of_chunks(chunks: &'a [Arc<Vec<T>>], offset: usize, len: usize) -> Self {
        if len == 0 {
            return Self::from(&[][..]);
        }
        let skip = offset / CHUNK;
        Self {
            repr: Repr::Chunked {
                chunks: &chunks[skip..],
                offset: offset % CHUNK,
                len,
            },
        }
    }

    /// Returns the number of samples.
    #[must_use]
    pub fn len(&self) -> usize {
        match self.repr {
            Repr::Flat(items) => items.len(),
            Repr::Chunked { len, .. } => len,
        }
    }

    /// Returns `true` when there are no samples.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns the sample at `index`, if in bounds.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&'a T> {
        match self.repr {
            Repr::Flat(items) => items.get(index),
            Repr::Chunked {
                chunks,
                offset,
                len,
            } => {
                if index >= len {
                    return None;
                }
                let position = offset + index;
                chunks.get(position / CHUNK)?.get(position % CHUNK)
            }
        }
    }

    /// Returns the first sample.
    #[must_use]
    pub fn first(&self) -> Option<&'a T> {
        self.get(0)
    }

    /// Returns the last sample.
    #[must_use]
    pub fn last(&self) -> Option<&'a T> {
        self.get(self.len().checked_sub(1)?)
    }

    /// Returns the samples in `range`, with no copy.
    ///
    /// # Panics
    ///
    /// When the range is reversed or reaches past the end, as slicing does.
    #[must_use]
    pub fn range(&self, range: impl RangeBounds<usize>) -> Samples<'a, T> {
        let start = match range.start_bound() {
            Bound::Included(&start) => start,
            Bound::Excluded(&start) => start + 1,
            Bound::Unbounded => 0,
        };
        let end = match range.end_bound() {
            Bound::Included(&end) => end + 1,
            Bound::Excluded(&end) => end,
            Bound::Unbounded => self.len(),
        };
        assert!(
            start <= end && end <= self.len(),
            "range {start}..{end} is out of bounds for {} samples",
            self.len()
        );
        if start == end {
            return Samples::from(&[][..]);
        }
        match self.repr {
            Repr::Flat(items) => Samples::from(&items[start..end]),
            Repr::Chunked { chunks, offset, .. } => {
                Samples::of_chunks(chunks, offset + start, end - start)
            }
        }
    }

    /// Returns the number of leading samples for which `predicate` holds,
    /// when it holds for a prefix and for nothing after it: a binary search
    /// over the chunks' first samples, then within one chunk.
    #[must_use]
    pub fn partition_point(&self, mut predicate: impl FnMut(&T) -> bool) -> usize {
        let (mut low, mut high) = (0, self.piece_count());
        while low < high {
            let middle = low + (high - low) / 2;
            match self.piece(middle).first() {
                Some(first) if predicate(first) => low = middle + 1,
                _ => high = middle,
            }
        }
        if low == 0 {
            return 0;
        }
        self.piece_start(low - 1) + self.piece(low - 1).partition_point(predicate)
    }

    /// Returns what [`Samples::partition_point`] does, looked for from the last
    /// sample back in steps that grow: at once when it is near the end, as for
    /// what a live column was given last.
    #[must_use]
    pub fn partition_point_back(&self, mut predicate: impl FnMut(&T) -> bool) -> usize {
        let (mut end, mut length) = (self.len(), 1);
        let start = loop {
            let Some(start) = end.checked_sub(length) else {
                break 0;
            };
            if self.get(start).is_none_or(&mut predicate) {
                break start;
            }
            (end, length) = (start, length.saturating_mul(2));
        };
        start + self.range(start..end).partition_point(predicate)
    }

    /// Returns the samples, in order.
    #[must_use]
    pub fn iter(&self) -> Iter<'a, T> {
        Iter::of(*self)
    }

    /// Returns the contiguous pieces of the view, in order: one slice for a
    /// view of one slice, one per chunk otherwise. Hot loops use these.
    #[must_use]
    pub fn slices(&self) -> Slices<'a, T> {
        Slices::of(*self)
    }

    /// Returns every two neighbouring samples, in order, **including the pair
    /// that straddles two chunks**: one fewer than there are samples, and
    /// none for fewer than two. Each chunk's pairs are those of a slice, and
    /// the one pair between two chunks is made on its own, so a loop over
    /// the pairs costs what it does over a slice.
    pub fn pairs(&self) -> impl Iterator<Item = (&'a T, &'a T)> {
        let mut before: Option<&'a T> = None;
        self.slices().flat_map(move |piece| {
            let straddling = before.zip(piece.first());
            before = piece.last();
            straddling
                .into_iter()
                .chain(piece.windows(2).map(|pair| (&pair[0], &pair[1])))
        })
    }

    /// Returns whether the samples are in ascending order, equal ones
    /// allowed; a view of fewer than two is.
    #[must_use]
    pub fn is_sorted(&self) -> bool
    where
        T: PartialOrd,
    {
        self.pairs().all(|(a, b)| a <= b)
    }

    /// Returns whether this view and `other` are the same samples of the same
    /// storage, as two channels that share a time column are: the same length
    /// and offset, and **every** chunk shared. Two clones that went on apart
    /// share their first chunks and not their last, so the last is looked at
    /// first.
    #[must_use]
    pub fn shares_storage(&self, other: &Samples<'_, T>) -> bool {
        match (self.repr, other.repr) {
            (Repr::Flat(mine), Repr::Flat(theirs)) => {
                mine.len() == theirs.len() && std::ptr::eq(mine.as_ptr(), theirs.as_ptr())
            }
            (
                Repr::Chunked {
                    chunks: mine,
                    offset,
                    len,
                },
                Repr::Chunked {
                    chunks: theirs,
                    offset: theirs_offset,
                    len: theirs_len,
                },
            ) => {
                let used = (offset + len).div_ceil(CHUNK);
                offset == theirs_offset
                    && len == theirs_len
                    && mine[..used]
                        .iter()
                        .zip(&theirs[..used])
                        .rev()
                        .all(|(a, b)| Arc::ptr_eq(a, b))
            }
            _ => false,
        }
    }

    /// Copies the samples into a vector.
    #[must_use]
    pub fn to_vec(&self) -> Vec<T>
    where
        T: Clone,
    {
        let mut copy = Vec::with_capacity(self.len());
        for piece in self.slices() {
            copy.extend_from_slice(piece);
        }
        copy
    }

    /// Returns how many contiguous pieces the view has.
    pub(crate) fn piece_count(&self) -> usize {
        match self.repr {
            Repr::Flat(items) => usize::from(!items.is_empty()),
            Repr::Chunked { offset, len, .. } => {
                if len == 0 {
                    0
                } else {
                    (offset + len - 1) / CHUNK + 1
                }
            }
        }
    }

    /// Returns piece `index`, which is not empty.
    pub(crate) fn piece(&self, index: usize) -> &'a [T] {
        match self.repr {
            Repr::Flat(items) => items,
            Repr::Chunked {
                chunks,
                offset,
                len,
            } => {
                let chunk: &'a [T] = &chunks[index];
                let start = if index == 0 { offset } else { 0 };
                let end = chunk.len().min(offset + len - index * CHUNK);
                &chunk[start..end]
            }
        }
    }

    /// Returns the index in the view of the first sample of piece `index`.
    pub(crate) fn piece_start(&self, index: usize) -> usize {
        match self.repr {
            Repr::Flat(_) => 0,
            Repr::Chunked { offset, .. } => {
                if index == 0 {
                    0
                } else {
                    index * CHUNK - offset
                }
            }
        }
    }
}

impl<T> Index<usize> for Samples<'_, T> {
    type Output = T;

    /// Returns the sample at `index`.
    ///
    /// # Panics
    ///
    /// When `index` is out of bounds, as a slice does.
    fn index(&self, index: usize) -> &T {
        match self.get(index) {
            Some(item) => item,
            None => panic!("index {index} is out of bounds for {} samples", self.len()),
        }
    }
}

impl<'a, T> IntoIterator for Samples<'a, T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Iter<'a, T> {
        self.iter()
    }
}

impl<'a, T> IntoIterator for &Samples<'a, T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Iter<'a, T> {
        self.iter()
    }
}

impl<T: fmt::Debug> fmt::Debug for Samples<'_, T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_list().entries(self.iter()).finish()
    }
}

impl<T: PartialEq<U>, U> PartialEq<[U]> for Samples<'_, T> {
    fn eq(&self, other: &[U]) -> bool {
        self.len() == other.len() && self.iter().zip(other).all(|(a, b)| a == b)
    }
}

impl<T: PartialEq<U>, U> PartialEq<&[U]> for Samples<'_, T> {
    fn eq(&self, other: &&[U]) -> bool {
        *self == **other
    }
}

impl<T: PartialEq<U>, U, const N: usize> PartialEq<[U; N]> for Samples<'_, T> {
    fn eq(&self, other: &[U; N]) -> bool {
        *self == other[..]
    }
}

impl<T: PartialEq<U>, U, const N: usize> PartialEq<&[U; N]> for Samples<'_, T> {
    fn eq(&self, other: &&[U; N]) -> bool {
        *self == other[..]
    }
}

impl<T: PartialEq<U>, U> PartialEq<Vec<U>> for Samples<'_, T> {
    fn eq(&self, other: &Vec<U>) -> bool {
        *self == other[..]
    }
}

impl<'b, T: PartialEq<U>, U> PartialEq<Samples<'b, U>> for Samples<'_, T> {
    fn eq(&self, other: &Samples<'b, U>) -> bool {
        self.len() == other.len() && self.iter().zip(other.iter()).all(|(a, b)| a == b)
    }
}
