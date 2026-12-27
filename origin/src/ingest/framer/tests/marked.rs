//! # Tests of Frames Whose Length Is Known
//!
//! Frames of a fixed length, frames that start with a marker, and frames whose
//! id says how long they are.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/framer/tests/marked.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | frames, what is skipped between them, and the bound on the buffer |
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

use super::*;

#[test]
fn fixed_length_frames_are_cut_across_chunks() {
    let mut framer = framer(FrameMode::FixedLength(3), 8);
    let frames = frames_of(&mut framer, &[b"ab", b"cdefg", b"h", b"i"]);
    assert_eq!(frames, [b"abc".to_vec(), b"def".to_vec(), b"ghi".to_vec()]);
    assert_eq!(framer.buffered(), 0);
}

#[test]
fn a_fixed_length_partial_frame_stays_within_the_bound() {
    for max_frame in 1..=3_usize {
        let stream = vec![7_u8; 6 * max_frame + 1];
        // One byte at a time.
        let mut framer = framer(FrameMode::FixedLength(max_frame), max_frame);
        for byte in &stream {
            framer.push(std::slice::from_ref(byte), |_| {});
            assert!(framer.buffer_capacity() <= max_frame);
        }
        // Chunks of one byte short of a frame, then one byte.
        let mut framer = self::framer(FrameMode::FixedLength(max_frame), max_frame);
        let part = max_frame.saturating_sub(1).max(1);
        for chunk in stream.chunks(part) {
            framer.push(chunk, |_| {});
            assert!(framer.buffer_capacity() <= max_frame);
            framer.push(&[7], |_| {});
            assert!(framer.buffer_capacity() <= max_frame);
        }
    }
}

#[test]
fn a_marker_resynchronizes_and_garbage_costs_only_its_own_bytes() {
    let mode = FrameMode::StartMarker {
        marker: vec![0xAA, 0x55],
        length: 4,
    };
    let mut framer = framer(mode, 8);
    // Three garbage bytes, a frame, two garbage bytes, a lone half
    // marker, a frame split across chunks.
    let stream: &[&[u8]] = &[
        &[1, 2, 3, 0xAA, 0x55, 7, 8, 9, 0xAA],
        &[0xAA, 0x55, 5, 6, 0xAA, 0x55],
        &[1, 2],
    ];
    let frames = frames_of(&mut framer, stream);
    assert_eq!(
        frames,
        [
            vec![0xAA, 0x55, 7, 8],
            vec![0xAA, 0x55, 5, 6],
            vec![0xAA, 0x55, 1, 2]
        ]
    );
    let stats = framer.stats();
    // 1, 2, 3 and 9 and the first 0xAA (which was not followed by 0x55).
    assert_eq!(stats.skipped, 5);
    assert_eq!((stats.frames_out, stats.bytes_in), (3, 17));
}

/// A framer of frames that start `AA 55`, have their id at byte 2 and are
/// 5, 8 or 6 bytes long for the ids 1, 2 and 3.
pub(super) fn by_id() -> Framer {
    framer(
        FrameMode::MarkerById {
            marker: vec![0xAA, 0x55],
            id_offset: 2,
            lengths: vec![(1, 5), (2, 8), (3, 6)],
        },
        16,
    )
}

#[test]
fn an_id_says_how_long_the_frame_is() {
    let mut framer = by_id();
    let stream = [
        0x00, 0xAA, 0x55, 0x01, 0x10, 0x11, // junk, then a frame of id 1 (5 bytes)
        0xAA, 0x55, 0x02, 1, 2, 3, 4, 5, // id 2 (8 bytes)
        0xAA, 0x55, 0x03, 9, 9, 9, // id 3 (6 bytes)
    ];
    let frames = frames_of(&mut framer, &[&stream]);
    assert_eq!(
        frames,
        [
            vec![0xAA, 0x55, 0x01, 0x10, 0x11],
            vec![0xAA, 0x55, 0x02, 1, 2, 3, 4, 5],
            vec![0xAA, 0x55, 0x03, 9, 9, 9],
        ]
    );
    let stats = framer.stats();
    assert_eq!(
        (stats.frames_out, stats.skipped, stats.unknown_ids),
        (3, 1, 0)
    );
}

#[test]
fn an_unknown_id_is_counted_and_the_search_goes_on_from_the_next_byte() {
    let mut framer = by_id();
    // A marker whose id is 9; the real marker of a frame of id 1 follows
    // at once, inside what the longest frame would have swallowed.
    let stream = [0xAA, 0x55, 0x09, 0xAA, 0x55, 0x01, 7, 8];
    let frames = frames_of(&mut framer, &[&stream]);
    assert_eq!(frames, [vec![0xAA, 0x55, 0x01, 7, 8]]);
    let stats = framer.stats();
    assert_eq!((stats.unknown_ids, stats.frames_out), (1, 1));
    // A marker inside the payload of a frame is payload, not a new frame.
    let mut framer = by_id();
    let stream = [0xAA, 0x55, 0x01, 0xAA, 0x55, 0xAA, 0x55, 0x01, 1, 2];
    let frames = frames_of(&mut framer, &[&stream]);
    assert_eq!(
        frames,
        [
            vec![0xAA, 0x55, 0x01, 0xAA, 0x55],
            vec![0xAA, 0x55, 0x01, 1, 2]
        ]
    );
}

/// A marker may begin inside the marker of what was not a frame.
#[test]
fn a_marker_that_overlaps_a_false_one_is_found() {
    let mode = FrameMode::MarkerById {
        marker: vec![1, 1, 2],
        id_offset: 4,
        lengths: vec![(7, 6)],
    };
    let mut framer = framer(mode, 6);
    // The id of the first is 1: the next marker began at its last byte but one.
    let frames = frames_of(&mut framer, &[&[1, 1, 1, 2, 1, 1, 2, 0, 7, 9]]);
    assert_eq!(frames, [vec![1, 1, 2, 0, 7, 9]]);
    let stats = framer.stats();
    assert_eq!((stats.skipped, stats.unknown_ids), (4, 1));
}

#[test]
fn an_unfinished_frame_that_is_dropped_leaves_the_next_whole() {
    let mut framer = by_id();
    let cut = [0xAA, 0x55, 0x02, 1, 2];
    assert!(frames_of(&mut framer, &[&cut]).is_empty());
    framer.drop_unfinished();
    assert_eq!((framer.buffered(), framer.stats().skipped), (0, 5));
    let whole = [0xAA, 0x55, 0x01, 7, 8];
    assert_eq!(frames_of(&mut framer, &[&whole]), [whole.to_vec()]);
}
