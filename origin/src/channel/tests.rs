//! # Channel Tests
//!
//! Building a channel and asking it for its samples; what follows a channel
//! that grows is tested beside, a file for each part.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/channel/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `append`, `trim`, `gaps`, `transitions` | modules | the tests of a growing channel, of a trimmed one, of its gaps and of its changes |
//! | `support` | module | the channels they start from, and how two are compared |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::Channel`]; `proptest` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod append;
mod gaps;
mod support;
mod transitions;
mod trim;

use super::*;
use proptest::prelude::*;
use std::time::Duration;

fn at(seconds: u64) -> Timestamp {
    Timestamp::UNIX_EPOCH + Duration::from_secs(seconds)
}

fn id() -> ChannelId {
    ChannelId::parse("test/channel").unwrap()
}

fn float(times: &[u64]) -> Channel {
    Channel::float(id(), times.iter().map(|&time| (at(time), time as f64)))
}

fn labels() -> Vec<String> {
    ["IDLE", "PURGE", "RUN"].map(str::to_owned).to_vec()
}

#[test]
fn samples_are_sorted_on_construction_with_values_kept_aligned() {
    let channel = float(&[5, 1, 3]);
    assert_eq!(channel.times(), [at(1), at(3), at(5)]);
    assert_eq!(channel.data(), &ChannelData::Float(vec![1.0, 3.0, 5.0]));
}

#[test]
fn equal_times_keep_their_original_order() {
    let channel = Channel::integer(id(), [(at(1), 10), (at(1), 20), (at(0), 0)]);
    assert_eq!(channel.data(), &ChannelData::Integer(vec![0, 10, 20]));
}

#[test]
fn accessors_return_construction_values() {
    let channel = float(&[1, 2]).with_unit("bar");
    assert_eq!(channel.id().as_str(), "test/channel");
    assert_eq!(channel.unit(), Some("bar"));
    assert_eq!(channel.value_type(), ValueType::Float);
    assert_eq!(channel.len(), 2);
    assert!(!channel.is_empty());
    assert_eq!(float(&[]).unit(), None);
}

#[test]
fn label_defaults_to_the_last_id_segment_and_can_be_replaced() {
    assert_eq!(float(&[]).label(), "channel");
    let labeled = float(&[]).with_label("Main channel");
    assert_eq!(labeled.label(), "Main channel");
    assert_eq!(
        labeled.id().as_str(),
        "test/channel",
        "the label is not the identity"
    );
}

#[test]
fn metadata_is_replaced_as_a_whole() {
    let meta = ChannelMeta {
        unit: Some("°C".to_owned()),
        description: Some("Cabin air".to_owned()),
        ..ChannelMeta::default()
    };
    let channel = float(&[]).with_meta(meta.clone());
    assert_eq!(channel.meta(), &meta);
}

#[test]
fn every_value_type_round_trips_through_its_constructor() {
    let boolean = Channel::boolean(id(), [(at(1), true)]);
    assert_eq!(boolean.value(0), Some(Value::Boolean(true)));
    let text = Channel::text(id(), [(at(1), "ignition".to_owned())]);
    assert_eq!(text.value(0), Some(Value::Text("ignition")));
    let state = Channel::state(id(), labels(), [(at(1), 2)]).unwrap();
    assert_eq!(
        state.value(0),
        Some(Value::State {
            code: 2,
            label: "RUN"
        })
    );
    assert_eq!(state.value_type(), ValueType::State);
    assert_eq!(state.value(1), None);
}

#[test]
fn mismatched_columns_and_unknown_state_codes_are_rejected() {
    assert_eq!(
        Channel::new(id(), vec![at(1)], ChannelData::Float(vec![])),
        Err(ChannelError::LengthMismatch {
            times: 1,
            values: 0
        })
    );
    let error = Channel::state(id(), labels(), [(at(1), 3)]).unwrap_err();
    assert_eq!(
        error,
        ChannelError::StateCodeOutOfRange { code: 3, labels: 3 }
    );
    assert_eq!(error.to_string(), "state code 3 has no label (there are 3)");
    assert_eq!(
        ChannelError::LengthMismatch {
            times: 2,
            values: 1
        }
        .to_string(),
        "2 times but 1 values"
    );
}

#[test]
fn channels_can_share_one_time_column() {
    let at = |millis| Timestamp::UNIX_EPOCH + std::time::Duration::from_millis(millis);
    let times = Column::from_vec(vec![at(0), at(10), at(20)]);
    let a = Channel::with_shared_times(
        ChannelId::parse("r/a").unwrap(),
        times.clone(),
        ChannelData::Float(vec![1.0, 2.0, 3.0]),
    )
    .unwrap();
    let b = Channel::with_shared_times(
        ChannelId::parse("r/b").unwrap(),
        times,
        ChannelData::Boolean(vec![true, false, true]),
    )
    .unwrap();
    assert!(a.times().shares_storage(&b.times()));
    assert_eq!(
        a.value_at_or_before(at(15)),
        Some((at(10), Value::Float(2.0)))
    );
}

#[test]
fn a_shared_time_column_must_fit_and_be_in_order() {
    let at = |millis| Timestamp::UNIX_EPOCH + std::time::Duration::from_millis(millis);
    let id = || ChannelId::parse("r/a").unwrap();
    assert_eq!(
        Channel::with_shared_times(
            id(),
            Column::from_vec(vec![at(0)]),
            ChannelData::Float(vec![1.0, 2.0])
        ),
        Err(ChannelError::LengthMismatch {
            times: 1,
            values: 2
        })
    );
    assert_eq!(
        Channel::with_shared_times(
            id(),
            Column::from_vec(vec![at(10), at(0)]),
            ChannelData::Float(vec![1.0, 2.0])
        ),
        Err(ChannelError::UnsortedTimes)
    );
}

