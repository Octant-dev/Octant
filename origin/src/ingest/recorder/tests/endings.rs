//! # Tests of How a Recording Ends
//!
//! A stop, a disk that fails, and a file that cannot be made.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recorder/tests/endings.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | the report of the recorder, and what the file holds then |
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

#[test]
fn what_goes_through_the_tap_is_in_the_file_and_a_stop_ends_it_cleanly() {
    let sink = Memory::default();
    let bytes = Arc::clone(&sink.bytes);
    let (recorder, tap) = Recorder::start_writer(move || Ok(sink), source(), run());
    tap.try_send(RecordMessage::Connection(Timestamp::from_nanos(5)))
        .unwrap();
    tap.try_send(layout()).unwrap();
    tap.try_send(samples(0, 0, 3)).unwrap();
    tap.try_send(samples(1, 0, 2)).unwrap();
    tap.note_lost(7);
    tap.try_send(RecordMessage::Counters(LiveStats::default()))
        .unwrap();
    let report = recorder.stop();
    assert_eq!(report.result, Ok(()));
    assert_eq!((report.progress.samples, report.progress.lost), (5, 7));
    let read = read_recording(bytes.lock().unwrap().as_slice()).unwrap();
    assert!(read.ended_cleanly && read.problem.is_none());
    assert_eq!(read.connections.len(), 1);
    assert_eq!(read.channels[0].values, [0.0, 1.0, 2.0]);
    assert_eq!(read.channels[1].info.label, "B");
    assert_eq!((read.losses[0].samples, read.counters.len()), (7, 23));
}

#[test]
fn a_sink_that_fails_mid_frame_leaves_a_file_that_reads_to_the_last_whole_frame() {
    // The size of a file with two samples frames and the end frame, to
    // put the failure ten bytes into a third.
    let two_frames = {
        let sink = Memory::default();
        let bytes = Arc::clone(&sink.bytes);
        let (recorder, tap) = Recorder::start_writer(move || Ok(sink), source(), run());
        tap.try_send(layout()).unwrap();
        tap.try_send(samples(0, 0, BATCH)).unwrap();
        tap.try_send(samples(0, BATCH, BATCH)).unwrap();
        let _ = recorder.stop();
        let length = bytes.lock().unwrap().len();
        length - 9
    };
    let sink = Memory {
        budget: Some(two_frames + 10),
        ..Memory::default()
    };
    let bytes = Arc::clone(&sink.bytes);
    let (recorder, tap) = Recorder::start_writer(move || Ok(sink), source(), run());
    tap.try_send(layout()).unwrap();
    for from in [0, BATCH, 2 * BATCH] {
        tap.try_send(samples(0, from, BATCH)).unwrap();
    }
    let report = recorder.stop();
    assert!(report.result.unwrap_err().contains("disk is full"));
    let read = read_recording(bytes.lock().unwrap().as_slice()).unwrap();
    assert!(!read.ended_cleanly);
    assert_eq!(
        read.problem.map(|problem| problem.kind),
        Some(ProblemKind::Truncated)
    );
    assert_eq!(read.tail, 10, "the torn frame is the tail");
    assert_eq!(
        read.channels[0].values.len(),
        2 * RECORD_BATCH,
        "every whole frame before it is read (a message of a batch is a frame)"
    );
}

#[test]
fn a_recorder_that_cannot_open_its_file_ends_with_the_error() {
    let (recorder, _tap) = Recorder::start(
        Path::new("/this/folder/does/not/exist/never.octrec"),
        source(),
        run(),
    );
    let report = recorder.stop();
    assert!(report.result.is_err(), "{report:?}");
}

#[test]
fn a_file_is_created_flushed_and_ended_on_stop() {
    let path = std::env::temp_dir().join(format!("octant-recorder-{}.octrec", std::process::id()));
    let (recorder, tap) = Recorder::start(&path, source(), run());
    tap.try_send(layout()).unwrap();
    tap.try_send(samples(0, 0, 10)).unwrap();
    let report = recorder.stop();
    assert_eq!(report.result, Ok(()));
    let read = read_recording(std::fs::File::open(&path).unwrap()).unwrap();
    let size = std::fs::metadata(&path).unwrap().len();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        report.progress.bytes, size,
        "the progress is the file's size"
    );
    assert!(read.ended_cleanly);
    assert_eq!(read.channels[0].values.len(), 10);
}

/// A reader finds out about a stop at its next round, and hands over what it
/// has then: the recorder waits until it lets go of its tap.
#[test]
fn what_the_reader_hands_over_after_the_stop_is_in_the_file() {
    let sink = Memory::default();
    let bytes = Arc::clone(&sink.bytes);
    let (mut recorder, tap) = Recorder::start_writer(move || Ok(sink), source(), run());
    tap.try_send(layout()).unwrap();
    tap.try_send(samples(0, 0, 10)).unwrap();
    recorder.ask_to_stop();
    let reader = std::thread::spawn(move || {
        for from in 1..4 {
            std::thread::sleep(Duration::from_millis(30));
            tap.try_send(samples(0, from * 10, 10)).unwrap();
        }
        let last = LiveStats {
            record_lost: 7,
            ..LiveStats::default()
        };
        tap.try_send(RecordMessage::Counters(last)).unwrap();
    });
    let report = recorder.stop();
    reader.join().unwrap();
    assert_eq!((report.result, report.progress.samples), (Ok(()), 40));
    let bytes = bytes.lock().unwrap();
    let recording = read_recording(&bytes[..]).unwrap();
    assert!(recording.ended_cleanly, "{:?}", recording.problem);
    assert_eq!(recording.channels[0].values.len(), 40);
    assert!(recording.counters.contains(&("record_lost".to_owned(), 7)));
}

/// A reader that never lets go does not keep the file from being finished.
#[test]
fn a_tap_that_is_kept_delays_the_end_and_does_not_prevent_it() {
    let sink = Memory::default();
    let (recorder, tap) = Recorder::start_writer(move || Ok(sink), source(), run());
    tap.try_send(layout()).unwrap();
    let begun = std::time::Instant::now();
    assert_eq!(recorder.stop().result, Ok(()));
    assert!(begun.elapsed() < crate::waiting::WATCHDOG);
    assert!(tap.try_send(samples(0, 0, 1)).is_err(), "it has ended");
}
