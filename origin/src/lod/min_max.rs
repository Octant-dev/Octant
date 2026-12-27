//! # Level of Detail: Minima and Maxima
//!
//! The lowest and highest value of any range of a column, without reading all
//! of it: a mipmap over blocks of samples, whose partial blocks at either end
//! are scanned.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/lod/min_max.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`MinMaxIndex`] | struct | mipmap of per-block minima and maxima over one slice of `f64`; [`MinMaxIndex::build`] in `O(n)`, [`MinMaxIndex::extend`] in `O(appended)`, [`MinMaxIndex::range`] in `O(B + log n)` |
//! | `extremes_in` | fn | the same for whatever answers the blocks and scans the ends |
//! | `scan`, `scan_over` | fn | the extremes of a slice, or of a view that crosses chunks |
//!
//! ## Design
//!
//! Leaves summarize [`BLOCK`] samples, and a mipmap over the leaves answers any run
//! of whole blocks in `O(log n)`. The partial blocks at either end are scanned (at
//! most `2 · BLOCK` samples). The index costs `2 · n / BLOCK` pairs of `f64`, about
//! 1/16 of the column it indexes. `NaN` values are ignored.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::pyramid`] (the levels); [`crate::column::Samples`] |
//! | Used by | [`super::Numeric`] (one for each chunk); the cursor and the reader of a trace's columns |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::BLOCK;
use crate::column::Samples;
use crate::pyramid::{Merge, Pyramid};
use std::ops::Range;

/// The identity for combining extremes: an empty range.
const EMPTY: (f64, f64) = (f64::INFINITY, f64::NEG_INFINITY);

/// Combines two `(min, max)` pairs.
#[inline]
fn merge(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (a.0.min(b.0), a.1.max(b.1))
}

/// Returns the `(min, max)` of `values`, ignoring `NaN`; [`EMPTY`] when none.
#[inline]
pub(super) fn scan(values: &[f64]) -> (f64, f64) {
    values
        .iter()
        .filter(|value| !value.is_nan())
        .fold(EMPTY, |extremes, &value| merge(extremes, (value, value)))
}

/// [`scan`] over a view that can cross chunks.
pub(super) fn scan_over(values: Samples<'_, f64>) -> (f64, f64) {
    values
        .slices()
        .fold(EMPTY, |extremes, piece| merge(extremes, scan(piece)))
}

impl Merge for (f64, f64) {
    const EMPTY: Self = EMPTY;

    fn merge(self, other: Self) -> Self {
        merge(self, other)
    }
}

/// Minima and maxima of an `f64` column, for range queries. It can grow with
/// its column, for live data. A channel holds one of these for each chunk of
/// its column (see [`super::Numeric`]); on its own it indexes one slice.
///
/// # Examples
///
/// ```
/// use octant_origin::lod::MinMaxIndex;
///
/// let mut values: Vec<f64> = (0..1_000).map(|i| f64::from(i % 100)).collect();
/// let mut index = MinMaxIndex::build(&values);
/// assert_eq!(index.range(&values, 150..170), Some((50.0, 69.0)));
/// assert_eq!(index.range(&values, 0..1_000), Some((0.0, 99.0)));
/// assert_eq!(index.range(&values, 10..10), None);
///
/// values.extend([500.0; 64]);
/// index.extend(&values);
/// assert_eq!(index.range(&values, 0..values.len()), Some((0.0, 500.0)));
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MinMaxIndex {
    /// A mipmap: leaf `j` summarizes the complete block `j`. Only complete
    /// blocks are stored; a partial last block is scanned when queried.
    pyramid: Pyramid<(f64, f64)>,
}

impl MinMaxIndex {
    /// Returns the bytes the summaries take, from their count.
    pub(crate) fn used_bytes(&self) -> usize {
        self.pyramid.entries() * std::mem::size_of::<(f64, f64)>()
    }

    /// Returns the bytes the summaries have room for.
    pub(crate) fn capacity_bytes(&self) -> usize {
        self.pyramid.capacity() * std::mem::size_of::<(f64, f64)>()
    }

    /// Builds the index over `values`.
    #[must_use]
    pub fn build(values: &[f64]) -> Self {
        let mut index = Self::default();
        index.extend(values);
        index
    }

    /// Brings the index up to date with `values`, which must be the column it
    /// was built from with samples appended. Costs `O(appended)` amortized.
    pub fn extend(&mut self, values: &[f64]) {
        for block in self.pyramid.leaves()..values.len() / BLOCK {
            self.pyramid
                .push(scan(&values[block * BLOCK..(block + 1) * BLOCK]));
        }
    }

    /// Returns how many complete blocks the index covers.
    #[inline]
    pub(crate) fn blocks(&self) -> usize {
        self.pyramid.leaves()
    }

    /// Returns the `(min, max)` of the complete blocks in `range`.
    #[inline]
    pub(crate) fn blocks_range(&self, range: Range<usize>) -> (f64, f64) {
        self.pyramid.range(range)
    }

    /// Returns the `(min, max)` of `values[range]`, ignoring `NaN`, or `None`
    /// when the range holds no number. `values` must be the column the index
    /// was built from.
    #[must_use]
    pub fn range(&self, values: &[f64], range: Range<usize>) -> Option<(f64, f64)> {
        let end = range.end.min(values.len());
        let start = range.start.min(end);
        extremes_in(
            start..end,
            self.pyramid.leaves(),
            |part| scan(&values[part]),
            |blocks| self.pyramid.range(blocks),
        )
    }
}

/// Returns the `(min, max)` of the samples in `range`, ignoring `NaN`, or
/// `None` when the range holds no number: the whole blocks of the range (of
/// which `indexed` are summarized) from `blocks`, the partial blocks at either
/// end from `scanned`.
#[inline]
pub(super) fn extremes_in(
    range: Range<usize>,
    indexed: usize,
    scanned: impl Fn(Range<usize>) -> (f64, f64),
    blocks: impl Fn(Range<usize>) -> (f64, f64),
) -> Option<(f64, f64)> {
    let (start, end) = (range.start, range.end);
    let first_whole = start.div_ceil(BLOCK);
    let last_whole = (end / BLOCK).min(indexed);
    let extremes = if first_whole >= last_whole {
        scanned(start..end)
    } else {
        let head = scanned(start..first_whole * BLOCK);
        let tail = scanned(last_whole * BLOCK..end);
        merge(merge(head, tail), blocks(first_whole..last_whole))
    };
    (extremes.0 <= extremes.1).then_some(extremes)
}
