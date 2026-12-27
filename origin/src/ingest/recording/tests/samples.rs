//! # Tests of What a Session Writes
//!
//! The source, the layout, the samples, the counters and the silences of a
//! session, written and read back.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recording/tests/samples.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | what was written is what is read; what the writer refuses; a batch longer than a frame; how long a source was listened to |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::super::writer`], [`super::super::reader`]; [`crate::silence`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::silence::{Silence, SilenceWatch, Silent};

#[test]
fn a_recording_reads_back_what_was_written() {
    let (bytes, ends) = small();
    let recording = read(&bytes);
    assert_eq!(recording.source, Some(source()));
    assert_eq!(recording.connections, [at(5), at(20)]);
    assert_eq!(recording.channels.len(), 2);
    assert_eq!(recording.channels[0].info, info("ch1", "lat", Some("ns")));
    assert_eq!(recording.channels[0].times, [at(1), at(2), at(30)]);
    assert_eq!(recording.channels[0].values, [1.5, -2.5, 0.0]);
    assert_eq!(recording.channels[1].info, info("temp", "Temp", None));
    assert_eq!(recording.channels[1].values, [f64::INFINITY]);
    assert_eq!(recording.counters, [("lines".to_owned(), 5)]);
    assert_eq!(
        recording.losses,
        [Loss {
            at: at(9),
            samples: 4
        }]
    );
    assert!(recording.ended_cleanly);
    assert_eq!(recording.frames as usize, ends.len() - 1);
    assert_eq!((recording.tail, recording.problem), (0, None));
}

#[test]
fn the_writer_refuses_what_would_make_the_file_unreadable() {
    let mut writer = RecordingWriter::new(Vec::new()).unwrap();
    let before = "before the source";
    assert!(writer.connection(at(1)).is_err(), "{before}");
    assert!(writer.layout(&[]).is_err(), "{before}");
    assert!(writer.counters(&[]).is_err(), "{before}");
    assert!(writer.quiet(at(1)).is_err(), "{before}");
    assert!(writer.loss(at(1), 1).is_err(), "{before}");
    assert!(writer.end().is_err(), "{before}");
    writer.source(&source()).unwrap();
    let many = vec![info("a", "a", None); MAX_FIELDS + 1];
    assert!(writer.layout(&many).is_err(), "more channels than a source");
    assert!(writer.source(&source()).is_err(), "twice");
    assert!(writer.samples(0, &[at(1)], &[1.0]).is_err(), "no layout");
    writer.layout(&[info("a", "a", None)]).unwrap();
    assert!(writer.layout(&[info("a", "a", None)]).is_err(), "twice");
    assert!(writer.samples(1, &[at(1)], &[1.0]).is_err(), "no channel 1");
    assert!(writer.samples(0, &[at(1)], &[]).is_err(), "unequal");
    assert!(writer.relabel(&[]).is_err(), "wrong count");
    let before = writer.bytes_written();
    writer.samples(0, &[], &[]).unwrap();
    assert_eq!(writer.bytes_written(), before, "an empty batch is nothing");
}

#[test]
fn a_long_batch_is_split_into_frames_of_the_limit() {
    let count = MAX_FRAME_SAMPLES + 5;
    let times: Vec<Timestamp> = (0..count as i64).map(at).collect();
    let values: Vec<f64> = (0..count).map(|n| n as f64).collect();
    let mut writer = writer_of(&[info("a", "a", None)]);
    writer.samples(0, &times, &values).unwrap();
    let recording = read_back(writer);
    assert_eq!(
        recording.frames, 5,
        "source, layout, two sample frames, end"
    );
    assert_eq!(recording.channels[0].times, times);
    assert_eq!(recording.channels[0].values, values);
}

#[test]
fn a_recording_knows_how_long_its_source_was_listened_to() {
    let second = |seconds: i64| at(seconds * 1_000_000_000);
    let batch = |from: i64| -> Vec<Timestamp> { (from..from + 20).map(second).collect() };
    let mut writer = writer_of(&kind_layout());
    writer.connection(second(0)).unwrap();
    writer.samples(0, &batch(0), &[0.0; 20]).unwrap();
    // Nothing for a minute, then the connection ends; the next one.
    for until in 20..80 {
        writer.quiet(second(until)).unwrap();
    }
    writer.connection(second(500)).unwrap();
    writer.samples(0, &batch(500), &[0.0; 20]).unwrap();
    // It stops again, and the recording is stopped a while later.
    writer.quiet(second(600)).unwrap();
    let mut recording = read_back(writer);
    assert_eq!(recording.unknown_frames, 0);
    let listened = recording.listened.clone();
    let channels = recording.take_channels("board").channels;
    let (mut watch, mut found) = (SilenceWatch::default(), Vec::new());
    assert!(!watch.read(&channels, &listened, usize::MAX, &mut found));
    found.extend_from_slice(watch.open());
    let silence = |from, until, over| Silence {
        from: second(from),
        until: second(until),
        silent: Silent::All,
        over,
    };
    assert_eq!(found, [silence(19, 79, true), silence(519, 600, false)]);
}
