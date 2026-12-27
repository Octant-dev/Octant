//! # Channel Tests: Appending
//!
//! A channel grown in batches answers as one built whole, a refused batch
//! changes nothing, and a snapshot keeps what it had.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/channel/tests/append.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | a grown channel against one built whole; refused batches; snapshots; the bytes; longer lists of state names |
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
    append, assert_same, assert_same_statistics, at, boundary_run, channel_of, data_of, id, labels,
    samples, warm,
};
use crate::channel::{Channel, ChannelData, ChannelError, Transition};
use crate::column::{Column, CHUNK};
use crate::lod::{CodeIndex, BLOCK};
use crate::{ChannelId, ChannelKind, Timestamp, Value, ValueType};
use proptest::prelude::*;
use std::sync::Arc;
use std::time::{Duration, Instant};

proptest! {
    /// A channel grown by appending equals one built whole: from empty
    /// with its caches built before every append, from a prefix likewise,
    /// and from a prefix with no cache built until the end.
    #[test]
    fn append_equals_built(
        kind in 0_u8..4,
        samples in samples(),
        sizes in proptest::collection::vec(0_usize..70, 1..12),
        prefix in 0_usize..400,
        mode in 0_u8..3,
        probes in proptest::collection::vec((0_usize..=1000, 0_usize..=1000, 1_usize..300), 1..5),
    ) {
        let built = channel_of(kind, &samples);
        let start = if mode == 0 { 0 } else { prefix.min(samples.len()) };
        let mut grown = channel_of(kind, &samples[..start]);
        let mut rest = &samples[start..];
        let mut sizes = sizes.into_iter().cycle();
        while !rest.is_empty() {
            let mut take = sizes.next().unwrap_or(1).min(rest.len());
            if mode != 2 {
                warm(&grown);
            }
            if take == 0 {
                // An empty batch changes nothing; then go on with one sample.
                append(&mut grown, kind, &[]).unwrap();
                take = 1;
            }
            append(&mut grown, kind, &rest[..take]).unwrap();
            rest = &rest[take..];
        }
        assert_same(&mut grown, &built, &probes)?;
    }
}

#[test]
fn append_adds_samples_at_the_end_and_checks_the_batch() {
    let mut channel = channel_of(0, &[(1, 10), (2, 20)]);
    append(&mut channel, 0, &[(2, 30), (3, 40)]).unwrap();
    assert_eq!(channel.times(), [at(1), at(2), at(2), at(3)]);
    assert_eq!(channel.len(), 4);
    // An empty batch changes nothing.
    let before = channel.clone();
    channel.append(&[], ChannelData::Float(Vec::new())).unwrap();
    assert_eq!(channel, before);
}

/// Asserts that `channel` still equals `before` in columns and caches.
fn assert_unchanged(channel: &Channel, before: &Channel) {
    assert_eq!(channel, before);
    assert_eq!(channel.gaps(), before.gaps());
    assert_eq!(channel.transitions(), before.transitions());
    assert_eq!(channel.code_index(), before.code_index());
    assert_eq!(
        channel.numeric().map(|n| n.index().indexed_blocks()),
        before.numeric().map(|n| n.index().indexed_blocks())
    );
}

