//! # Test of a Column against a Vector
//!
//! Any run of appends, drops, reservations and snapshots reads as the vector it
//! stands for.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/column/tests/model.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | a random run of steps on a column and on a vector |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::super::Column`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use proptest::prelude::*;

/// One step of the model test.
#[derive(Clone, Debug)]
enum Step {
    /// Append this many samples in one batch.
    Extend(usize),
    /// Append this many samples one at a time.
    Push(usize),
    /// Drop this many from the front.
    Drop(usize),
    /// Take a snapshot to compare with later.
    Snapshot,
    /// Reserve the open chunk.
    Reserve,
}

/// A batch size: often small, sometimes up to three chunks, sometimes
/// just beside an edge.
fn sizes() -> impl Strategy<Value = usize> {
    prop_oneof![
        4 => 0..100_usize,
        2 => 0..3 * CHUNK,
        1 => prop::sample::select(vec![CHUNK - 1, CHUNK, CHUNK + 1, 2 * CHUNK]),
    ]
}

/// A random step.
fn steps() -> impl Strategy<Value = Step> {
    prop_oneof![
        4 => sizes().prop_map(Step::Extend),
        1 => (0..70_usize).prop_map(Step::Push),
        3 => sizes().prop_map(Step::Drop),
        2 => Just(Step::Snapshot),
        1 => Just(Step::Reserve),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Any run of appends, drops, reservations and snapshots reads as
    /// the vector it stands for, and each snapshot keeps its samples.
    #[test]
    fn a_column_reads_as_its_model_and_snapshots_keep_theirs(
        steps in prop::collection::vec(steps(), 1..14)
    ) {
        let mut column = Column::<u32>::new();
        let mut model: Vec<u32> = Vec::new();
        let mut taken: Vec<(Column<u32>, Vec<u32>)> = Vec::new();
        let mut next = 0_u32;
        for step in steps {
            match step {
                Step::Extend(count) => {
                    let batch: Vec<u32> = (next..next + count as u32).collect();
                    next += count as u32;
                    column.extend_from_slice(&batch);
                    model.extend(batch);
                }
                Step::Push(count) => {
                    for _ in 0..count {
                        column.push(next);
                        model.push(next);
                        next += 1;
                    }
                }
                Step::Drop(count) => {
                    let dropped = column.drop_front(count);
                    prop_assert_eq!(dropped, count.min(model.len()));
                    model.drain(..dropped);
                }
                Step::Snapshot => taken.push((column.clone(), model.clone())),
                Step::Reserve => column.reserve_open_chunk(),
            }
            prop_assert_eq!(column.len(), model.len());
            prop_assert!(column.head() < CHUNK);
            prop_assert!(column.chunks().iter().rev().skip(1).all(|c| c.len() == CHUNK));
            prop_assert!(column.chunks().iter().all(|c| c.capacity() <= CHUNK));
            let view = column.view();
            prop_assert_eq!(view, &model[..]);
            prop_assert_eq!(view.slices().map(<[u32]>::len).sum::<usize>(), model.len());
            prop_assert_eq!(view.pairs().count(), model.len().saturating_sub(1));
            prop_assert!(view.pairs().zip(model.windows(2)).all(|((a, b), w)| (*a, *b) == (w[0], w[1])));
            prop_assert!(view.is_sorted());
            for key in [0, next / 3, next / 2, next] {
                prop_assert_eq!(
                    view.partition_point(|&item| item < key),
                    model.partition_point(|&item| item < key)
                );
            }
            if !model.is_empty() {
                let (a, b) = (model.len() / 3, model.len() - model.len() / 5);
                prop_assert_eq!(view.range(a..b), &model[a..b]);
                prop_assert_eq!(view[model.len() - 1], model[model.len() - 1]);
            }
        }
        for (snapshot, kept) in &taken {
            prop_assert_eq!(snapshot.view(), &kept[..]);
        }
    }
}
