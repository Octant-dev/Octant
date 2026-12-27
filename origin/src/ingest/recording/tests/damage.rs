//! # Tests of Damaged and Odd Files
//!
//! A file that is cut, changed, of another version or that makes no sense: read
//! as far as it goes, or refused.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recording/tests/damage.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | a cut at every byte, a flipped bit in every frame, other versions, unknown kinds, frames that make no sense |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::super::reader`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::ingest::recording::payload::{put_count, put_str};

/// Whether `bytes` are not a recording at all.
fn is_not_a_recording(bytes: &[u8]) -> bool {
    matches!(read_recording(bytes), Err(RecordingError::NotARecording))
}

#[test]
fn a_file_of_version_0_is_not_a_recording() {
    let (mut bytes, _) = small();
    bytes[MAGIC.len()] = 0;
    assert!(is_not_a_recording(&bytes));
}

#[test]
fn not_a_recording_and_a_newer_version_are_errors() {
    assert!(is_not_a_recording(b"hello world, this is text"));
    assert!(is_not_a_recording(b""));
    let (mut bytes, _) = small();
    bytes[MAGIC.len()] = VERSION + 1;
    assert!(matches!(
        read_recording(bytes.as_slice()),
        Err(RecordingError::UnsupportedVersion(2))
    ));
}

#[test]
fn a_recording_cut_at_every_byte_reads_every_whole_frame_before_the_cut() {
    let (bytes, ends) = small();
    for cut in 0..HEADER_LEN {
        assert!(is_not_a_recording(&bytes[..cut]), "cut {cut}");
    }
    for cut in HEADER_LEN..=bytes.len() {
        let recording = read(&bytes[..cut]);
        let whole = ends.iter().rposition(|end| *end <= cut).unwrap();
        assert_eq!(recording.frames as usize, whole, "cut {cut}");
        assert_eq!(recording.tail as usize, cut - ends[whole], "cut {cut}");
        // A cut inside a frame is a problem; one between two is not.
        let problem = (cut != ends[whole]).then_some(Problem {
            offset: ends[whole] as u64,
            kind: ProblemKind::Truncated,
        });
        assert_eq!(recording.problem, problem, "cut {cut}");
        assert_eq!(recording.ended_cleanly, cut == bytes.len(), "cut {cut}");
        // The same is read from the file that ends at the boundary.
        let mut prefix = read(&bytes[..ends[whole]]);
        (prefix.tail, prefix.problem) = (recording.tail, recording.problem);
        assert_eq!(recording, prefix, "cut {cut}");
    }
}

#[test]
fn one_flipped_bit_anywhere_in_a_frame_stops_the_reading_at_that_frame() {
    let (bytes, ends) = small();
    for frame in 1..ends.len() {
        let start = ends[frame - 1];
        for flipped in start..ends[frame] {
            let mut damaged = bytes.clone();
            damaged[flipped] ^= 0x10;
            let recording = read(&damaged);
            let problem = recording.problem.expect("a problem");
            assert_eq!(problem.offset as usize, start, "byte {flipped}");
            // A length that is not the frame's may also run past the input.
            if !(start + 1..start + FRAME_HEAD).contains(&flipped) {
                assert_eq!(problem.kind, ProblemKind::BadChecksum, "byte {flipped}");
            }
            assert_eq!(recording.frames as usize, frame - 1, "byte {flipped}");
            assert_eq!(recording.tail as usize, bytes.len() - start);
            assert!(!recording.ended_cleanly);
        }
    }
}

#[test]
fn a_frame_of_an_unknown_kind_is_skipped_and_counted() {
    let (bytes, ends) = small();
    let (before, after) = bytes.split_at(ends[1]);
    let unknown = frame(200, b"from a newer writer");
    let recording = read(&[before, &unknown, after].concat());
    let plain = read(&bytes);
    assert_eq!(recording.unknown_frames, 1);
    assert_eq!(recording.channels, plain.channels);
    assert_eq!(recording.frames, plain.frames + 1);
    assert!(recording.ended_cleanly && recording.problem.is_none());
}