#[test]
fn a_refused_batch_leaves_the_channel_unchanged() {
    let samples: Vec<(u64, u8)> = (0..100).map(|n| (n, (n % 5) as u8)).collect();
    for kind in [0_u8, 3] {
        let mut channel = channel_of(kind, &samples);
        warm(&channel);
        let before = channel.clone();
        let times = [at(200), at(201)];
        let wrong_type = if kind == 0 {
            ChannelData::Integer(vec![1, 2])
        } else {
            ChannelData::Float(vec![1.0, 2.0])
        };
        assert_eq!(
            channel.append(&times, wrong_type),
            Err(ChannelError::TypeMismatch {
                expected: channel.value_type(),
                found: if kind == 0 {
                    ValueType::Integer
                } else {
                    ValueType::Float
                },
            })
        );
        assert_unchanged(&channel, &before);
        assert_eq!(
            channel.append(&times, data_of(kind, &[1])),
            Err(ChannelError::LengthMismatch {
                times: 2,
                values: 1
            })
        );
        assert_unchanged(&channel, &before);
        assert_eq!(
            channel.append(&[at(201), at(200)], data_of(kind, &[1, 2])),
            Err(ChannelError::UnsortedTimes),
            "a batch not in order"
        );
        assert_unchanged(&channel, &before);
        assert_eq!(
            channel.append(&[at(98)], data_of(kind, &[1])),
            Err(ChannelError::UnsortedTimes),
            "a batch starting before the channel's last time"
        );
        assert_unchanged(&channel, &before);
    }
    let mut channel = channel_of(3, &samples);
    warm(&channel);
    let before = channel.clone();
    let other = ChannelData::State {
        codes: vec![0],
        labels: ["A", "B"].map(str::to_owned).to_vec().into(),
    };
    assert!(matches!(
        channel.append(&[at(300)], other),
        Err(ChannelError::TypeMismatch { .. })
    ));
    let unlabeled = ChannelData::State {
        codes: vec![0, 7],
        labels: labels(),
    };
    assert_eq!(
        channel.append(&[at(300), at(301)], unlabeled),
        Err(ChannelError::StateCodeOutOfRange { code: 7, labels: 3 })
    );
    assert_unchanged(&channel, &before);
}

#[test]
fn appending_follows_the_built_caches_in_place() {
    let mut channel = Channel::float(id(), (0..1_000).map(|n| (at(n), n as f64)));
    let blocks = |c: &Channel| c.numeric().map(|n| n.index().indexed_blocks());
    assert_eq!(blocks(&channel), Some(1_000 / BLOCK));
    assert!(channel.numeric_built());
    let times: Vec<Timestamp> = (1_000..1_100).map(at).collect();
    channel
        .append(
            &times,
            ChannelData::Float((1_000..1_100).map(f64::from).collect()),
        )
        .unwrap();
    assert!(channel.numeric_built(), "the numeric view was not reset");
    assert_eq!(blocks(&channel), Some(1_100 / BLOCK), "the index grew");
    assert_eq!(
        channel
            .numeric()
            .and_then(|n| n.index().range(n.values(&channel), 0..1_100)),
        Some((0.0, 1_099.0))
    );
}

#[test]
fn caches_that_were_not_built_stay_unbuilt() {
    let mut channel = channel_of(2, &[(0, 0), (1, 1)]);
    append(&mut channel, 2, &[(2, 0)]).unwrap();
    assert!(!channel.numeric_built());
    assert_eq!(channel.transitions().len(), 3, "exact on first use");
}

#[test]
fn used_bytes_counts_the_columns_and_the_built_caches_from_their_lengths() {
    let mut channel = Channel::float(id(), (0..4).map(|n| (at(n), 1.0 + n as f64)));
    assert_eq!(channel.used_bytes(), 4 * 8 + 4 * 8, "times and values");
    let _ = channel.numeric();
    // The view adds no converted values for a float column and no
    // complete block of 32 samples yet, but keeps the start time of the
    // block the samples are in.
    assert_eq!(channel.used_bytes(), 4 * 8 + 4 * 8 + 8);
    let more: Vec<Timestamp> = (4..100).map(at).collect();
    channel
        .append(&more, ChannelData::Float(vec![0.5; 96]))
        .unwrap();
    // 100 samples: three complete blocks of 32 are indexed (16 bytes
    // each) with one summary of the first pair, and four block start
    // times are kept; the sums index has the same three blocks (a sample
    // follows each) and the same one pair, 48 bytes each.
    let expected = 100 * 8 + 100 * 8 + (3 + 1) * 16 + 4 * 8 + (3 + 1) * 48;
    assert_eq!(channel.used_bytes(), expected);
    let text = Channel::text(id(), [(at(1), "ab".to_owned())]);
    assert_eq!(text.used_bytes(), 8 + 2 + size_of::<String>());
}

