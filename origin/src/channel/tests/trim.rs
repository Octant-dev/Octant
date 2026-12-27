//! # Channel Tests: Trimming
//!
//! A channel that lost its front answers as one built from the samples that
//! remain, and lets go of whole blocks or whole chunks only.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/channel/tests/trim.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | a trimmed channel against one built from what remains; whole blocks and whole chunks only |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `super::support`; `proptest` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::support::{
    append, assert_same, assert_same_statistics, assert_snapped_same, at, batch, channel_of, grow,
    id, long_samples, samples, warm,
};
use crate::channel::{Channel, ChannelData, Transition};
use crate::column::{Column, CHUNK};
use crate::lod::{CodeIndex, BLOCK};
use crate::{ChannelId, Timestamp, Value};
use proptest::prelude::*;

proptest! {
    /// A channel that grows by appending and shrinks from the front, in
    /// any order, answers as one built from the samples that remain:
    /// with its caches built before every step, and with none built.
    #[test]
    fn trim_equals_built(
        kind in 0_u8..4,
        samples in samples(),
        start in 0_usize..200,
        ops in proptest::collection::vec((0_u8..3, 0_usize..250), 1..10),
        warm_first in any::<bool>(),
        probes in proptest::collection::vec((0_usize..=1000, 0_usize..=1000, 1_usize..300), 1..4),
    ) {
        let start = start.min(samples.len());
        let mut grown = channel_of(kind, &samples[..start]);
        let mut model: Vec<(u64, u8)> = samples[..start].to_vec();
        let mut next = start;
        for (op, arg) in ops {
            if warm_first {
                warm(&grown);
            }
            match op {
                0 => {
                    let take = (arg % 80).min(samples.len() - next);
                    append(&mut grown, kind, &samples[next..next + take]).unwrap();
                    model.extend_from_slice(&samples[next..next + take]);
                    next += take;
                }
                1 => {
                    let removed = grown.drop_front(arg);
                    let wanted = arg.min(model.len());
                    prop_assert_eq!(removed % BLOCK, 0);
                    prop_assert!(removed <= wanted && wanted - removed < BLOCK);
                    model.drain(..removed);
                }
                _ => {
                    let before = model.len();
                    let removed = grown.trim_to(arg);
                    // Only whole chunks go, so with fewer samples than a chunk
                    // nothing does; what is kept is never fewer than wanted.
                    prop_assert!(removed == 0 || before - removed >= arg);
                    prop_assert_eq!(removed % BLOCK, 0);
                    model.drain(..removed);
                }
            }
            let built = channel_of(kind, &model);
            let mut probe = grown.clone();
            assert_same(&mut probe, &built, &probes)?;
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// A channel that grows by batches of up to three chunks, loses its
    /// front by `drop_front` and `trim_to`, and is snapshotted (the
    /// snapshot then grows on its own), answers every query as one built
    /// whole from the samples that remain, and a snapshot keeps the
    /// samples it had when it was taken. The real chunk size is used.
    #[test]
    fn a_chunked_channel_equals_one_built_whole(
        kind in 0_u8..4,
        ops in proptest::collection::vec((0_u8..5, 0_usize..=3 * CHUNK, any::<u64>()), 2..8),
        warm_first in any::<bool>(),
        probes in proptest::collection::vec((0_usize..=1000, 0_usize..=1000, 1_usize..300), 1..3),
    ) {
        let mut grown = channel_of(kind, &[]);
        let mut model: Vec<(u64, u8)> = Vec::new();
        let mut snapshots: Vec<(Channel, Vec<(u64, u8)>)> = Vec::new();
        for (op, arg, seed) in ops {
            if warm_first {
                warm(&grown);
            }
            let mut time = model.last().map_or(0, |sample| sample.0);
            match op {
                0 | 1 => {
                    let more = batch(seed, arg, &mut time);
                    append(&mut grown, kind, &more).unwrap();
                    model.extend_from_slice(&more);
                }
                2 => {
                    let removed = grown.drop_front(arg);
                    prop_assert_eq!(removed % BLOCK, 0);
                    model.drain(..removed);
                }
                3 => {
                    let before = model.len();
                    let removed = grown.trim_to(arg);
                    prop_assert!(removed == 0 || before - removed >= arg);
                    prop_assert_eq!(removed % BLOCK, 0);
                    model.drain(..removed);
                }
                _ => {
                    // A snapshot grows on its own; the original is not
                    // touched, and the snapshot taken is kept to the end.
                    let mut copy = grown.clone();
                    let mut copy_model = model.clone();
                    let more = batch(seed, arg.min(CHUNK + 5), &mut time);
                    append(&mut copy, kind, &more).unwrap();
                    copy_model.extend_from_slice(&more);
                    let mut probe = copy.clone();
                    assert_same(&mut probe, &channel_of(kind, &copy_model), &probes)?;
                    if snapshots.len() < 3 {
                        snapshots.push((grown.clone(), model.clone()));
                    }
                }
            }
            let built = channel_of(kind, &model);
            let mut probe = grown.clone();
            assert_same(&mut probe, &built, &probes)?;
            assert_same_statistics(&probe, &built, &probes)?;
            for (snapshot, samples) in &snapshots {
                prop_assert_eq!(snapshot, &channel_of(kind, samples));
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    /// In the snapped regime (thousands of samples a pixel column), a
    /// grown or trimmed channel's `visible_points` equals the built one's.
    #[test]
    fn long_traces_read_the_same_after_append_and_trim(
        kind in 0_u8..2,
        seed in any::<u64>(),
        len in 40_000_usize..42_000,
        sizes in proptest::collection::vec(
            prop_oneof![Just(1_usize), Just(31), Just(33), Just(1_000), 1_usize..2_000],
            1..6,
        ),
        cuts in proptest::collection::vec(0_usize..30_000, 1..4),
        probes in proptest::collection::vec((0_usize..=1000, 0_usize..=1000, 1_usize..=16), 1..5),
    ) {
        let samples = long_samples(len, seed);
        let mut grown = grow(kind, &samples, &sizes);
        let built = channel_of(kind, &samples);
        assert_snapped_same(&grown, &built, &probes)?;
        let mut model = samples;
        for cut in cuts {
            warm(&grown);
            let removed = grown.drop_front(cut);
            model.drain(..removed);
            assert_snapped_same(&grown, &channel_of(kind, &model), &probes)?;
        }
        warm(&grown);
        let removed = grown.trim_to(5_000);
        model.drain(..removed);
        assert_snapped_same(&grown, &channel_of(kind, &model), &probes)?;
    }
}

#[test]
fn trimming_follows_the_built_caches_in_place() {
    let mut channel = Channel::float(id(), (0..1_000).map(|n| (at(n), n as f64)));
    warm(&channel);
    let blocks = |c: &Channel| c.numeric().map(|n| n.index().indexed_blocks());
    assert_eq!(blocks(&channel), Some(1_000 / BLOCK));
    assert_eq!(channel.drop_front(100), 96, "rounded down to whole blocks");
    assert!(channel.numeric_built(), "the numeric view was not reset");
    assert_eq!(
        blocks(&channel),
        Some((1_000 - 96) / BLOCK),
        "the index dropped its blocks"
    );
    assert_eq!(channel.len(), 904);
    assert_eq!(
        channel
            .numeric()
            .and_then(|n| n.index().range(n.values(&channel), 0..904)),
        Some((96.0, 999.0))
    );
}

#[test]
fn trimming_beside_a_snapshot_leaves_its_transitions_alone() {
    // On, off, on, ...: a transition at every sample, in three chunks.
    let len = 2 * CHUNK + 100;
    let samples: Vec<(u64, u8)> = (0..len as u64)
        .map(|n| (n, u8::try_from(n % 2).unwrap()))
        .collect();
    let mut channel = channel_of(2, &samples);
    warm(&channel);
    let snapshot = channel.clone();
    let removed = channel.drop_front(CHUNK + 64);
    assert_eq!(removed, CHUNK + 64);
    assert_eq!(
        snapshot.transitions().len(),
        len,
        "the snapshot's transitions stay"
    );
    assert_eq!(snapshot.transitions()[0].at, at(0));
    let kept: Vec<(u64, u8)> = samples[removed..].to_vec();
    let built = channel_of(2, &kept);
    assert_eq!(channel.transitions(), built.transitions());
    assert_eq!(channel.transitions()[0].at, at(removed as u64));
    assert_eq!(
        channel.code_index(),
        &CodeIndex::build(channel.transition_column())
    );
}

#[test]
fn a_state_run_that_straddles_the_cut_still_reads_its_state() {
    // Samples 0 to 69 are state B (code 1), then state C (code 2); the cut
    // at 64 falls inside the run of B.
    let samples: Vec<(u64, u8)> = (0..100).map(|n| (n, if n < 70 { 1 } else { 2 })).collect();
    for warmed in [false, true] {
        let mut channel = channel_of(3, &samples);
        if warmed {
            warm(&channel);
        }
        assert_eq!(channel.drop_front(64), 64);
        let built = channel_of(3, &samples[64..]);
        assert_eq!(channel.transitions(), built.transitions());
        assert_eq!(
            channel.transitions(),
            [
                Transition {
                    at: at(64),
                    code: 1
                },
                Transition {
                    at: at(70),
                    code: 2
                }
            ]
        );
        assert_eq!(
            channel.value_at_or_before(at(64)),
            Some((
                at(64),
                Value::State {
                    code: 1,
                    label: "B"
                }
            ))
        );
        let whole = at(0)..=at(200);
        assert_eq!(channel.runs_in(&whole), built.runs_in(&whole));
        assert_eq!(channel.code_index(), built.code_index());
    }
}

#[test]
fn a_cut_between_samples_of_one_time_keeps_the_later_one() {
    // Samples 63 and 64 share a time; the cut falls between them.
    let mut samples: Vec<(u64, u8)> = (0..100).map(|n| (n, 0)).collect();
    samples[64] = (63, 2);
    samples[63] = (63, 0);
    for warmed in [false, true] {
        let mut channel = channel_of(3, &samples);
        if warmed {
            warm(&channel);
        }
        assert_eq!(channel.drop_front(64), 64);
        let built = channel_of(3, &samples[64..]);
        assert_eq!(channel.transitions(), built.transitions());
        assert_eq!(
            channel.transitions()[0],
            Transition {
                at: at(63),
                code: 2
            }
        );
    }
}

#[test]
fn trimming_everything_empties_the_channel_and_it_can_grow_again() {
    let samples: Vec<(u64, u8)> = (0..64).map(|n| (n, (n % 2) as u8)).collect();
    for kind in 0_u8..4 {
        let mut channel = channel_of(kind, &samples);
        warm(&channel);
        assert_eq!(channel.drop_front(1_000), 64);
        assert!(channel.is_empty());
        assert!(channel.transitions().is_empty() && channel.gaps().is_empty());
        assert_eq!(
            channel.numeric().map(|n| n.index().indexed_blocks()),
            Some(0)
        );
        let more: Vec<(u64, u8)> = (100..140).map(|n| (n, (n % 3) as u8)).collect();
        append(&mut channel, kind, &more).unwrap();
        assert_eq!(channel, channel_of(kind, &more));
        assert_eq!(channel.transitions(), channel_of(kind, &more).transitions());
    }
}

#[test]
fn a_count_that_is_not_a_block_multiple_rounds_down_and_a_partial_block_stays() {
    let samples: Vec<(u64, u8)> = (0..100).map(|n| (n, 0)).collect();
    let mut channel = channel_of(0, &samples);
    warm(&channel);
    assert_eq!(channel.drop_front(31), 0);
    assert_eq!(channel.len(), 100);
    assert_eq!(channel.drop_front(40), 32);
    assert_eq!(channel.times()[0], at(32));
    // 68 remain: two blocks and a partial one of 4, which is never dropped.
    assert_eq!(channel.drop_front(usize::MAX), 64);
    assert_eq!(channel.len(), 4);
    assert_eq!(channel, channel_of(0, &samples[96..]));
}

#[test]
fn trimming_a_shared_time_column_leaves_the_other_channel_alone() {
    let shared = Column::from_vec((0..100).map(at).collect::<Vec<_>>());
    let data = || ChannelData::Float((0..100).map(f64::from).collect());
    let mut trimmed = Channel::with_shared_times(id(), shared.clone(), data()).unwrap();
    let sibling =
        Channel::with_shared_times(ChannelId::parse("test/sibling").unwrap(), shared, data())
            .unwrap();
    assert_eq!(trimmed.drop_front(64), 64);
    assert_eq!(sibling.len(), 100);
    assert_eq!(sibling.times()[0], at(0));
    assert_eq!(trimmed.times()[0], at(64));
}

#[test]
fn trim_to_lets_go_of_whole_chunks_only_and_keeps_at_least_the_maximum() {
    let len = 3 * CHUNK + 100;
    let samples: Vec<(u64, u8)> = (0..len as u64).map(|n| (n, 0)).collect();
    let mut channel = channel_of(0, &samples);
    assert_eq!(channel.trim_to(len), 0);
    assert_eq!(
        channel.trim_to(len - CHUNK + 1),
        0,
        "a whole chunk would leave fewer than wanted"
    );
    assert_eq!(
        channel.trim_to(len - CHUNK),
        CHUNK,
        "exactly one chunk goes"
    );
    assert_eq!(channel.len(), len - CHUNK);
    assert_eq!(channel.times()[0], at(CHUNK as u64));
    // The first chunk's dropped samples count as gone: two chunks more
    // would leave 100 + CHUNK, so one more goes for a maximum of that.
    assert_eq!(channel.trim_to(CHUNK + 100), CHUNK);
    assert_eq!(channel.len(), CHUNK + 100);
    assert_eq!(channel.times()[0], at(2 * CHUNK as u64));
    assert_eq!(channel.trim_to(0), CHUNK, "the open chunk is never freed");
    assert_eq!(channel.len(), 100);
}

#[test]
fn trim_to_counts_the_samples_a_drop_front_left_in_the_first_chunk() {
    let len = 2 * CHUNK + 50;
    let samples: Vec<(u64, u8)> = (0..len as u64).map(|n| (n, 0)).collect();
    let mut channel = channel_of(0, &samples);
    assert_eq!(channel.drop_front(96), 96);
    // 96 are gone from the first chunk: its remaining samples are
    // CHUNK - 96, which is what a trim to one chunk and 50 lets go of.
    let kept = len - 96;
    assert_eq!(channel.trim_to(kept - (CHUNK - 96) + 1), 0);
    assert_eq!(channel.trim_to(kept - (CHUNK - 96)), CHUNK - 96);
    assert_eq!(channel.len(), CHUNK + 50);
    assert_eq!(channel.times()[0], at(CHUNK as u64));
}

/// Asserts that `block_starts[k]` is the time of sample `k * BLOCK`, and
/// the same as the built channel's.
fn assert_block_starts(channel: &Channel, built: &Channel) {
    let starts = channel.numeric().unwrap().block_starts();
    let expected: Vec<Timestamp> = channel.times().iter().step_by(BLOCK).copied().collect();
    assert_eq!(starts, expected);
    assert_eq!(starts, built.numeric().unwrap().block_starts());
}

#[test]
fn block_starts_are_the_times_of_every_block_after_append_and_trim() {
    let samples = long_samples(2_000, 7);
    for sizes in [vec![1], vec![31], vec![33, 1_000], vec![5, 64, 3]] {
        let mut grown = grow(0, &samples, &sizes);
        assert_block_starts(&grown, &channel_of(0, &samples));
        let mut model = samples.clone();
        for count in [1, 32, 100, 333, 64] {
            let removed = grown.drop_front(count);
            model.drain(..removed);
            assert_block_starts(&grown, &channel_of(0, &model));
        }
        let removed = grown.drop_front(grown.len().saturating_sub(300));
        model.drain(..removed);
        assert_block_starts(&grown, &channel_of(0, &model));
    }
}
