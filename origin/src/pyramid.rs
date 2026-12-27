//! # Pyramid
//!
//! A mipmap over a run of leaves that merge: the one structure under the
//! min/max index, the sums index and the summaries over a column's chunks. A
//! level holds the merge of two neighbours of the level below, so any run of
//! leaves is answered by merging `O(log n)` entries.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/pyramid.rs` | Core | Arturo de los Rios | 2026-12-14 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Merge`] | trait | what a leaf is: an empty value and an associative merge |
//! | [`Pyramid`] | struct | the leaves and the levels above them: `push`, `drop_front`, `range`, `leaves` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std` only |
//! | Used by | [`crate::lod`] (min/max summaries), [`crate::sums`] (sums) |
//!
//! ## Design
//!
//! `levels[0]` holds the leaves and `levels[k][j]` the merge of leaves
//! `j·2ᵏ..(j+1)·2ᵏ`. Only complete groups are stored, so a push is `O(1)`
//! amortized and a leaf never changes once pushed. A query takes the largest
//! aligned group available at each step, left to right.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::ops::Range;

/// What a pyramid holds: values that merge.
pub(crate) trait Merge: Copy {
    /// The value of no leaves: merging it changes nothing.
    const EMPTY: Self;

    /// Returns `self` and `other` taken together, `other` coming after.
    fn merge(self, other: Self) -> Self;
}

/// The leaves and the levels above them. See the module documentation.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pyramid<T> {
    /// `levels[k][j]` is leaves `j·2ᵏ..(j+1)·2ᵏ`; `levels[0]` are the leaves.
    levels: Vec<Vec<T>>,
}

impl<T> Default for Pyramid<T> {
    fn default() -> Self {
        Self { levels: Vec::new() }
    }
}

impl<T: Merge> Pyramid<T> {
    /// Returns how many leaves there are.
    pub(crate) fn leaves(&self) -> usize {
        self.levels.first().map_or(0, Vec::len)
    }

    /// Returns how many entries there are, in every level.
    pub(crate) fn entries(&self) -> usize {
        self.levels.iter().map(Vec::len).sum()
    }

    /// Returns how many entries the levels have room for.
    pub(crate) fn capacity(&self) -> usize {
        self.levels.iter().map(Vec::capacity).sum()
    }

    /// Adds a leaf after the others, and every group it completes.
    pub(crate) fn push(&mut self, leaf: T) {
        if self.levels.is_empty() {
            self.levels.push(Vec::new());
        }
        self.levels[0].push(leaf);
        let mut level = 0;
        while self.levels[level].len().is_multiple_of(2) {
            let below = &self.levels[level];
            let pair = below[below.len() - 2].merge(below[below.len() - 1]);
            if self.levels.len() == level + 1 {
                self.levels.push(Vec::new());
            }
            self.levels[level + 1].push(pair);
            level += 1;
        }
    }

    /// Forgets the first `count` leaves, or all of them if there are fewer,
    /// and makes the levels above again from the leaves that remain, in
    /// `O(leaves)`. The groups of the leaves that remain are not those they
    /// were in, so no entry above the leaves is kept; the leaves are the only
    /// thing read, and the vectors of the levels keep their room. The result
    /// is the one `push` makes of the same leaves.
    pub(crate) fn drop_front(&mut self, count: usize) {
        let Some(first) = self.levels.first_mut() else {
            return;
        };
        first.drain(..count.min(first.len()));
        if first.is_empty() {
            self.levels.clear();
            return;
        }
        let mut level = 0;
        while self.levels[level].len() >= 2 {
            if self.levels.len() == level + 1 {
                self.levels.push(Vec::new());
            }
            let (below, above) = self.levels.split_at_mut(level + 1);
            let (below, above) = (&below[level], &mut above[0]);
            above.clear();
            above.extend(below.as_chunks::<2>().0.iter().map(|[a, b]| a.merge(*b)));
            level += 1;
        }
        self.levels.truncate(level + 1);
    }

    /// Returns the leaves in `range` merged, taking the largest aligned group
    /// available at each step, in order. The range must hold leaves that
    /// exist.
    pub(crate) fn range(&self, range: Range<usize>) -> T {
        let mut total = T::EMPTY;
        let mut low = range.start;
        while low < range.end {
            let mut level = 0;
            while level + 1 < self.levels.len() {
                let size = 1 << (level + 1);
                if !low.is_multiple_of(size)
                    || low + size > range.end
                    || (low >> (level + 1)) >= self.levels[level + 1].len()
                {
                    break;
                }
                level += 1;
            }
            total = total.merge(self.levels[level][low >> level]);
            low += 1 << level;
        }
        total
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// A leaf that remembers which leaves it holds, so a wrong grouping shows:
    /// the first and last leaf and how many there are.
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Span {
        first: u32,
        last: u32,
        count: u32,
    }

    impl Merge for Span {
        const EMPTY: Self = Self {
            first: u32::MAX,
            last: 0,
            count: 0,
        };

        fn merge(self, other: Self) -> Self {
            Self {
                first: self.first.min(other.first),
                last: self.last.max(other.last),
                count: self.count + other.count,
            }
        }
    }

    fn leaf(number: u32) -> Span {
        Span {
            first: number,
            last: number,
            count: 1,
        }
    }

    fn built(numbers: std::ops::Range<u32>) -> Pyramid<Span> {
        let mut pyramid = Pyramid::default();
        for number in numbers {
            pyramid.push(leaf(number));
        }
        pyramid
    }

    #[test]
    fn dropping_the_front_of_an_empty_pyramid_does_nothing() {
        let mut pyramid = Pyramid::<Span>::default();
        pyramid.drop_front(3);
        assert_eq!(pyramid, Pyramid::default());
    }

    #[test]
    fn dropping_more_leaves_than_there_are_leaves_none() {
        let mut pyramid = built(0..5);
        pyramid.drop_front(9);
        assert_eq!(pyramid.leaves(), 0);
        pyramid.push(leaf(7));
        assert_eq!(pyramid.range(0..1), leaf(7));
    }

    proptest! {
        /// A pyramid that lost its first leaves is the one built from the
        /// others, and answers every range as the leaves do.
        #[test]
        fn dropping_the_front_equals_building_from_what_remains(
            total in 0_u32..300,
            dropped in 0_usize..320,
            more in 0_u32..40,
        ) {
            let mut pyramid = built(0..total);
            pyramid.drop_front(dropped);
            let kept_from = u32::try_from(dropped).unwrap().min(total);
            let mut expected = built(kept_from..total);
            prop_assert_eq!(&pyramid, &expected);
            // It goes on growing as the other would.
            for number in total..total + more {
                pyramid.push(leaf(number));
                expected.push(leaf(number));
            }
            prop_assert_eq!(&pyramid, &expected);
            let leaves = pyramid.leaves();
            for from in (0..leaves).step_by(7) {
                for to in (from..=leaves).step_by(11) {
                    let wanted = (from..to).fold(Span::EMPTY, |all, at| {
                        all.merge(leaf(kept_from + u32::try_from(at).unwrap()))
                    });
                    prop_assert_eq!(pyramid.range(from..to), wanted);
                }
            }
        }
    }
}