#[test]
fn text_channels_append_too() {
    let mut channel = Channel::text(id(), [(at(1), "a".to_owned())]);
    warm(&channel);
    channel
        .append(&[at(2)], ChannelData::Text(vec!["b".to_owned()]))
        .unwrap();
    assert_eq!(channel.value(1), Some(Value::Text("b")));
    assert!(channel.numeric().is_none());
}

#[test]
fn appending_to_a_shared_time_column_copies_it_once() {
    let shared = Column::from_vec(vec![at(0), at(1)]);
    let mut grown =
        Channel::with_shared_times(id(), shared.clone(), ChannelData::Float(vec![1.0, 2.0]))
            .unwrap();
    let sibling = Channel::with_shared_times(
        ChannelId::parse("test/sibling").unwrap(),
        shared,
        ChannelData::Float(vec![3.0, 4.0]),
    )
    .unwrap();
    grown
        .append(&[at(2)], ChannelData::Float(vec![5.0]))
        .unwrap();
    assert_eq!(
        sibling.times(),
        [at(0), at(1)],
        "the sibling keeps its column"
    );
    assert_eq!(grown.times(), [at(0), at(1), at(2)]);
    assert!(!grown.times().shares_storage(&sibling.times()));
}

#[test]
fn lengths_at_the_chunk_boundaries_answer_as_one_built_whole() {
    let probes = [
        (0, 1000, 200),
        (400, 600, 37),
        (480, 520, 500),
        (0, 505, 64),
    ];
    for kind in 0..4 {
        for gap in [false, true] {
            for len in [CHUNK - 1, CHUNK, CHUNK + 1, 2 * CHUNK] {
                let samples = boundary_run(len, gap);
                let built = channel_of(kind, &samples);
                // In one batch, with the caches built before and after.
                let mut one = channel_of(kind, &[]);
                append(&mut one, kind, &samples).unwrap();
                assert_same(&mut one, &built, &probes).unwrap();
                // By appending the last sample alone to the rest.
                let mut alone = channel_of(kind, &samples[..len - 1]);
                warm(&alone);
                append(&mut alone, kind, &samples[len - 1..]).unwrap();
                assert_same(&mut alone, &built, &probes).unwrap();
                assert_same_statistics(&alone, &built, &probes).unwrap();
                // And a front dropped, by blocks and then by whole chunks.
                let mut cut = alone.clone();
                let mut rest = samples.clone();
                let removed = cut.drop_front(len / 3);
                rest.drain(..removed);
                assert_same(&mut cut, &channel_of(kind, &rest), &probes).unwrap();
                let removed = cut.trim_to(rest.len().saturating_sub(CHUNK / 2));
                rest.drain(..removed);
                assert_same(&mut cut, &channel_of(kind, &rest), &probes).unwrap();
                assert_same_statistics(&cut, &channel_of(kind, &rest), &probes).unwrap();
            }
        }
    }
}

#[test]
fn a_snapshot_shares_every_chunk_and_a_write_beside_it_copies_only_the_open_one() {
    let samples = boundary_run(2 * CHUNK + 10, false);
    let mut channel = channel_of(0, &samples);
    warm(&channel);
    let snapshot = channel.clone();
    assert!(channel.times().shares_storage(&snapshot.times()));
    append(&mut channel, 0, &[(samples.len() as u64 + 5, 1)]).unwrap();
    let (before, after) = (
        snapshot.times().range(..2 * CHUNK),
        channel.times().range(..2 * CHUNK),
    );
    assert!(
        before.shares_storage(&after),
        "the full chunks are still the same storage"
    );
    assert!(!snapshot.times().shares_storage(&channel.times()));
    assert_eq!(
        snapshot.len(),
        samples.len(),
        "the snapshot keeps its samples"
    );
    assert_eq!(&snapshot, &channel_of(0, &samples));
}