#[test]
fn asking_whether_a_channel_is_numeric_builds_nothing() {
    let id = |name: &str| ChannelId::parse(name).unwrap();
    let at = |n: u64| Timestamp::UNIX_EPOCH + std::time::Duration::from_secs(n);
    let integer = Channel::integer(id("t/i"), [(at(0), 1), (at(1), 2)]);
    let boolean = Channel::boolean(id("t/b"), [(at(0), true), (at(1), false)]);
    let text = Channel::text(id("t/s"), [(at(0), "a".to_owned())]);
    assert!(integer.is_numeric() && boolean.is_numeric());
    assert!(!text.is_numeric());
    assert!(!integer.numeric_built() && !boolean.numeric_built());
    assert!(integer.numeric().is_some());
    assert!(integer.numeric_built());
    assert!(
        !boolean.numeric_built(),
        "building one channel's view builds no other"
    );
}

#[test]
fn empty_channel_has_no_span_and_no_samples() {
    let channel = float(&[]);
    assert!(channel.is_empty());
    assert!(channel.data().is_empty());
    assert_eq!(channel.time_span(), None);
    assert_eq!(channel.samples_in(&(at(0)..=at(10))).count(), 0);
    assert_eq!(channel.value_at_or_before(at(10)), None);
}

#[test]
fn time_span_covers_first_to_last_sample() {
    assert_eq!(float(&[7, 2, 11]).time_span(), Some(at(2)..=at(11)));
}

#[test]
fn range_queries_include_both_ends() {
    let channel = float(&[2, 7, 11]);
    assert_eq!(channel.range_in(&(at(2)..=at(7))), 0..2);
    assert!(channel.range_in(&(at(3)..=at(6))).is_empty());
    assert_eq!(channel.samples_in(&(at(0)..=at(99))).count(), 3);
}

#[test]
fn inverted_range_selects_nothing() {
    let inverted = at(9)..=at(1);
    assert!(float(&[2, 7]).range_in(&inverted).is_empty());
}

#[test]
fn value_at_or_before_holds_the_latest_reading() {
    let channel = float(&[2, 7, 11]);
    assert_eq!(channel.value_at_or_before(at(1)), None);
    assert_eq!(
        channel.value_at_or_before(at(7)),
        Some((at(7), Value::Float(7.0)))
    );
    assert_eq!(
        channel.value_at_or_before(at(9)),
        Some((at(7), Value::Float(7.0)))
    );
    assert_eq!(
        channel.value_at_or_before(at(99)),
        Some((at(11), Value::Float(11.0)))
    );
}

/// Builds a channel of the type chosen by `kind` from `(seconds, raw)`
/// pairs.
fn typed(kind: u8, samples: &[(u64, u8)]) -> Channel {
    let pairs = samples.iter().map(|&(time, raw)| (at(time), raw));
    match kind % 5 {
        0 => Channel::float(id(), pairs.map(|(t, raw)| (t, f64::from(raw)))),
        1 => Channel::integer(id(), pairs.map(|(t, raw)| (t, i64::from(raw)))),
        2 => Channel::boolean(id(), pairs.map(|(t, raw)| (t, raw % 2 == 1))),
        3 => Channel::state(
            id(),
            labels(),
            pairs.map(|(t, raw)| (t, u32::from(raw % 3))),
        )
        .unwrap(),
        _ => Channel::text(id(), pairs.map(|(t, raw)| (t, raw.to_string()))),
    }
}

proptest! {
    /// For every value type, range and cursor queries agree with a linear
    /// scan over the sorted samples.
    #[test]
    fn queries_match_a_linear_scan_for_every_type(
        kind in 0_u8..5,
        samples in proptest::collection::vec((0_u64..200, any::<u8>()), 0..48),
        start in 0_u64..200,
        length in 0_u64..200,
        cursor in 0_u64..220,
    ) {
        let channel = typed(kind, &samples);
        let all: Vec<_> = (0..channel.len())
            .map(|index| (channel.times()[index], channel.value(index).unwrap()))
            .collect();
        prop_assert!(channel.times().is_sorted(), "sorted");

        let range = at(start)..=at(start + length);
        let expected: Vec<_> = all.iter().filter(|(time, _)| range.contains(time)).copied().collect();
        prop_assert_eq!(channel.samples_in(&range).collect::<Vec<_>>(), expected);

        let expected_cursor = all.iter().rev().find(|(time, _)| *time <= at(cursor)).copied();
        prop_assert_eq!(channel.value_at_or_before(at(cursor)), expected_cursor);
    }

    /// Construction keeps every `(time, value)` pair; it only reorders.
    #[test]
    fn construction_preserves_the_multiset_of_samples(
        samples in proptest::collection::vec((0_u64..50, any::<u8>()), 0..32),
    ) {
        let channel = Channel::integer(id(), samples.iter().map(|&(t, v)| (at(t), i64::from(v))));
        let mut expected: Vec<_> = samples.iter().map(|&(t, v)| (at(t), i64::from(v))).collect();
        let mut actual: Vec<_> = (0..channel.len())
            .filter_map(|index| match channel.value(index) {
                Some(Value::Integer(value)) => Some((channel.times()[index], value)),
                _ => None,
            })
            .collect();
        expected.sort_unstable();
        actual.sort_unstable();
        prop_assert_eq!(actual, expected);
    }
}
