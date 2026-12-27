//! # Fuzz target: `line_decoder`
//!
//! Arbitrary lines, with arrival times, into `ingest::LineDecoder` of each field
//! delimiter and time source. It must not panic; every sample must name a
//! channel of the layout and carry a finite value; the samples must add up to
//! the decoder's count; and a channel's times must not go back unless the
//! counters recorded a time reversal.
//!
//! The input is read as: one byte for the delimiter, one for the time source,
//! one for where the arrival times start, and the rest is the text, a line at
//! each newline, each line arriving up to 1 s after the one before it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `fuzz/fuzz_targets/line_decoder.rs` | Fuzz | Arturo de los Rios | 2026-11-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `fuzz_target!` | fuzz target | the check above, run by `cargo fuzz run line_decoder` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::ingest::{LineDecoder, LineDecoderConfig, TimeSource, TimeUnit}`; `octant_origin::Timestamp`; `libfuzzer-sys` |
//! | Used by | `.github/workflows/fuzz.yml` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

#![no_main]

use libfuzzer_sys::fuzz_target;
use octant_origin::ingest::{LineDecoder, LineDecoderConfig, TimeSource, TimeUnit};
use octant_origin::Timestamp;

fuzz_target!(|bytes: &[u8]| {
    let [delimiter, time, start, text @ ..] = bytes else {
        return;
    };
    let config = LineDecoderConfig {
        delimiter: b",;\t "[usize::from(*delimiter % 4)],
        time: match time % 5 {
            0 => TimeSource::Host,
            1 => TimeSource::Column(TimeUnit::Seconds),
            2 => TimeSource::Column(TimeUnit::Milliseconds),
            3 => TimeSource::Column(TimeUnit::Microseconds),
            _ => TimeSource::Column(TimeUnit::Nanoseconds),
        },
    };
    let mut decoder = LineDecoder::new(config);
    let mut arrival = i64::from(*start) * 1_000_000_000;
    let mut samples = Vec::new();
    for (number, line) in text.split(|byte| *byte == b'\n').enumerate() {
        // A step that depends on the line, so the arrivals are not uniform.
        arrival += (number as i64 * 7_919) % 1_000_000_000;
        decoder.decode_line(line, Timestamp::from_nanos(arrival), &mut samples);
    }
    let stats = decoder.stats();
    let channels = decoder.channels().map_or(0, |known| known.names.len());
    assert_eq!(
        samples.len() as u64,
        stats.samples,
        "the samples are not the counted ones"
    );
    let mut last: Vec<Option<Timestamp>> = vec![None; channels];
    for sample in &samples {
        assert!(
            sample.channel < channels,
            "a sample of a channel without a name"
        );
        assert!(sample.value.is_finite(), "a sample that is not finite");
        if let Some(previous) = last[sample.channel] {
            assert!(
                sample.time >= previous || stats.time_reversals > 0,
                "times went back with no reversal counted"
            );
        }
        last[sample.channel] = Some(sample.time);
    }
});
