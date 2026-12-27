//! # Tests of the Channels Frame
//!
//! What each channel is, kept in a recording: its kind, its state labels, its
//! limits and its range.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recording/tests/descriptions.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | typed channels from the frame, numbers without it, what is refused when read and when written |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::super::frames`]; [`crate::ingest::device`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::ingest::recording::format::{
    CHANNEL_BOOLEAN, CHANNEL_NUMBER, CHANNEL_STATE, LIMIT_HIGH, LIMIT_LOW,
};
use crate::ingest::recording::frames::{put_description, put_descriptions, put_layout};
use crate::ingest::recording::payload::put_count;

#[test]
fn a_recording_with_a_channels_frame_opens_typed_with_labels_limits_and_ranges() {
    let mut recording = read(&typed_session(true));
    assert_eq!(recording.descriptions, Some(kinds()));
    assert!(recording.ended_cleanly && recording.problem.is_none());
    let opened = recording.take_channels("board");
    assert_eq!(opened.rejected, 1, "the 3 of the on/off channel");
    let [mode, button, latency] = &opened.channels[..] else {
        panic!("three channels");
    };
    assert_eq!(
        mode.state_labels().unwrap(),
        ["IDLE", "MASKED", "BUSY", "#3", "#4", "#5", "#6", "#7"]
    );
    assert_eq!(mode.len(), 5);
    assert_eq!(button.kind(), ChannelKind::Boolean);
    assert_eq!(button.len(), 2, "the 3 is left out with its time");
    assert_eq!(latency.kind(), ChannelKind::Number);
    assert_eq!(latency.unit(), Some("ns"));
    assert_eq!(latency.meta().warning, kinds()[2].warning);
    assert_eq!(latency.meta().alarm, kinds()[2].alarm);
    assert_eq!(latency.meta().range, kinds()[2].range);
}

#[test]
fn a_recording_without_the_frame_opens_as_floats_as_before() {
    let mut recording = read(&typed_session(false));
    assert_eq!(recording.descriptions, None);
    assert_eq!(recording.unknown_frames, 0);
    let opened = recording.take_channels("board");
    assert_eq!(opened.rejected, 0);
    for channel in &opened.channels {
        assert_eq!(channel.kind(), ChannelKind::Number);
    }
    assert_eq!(opened.channels[1].len(), 3, "the 3 stays a number");
    assert!(opened.channels[0].meta().warning.is_none());
}

#[test]
fn a_recording_written_without_descriptions_holds_no_channels_frame() {
    let (bytes, _) = small();
    let recording = read(&bytes);
    assert_eq!(recording.unknown_frames, 0);
    assert_eq!(recording.descriptions, None);
    let described = |file: &[u8]| {
        let frames = frames_of(file);
        frames.iter().any(|(kind, _)| *kind == KIND_CHANNELS)
    };
    assert!(!described(&bytes));
    assert!(described(&typed_session(true)));
}

#[test]
fn a_reader_that_skips_kind_9_reads_the_same_file_as_floats() {
    let mut recording = read(&as_unknown(&typed_session(true), &[KIND_CHANNELS]));
    assert_eq!(recording.unknown_frames, 1);
    assert_eq!(recording.descriptions, None);
    assert!(recording.ended_cleanly && recording.problem.is_none());
    let plain = read(&typed_session(false));
    assert_eq!(
        recording.channels, plain.channels,
        "the numbers are all there"
    );
    let opened = recording.take_channels("board");
    assert!(opened
        .channels
        .iter()
        .all(|channel| channel.kind() == ChannelKind::Number));
}

/// The `Source` and `Layout` frames of the three kinds, and a `Channels` frame
/// of `payload`.
fn described_by(payload: &[u8]) -> Vec<Vec<u8>> {
    let mut layout = Vec::new();
    put_layout(&mut layout, &kind_layout());
    vec![
        source_frame(),
        frame(KIND_LAYOUT, &layout),
        frame(KIND_CHANNELS, payload),
    ]
}

