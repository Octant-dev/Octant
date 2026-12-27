//! # Iterators over a View
//!
//! The contiguous pieces of a view, and its samples one by one.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/column/iter.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Slices`] | struct | the contiguous pieces of a view, in order, from either end |
//! | [`Iter`] | struct | the samples of a view, in order, from either end; it skips whole pieces |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Samples`] |
//! | Used by | [`Samples::slices`], [`Samples::iter`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::Samples;
use std::iter::FusedIterator;
use std::slice;

/// The contiguous pieces of a [`Samples`], in order. Made by
/// [`Samples::slices`].
pub struct Slices<'a, T> {
    /// The view being cut.
    view: Samples<'a, T>,
    /// The next piece from the front.
    front: usize,
    /// One past the next piece from the back.
    back: usize,
}

impl<'a, T> Slices<'a, T> {
    /// Returns all the pieces of `view`.
    pub(super) fn of(view: Samples<'a, T>) -> Self {
        Self {
            view,
            front: 0,
            back: view.piece_count(),
        }
    }
}

impl<T> Clone for Slices<'_, T> {
    fn clone(&self) -> Self {
        Self {
            view: self.view,
            front: self.front,
            back: self.back,
        }
    }
}

impl<'a, T> Iterator for Slices<'a, T> {
    type Item = &'a [T];

    fn next(&mut self) -> Option<&'a [T]> {
        if self.front >= self.back {
            return None;
        }
        self.front += 1;
        Some(self.view.piece(self.front - 1))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.back - self.front;
        (left, Some(left))
    }
}

impl<T> DoubleEndedIterator for Slices<'_, T> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.front >= self.back {
            return None;
        }
        self.back -= 1;
        Some(self.view.piece(self.back))
    }
}

impl<T> ExactSizeIterator for Slices<'_, T> {}

impl<T> FusedIterator for Slices<'_, T> {}

/// The samples of a [`Samples`], in order. Made by [`Samples::iter`].
pub struct Iter<'a, T> {
    /// What is left of the piece being read from the front.
    front: slice::Iter<'a, T>,
    /// What is left of the piece being read from the back.
    back: slice::Iter<'a, T>,
    /// The pieces between the two.
    pieces: Slices<'a, T>,
    /// The samples not yet returned.
    remaining: usize,
}

impl<'a, T> Iter<'a, T> {
    /// Returns all the samples of `view`.
    pub(super) fn of(view: Samples<'a, T>) -> Self {
        let mut pieces = view.slices();
        let front = pieces.next().map_or([].iter(), <[T]>::iter);
        let back = pieces.next_back().map_or([].iter(), <[T]>::iter);
        Self {
            front,
            back,
            pieces,
            remaining: view.len(),
        }
    }
}

impl<T> Clone for Iter<'_, T> {
    fn clone(&self) -> Self {
        Self {
            front: self.front.clone(),
            back: self.back.clone(),
            pieces: self.pieces.clone(),
            remaining: self.remaining,
        }
    }
}

impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<&'a T> {
        loop {
            if let Some(item) = self.front.next() {
                self.remaining -= 1;
                return Some(item);
            }
            if let Some(piece) = self.pieces.next() {
                self.front = piece.iter();
                continue;
            }
            let item = self.back.next()?;
            self.remaining -= 1;
            return Some(item);
        }
    }

    /// Skips whole pieces without visiting their items, so that `step_by`
    /// over a view costs what it does over a slice.
    fn nth(&mut self, mut n: usize) -> Option<&'a T> {
        loop {
            let in_front = self.front.len();
            if n < in_front {
                self.remaining -= n + 1;
                return self.front.nth(n);
            }
            n -= in_front;
            self.remaining -= in_front;
            self.front = [].iter();
            if let Some(piece) = self.pieces.next() {
                self.front = piece.iter();
                continue;
            }
            let in_back = self.back.len();
            if n < in_back {
                self.remaining -= n + 1;
                return self.back.nth(n);
            }
            self.remaining -= in_back;
            self.back = [].iter();
            return None;
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}

impl<T> DoubleEndedIterator for Iter<'_, T> {
    fn next_back(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(item) = self.back.next_back() {
                self.remaining -= 1;
                return Some(item);
            }
            if let Some(piece) = self.pieces.next_back() {
                self.back = piece.iter();
                continue;
            }
            let item = self.front.next_back()?;
            self.remaining -= 1;
            return Some(item);
        }
    }
}

impl<T> ExactSizeIterator for Iter<'_, T> {}

impl<T> FusedIterator for Iter<'_, T> {}
