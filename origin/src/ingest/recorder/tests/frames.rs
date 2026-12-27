//! # Tests of the Other Frames of a Recording
//!
//! The layout, its names, the counters, the run and its marks.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recorder/tests/frames.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | what each message becomes in the file |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Recorder`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use std::time::Instant;

#[test]
fn a_layout_with_descriptions_writes_one_channels_frame_and_a_reconnect_none() {
    let sink = Memory::default();
    let bytes = Arc::clone(&sink.bytes);
    let (recorder, tap) = Recorder::start_writer(move || Ok(sink), source(), run());
    let described = vec![
        ChannelDescription {
            kind: crate::ChannelKind::Boolean,
            ..ChannelDescription::default()
        },
        ChannelDescription::default(),
    ];
    let with = |descriptions| {
        RecordMessage::Layout(Layout {
            channels: channels(&[("a", "A", None), ("b", "B", None)]),
            descriptions,
        })
    };
    tap.try_send(with(Some(described.clone()))).unwrap();
    tap.try_send(samples(0, 0, 2)).unwrap();
    tap.try_send(RecordMessage::Connection(Timestamp::from_nanos(9)))
        .unwrap();
    tap.try_send(with(Some(described.clone()))).unwrap();
    assert_eq!(recorder.stop().result, Ok(()));
    let read = read_recording(bytes.lock().unwrap().as_slice()).unwrap();
    assert!(read.ended_cleanly && read.problem.is_none());
    assert_eq!(read.descriptions, Some(described));
    assert_eq!(read.unknown_frames, 0);
    // A layout with none writes no `Channels` frame.
    let sink = Memory::default();
    let plain = Arc::clone(&sink.bytes);
    let (recorder, tap) = Recorder::start_writer(move || Ok(sink), source(), run());
    tap.try_send(with(None)).unwrap();
    assert_eq!(recorder.stop().result, Ok(()));
    let read = read_recording(plain.lock().unwrap().as_slice()).unwrap();
    assert_eq!(read.descriptions, None);
}

#[test]
fn the_counters_frame_carries_the_refusals_of_the_binary_decoder_and_the_framer() {
    let sink = Memory::default();
    let bytes = Arc::clone(&sink.bytes);
    let (recorder, tap) = Recorder::start_writer(move || Ok(sink), source(), run());
    let mut stats = LiveStats::default();
    stats.decoder.bad_checksums = 3;
    stats.decoder.short_frames = 4;
    stats.decoder.header_mismatches = 5;
    stats.framer.unknown_ids = 6;
    tap.try_send(RecordMessage::Counters(stats)).unwrap();
    assert_eq!(recorder.stop().result, Ok(()));
    let read = read_recording(bytes.lock().unwrap().as_slice()).unwrap();
    let counter = |name: &str| {
        read.counters
            .iter()
            .find(|(counter, _)| counter == name)
            .map(|(_, value)| *value)
    };
    assert_eq!(counter("bad_checksums"), Some(3));
    assert_eq!(counter("short_frames"), Some(4));
    assert_eq!(counter("header_mismatches"), Some(5));
    assert_eq!(counter("unknown_ids"), Some(6));
    assert_eq!(counter("lines"), Some(0));
}

#[test]
fn a_second_layout_of_the_same_channels_is_a_relabel_and_other_channels_end_the_recorder() {
    let sink = Memory::default();
    let bytes = Arc::clone(&sink.bytes);
    let (recorder, tap) = Recorder::start_writer(move || Ok(sink), source(), run());
    tap.try_send(layout()).unwrap();
    tap.try_send(layout_of(&[("a", "Alpha", Some("V")), ("b", "B", None)]))
        .unwrap();
    tap.try_send(samples(0, 0, 1)).unwrap();
    tap.try_send(layout_of(&[("x", "x", None)])).unwrap();
    tap.try_send(samples(0, 5, 1)).unwrap();
    let report = recorder.stop();
    let error = report.result.unwrap_err();
    assert!(error.contains("channels changed"), "{error}");
    let read = read_recording(bytes.lock().unwrap().as_slice()).unwrap();
    assert_eq!(read.channels[0].info.label, "Alpha", "written as a relabel");
    assert_eq!(read.channels[0].values, [0.0], "what came before is kept");
    assert!(!read.ended_cleanly);
}

#[test]
fn the_run_frame_follows_the_source_and_marks_are_written_in_order() {
    let sink = Memory::default();
    let bytes = Arc::clone(&sink.bytes);
    let mut info = run();
    info.operator = "Ada".to_owned();
    let (recorder, tap) = Recorder::start_writer(move || Ok(sink), source(), info.clone());
    tap.try_send(layout()).unwrap();
    tap.try_send(samples(0, 0, 2)).unwrap();
    assert!(recorder.mark(Event::new(Timestamp::from_nanos(7), "first").unwrap()));
    tap.try_send(samples(0, 2, 2)).unwrap();
    assert!(recorder.mark(Event::new(Timestamp::from_nanos(9), "second").unwrap()));
    let report = recorder.stop();
    assert_eq!((report.result, report.marks_lost), (Ok(()), 0));
    let read = read_recording(bytes.lock().unwrap().as_slice()).unwrap();
    assert!(read.problem.is_none() && read.ended_cleanly);
    assert_eq!(read.run, Some(info));
    let labels: Vec<&str> = read.events.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(labels, ["first", "second"]);
    assert_eq!(read.channels[0].values, [0.0, 1.0, 2.0, 3.0]);
}

#[test]
fn a_mark_on_a_full_queue_returns_false_at_once_and_the_report_counts_it() {
    let sink = Memory::default();
    let bytes = Arc::clone(&sink.bytes);
    let (release, wait) = std::sync::mpsc::channel::<()>();
    // The thread waits in `open`, so nothing is taken off the queue.
    let (recorder, _tap) = Recorder::start_sized(
        move || {
            let _ = wait.recv();
            Ok(sink)
        },
        source(),
        run(),
        2,
    );
    let mark = |label: &str| Event::new(Timestamp::from_nanos(1), label).unwrap();
    assert!(recorder.mark(mark("one")));
    assert!(recorder.mark(mark("two")));
    let started = Instant::now();
    assert!(!recorder.mark(mark("three")), "the queue holds two");
    assert!(!recorder.mark(mark("four")));
    assert!(started.elapsed() < Duration::from_secs(1), "never waits");
    let mut broken = mark("broken");
    broken.end = Some(Timestamp::from_nanos(0));
    assert!(!recorder.mark(broken), "an event that breaks the rules");
    release.send(()).unwrap();
    let report = recorder.stop();
    assert_eq!((report.result, report.marks_lost), (Ok(()), 3));
    let read = read_recording(bytes.lock().unwrap().as_slice()).unwrap();
    let labels: Vec<&str> = read.events.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(labels, ["one", "two"]);
}