/// The payload of a `Channels` frame of the three kinds.
fn kinds_payload() -> Vec<u8> {
    let mut payload = Vec::new();
    put_descriptions(&mut payload, &kinds());
    payload
}

#[test]
fn a_channels_frame_that_makes_no_sense_is_malformed_and_changes_nothing() {
    let (low, high) = (5.0_f64.to_le_bytes(), 1.0_f64.to_le_bytes());
    let nan = f64::NAN.to_le_bytes();
    let a = [1, 0, 0, 0, b'A'];
    let kinds_after = &kinds()[1..];
    // The first of the three channels as these bytes, the others as they are.
    let first = |parts: &[&[u8]]| {
        let mut payload = Vec::new();
        put_count(&mut payload, 3);
        payload.extend(parts.concat());
        for description in kinds_after {
            put_description(&mut payload, description);
        }
        payload
    };
    let mut two = kinds_payload();
    two[0] = 2;
    let mut longer = kinds_payload();
    longer.push(0);
    for (what, payload) in [
        ("a count that is not the layout's", two),
        ("bytes after the last description", longer),
        ("an unknown kind", first(&[&[3, 0, 0, 0]])),
        (
            "a flag bit that is not defined",
            first(&[&[CHANNEL_NUMBER, 4, 0, 0]]),
        ),
        (
            "a NaN bound",
            first(&[&[CHANNEL_NUMBER, LIMIT_LOW], &nan, &[0, 0]]),
        ),
        (
            "a state with no label",
            first(&[&[CHANNEL_STATE, 0, 0, 0, 0, 0]]),
        ),
        (
            "a state with a repeated label",
            first(&[&[CHANNEL_STATE, 2, 0], &a, &a, &[0, 0, 0]]),
        ),
        (
            "a limit on an on/off channel",
            first(&[&[CHANNEL_BOOLEAN, LIMIT_HIGH], &high, &[0, 0]]),
        ),
        (
            "a low bound above the high",
            first(&[
                &[CHANNEL_NUMBER, LIMIT_LOW | LIMIT_HIGH],
                &low,
                &high,
                &[0, 0],
            ]),
        ),
        (
            "a range that is not ascending",
            first(&[&[CHANNEL_NUMBER, 0, 0, 1], &low, &low]),
        ),
    ] {
        println!("{what}");
        let recording = malformed(&described_by(&payload));
        assert_eq!(recording.descriptions, None, "{what}");
        assert_eq!(recording.channels.len(), 3, "{what}");
    }
    // The same bytes with nothing wrong in them are read.
    let sound = read(&file_of(&described_by(&first(&[&[
        CHANNEL_NUMBER,
        0,
        0,
        0,
    ]]))));
    assert_eq!(sound.problem, None);
}

#[test]
fn a_second_channels_frame_and_one_before_the_layout_are_malformed() {
    let mut twice = described_by(&kinds_payload());
    let channels = twice[2].clone();
    twice.push(channels.clone());
    let recording = malformed(&twice);
    assert_eq!(recording.descriptions, Some(kinds()), "the first stands");
    let early = malformed(&[source_frame(), channels]);
    assert_eq!(early.descriptions, None);
}

#[test]
fn the_writer_refuses_a_channels_frame_that_would_not_read() {
    assert!(
        with_source().descriptions(&kinds()).is_err(),
        "before the layout"
    );
    let mut writer = writer_of(&kind_layout());
    assert!(writer.descriptions(&kinds()[..2]).is_err(), "another count");
    let mut bad = kinds();
    bad[1].warning = Some(Limits::new(None, Some(1.0)).unwrap());
    assert!(
        writer.descriptions(&bad).is_err(),
        "a limit on an on/off channel"
    );
    let before = writer_of(&kind_layout()).bytes_written();
    assert_eq!(writer.bytes_written(), before, "nothing was written");
    writer.descriptions(&kinds()).unwrap();
    assert!(writer.descriptions(&kinds()).is_err(), "twice");
}
