//! # Tests That Chunks Do Not Matter
//!
//! A stream gives the same frames and counters however it is split.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/framer/tests/chunking.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | properties of random streams, cut anywhere |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Framer`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::marked::by_id;
use super::*;
use proptest::prelude::*;

/// Splits `stream` at the cut points `cuts` (each a position modulo the
/// stream's length).
fn split<'a>(stream: &'a [u8], cuts: &[usize]) -> Vec<&'a [u8]> {
    let mut points: Vec<usize> = cuts.iter().map(|cut| cut % (stream.len() + 1)).collect();
    points.sort_unstable();
    let mut chunks = Vec::new();
    let mut from = 0;
    for point in points {
        chunks.push(&stream[from..point]);
        from = point;
    }
    chunks.push(&stream[from..]);
    chunks
}

/// Streams of lines, garbage, `\r\n`, empty lines and long runs.
fn streams() -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(
        prop_oneof![
            4 => proptest::sample::select(vec![b'a', b'1', b',', b'.']),
            2 => Just(b'\n'),
            1 => Just(b'\r'),
            1 => any::<u8>(),
        ],
        0..300,
    )
}

/// Settings with their longest frame.
fn modes() -> impl Strategy<Value = (FrameMode, usize)> {
    prop_oneof![
        (1_usize..12).prop_map(|max| (FrameMode::Delimiter(vec![b'\n']), max)),
        (1_usize..12).prop_map(|max| (FrameMode::Delimiter(b"\r\n".to_vec()), max)),
        (1_usize..6).prop_map(|length| (FrameMode::FixedLength(length), 8)),
        (2_usize..8).prop_map(|length| (
            FrameMode::StartMarker {
                marker: vec![b'a', b','],
                length
            },
            8
        )),
    ]
}

proptest! {
    /// Any split of a stream into chunks, one byte at a time included,
    /// gives the frames and the statistics of one push.
    #[test]
    fn chunking_does_not_change_the_frames(
        stream in streams(),
        cuts in proptest::collection::vec(any::<usize>(), 0..20),
        (mode, max_frame) in modes(),
    ) {
        let mut whole = framer(mode.clone(), max_frame);
        let expected = frames_of(&mut whole, &[&stream]);
        let mut pieces = framer(mode.clone(), max_frame);
        let chunks = split(&stream, &cuts);
        prop_assert_eq!(frames_of(&mut pieces, &chunks), expected.clone());
        prop_assert_eq!(pieces.stats(), whole.stats());
        let mut single = framer(mode, max_frame);
        let bytes: Vec<&[u8]> = stream.chunks(1).collect();
        prop_assert_eq!(frames_of(&mut single, &bytes), expected);
        prop_assert_eq!(single.stats(), whole.stats());
        prop_assert!(whole.buffer_capacity() <= max_frame + 2);
    }
}

proptest! {
    /// Any split of a stream of marked frames, unknown ids and markers
    /// inside payloads included, gives the frames and the statistics of
    /// one push, and the buffer never holds more than the longest frame.
    #[test]
    fn chunking_does_not_change_id_framed_frames(
        stream in proptest::collection::vec(
            prop_oneof![
                4 => proptest::sample::select(vec![0xAA_u8, 0x55]),
                3 => proptest::sample::select(vec![1_u8, 2, 3, 9]),
                1 => any::<u8>(),
            ],
            0..200,
        ),
        cuts in proptest::collection::vec(any::<usize>(), 0..20),
    ) {
        let mut whole = by_id();
        let expected = frames_of(&mut whole, &[&stream]);
        let mut pieces = by_id();
        let chunks = split(&stream, &cuts);
        prop_assert_eq!(frames_of(&mut pieces, &chunks), expected.clone());
        prop_assert_eq!(pieces.stats(), whole.stats());
        let mut single = by_id();
        let bytes: Vec<&[u8]> = stream.chunks(1).collect();
        prop_assert_eq!(frames_of(&mut single, &bytes), expected.clone());
        prop_assert_eq!(single.stats(), whole.stats());
        prop_assert!(whole.buffer_capacity() <= 16);
        for frame in &expected {
            prop_assert!(frame.starts_with(&[0xAA, 0x55]));
            let length = match frame[2] { 1 => 5, 2 => 8, _ => 6 };
            prop_assert_eq!(frame.len(), length);
        }
    }
}
