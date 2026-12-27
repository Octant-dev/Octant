//! # Tests of the Values of a Line
//!
//! What is a value, a missing one, a bad cell and a bad line.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/line_decoder/tests/values.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | cells of every kind, delimiters, and any lines at all |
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
use proptest::prelude::*;

#[test]
fn missing_values_and_bad_cells_and_bad_lines_are_counted_apart() {
    let mut decoder = LineDecoder::default();
    let samples = decode(
        &mut decoder,
        &[
            "1,2,3", "4,,6", "7,abc,9", "1,2", "1,2,3,4", ",,", "10,11,12",
        ],
        0,
    );
    assert_eq!(
        values(&samples),
        [
            (0, 1.0),
            (1, 2.0),
            (2, 3.0),
            (0, 4.0),
            (2, 6.0),
            (0, 7.0),
            (2, 9.0),
            (0, 10.0),
            (1, 11.0),
            (2, 12.0)
        ]
    );
    let stats = decoder.stats();
    assert_eq!(
        stats,
        LineStats {
            lines: 7,
            blank: 1,
            bad_lines: 2,
            bad_cells: 1,
            samples: 10,
            time_reversals: 0,
            restarts: 0,
            time_jumps: 0,
            headers: 0,
            bad_checksums: 0,
            short_frames: 0,
            header_mismatches: 0
        }
    );
}

#[test]
fn hostile_cells_have_defined_results() {
    let mut decoder = LineDecoder::default();
    // The layout is three channels; each line below is one cell kind.
    decode(&mut decoder, &["0,0,0", "0,0,0"], 0);
    for cell in [
        "NaN", "inf", "-inf", "1e999", "-", "+", "0x10", "1_0", "--1", "1,5",
    ] {
        let before = decoder.stats();
        let samples = decode(&mut decoder, &[format!("{cell},,").as_str()], 0);
        let after = decoder.stats();
        if cell == "1,5" {
            // The comma splits it into two fields: a four-field line.
            assert_eq!(after.bad_lines, before.bad_lines + 1, "{cell}");
        } else {
            assert!(samples.is_empty(), "{cell} is no number");
            assert_eq!(after.bad_cells, before.bad_cells + 1, "{cell}");
        }
    }
    let samples = decode(&mut decoder, &["+1.5e-3, .5 ,5."], 0);
    assert_eq!(values(&samples), [(0, 0.0015), (1, 0.5), (2, 5.0)]);
}

#[test]
fn a_lone_delimiter_is_a_blank_line_and_teaches_nothing() {
    let mut decoder = LineDecoder::default();
    let samples = decode(&mut decoder, &[",", "", "   ", ",,,"], 0);
    assert!(samples.is_empty());
    assert!(decoder.channels().is_none());
    assert_eq!(decoder.stats().blank, 4);
}

#[test]
fn a_line_of_100_000_fields_is_one_bad_line() {
    let mut decoder = LineDecoder::default();
    let line = "1,".repeat(100_000);
    let samples = decode(&mut decoder, &[&line], 0);
    assert!(samples.is_empty());
    assert!(decoder.channels().is_none(), "not learned from it");
    assert_eq!(decoder.stats().bad_lines, 1);
    // The most fields allowed are accepted.
    let line = vec!["1"; MAX_FIELDS].join(",");
    let samples = decode(&mut decoder, &[&line, &line], 0);
    assert_eq!(samples.len(), 2 * MAX_FIELDS, "the held line too");
}

#[test]
fn other_delimiters_are_configurable() {
    for (delimiter, line) in [(b';', "1;2"), (b'\t', "1\t2"), (b' ', "1 2")] {
        let mut decoder = LineDecoder::new(LineDecoderConfig {
            delimiter,
            time: TimeSource::Host,
        });
        let samples = decode(&mut decoder, &[line, line], 0);
        assert_eq!(
            values(&samples),
            [(0, 1.0), (1, 2.0), (0, 1.0), (1, 2.0)],
            "{delimiter}"
        );
    }
}

proptest! {
    /// Arbitrary bytes never panic the decoder, whatever the settings, and
    /// every sample is finite and names a channel of the layout.
    #[test]
    fn arbitrary_lines_never_panic(
        lines in proptest::collection::vec(proptest::collection::vec(any::<u8>(), 0..80), 0..20),
        delimiter in proptest::sample::select(vec![b',', b';', b'\t', b' ']),
        device in any::<bool>(),
    ) {
        let time = if device { TimeSource::Column(TimeUnit::Microseconds) } else { TimeSource::Host };
        let mut decoder = LineDecoder::new(LineDecoderConfig { delimiter, time });
        let mut out = Vec::new();
        for line in &lines {
            decoder.decode_line(line, at(0), &mut out);
        }
        let channels = decoder.channels().map_or(0, |known| known.names.len());
        prop_assert!(out.iter().all(|s| s.value.is_finite() && s.channel < channels));
        prop_assert_eq!(usize::try_from(decoder.stats().samples).unwrap(), out.len());
    }
}