#[test]
fn equal_times_across_a_batch_boundary_merge_as_in_one_build() {
    let flips = [(0, 0_u8), (1, 1), (1, 0), (2, 0)];
    let built = channel_of(2, &flips);
    // Boolean: v % 2 == 0 is true; the second sample is false, then true again at the same time.
    let mut grown = channel_of(2, &flips[..2]);
    warm(&grown);
    assert_eq!(grown.transitions().len(), 2);
    append(&mut grown, 2, &flips[2..]).unwrap();
    assert_eq!(grown.transitions(), built.transitions());
    assert_eq!(
        grown.transitions(),
        [Transition { at: at(0), code: 1 }],
        "the later sample at one time overwrites and merges with the run before"
    );
    // The same for a state channel, with its mask index built.
    let states = [(0, 0_u8), (1, 1), (1, 0), (2, 1)];
    let built = channel_of(3, &states);
    let mut grown = channel_of(3, &states[..2]);
    warm(&grown);
    append(&mut grown, 3, &states[2..]).unwrap();
    assert_eq!(grown.transitions(), built.transitions());
    assert_eq!(grown.code_index(), built.code_index());
}

#[test]
fn a_batch_of_many_transitions_with_repeated_times_equals_a_built_channel() {
    // Alternating values, every seventh sample at the time of the one
    // before: over two chunks of transitions in one batch, so the ones
    // found wait and are handed over more than once, and an overwrite
    // comes while some wait.
    let samples: Vec<(u64, u8)> = (0..3 * CHUNK as u64)
        .scan(0, |time, n| {
            *time += u64::from(n % 7 != 0);
            Some((*time, u8::try_from(n % 2).unwrap()))
        })
        .collect();
    let built = channel_of(2, &samples);
    for start in [0, 1, 50, CHUNK - 1, CHUNK, CHUNK + 1] {
        let mut grown = channel_of(2, &samples[..start]);
        warm(&grown);
        append(&mut grown, 2, &samples[start..]).unwrap();
        assert!(grown.transitions() == built.transitions(), "from {start}");
        assert!(grown.code_index() == built.code_index(), "from {start}");
    }
}

/// A state channel of 100 labels over `codes`, one sample a second, two
/// to a time when `doubled`.
fn coded(codes: &[u32], first: usize, doubled: bool) -> (Channel, Arc<[String]>) {
    let labels: Arc<[String]> = (0..100).map(|n| format!("S{n}")).collect::<Vec<_>>().into();
    let times: Vec<Timestamp> = (0..codes.len())
        .map(|n| at(if doubled { n as u64 / 2 } else { n as u64 }))
        .collect();
    let channel = Channel::new(
        id(),
        times[..first].to_vec(),
        ChannelData::State {
            codes: codes[..first].to_vec(),
            labels: Arc::clone(&labels),
        },
    )
    .unwrap();
    (channel, labels)
}

proptest! {
    /// The code index of a state channel grown by appends, built before
    /// the first one, equals the index built over the final transitions:
    /// codes below and above 64, samples that share a time (the last
    /// transition is overwritten or dropped), any split into batches.
    #[test]
    fn the_code_index_grown_in_place_equals_the_built_one(
        codes in proptest::collection::vec(0_u32..100, 0..3_000),
        small in any::<bool>(),
        doubled in any::<bool>(),
        first in 0_usize..40,
        cuts in proptest::collection::vec(1_usize..400, 1..10),
    ) {
        let codes: Vec<u32> = if small {
            codes.iter().map(|code| code % 6).collect()
        } else {
            codes
        };
        let first = first.min(codes.len());
        let (mut channel, labels) = coded(&codes, first, doubled);
        let _ = channel.code_index();
        let mut start = first;
        let mut cuts = cuts.into_iter().cycle();
        while start < codes.len() {
            let end = (start + cuts.next().unwrap()).min(codes.len());
            let times: Vec<Timestamp> = (start..end)
                .map(|n| at(if doubled { n as u64 / 2 } else { n as u64 }))
                .collect();
            channel
                .append(
                    &times,
                    ChannelData::State {
                        codes: codes[start..end].to_vec(),
                        labels: Arc::clone(&labels),
                    },
                )
                .unwrap();
            start = end;
            prop_assert_eq!(
                channel.code_index(),
                &CodeIndex::build(channel.transition_column())
            );
        }
    }
}

