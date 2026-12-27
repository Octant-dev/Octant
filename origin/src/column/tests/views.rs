//! # Tests of the Views of a Column
//!
//! That a view reads as the slice it stands for, wherever the chunks end.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/column/tests/views.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | ranges, pieces, pairs, searches, iterators and comparisons |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Samples`], [`super::super::Slices`], [`super::super::Iter`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

#[test]
fn views_with_a_head_offset_read_the_same_as_the_vector_they_stand_for() {
    let all = ramp(2 * CHUNK + 40);
    for head in [0, 1, 31, 32, CHUNK - 1, CHUNK, CHUNK + 1, 2 * CHUNK + 39] {
        let mut column = Column::from_vec(all.clone());
        column.drop_front(head);
        let expected = &all[head..];
        assert_reads_as(column.view(), expected);
        for (start, end) in [
            (0, expected.len()),
            (0, 0),
            (expected.len(), expected.len()),
            (expected.len() / 2, expected.len()),
            (CHUNK.min(expected.len()), expected.len()),
            (
                CHUNK.saturating_sub(head).min(expected.len()),
                expected.len(),
            ),
            (1.min(expected.len()), CHUNK.min(expected.len())),
        ] {
            let view = column.view().range(start..end);
            assert_reads_as(view, &expected[start..end]);
            let again = view.range(..view.len() / 2);
            assert_reads_as(again, &expected[start..start + (end - start) / 2]);
        }
    }
}

#[test]
fn a_view_that_ends_on_a_chunk_edge_has_no_empty_last_piece() {
    let column = Column::from_vec(ramp(2 * CHUNK));
    let sizes: Vec<usize> = column.view().slices().map(<[u32]>::len).collect();
    assert_eq!(sizes, [CHUNK, CHUNK]);
    let cut = column.view().range(CHUNK - 3..CHUNK + 3);
    let sizes: Vec<usize> = cut.slices().map(<[u32]>::len).collect();
    assert_eq!(sizes, [3, 3]);
    assert_eq!(
        cut,
        [
            CHUNK as u32 - 3,
            CHUNK as u32 - 2,
            CHUNK as u32 - 1,
            CHUNK as u32,
            CHUNK as u32 + 1,
            CHUNK as u32 + 2
        ]
    );
    let mut pieces = cut.slices();
    assert_eq!(pieces.next_back().map(<[u32]>::len), Some(3));
    assert_eq!(pieces.next().map(<[u32]>::len), Some(3));
    assert_eq!(pieces.next(), None);
}

#[test]
fn pairs_include_the_pair_that_straddles_two_chunks() {
    let column = Column::from_vec(ramp(CHUNK + 1));
    let straddling = (CHUNK as u32 - 1, CHUNK as u32);
    assert!(column.view().pairs().any(|(a, b)| (*a, *b) == straddling));
    assert_eq!(column.view().pairs().count(), CHUNK);
    let per_slice: usize = column.view().slices().map(|s| s.windows(2).count()).sum();
    assert_eq!(per_slice, CHUNK - 1, "windows(2) per slice would lose it");
    assert_eq!(Column::<u32>::new().view().pairs().count(), 0);
    assert_eq!(Column::from_vec(vec![1_u32]).view().pairs().count(), 0);
}

#[test]
fn is_sorted_sees_a_break_across_a_chunk_boundary() {
    let mut values = ramp(CHUNK + 4);
    assert!(Column::from_vec(values.clone()).view().is_sorted());
    values[CHUNK] = 0;
    let column = Column::from_vec(values);
    assert!(column.view().slices().all(<[u32]>::is_sorted));
    assert!(
        !column.view().is_sorted(),
        "the pair across the boundary is not ascending"
    );
    assert!(Column::<u32>::new().view().is_sorted());
}

