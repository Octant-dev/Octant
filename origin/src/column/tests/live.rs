//! # Tests of the Room of a Column
//!
//! The memory a column asks for: exact for a file, whole chunks for a live
//! source, and a freed chunk used again.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/column/tests/live.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | capacity of the open chunk, and the spare one |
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

#[test]
fn the_open_chunk_never_reserves_past_a_chunk() {
    let mut column = Column::new();
    for count in 1..=CHUNK + 5 {
        column.push(count as u32);
        let capacity = column.chunks().last().map_or(0, |chunk| chunk.capacity());
        assert!(
            capacity <= CHUNK,
            "capacity {capacity} after {count} pushes"
        );
    }
    let mut column = Column::new();
    column.extend_from_slice(&ramp(CHUNK - 3));
    column.extend_from_slice(&ramp(10));
    assert_eq!(column.chunks()[0].len(), CHUNK);
    assert!(column
        .chunks()
        .iter()
        .all(|chunk| chunk.capacity() <= CHUNK));
}

#[test]
fn a_file_column_is_exact_sized_and_a_reserved_one_holds_a_whole_chunk() {
    let mut exact = Column::new();
    exact.extend_from_slice(&ramp(100));
    assert_eq!(
        exact.chunks()[0].capacity(),
        100,
        "a file's last chunk is exact"
    );

    let mut live = Column::new();
    live.reserve_open_chunk();
    assert_eq!(live.chunks().len(), 1);
    assert_eq!(live.chunks()[0].capacity(), CHUNK);
    assert!(live.is_empty());
    let address = live.chunks()[0].as_ptr();
    live.extend_from_slice(&ramp(CHUNK - 1));
    assert_eq!(
        live.chunks()[0].as_ptr(),
        address,
        "no reallocation while filling"
    );
    live.push(0);
    live.push(1);
    assert_eq!(live.chunks().len(), 2);
    assert_eq!(
        live.chunks()[1].capacity(),
        FIRST_RESERVE,
        "a new chunk grows like a Vec until reserved"
    );
    live.reserve_open_chunk();
    assert_eq!(live.chunks()[1].capacity(), CHUNK);
    live.extend_from_slice(&ramp(CHUNK - 1));
    assert_eq!(live.chunks().len(), 2);
    live.reserve_open_chunk();
    assert_eq!(
        live.chunks().len(),
        3,
        "a full last chunk opens the next one reserved"
    );
    assert_eq!(live.chunks()[2].capacity(), CHUNK);
    assert_eq!(live.len(), 2 * CHUNK);
}

#[test]
fn the_copy_of_a_reserved_open_chunk_is_reserved_again() {
    let mut live = Column::new();
    live.reserve_open_chunk();
    live.extend_from_slice(&ramp(100));
    let snapshot = live.clone();
    assert!(Arc::ptr_eq(&live.chunks()[0], &snapshot.chunks()[0]));
    live.push(1);
    assert!(!Arc::ptr_eq(&live.chunks()[0], &snapshot.chunks()[0]));
    assert_eq!(
        live.chunks()[0].capacity(),
        CHUNK,
        "the copy keeps the reservation"
    );
    assert_eq!(live.chunks()[0].len(), 101);
    assert_eq!(snapshot.chunks()[0].len(), 100);
    let address = live.chunks()[0].as_ptr();
    live.extend_from_slice(&ramp(CHUNK - 101));
    assert_eq!(
        live.chunks()[0].as_ptr(),
        address,
        "and nothing reallocates after"
    );

    let mut sparse = Column::from_vec(ramp(5));
    let other = sparse.clone();
    sparse.push(9);
    assert!(sparse.chunks()[0].capacity() >= 6);
    assert_eq!(other.len(), 5);
}

#[test]
fn reserving_an_open_chunk_that_a_snapshot_shares_copies_it_reserved() {
    let mut live = Column::from_vec(ramp(10));
    let snapshot = live.clone();
    live.reserve_open_chunk();
    assert_eq!(live.chunks()[0].capacity(), CHUNK);
    assert_eq!(snapshot.chunks()[0].len(), 10);
    assert_eq!(
        snapshot.chunks()[0].capacity(),
        10,
        "the snapshot is untouched"
    );
}

/// A column of `chunks` full chunks and one sample, reserved.
fn live_column(chunks: usize) -> Column<u32> {
    let mut column = Column::from_vec((0..=(chunks * CHUNK) as u32).collect());
    column.reserve_open_chunk();
    column
}

#[test]
fn a_live_column_opens_its_next_chunk_in_the_one_it_let_go_of() {
    let mut column = live_column(3);
    let freed = column.chunks()[0].as_ptr();
    let capacity = column.capacity();
    column.drop_front(CHUNK);
    assert_eq!(
        column.capacity(),
        capacity,
        "the freed chunk's room is kept, and counted"
    );
    assert_eq!(column.len(), 2 * CHUNK + 1);
    // Fill the open chunk and a whole one more: the next chunk is the spare.
    column.extend_from_slice(&vec![7; 2 * CHUNK - 1]);
    assert_eq!(column.chunks().len(), 4);
    assert_eq!(
        column.chunks().last().map(|chunk| chunk.as_ptr()),
        Some(freed)
    );
    assert_eq!(
        column.capacity(),
        capacity,
        "no new allocation was asked for"
    );
    assert_eq!(column.view().last(), Some(&7));
}

#[test]
fn a_column_not_fed_live_gives_a_freed_chunk_back() {
    let mut column = Column::from_vec((0..3 * CHUNK as u32).collect());
    let capacity = column.capacity();
    column.drop_front(CHUNK);
    assert_eq!(column.capacity(), capacity - CHUNK);
}

#[test]
fn a_chunk_a_snapshot_reads_is_not_kept() {
    let mut column = live_column(3);
    let snapshot = column.clone();
    let capacity = column.capacity();
    column.drop_front(CHUNK);
    assert_eq!(column.capacity(), capacity - CHUNK);
    assert_eq!(snapshot.len(), 3 * CHUNK + 1);
    assert_eq!(snapshot.view()[0], 0, "the snapshot still reads it");
    // Dropping again, with the snapshot gone, keeps one.
    drop(snapshot);
    column.drop_front(CHUNK);
    assert_eq!(column.capacity(), capacity - CHUNK);
    column.drop_front(CHUNK);
    assert_eq!(column.capacity(), capacity - 2 * CHUNK, "one spare at most");
}

#[test]
fn a_snapshot_of_a_live_column_does_not_hold_its_spare() {
    let mut column = live_column(2);
    column.drop_front(CHUNK);
    let capacity = column.capacity();
    let snapshot = column.clone();
    assert_eq!(snapshot.capacity(), capacity - CHUNK);
}
