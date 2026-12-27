//! # Tests of Learning the Layout
//!
//! How many channels a stream has, learned from its first lines.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/line_decoder/tests/layout.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | two lines that agree, a stub before them, and a header after one |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`LineDecoder`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

#[test]
fn a_glued_first_line_is_one_bad_line_and_the_layout_comes_from_two_agreeing_lines() {
    let mut decoder = LineDecoder::default();
    // Stale bytes glued to the stream: five fields, then the real width.
    let samples = decode(&mut decoder, &["1,2,3,4\r5,6"], 0);
    assert!(samples.is_empty() && decoder.channels().is_none(), "held");
    let samples = decode(&mut decoder, &["7,8"], 0);
    assert!(
        samples.is_empty() && decoder.channels().is_none(),
        "held again"
    );
    let samples = decode(&mut decoder, &["9,10"], 0);
    assert_eq!(names(&decoder), ["ch1", "ch2"]);
    assert_eq!(
        values(&samples),
        [(0, 7.0), (1, 8.0), (0, 9.0), (1, 10.0)],
        "values from 7,8 on"
    );
    let stats = decoder.stats();
    assert_eq!(
        (stats.lines, stats.bad_lines, stats.samples),
        (3, 1, 4),
        "the glued line is one bad line; every line counted once"
    );
}

#[test]
fn two_agreeing_first_lines_keep_both_and_count_each_once() {
    let mut decoder = LineDecoder::default();
    let samples = decode(&mut decoder, &["1,2", "3,4"], 0);
    assert_eq!(
        values(&samples),
        [(0, 1.0), (1, 2.0), (0, 3.0), (1, 4.0)],
        "the held line is not lost"
    );
    let stats = decoder.stats();
    assert_eq!((stats.lines, stats.bad_lines, stats.samples), (2, 0, 4));
    // The held line keeps its own arrival time.
    let mut decoder = LineDecoder::default();
    let mut out = Vec::new();
    decoder.decode_line(b"1,2", at(10), &mut out);
    decoder.decode_line(b"3,4", at(20), &mut out);
    assert_eq!(
        out.iter().map(|s| s.time).collect::<Vec<_>>(),
        [at(10), at(10), at(20), at(20)]
    );
}

#[test]
fn a_header_sets_the_layout_at_once_and_a_held_line_is_read_against_it() {
    let mut decoder = LineDecoder::default();
    let _ = decode(&mut decoder, &["1,2,3"], 0);
    let samples = decode(&mut decoder, &["a,b"], 0);
    assert_eq!(names(&decoder), ["a", "b"], "no wait for a partner");
    assert!(samples.is_empty());
    assert_eq!(
        (decoder.stats().bad_lines, decoder.stats().lines),
        (1, 2),
        "the held line has the wrong width: one bad line"
    );
    let mut decoder = LineDecoder::default();
    let _ = decode(&mut decoder, &["5,6"], 0);
    let samples = decode(&mut decoder, &["a,b"], 0);
    assert_eq!(values(&samples), [(0, 5.0), (1, 6.0)]);
}

#[test]
fn a_stream_of_one_line_yields_no_samples() {
    let mut decoder = LineDecoder::default();
    let samples = decode(&mut decoder, &["1,2", "", " "], 0);
    assert!(samples.is_empty() && decoder.channels().is_none());
    assert_eq!(decoder.stats().lines, 3);
}

#[test]
fn numbers_only_line_names_channels_ch1_ch2_and_is_data() {
    let mut decoder = LineDecoder::default();
    let samples = decode(&mut decoder, &["1.5,-2,3e2", "1.5,-2,3e2"], 7);
    assert_eq!(names(&decoder), ["ch1", "ch2", "ch3"]);
    assert_eq!(values(&samples).len(), 6, "the held line is decoded too");
    assert_eq!(values(&samples)[..3], [(0, 1.5), (1, -2.0), (2, 300.0)]);
    assert!(
        samples.iter().all(|s| s.time == at(7)),
        "stamped with the arrival"
    );
}
