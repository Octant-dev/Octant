//! # Tests of the Run and Its Marks
//!
//! The `Run` and `Event` frames: written, read back, and refused when they
//! break the rules.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recording/tests/run.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | where the run goes, what an event may be, ids that repeat, and a reader that knows neither |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::super::frames`]; [`crate::run`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::ingest::recording::payload::{put_count, put_optional, put_str, put_time};

/// Appends bytes as a string is written, whether they are text or not.
fn put_bytes(payload: &mut Vec<u8>, bytes: &[u8]) {
    put_count(payload, bytes.len());
    payload.extend(bytes);
}

/// The payload of a `Run` frame, by hand.
fn run_payload(id: [u8; 16], operator: &[u8], device: Option<&[u8]>) -> Vec<u8> {
    let mut payload = id.to_vec();
    put_bytes(&mut payload, operator);
    put_optional(&mut payload, device, |payload, text| {
        put_bytes(payload, b"d");
        put_bytes(payload, text);
    });
    payload.extend([0; 8]);
    payload
}

/// The payload of an `Event` frame at 100 ns, by hand.
fn event_payload(id: u64, end: Option<i64>, label: &[u8], note: Option<&str>) -> Vec<u8> {
    let mut payload = id.to_le_bytes().to_vec();
    put_time(&mut payload, at(100));
    put_optional(&mut payload, end.map(at), put_time);
    put_bytes(&mut payload, label);
    put_optional(&mut payload, note, put_str);
    payload
}

/// A good id's bytes.
fn good_id() -> [u8; 16] {
    run_info().run_id.to_bytes()
}

/// The `Run` frame of a good run.
fn run_frame() -> Vec<u8> {
    frame(KIND_RUN, &run_payload(good_id(), b"Ada", None))
}

/// An `Event` frame of a good event, with `label`.
fn event_frame(id: u64, label: &str) -> Vec<u8> {
    frame(KIND_EVENT, &event_payload(id, None, label.as_bytes(), None))
}

#[test]
fn a_run_and_its_events_are_written_and_read_back() {
    let read = read(&run_session());
    assert!(read.ended_cleanly && read.problem.is_none());
    assert_eq!(read.run, Some(run_info()));
    assert_eq!(read.events, [event(1, "mark"), span()]);
    assert_eq!(read.events_left_out, 0);
}

#[test]
fn the_writer_keeps_the_run_right_after_the_source_and_only_once() {
    let mut writer = RecordingWriter::new(Vec::new()).unwrap();
    assert!(writer.run(&run_info()).is_err(), "before the source");
    writer.source(&source()).unwrap();
    assert!(writer.event(&event(1, "x")).is_err(), "event before run");
    let mut long_device = run_info();
    long_device.device = Some(("d".to_owned(), "x".repeat(MAX_DEVICE_TEXT + 1)));
    assert!(writer.run(&long_device).is_err(), "device text over 1 MiB");
    writer.run(&run_info()).unwrap();
    assert!(writer.run(&run_info()).is_err(), "a second run");
    let backwards = Event {
        end: Some(at(0)),
        ..event(1, "x")
    };
    assert!(writer.event(&backwards).is_err(), "end before start");
    // A run after another frame is not right after the source either.
    let mut late = with_source();
    late.connection(at(3)).unwrap();
    assert!(late.run(&run_info()).is_err());
}

#[test]
fn a_run_that_is_not_right_after_the_source_is_malformed() {
    let read = malformed(&[
        source_frame(),
        frame(KIND_CONNECTION, &5_i64.to_le_bytes()),
        run_frame(),
    ]);
    assert_eq!(read.run, None);
}

#[test]
fn a_second_run_is_malformed_and_the_first_stays() {
    let read = malformed(&[source_frame(), run_frame(), run_frame()]);
    assert_eq!(read.run.unwrap().operator, "Ada");
}

#[test]
fn a_run_id_that_is_not_version_4_with_the_rfc_variant_is_malformed() {
    let (mut version, mut variant) = (good_id(), good_id());
    version[6] = 0x12;
    variant[8] = 0xC0;
    for id in [version, variant] {
        let run = frame(KIND_RUN, &run_payload(id, b"", None));
        assert_eq!(malformed(&[source_frame(), run]).run, None);
    }
}

