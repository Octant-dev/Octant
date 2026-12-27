//! # Round Trips of Recordings
//!
//! Any session, any descriptions and any run, written in any batching, read
//! back equal.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recording/tests/round_trip.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | three properties over sessions, descriptions with samples, and runs with events |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::super::writer`], [`super::super::reader`]; `proptest` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::{convert, ChannelData};
use proptest::prelude::*;

/// One thing a test session writes.
#[derive(Clone, Debug)]
enum Step {
    Samples {
        channel: usize,
        batch: Vec<(i64, f64)>,
    },
    Connection(i64),
    Counters(Vec<(String, u64)>),
    Loss(i64, u64),
    Relabel(Vec<(String, Option<String>)>),
}

/// A value that is equal to itself.
fn finite() -> impl Strategy<Value = f64> {
    any::<f64>().prop_filter("finite", |value| value.is_finite())
}

/// Any short text.
fn text() -> impl Strategy<Value = String> {
    ".{0,12}"
}

proptest! {
    /// Any session, whatever its channels are called and however its samples
    /// are batched, reads back as it was written, bit for bit.
    #[test]
    fn any_session_written_in_any_batching_reads_back_equal(
        name in text(),
        description in text(),
        version in text(),
        started in any::<i64>(),
        layout in proptest::collection::vec((text(), text(), proptest::option::of(text())), 0..=8),
        steps in proptest::collection::vec(0_u8..5, 0..40),
        seed in proptest::collection::vec((any::<i64>(), finite()), 0..30),
        more in proptest::collection::vec(text(), 0..8),
    ) {
        let channels = layout.len();
        let layout: Vec<ChannelInfo> = layout
            .into_iter()
            .map(|(segment, label, unit)| ChannelInfo { segment, label, unit })
            .collect();
        let mut texts = more.into_iter().cycle();
        let mut samples = seed.into_iter().cycle();
        let mut plan = Vec::new();
        for (number, kind) in steps.into_iter().enumerate() {
            let step = match kind {
                0 | 1 if channels > 0 => Step::Samples {
                    channel: number % channels,
                    batch: samples.by_ref().take(number % 7 + 1).collect(),
                },
                2 => Step::Connection(number as i64 * 1_000),
                3 => Step::Counters(vec![(texts.next().unwrap_or_default(), number as u64)]),
                4 if channels > 0 => Step::Relabel(
                    (0..channels)
                        .map(|index| (format!("{}{index}", texts.next().unwrap_or_default()), None))
                        .collect(),
                ),
                _ => Step::Loss(number as i64, number as u64 * 3),
            };
            plan.push(step);
        }

        let mut writer = RecordingWriter::new(Vec::new()).unwrap();
        let expected_source = SourceInfo { name, description, version, started: at(started) };
        writer.source(&expected_source).unwrap();
        writer.layout(&layout).unwrap();
        let mut expected: Vec<RecordedChannel> = layout
            .iter()
            .map(|info| RecordedChannel { info: info.clone(), times: Vec::new(), values: Vec::new() })
            .collect();
        let (mut connections, mut counters, mut losses) = (Vec::new(), Vec::new(), Vec::new());
        for step in plan {
            match step {
                Step::Samples { channel, batch } => {
                    let times: Vec<Timestamp> = batch.iter().map(|(time, _)| at(*time)).collect();
                    let values: Vec<f64> = batch.iter().map(|(_, value)| *value).collect();
                    writer.samples(channel, &times, &values).unwrap();
                    expected[channel].times.extend(times);
                    expected[channel].values.extend(values);
                }
                Step::Connection(time) => {
                    writer.connection(at(time)).unwrap();
                    connections.push(at(time));
                }
                Step::Counters(list) => {
                    let borrowed: Vec<(&str, u64)> =
                        list.iter().map(|(name, value)| (name.as_str(), *value)).collect();
                    writer.counters(&borrowed).unwrap();
                    counters = list;
                }
                Step::Loss(time, lost) => {
                    writer.loss(at(time), lost).unwrap();
                    losses.push(Loss { at: at(time), samples: lost });
                }
                Step::Relabel(labels) => {
                    let infos: Vec<ChannelInfo> = labels
                        .iter()
                        .zip(&layout)
                        .map(|((label, unit), info)| ChannelInfo {
                            segment: info.segment.clone(),
                            label: label.clone(),
                            unit: unit.clone(),
                        })
                        .collect();
                    writer.relabel(&infos).unwrap();
                    for (channel, (label, unit)) in expected.iter_mut().zip(labels) {
                        channel.info.label = label;
                        channel.info.unit = unit;
                    }
                }
            }
        }
        let recording = read_back(writer);

        prop_assert_eq!(recording.source, Some(expected_source));
        prop_assert_eq!(recording.connections, connections);
        prop_assert_eq!(recording.counters, counters);
        prop_assert_eq!(recording.losses, losses);
        prop_assert!(recording.ended_cleanly);
        prop_assert_eq!((recording.tail, recording.problem), (0, None));
        prop_assert_eq!(recording.channels.len(), expected.len());
        for (got, want) in recording.channels.iter().zip(&expected) {
            prop_assert_eq!(&got.info, &want.info);
            prop_assert_eq!(&got.times, &want.times);
            let got_bits: Vec<u64> = got.values.iter().map(|value| value.to_bits()).collect();
            let want_bits: Vec<u64> = want.values.iter().map(|value| value.to_bits()).collect();
            prop_assert_eq!(got_bits, want_bits, "bit for bit");
        }
    }
}

