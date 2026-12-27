//! # Tests of Frames That End With a Delimiter
//!
//! Lines and other delimited frames, the partial first line, and stretches too
//! long to be a frame.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/framer/tests/delimited.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | frames, what is skipped, and the bound on the buffer |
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

/// A framer of `mode` that skips a partial first line.
fn skipping(mode: FrameMode) -> Framer {
    Framer::new(&FramerConfig {
        mode,
        max_frame: 64,
        skip_first_partial: true,
    })
    .unwrap()
}

#[test]
fn lines_end_at_a_newline_and_a_carriage_return_is_not_part_of_them() {
    let mut framer = Framer::default();
    let frames = frames_of(&mut framer, &[b"a,1\r\nb,2\n\nc"]);
    assert_eq!(frames, [b"a,1".to_vec(), b"b,2".to_vec(), Vec::new()]);
    assert_eq!(framer.buffered(), 1, "an unfinished line is held");
    let stats = framer.stats();
    assert_eq!((stats.bytes_in, stats.frames_out), (11, 3));
    let frames = frames_of(&mut framer, &[b"\r"]);
    assert!(
        frames.is_empty(),
        "a lone carriage return is kept until the line ends"
    );
    let frames = frames_of(&mut framer, &[b"\n"]);
    assert_eq!(frames, [b"c".to_vec()]);
}

#[test]
fn the_partial_first_line_is_skipped_at_every_chunking() {
    let data = b"5,1\n6,2\n";
    for split in 0..=data.len() {
        let (head, tail) = data.split_at(split);
        let mut skipping = skipping(FrameMode::Delimiter(b"\n".to_vec()));
        let frames = frames_of(&mut skipping, &[head, tail]);
        assert_eq!(frames, [b"6,2".to_vec()], "split at {split}");
        assert_eq!(skipping.stats().skipped, 4, "split at {split}");
    }
    // One byte at a time, with the line ends of a serial port.
    let mut one = skipping(FrameMode::Delimiter(b"\n".to_vec()));
    let mut frames = Vec::new();
    for byte in b"5,1\r\n6,2\r\n7,3\r\n" {
        one.push(&[*byte], |frame| frames.push(frame.to_vec()));
    }
    assert_eq!(frames, [b"6,2".to_vec(), b"7,3".to_vec()]);
    assert_eq!(one.stats().skipped, 5);
    // Without the option both lines come out.
    let mut plain = framer(FrameMode::Delimiter(b"\n".to_vec()), 64);
    assert_eq!(
        frames_of(&mut plain, &[data]),
        [b"5,1".to_vec(), b"6,2".to_vec()]
    );
    assert_eq!(plain.stats().skipped, 0);
}

#[test]
fn the_partial_first_line_is_skipped_for_a_delimiter_of_several_bytes_too() {
    let mut several = skipping(FrameMode::Delimiter(b"\r\n".to_vec()));
    let mut frames = Vec::new();
    for byte in b"5,1\r\n6,2\r\n" {
        several.push(&[*byte], |frame| frames.push(frame.to_vec()));
    }
    assert_eq!(frames, [b"6,2".to_vec()]);
    assert_eq!(several.stats().skipped, 5);
    // A fixed-length framer has no partial line: the option is ignored.
    let mut fixed = skipping(FrameMode::FixedLength(2));
    assert_eq!(
        frames_of(&mut fixed, &[b"abcd"]),
        [b"ab".to_vec(), b"cd".to_vec()]
    );
}

#[test]
fn a_delimiter_of_several_bytes_may_be_split_across_chunks() {
    let mut framer = framer(FrameMode::Delimiter(b"\r\n".to_vec()), 16);
    let frames = frames_of(&mut framer, &[b"ab\r", b"\ncd\r\r", b"\n"]);
    assert_eq!(frames, [b"ab".to_vec(), b"cd\r".to_vec()]);
}

#[test]
fn a_long_delimiter_with_a_short_frame_stays_within_the_bound() {
    let delimiter = b"\r\n\r\n".to_vec();
    for max_frame in 1..=2_usize {
        let bound = max_frame + delimiter.len();
        let mut stream = Vec::new();
        for _ in 0..4 {
            // A frame of the longest length, then one that is too long.
            stream.extend_from_slice(&vec![b'w'; max_frame]);
            stream.extend_from_slice(&delimiter);
            stream.extend_from_slice(&vec![b'x'; 3 * max_frame]);
            stream.extend_from_slice(&delimiter);
            stream.extend_from_slice(&vec![b'y'; max_frame]);
        }
        stream.extend_from_slice(&[b'z'; 40]);
        let with_delimiter = stream.clone();
        let without: Vec<u8> = vec![b'q'; 64];
        for stream in [&with_delimiter, &without] {
            let mut one = framer(FrameMode::Delimiter(delimiter.clone()), max_frame);
            for byte in stream {
                one.push(std::slice::from_ref(byte), |_| {});
                assert!(
                    one.buffer_capacity() <= bound,
                    "{max_frame}, a byte at a time"
                );
            }
            let mut whole = self::framer(FrameMode::Delimiter(delimiter.clone()), max_frame);
            whole.push(stream, |_| {});
            assert!(
                whole.buffer_capacity() <= bound,
                "{max_frame}, in one chunk"
            );
        }
    }
}

#[test]
fn a_stretch_longer_than_the_longest_frame_is_dropped_and_counted_once() {
    let mut framer = framer(FrameMode::Delimiter(vec![b'\n']), 4);
    let frames = frames_of(&mut framer, &[b"abcd\n", b"abcde", b"fghij", b"\nok\n"]);
    assert_eq!(frames, [b"abcd".to_vec(), b"ok".to_vec()]);
    let stats = framer.stats();
    assert_eq!(stats.oversize, 1);
    assert_eq!(
        stats.skipped, 10,
        "the ten bytes of the long stretch, not its newline"
    );
    // The same with a delimiter of two bytes.
    let mut framer = self::framer(FrameMode::Delimiter(b"\r\n".to_vec()), 4);
    let frames = frames_of(&mut framer, &[b"abcdefghij\r", b"\nok\r\n"]);
    assert_eq!(frames, [b"ok".to_vec()]);
    let stats = framer.stats();
    assert_eq!((stats.oversize, stats.skipped), (1, 10));
}

#[test]
fn a_stream_with_no_delimiter_never_holds_more_than_the_longest_frame() {
    let mut framer = Framer::default();
    let chunk = vec![b'x'; 4_096];
    for _ in 0..(10 * 1024 * 1024 / chunk.len()) {
        framer.push(&chunk, |_| unreachable!("there is no delimiter"));
        assert!(framer.buffer_capacity() <= DEFAULT_MAX_FRAME + 1);
    }
    let stats = framer.stats();
    assert_eq!(stats.oversize, 1);
    assert_eq!(stats.bytes_in, 10 * 1024 * 1024);
    assert!(framer.buffered() <= DEFAULT_MAX_FRAME);
}

/// The rest of a stretch that was dropped is not in the next read of a source
/// whose reads never share a frame.
#[test]
fn a_dropped_stretch_ends_where_the_read_does() {
    let mut framer = framer(FrameMode::Delimiter(b"\r\n".to_vec()), 4);
    assert!(frames_of(&mut framer, &[b"abcdefgh\r"]).is_empty());
    framer.drop_unfinished();
    assert_eq!((framer.buffered(), framer.stats().skipped), (0, 9));
    assert_eq!(frames_of(&mut framer, &[b"ok\r\n"]), [b"ok".to_vec()]);
    assert_eq!(framer.stats().oversize, 1);
}
