//! # Tests of What a Column Stores
//!
//! Appending, building from a vector, and dropping the front.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/column/tests/stored.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | what is read back at the chunk edges, and which chunks there are |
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
fn a_chunk_is_a_power_of_two_and_whole_blocks() {
    assert_eq!(CHUNK, 8_192);
    assert!(CHUNK.is_power_of_two());
    assert_eq!(CHUNK % BLOCK, 0);
}

#[test]
fn a_column_reads_back_what_was_pushed_at_the_chunk_edges() {
    for count in EDGES {
        let expected = ramp(count);
        let mut pushed = Column::new();
        for &value in &expected {
            pushed.push(value);
        }
        let mut extended = Column::new();
        extended.extend_from_slice(&expected);
        let from_vec = Column::from_vec(expected.clone());
        for column in [&pushed, &extended, &from_vec] {
            assert_reads_as(column.view(), &expected);
            assert_eq!(column.len(), count);
            assert_eq!(column.chunks().len(), count.div_ceil(CHUNK), "{count}");
            for chunk in column.chunks().iter().rev().skip(1) {
                assert_eq!(chunk.len(), CHUNK, "only the last chunk is not full");
            }
        }
    }
}

#[test]
fn the_last_sample_appended_alone_reads_as_one_batch() {
    for count in EDGES {
        let expected = ramp(count);
        let mut column = Column::new();
        column.extend_from_slice(&expected[..count.saturating_sub(1)]);
        if let Some(&last) = expected.last() {
            column.push(last);
        }
        assert_reads_as(column.view(), &expected);
    }
}

#[test]
fn a_vector_of_one_chunk_is_not_copied_and_a_longer_one_is_split() {
    let one = ramp(CHUNK);
    let address = one.as_ptr();
    let column = Column::from_vec(one);
    assert_eq!(column.chunks().len(), 1);
    assert_eq!(column.chunks()[0].as_ptr(), address, "no copy");

    let long = Column::from_vec(ramp(CHUNK + 1));
    assert_eq!(long.chunks().len(), 2);
    assert_eq!(long.chunks()[0].len(), CHUNK);
    assert_eq!(long.chunks()[1].len(), 1);
    assert!(Column::<u32>::from_vec(Vec::new()).chunks().is_empty());
}

#[test]
fn dropping_the_front_frees_whole_chunks_and_moves_nothing() {
    let all = ramp(3 * CHUNK + 5);
    let mut column = Column::from_vec(all.clone());
    let third = Arc::clone(&column.chunks()[2]);
    for (dropped, head, chunks) in [
        (1, 1, 4),
        (CHUNK - 2, CHUNK - 1, 4),
        (1, 0, 3),
        (CHUNK, 0, 2),
        (5, 5, 2),
    ] {
        assert_eq!(column.drop_front(dropped), dropped);
        assert_eq!((column.head(), column.chunks().len()), (head, chunks));
    }
    let gone = 1 + (CHUNK - 2) + 1 + CHUNK + 5;
    assert_reads_as(column.view(), &all[gone..]);
    assert!(
        Arc::ptr_eq(&column.chunks()[0], &third),
        "a chunk that stays is not moved or copied"
    );
}

#[test]
fn dropping_more_than_there_is_drops_everything_and_keeps_the_open_chunk() {
    let mut column = Column::from_vec(ramp(CHUNK + 3));
    assert_eq!(column.drop_front(usize::MAX), CHUNK + 3);
    assert!(column.is_empty());
    assert_eq!(column.chunks().len(), 1, "the open chunk stays");
    column.push(9);
    assert_reads_as(column.view(), &[9]);

    let mut full = Column::from_vec(ramp(CHUNK));
    assert_eq!(full.drop_front(CHUNK), CHUNK);
    assert!(full.chunks().is_empty(), "a full chunk that is passed goes");
    assert_eq!(full.head(), 0);
}

#[test]
fn strings_are_held_and_dropped_like_numbers() {
    let words: Vec<String> = (0..CHUNK + 3).map(|i| i.to_string()).collect();
    let mut column = Column::from_vec(words.clone());
    column.drop_front(CHUNK + 1);
    assert_eq!(column.view(), &words[CHUNK + 1..]);
    column.push("x".to_string());
    assert_eq!(column.view().last().map(String::as_str), Some("x"));
}
