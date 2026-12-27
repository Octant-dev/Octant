//! # Tests of the Line Decoder
//!
//! What the tests of the decoder share: decoding some lines, and reading the
//! names, times and values that came of them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/line_decoder/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `decode`, `device_times` | fn | the samples of some lines, or the times of the first channel |
//! | `device_decoder` | fn | a decoder of device time in milliseconds |
//! | `names`, `values` | fn | the names a decoder knows; the channel and the value of each sample |
//! | `at`, `MS` | fn, const | a time in nanoseconds, and a millisecond of them |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::LineDecoder`] |
//! | Used by | the test files beside this one |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod headers;
mod layout;
mod time;
mod values;

use super::*;

/// The nanoseconds in a millisecond.
const MS: i64 = 1_000_000;

/// Returns the time `nanos` nanoseconds after 1970.
fn at(nanos: i64) -> Timestamp {
    Timestamp::from_nanos(nanos)
}

/// Decodes `lines` (all arriving at `arrival`) and returns the samples.
fn decode(decoder: &mut LineDecoder, lines: &[&str], arrival: i64) -> Vec<Decoded> {
    let mut out = Vec::new();
    for line in lines {
        decoder.decode_line(line.as_bytes(), at(arrival), &mut out);
    }
    out
}

/// A decoder of device time in milliseconds.
fn device_decoder() -> LineDecoder {
    LineDecoder::new(LineDecoderConfig {
        delimiter: b',',
        time: TimeSource::Column(TimeUnit::Milliseconds),
    })
}

/// Decodes `lines`, each arriving at the time with it, and returns the
/// times of the samples of channel 0.
fn device_times(decoder: &mut LineDecoder, lines: &[(&str, i64)]) -> Vec<i64> {
    let mut out = Vec::new();
    for (line, arrival) in lines {
        decoder.decode_line(line.as_bytes(), at(*arrival), &mut out);
    }
    out.iter().map(|sample| sample.time.as_nanos()).collect()
}

/// Returns the names of the channels, which must be known.
fn names(decoder: &LineDecoder) -> &[String] {
    &decoder.channels().unwrap().names
}

/// Returns the channel and the value of each sample.
fn values(samples: &[Decoded]) -> Vec<(usize, f64)> {
    samples.iter().map(|s| (s.channel, s.value)).collect()
}