/// A description a device file could give.
fn description() -> impl Strategy<Value = ChannelDescription> {
    let bound = || proptest::option::of(-1_000_i32..1_000).prop_map(|b| b.map(f64::from));
    prop_oneof![
        Just(ChannelDescription::default()),
        Just(ChannelDescription {
            kind: ChannelKind::Boolean,
            ..ChannelDescription::default()
        }),
        (1_usize..6).prop_map(|count| ChannelDescription {
            kind: ChannelKind::State((0..count).map(|n| format!("S{n}")).collect()),
            ..ChannelDescription::default()
        }),
        (
            bound(),
            bound(),
            proptest::option::of((-100_i32..100, 1_i32..100)),
            any::<bool>(),
        )
            .prop_map(|(low, high, range, alarm)| {
                let (low, high) = match (low, high) {
                    (Some(a), Some(b)) => (Some(a.min(b)), Some(a.max(b))),
                    other => other,
                };
                let warning =
                    (low.is_some() || high.is_some()).then(|| Limits::new(low, high).unwrap());
                let alarm = (alarm && warning.is_some())
                    .then(|| Limits::new(low.map(|l| l - 10.0), high.map(|h| h + 10.0)).unwrap());
                ChannelDescription {
                    kind: ChannelKind::Number,
                    warning,
                    alarm,
                    range: range.map(|(min, span)| {
                        Limits::range(f64::from(min), f64::from(min + span)).unwrap()
                    }),
                }
            }),
    ]
}

proptest! {
    /// Any descriptions and any samples, written in any batching, read
    /// back as equal descriptions and as the channels the one conversion
    /// rule makes of the same numbers.
    #[test]
    fn any_descriptions_and_samples_read_back_equal_and_typed(
        described in proptest::collection::vec(description(), 1..6),
        cuts in proptest::collection::vec(1_usize..9, 1..8),
        values in proptest::collection::vec(
            prop_oneof![
                (-2_i32..9).prop_map(f64::from),
                Just(0.5),
                Just(300.0),
                Just(f64::NAN),
                Just(f64::INFINITY),
            ],
            0..40,
        ),
    ) {
        let layout: Vec<ChannelInfo> = (0..described.len())
            .map(|n| info(&format!("c{n}"), &format!("C{n}"), None))
            .collect();
        let mut writer = writer_of(&layout);
        writer.descriptions(&described).unwrap();
        let times: Vec<Timestamp> = (0..values.len() as i64).map(at).collect();
        for channel in 0..described.len() {
            let mut start = 0;
            let mut cut = cuts.iter().cycle();
            while start < values.len() {
                let end = (start + cut.next().unwrap()).min(values.len());
                writer
                    .samples(channel, &times[start..end], &values[start..end])
                    .unwrap();
                start = end;
            }
        }
        let mut recording = read_back(writer);
        prop_assert_eq!(&recording.descriptions, &Some(described.clone()));
        let opened = recording.take_channels("board");
        prop_assert_eq!(opened.channels.len(), described.len());
        let mut rejected = 0;
        for (channel, description) in opened.channels.iter().zip(&described) {
            let made = convert(&description.kind, &times, values.clone());
            rejected += made.rejected;
            prop_assert_eq!(channel.len(), made.times.len());
            prop_assert_eq!(channel.times(), &made.times[..]);
            match (&description.kind, &made.data) {
                (ChannelKind::State(_), ChannelData::State { labels, .. }) => {
                    prop_assert_eq!(channel.state_labels().unwrap(), &labels[..]);
                }
                (ChannelKind::Boolean, _) => {
                    prop_assert_eq!(channel.kind(), ChannelKind::Boolean);
                }
                _ => prop_assert_eq!(channel.kind(), ChannelKind::Number),
            }
            prop_assert_eq!(channel.meta().warning, description.warning);
            prop_assert_eq!(channel.meta().alarm, description.alarm);
            prop_assert_eq!(channel.meta().range, description.range);
        }
        prop_assert_eq!(opened.rejected, rejected);
    }
}

/// Any good run id.
fn run_ids() -> impl Strategy<Value = RunId> {
    any::<[u8; 16]>().prop_map(|mut bytes| {
        bytes[6] = (bytes[6] & 0x0F) | 0x40;
        bytes[8] = (bytes[8] & 0x3F) | 0x80;
        RunId::from_bytes(bytes).unwrap()
    })
}

proptest! {
    /// Any run and any events that follow the rules read back equal.
    #[test]
    fn any_run_and_any_valid_events_read_back_equal(
        run_id in run_ids(),
        operator in "\\PC{0,20}",
        device in proptest::option::of(("\\PC{0,12}", "\\PC{0,60}")),
        before_record in any::<u64>(),
        base in any::<u64>(),
        events in proptest::collection::vec(
            (any::<i64>(), proptest::option::of(0_u32..1_000_000), "[a-z ]{0,5}[a-z]\\PC{0,20}", proptest::option::of("\\PC{0,40}")),
            0..12,
        ),
    ) {
        let run = RunInfo { run_id, operator, device, before_record };
        let events: Vec<Event> = events
            .into_iter()
            .enumerate()
            .map(|(index, (time, span, label, note))| Event {
                id: EventId::from_u64(base.wrapping_add(index as u64)),
                at: at(time / 2),
                end: span.map(|span| at(time / 2 + i64::from(span))),
                label: label.chars().take(128).collect(),
                note,
            })
            .collect();
        let mut writer = with_source();
        writer.run(&run).unwrap();
        for event in &events {
            writer.event(event).unwrap();
        }
        let read = read_back(writer);
        prop_assert!(read.problem.is_none() && read.ended_cleanly);
        prop_assert_eq!(read.run, Some(run));
        prop_assert_eq!(read.events, events);
        prop_assert_eq!(read.events_left_out, 0);
    }
}