#[test]
fn partition_point_finds_the_same_place_as_a_slice_does() {
    let all: Vec<u32> = (0..2 * CHUNK as u32 + 100).map(|i| i / 3).collect();
    for head in [0, 7, CHUNK - 1, CHUNK + 5] {
        let mut column = Column::from_vec(all.clone());
        column.drop_front(head);
        let expected = &all[head..];
        let view = column.view();
        let top = expected.last().copied().unwrap_or(0) + 2;
        for key in (0..top).step_by(97).chain([0, 1, top - 1, top]) {
            assert_eq!(
                view.partition_point(|&item| item < key),
                expected.partition_point(|&item| item < key),
                "head {head}, key {key}"
            );
            assert_eq!(
                view.partition_point(|&item| item <= key),
                expected.partition_point(|&item| item <= key)
            );
            assert_eq!(
                view.partition_point_back(|&item| item < key),
                expected.partition_point(|&item| item < key),
                "from the end, head {head}, key {key}"
            );
        }
        let cut = view.range(CHUNK / 2..view.len() - 3);
        for key in [0, 5, CHUNK as u32 / 3, top] {
            assert_eq!(
                cut.partition_point(|&item| item < key),
                expected[CHUNK / 2..expected.len() - 3].partition_point(|&item| item < key)
            );
        }
    }
    assert_eq!(Column::<u32>::new().view().partition_point(|_| true), 0);
    let none = Column::<u32>::new();
    assert_eq!(none.view().partition_point_back(|_| true), 0);
}

#[test]
fn a_flat_view_reads_the_same_as_a_chunked_one() {
    let all = ramp(CHUNK + 20);
    let flat = Samples::from(&all);
    let column = Column::from_vec(all.clone());
    assert_eq!(flat, column.view());
    assert_reads_as(flat, &all);
    assert_eq!(flat.slices().count(), 1);
    assert_eq!(column.view().slices().count(), 2);
    assert_eq!(Samples::from(&[] as &[u32]).slices().count(), 0);
}

#[test]
fn nth_and_step_by_skip_like_a_slice_does() {
    let all = ramp(2 * CHUNK + 40);
    for head in [0, 5, CHUNK - 1, CHUNK + 3] {
        let mut column = Column::from_vec(all.clone());
        column.drop_front(head);
        let expected = &all[head..];
        let view = column.view();
        for step in [1, 3, BLOCK, 1000, CHUNK, CHUNK + 1, 100_000] {
            let got: Vec<u32> = view.iter().step_by(step).copied().collect();
            let want: Vec<u32> = expected.iter().step_by(step).copied().collect();
            assert_eq!(got, want, "head {head}, step {step}");
        }
        for n in [
            0,
            1,
            CHUNK.saturating_sub(head),
            CHUNK.saturating_sub(head + 1),
            (2 * CHUNK).saturating_sub(head + 1),
            (2 * CHUNK).saturating_sub(head),
            expected.len() - 1,
            expected.len(),
        ] {
            let mut mine = view.iter();
            let mut theirs = expected.iter();
            assert_eq!(mine.nth(n), theirs.nth(n), "head {head}, nth {n}");
            assert_eq!(mine.len(), theirs.len());
            assert_eq!(mine.next(), theirs.next());
            assert_eq!(mine.next_back(), theirs.next_back());
        }
    }
}

#[test]
fn views_compare_with_slices_arrays_vectors_and_each_other_and_print_as_lists() {
    let column = Column::from_vec(vec![1_u32, 2, 3]);
    let view = column.view();
    assert_eq!(view, [1, 2, 3]);
    assert_eq!(view, &[1, 2, 3]);
    assert_eq!(view, vec![1, 2, 3]);
    assert_eq!(view, &[1, 2, 3][..]);
    assert_eq!(view, Samples::from(&[1_u32, 2, 3]));
    assert_ne!(view, [1, 2]);
    assert_ne!(view, [1, 2, 4]);
    assert_eq!(format!("{view:?}"), "[1, 2, 3]");
    assert_eq!(view[1], 2);
}

#[test]
#[should_panic(expected = "out of bounds")]
fn indexing_past_the_end_panics_as_a_slice_does() {
    let column = Column::from_vec(vec![1_u32]);
    let _ = column.view()[1];
}

#[test]
#[should_panic(expected = "out of bounds")]
fn a_range_past_the_end_panics_as_a_slice_does() {
    let column = Column::from_vec(vec![1_u32]);
    let _ = column.view().range(0..2);
}