#[test]
fn a_run_with_bad_text_or_a_long_device_text_is_malformed() {
    let long = vec![b'x'; MAX_DEVICE_TEXT + 1];
    let mut flag = run_payload(good_id(), b"", None);
    let flag_at = flag.len() - 9;
    flag[flag_at] = 2;
    for payload in [
        run_payload(good_id(), &[0xFF, 0xFE], None),
        run_payload(good_id(), b"", Some(&[0xC3, 0x28])),
        run_payload(good_id(), b"", Some(&long)),
        flag,
    ] {
        malformed(&[source_frame(), frame(KIND_RUN, &payload)]);
    }
    let at_the_limit = run_payload(good_id(), b"", Some(&long[1..]));
    let whole = read(&file_of(&[source_frame(), frame(KIND_RUN, &at_the_limit)]));
    assert_eq!(whole.problem, None);
}

#[test]
fn an_event_before_the_run_is_malformed() {
    let read = malformed(&[source_frame(), event_frame(1, "early")]);
    assert!(read.events.is_empty());
}

#[test]
fn an_event_with_an_end_before_its_start_is_malformed() {
    let backwards = event_payload(1, Some(99), b"span", None);
    let read = malformed(&[
        source_frame(),
        run_frame(),
        event_frame(7, "kept"),
        frame(KIND_EVENT, &backwards),
    ]);
    assert_eq!(read.events.len(), 1, "the event before it is kept");
}

#[test]
fn an_event_with_a_bad_label_or_note_is_malformed() {
    let (label, note) = ("l".repeat(129), "n".repeat(4_097));
    let mut flag = event_payload(1, None, b"ok", None);
    let flag_at = flag.len() - 1;
    flag[flag_at] = 2;
    for payload in [
        event_payload(1, None, b"  ", None),
        event_payload(1, None, label.as_bytes(), None),
        event_payload(1, None, &[0xFF], None),
        event_payload(1, None, b"ok", Some(&note)),
        flag,
    ] {
        let read = malformed(&[source_frame(), run_frame(), frame(KIND_EVENT, &payload)]);
        assert!(read.events.is_empty());
    }
    let longest = event_payload(1, None, &label.as_bytes()[1..], Some(&note[1..]));
    let event = frame(KIND_EVENT, &longest);
    let whole = read(&file_of(&[source_frame(), run_frame(), event]));
    assert!(whole.problem.is_none() && whole.events.len() == 1);
}

#[test]
fn an_event_whose_id_an_earlier_event_has_is_left_out_and_counted() {
    let read = read(&file_of(&[
        source_frame(),
        run_frame(),
        event_frame(5, "first"),
        event_frame(6, "other"),
        event_frame(5, "again"),
    ]));
    assert!(read.problem.is_none(), "not malformed");
    let labels: Vec<&str> = read.events.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(labels, ["first", "other"]);
    assert_eq!(read.events_left_out, 1);
}

#[test]
fn a_reader_that_does_not_know_kinds_10_and_11_reads_the_file_as_before() {
    let write = |with_run: bool| {
        let mut writer = with_source();
        if with_run {
            writer.run(&run_info()).unwrap();
        }
        writer.layout(&[info("a", "a", Some("V"))]).unwrap();
        writer.samples(0, &[at(1), at(2)], &[1.0, 2.0]).unwrap();
        if with_run {
            writer.event(&event(1, "one")).unwrap();
            writer.event(&event(2, "two")).unwrap();
        }
        writer.finish().unwrap()
    };
    let mut old_view = read(&as_unknown(&write(true), &[KIND_RUN, KIND_EVENT]));
    let before = read(&write(false));
    assert_eq!((old_view.unknown_frames, old_view.run.is_none()), (3, true));
    assert!(old_view.events.is_empty());
    old_view.unknown_frames -= 3;
    old_view.frames -= 3;
    assert_eq!(old_view, before);
}