/// The payload of a `Layout` frame of `count` channels `a`, each with a
/// label and the unit flag `flag` (and no unit text).
fn channels_payload(count: usize, flag: u8) -> Vec<u8> {
    let mut payload = Vec::new();
    put_count(&mut payload, count);
    for _ in 0..count {
        put_str(&mut payload, "a");
        put_str(&mut payload, "a");
        payload.push(flag);
    }
    payload
}

/// A `Samples` frame of the channel `channel` that says it holds `count`
/// samples and holds `held`.
fn samples_frame(channel: usize, count: usize, held: usize) -> Vec<u8> {
    let mut payload = Vec::new();
    put_count(&mut payload, channel);
    put_count(&mut payload, count);
    payload.resize(payload.len() + 16 * held, 0);
    frame(KIND_SAMPLES, &payload)
}

#[test]
fn a_good_checksum_does_not_make_a_nonsense_frame_good() {
    let layout = |count, flag| frame(KIND_LAYOUT, &channels_payload(count, flag));
    let not_text = [2, 0, 0, 0, 0xFF, 0xFE];
    let relabel = [&2_u32.to_le_bytes()[..], &channels_payload(1, 0)].concat();
    let source = source_frame;
    for (what, frames) in [
        (
            "the first frame is not the source",
            vec![frame(KIND_CONNECTION, &[0; 8])],
        ),
        ("a second source", vec![source(), source()]),
        (
            "a string that is not text",
            vec![frame(KIND_SOURCE, &not_text)],
        ),
        (
            "samples before the layout",
            vec![source(), samples_frame(0, 0, 0)],
        ),
        (
            "a channel the layout lacks",
            vec![source(), layout(1, 0), samples_frame(7, 1, 1)],
        ),
        (
            "a payload that is not its count",
            vec![source(), layout(1, 0), samples_frame(0, 2, 1)],
        ),
        (
            "a relabel before the layout",
            vec![source(), frame(KIND_RELABEL, &[0; 4])],
        ),
        (
            "a relabel of another number of channels",
            vec![source(), layout(1, 0), frame(KIND_RELABEL, &relabel)],
        ),
        (
            "a unit flag that is neither 0 nor 1",
            vec![source(), layout(1, 2)],
        ),
        (
            "a layout of more channels than a source may have",
            vec![source(), layout(MAX_FIELDS + 1, 0)],
        ),
        (
            "a time with a byte too many",
            vec![source(), frame(KIND_QUIET, &[0; 9])],
        ),
    ] {
        println!("{what}");
        assert!(!malformed(&frames).ended_cleanly, "{what}");
    }
}

#[test]
fn a_samples_frame_over_the_limit_is_malformed_and_one_at_the_limit_is_read_whole() {
    let frames = |count| {
        let layout = frame(KIND_LAYOUT, &channels_payload(1, 0));
        let samples = samples_frame(0, count, count);
        [source_frame(), layout, samples_frame(0, 1, 1), samples]
    };
    let whole = read(&file_of(&frames(MAX_FRAME_SAMPLES)));
    assert_eq!(whole.problem, None);
    assert_eq!(whole.channels[0].times.len(), 1 + MAX_FRAME_SAMPLES);
    let over = malformed(&frames(MAX_FRAME_SAMPLES + 1));
    assert_eq!(
        over.channels[0].times.len(),
        1,
        "what came before it is kept, and none of the frame"
    );
}

#[test]
fn a_length_past_the_limit_is_not_read() {
    let recording = read(&file_of(&[vec![KIND_SOURCE, 255, 255, 255, 255, 1, 2, 3]]));
    assert_eq!(
        recording.problem,
        Some(Problem {
            offset: HEADER_LEN as u64,
            kind: ProblemKind::Malformed
        })
    );
    assert_eq!(recording.tail, 8);
}
