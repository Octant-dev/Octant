//! # Tests of the Chunked Column
//!
//! What the tests of a column share: the lengths beside the edges of a chunk,
//! and the check of a view through every one of its readers.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/column/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `EDGES`, `ramp` | const, fn | lengths on and beside the chunk edges; the numbers from 0 |
//! | `assert_reads_as` | fn | a view reads as a vector, by every way to read it |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::Column`], [`Samples`] |
//! | Used by | the test files beside this one |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod live;
mod model;
mod snapshots;
mod stored;
mod views;

use super::*;

/// The lengths that sit on and beside the chunk boundaries.
const EDGES: [usize; 6] = [0, CHUNK - 1, CHUNK, CHUNK + 1, 2 * CHUNK, 2 * CHUNK + 1];

/// Returns `0..count` as `u32`.
fn ramp(count: usize) -> Vec<u32> {
    (0..count as u32).collect()
}

/// Checks a view against the vector it must read as, through every
/// reader the readers use.
fn assert_reads_as(view: Samples<'_, u32>, expected: &[u32]) {
    assert_eq!(view.len(), expected.len());
    assert_eq!(view.is_empty(), expected.is_empty());
    assert_eq!(view, expected);
    assert_eq!(view.to_vec(), expected);
    assert_eq!(view.first(), expected.first());
    assert_eq!(view.last(), expected.last());
    assert_eq!(view.iter().copied().collect::<Vec<_>>(), expected);
    assert_eq!(
        view.iter().rev().copied().collect::<Vec<_>>(),
        expected.iter().rev().copied().collect::<Vec<_>>()
    );
    assert_eq!(view.iter().len(), expected.len());
    let joined: Vec<u32> = view.slices().flatten().copied().collect();
    assert_eq!(joined, expected);
    let pairs: Vec<(u32, u32)> = view.pairs().map(|(a, b)| (*a, *b)).collect();
    let want: Vec<(u32, u32)> = expected.windows(2).map(|w| (w[0], w[1])).collect();
    assert_eq!(pairs, want, "every neighbouring pair, boundaries included");
    for index in [
        0,
        1,
        CHUNK - 1,
        CHUNK,
        CHUNK + 1,
        expected.len().saturating_sub(1),
    ] {
        assert_eq!(view.get(index), expected.get(index), "get({index})");
    }
    assert_eq!(view.get(expected.len()), None);
}