/// One appended sample to an alternating on/off channel with its code
/// index built: the append now, and the rebuild it replaced. Run with
/// `cargo test -p octant-origin --release --lib code_index_probe --
/// --ignored --nocapture`.
#[test]
#[ignore = "timing probe; run in release"]
fn code_index_probe() {
    for count in [1_000_000_u64, 8_000_000] {
        let times: Vec<Timestamp> = (0..count).map(at).collect();
        let values: Vec<bool> = (0..count).map(|n| n % 2 == 0).collect();
        let mut channel = Channel::new(id(), times, ChannelData::Boolean(values)).unwrap();
        let _ = channel.code_index();
        // The median of 101 single appends: a column that grows past its
        // capacity copies once, and that is not the index's cost.
        let mut each: Vec<Duration> = (0..101)
            .map(|step| {
                let begun = Instant::now();
                channel
                    .append(
                        &[at(count + step)],
                        ChannelData::Boolean(vec![step % 2 == 0]),
                    )
                    .unwrap();
                begun.elapsed()
            })
            .collect();
        each.sort_unstable();
        let appended = each[50];
        let begun = Instant::now();
        let rebuilt = CodeIndex::build(channel.transition_column());
        let full = begun.elapsed();
        assert_eq!(channel.code_index(), &rebuilt);
        println!(
            "{count} samples: one append (median) {appended:?}, the rebuild it replaced {full:?}"
        );
    }
}

#[test]
fn a_state_channel_grows_its_labels_and_keeps_codes_index_and_transitions() {
    let labels = vec!["IDLE".to_owned(), "BUSY".to_owned()];
    let mut channel = Channel::state(
        id(),
        labels.clone(),
        [(at(1), 0), (at(2), 1), (at(3), 1), (at(4), 0)],
    )
    .unwrap();
    let before = channel.transitions().to_vec();
    let runs_before = channel.code_index().clone();
    let mut longer = labels.clone();
    longer.push("#2".to_owned());
    channel
        .grow_state_labels(Arc::from(longer.clone()))
        .unwrap();
    assert_eq!(channel.state_labels().unwrap(), &longer[..]);
    assert_eq!(channel.transitions(), &before[..]);
    assert_eq!(channel.code_index(), &runs_before);
    // A batch with the new labels is taken, and uses code 2.
    channel
        .append(
            &[at(5)],
            ChannelData::State {
                codes: vec![2],
                labels: Arc::from(longer),
            },
        )
        .unwrap();
    assert_eq!(
        channel.value(4),
        Some(Value::State {
            code: 2,
            label: "#2"
        })
    );
    assert_eq!(
        channel.kind(),
        ChannelKind::State(Arc::from(channel.state_labels().unwrap()))
    );
}

#[test]
fn labels_that_do_not_begin_with_the_old_ones_or_pass_256_are_refused() {
    let mut channel =
        Channel::state(id(), vec!["A".to_owned(), "B".to_owned()], [(at(1), 0)]).unwrap();
    let other: Arc<[String]> = Arc::from(vec!["B".to_owned(), "A".to_owned(), "C".to_owned()]);
    assert_eq!(
        channel.grow_state_labels(other),
        Err(ChannelError::StateLabelsNotExtended)
    );
    let wide: Arc<[String]> = (0..257)
        .map(|n| {
            if n == 0 {
                "A".to_owned()
            } else if n == 1 {
                "B".to_owned()
            } else {
                format!("#{n}")
            }
        })
        .collect();
    assert_eq!(
        channel.grow_state_labels(wide),
        Err(ChannelError::StateLabelsNotExtended)
    );
    let mut float = Channel::float(id(), std::iter::empty());
    assert_eq!(
        float.grow_state_labels(Arc::from(vec!["A".to_owned()])),
        Err(ChannelError::StateLabelsNotExtended)
    );
    assert_eq!(float.kind(), ChannelKind::Number);
}
