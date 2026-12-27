//! # Tests of Snapshots
//!
//! That a clone shares its chunks, and that a write to one never reaches the
//! other.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/column/tests/snapshots.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | which chunks are shared, copied, and said to be the same storage |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::super::Column`], [`Samples::shares_storage`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

#[test]
fn a_snapshot_shares_every_chunk_and_a_write_copies_only_the_open_one() {
    let mut column = Column::from_vec(ramp(2 * CHUNK + 10));
    let snapshot = column.clone();
    for (mine, theirs) in column.chunks().iter().zip(snapshot.chunks()) {
        assert!(Arc::ptr_eq(mine, theirs), "a clone shares its chunks");
    }
    column.push(77);
    let (mine, theirs) = (column.chunks(), snapshot.chunks());
    assert!(
        Arc::ptr_eq(&mine[0], &theirs[0]),
        "a full chunk is never copied"
    );
    assert!(Arc::ptr_eq(&mine[1], &theirs[1]));
    assert!(
        !Arc::ptr_eq(&mine[2], &theirs[2]),
        "the open chunk was copied"
    );
    assert_reads_as(snapshot.view(), &ramp(2 * CHUNK + 10));
    assert_eq!(column.view().last(), Some(&77));
    assert_eq!(snapshot.len(), 2 * CHUNK + 10);
}

#[test]
fn a_snapshot_keeps_its_samples_when_the_original_drops_or_grows() {
    let all = ramp(2 * CHUNK + 10);
    let mut column = Column::from_vec(all.clone());
    let snapshot = column.clone();
    column.drop_front(CHUNK + 4);
    column.extend_from_slice(&ramp(3 * CHUNK));
    assert_reads_as(snapshot.view(), &all);
    assert_eq!(column.len(), CHUNK + 6 + 3 * CHUNK);
}

#[test]
fn a_snapshot_written_to_leaves_the_original_alone() {
    let all = ramp(CHUNK + 10);
    let column = Column::from_vec(all.clone());
    let mut snapshot = column.clone();
    snapshot.extend_from_slice(&[1, 2, 3]);
    assert_reads_as(column.view(), &all);
    assert_eq!(snapshot.len(), all.len() + 3);
}

#[test]
fn clones_that_went_on_apart_share_their_first_chunks_and_not_their_storage() {
    let mut one = Column::from_vec(ramp(2 * CHUNK + 10));
    let mut two = one.clone();
    assert!(one.view().shares_storage(&two.view()));
    // The same samples appended to each, across two more chunks: the
    // first three chunks are still the same Arcs, the last are not.
    let more = ramp(2 * CHUNK);
    one.extend_from_slice(&more);
    two.extend_from_slice(&more);
    assert_eq!(one.view(), two.view());
    assert!(
        Arc::ptr_eq(&one.chunks()[0], &two.chunks()[0]),
        "the first chunk is still shared"
    );
    assert!(
        !one.view().shares_storage(&two.view()),
        "equal lengths, equal samples, and not the same storage"
    );
    // Different lengths, the first chunks still shared.
    let mut three = one.clone();
    three.push(7);
    assert!(!one.view().shares_storage(&three.view()));
    assert!(one.view().shares_storage(&one.clone().view()));
    // A sub-view of the same samples, cut the same way, is the same.
    assert!(one
        .view()
        .range(5..CHUNK + 5)
        .shares_storage(&one.clone().view().range(5..CHUNK + 5)));
}

#[test]
fn views_of_the_same_storage_say_so_and_others_do_not() {
    let all = ramp(CHUNK + 5);
    let (one, two) = (Samples::from(&all), Samples::from(&all));
    assert!(one.shares_storage(&two));
    assert!(!one.shares_storage(&one.range(1..)));
    assert!(!one.shares_storage(&Samples::from(&ramp(CHUNK + 5))));

    let column = Column::from_vec(all.clone());
    let snapshot = column.clone();
    assert!(column.view().shares_storage(&snapshot.view()));
    let copy = Column::from_vec(all.clone());
    assert!(!column.view().shares_storage(&copy.view()));
    let mut trimmed = column.clone();
    trimmed.drop_front(1);
    assert!(!column.view().shares_storage(&trimmed.view()));
    assert!(!column.view().shares_storage(&one));
}
