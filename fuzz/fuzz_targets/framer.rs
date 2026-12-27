//! # Fuzz target: `framer`
//!
//! A stream and a framer setting, both chosen by the fuzzer, into
//! `ingest::Framer` in a few chunks cut at fuzz-chosen points. It must not
//! panic; the frames and the statistics must be those of the same stream fed
//! whole; and the memory it holds must stay within its configuration (a frame
//! buffer of at most the longest frame plus the longest delimiter, 4 bytes,
//! the framer's own limit).
//!
//! The input is read as: one byte for the mode (delimiter, fixed length, start
//! marker, start marker with an id), one for whether the partial first line is skipped, the settings the
//! mode needs, up to 8 cut points, and the rest is the stream.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `fuzz/fuzz_targets/framer.rs` | Fuzz | Arturo de los Rios | 2026-11-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `fuzz_target!` | fuzz target | the check above, run by `cargo fuzz run framer` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::ingest::{Framer, FramerConfig, FrameMode, FramerStats, DEFAULT_MAX_FRAME}`; `libfuzzer-sys` |
//! | Used by | `.github/workflows/fuzz.yml` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

#![no_main]

use libfuzzer_sys::arbitrary::Unstructured;
use libfuzzer_sys::fuzz_target;
use octant_origin::ingest::{FrameMode, Framer, FramerConfig, FramerStats, DEFAULT_MAX_FRAME};

/// The most cut points the stream is split at.
const MAX_CUTS: usize = 8;

/// Reads the settings the fuzzer chose, or `None` when the input is too short.
fn config(input: &mut Unstructured<'_>) -> Option<FramerConfig> {
    let kind: u8 = input.arbitrary().ok()?;
    let skip_first_partial: bool = input.arbitrary().ok()?;
    let max_frame = input.int_in_range(1..=DEFAULT_MAX_FRAME).ok()?;
    let mode = match kind % 4 {
        0 => {
            let length = input.int_in_range(1..=4_usize).ok()?;
            FrameMode::Delimiter(input.bytes(length).ok()?.to_vec())
        }
        1 => FrameMode::FixedLength(input.int_in_range(1..=max_frame).ok()?),
        3 => {
            let marker_length = input.int_in_range(1..=4_usize.min(max_frame)).ok()?;
            let marker = input.bytes(marker_length).ok()?.to_vec();
            let id_offset = input.int_in_range(marker_length..=marker_length + 2).ok()?;
            let count = input.int_in_range(1..=3_usize).ok()?;
            let mut lengths: Vec<(u8, usize)> = Vec::new();
            for _ in 0..count {
                let id: u8 = input.arbitrary().ok()?;
                if lengths.iter().any(|(other, _)| *other == id) {
                    continue;
                }
                let length = input
                    .int_in_range(id_offset + 1..=max_frame.max(id_offset + 1))
                    .ok()?;
                lengths.push((id, length));
            }
            FrameMode::MarkerById {
                marker,
                id_offset,
                lengths,
            }
        }
        _ => {
            let marker_length = input.int_in_range(1..=4_usize.min(max_frame)).ok()?;
            let marker = input.bytes(marker_length).ok()?.to_vec();
            let length = input.int_in_range(marker_length..=max_frame).ok()?;
            FrameMode::StartMarker { marker, length }
        }
    };
    Some(FramerConfig {
        mode,
        max_frame,
        skip_first_partial,
    })
}

/// Feeds `chunks` to a new framer; returns its frames and statistics, and
/// checks the memory bound after every chunk.
fn run(config: &FramerConfig, chunks: &[&[u8]]) -> (Vec<Vec<u8>>, FramerStats) {
    let mut framer = Framer::new(config).expect("a valid setting");
    let mut frames = Vec::new();
    for chunk in chunks {
        framer.push(chunk, |frame| {
            assert!(
                frame.len() <= config.max_frame,
                "a frame longer than the longest"
            );
            frames.push(frame.to_vec());
        });
        assert!(
            framer.buffer_capacity() <= config.max_frame + 4,
            "the frame buffer outgrew its configuration"
        );
        assert!(
            framer.buffered() <= config.max_frame + 4,
            "an unfinished frame longer than the longest"
        );
    }
    (frames, framer.stats())
}

fuzz_target!(|bytes: &[u8]| {
    let mut input = Unstructured::new(bytes);
    let Some(config) = config(&mut input) else {
        return;
    };
    // A setting the framer refuses (an id-framed length above the longest
    // frame, say) is a right answer, not a crash: nothing to cut with it.
    if Framer::new(&config).is_err() {
        return;
    }
    let Ok(count) = input.int_in_range(0..=MAX_CUTS) else {
        return;
    };
    let mut cuts = Vec::with_capacity(count);
    for _ in 0..count {
        let Ok(cut) = input.arbitrary::<u16>() else {
            return;
        };
        cuts.push(usize::from(cut));
    }
    let stream = input.take_rest();
    let mut points: Vec<usize> = cuts.iter().map(|cut| cut % (stream.len() + 1)).collect();
    points.sort_unstable();
    let mut chunks = Vec::with_capacity(points.len() + 1);
    let mut from = 0;
    for point in points {
        chunks.push(&stream[from..point]);
        from = point;
    }
    chunks.push(&stream[from..]);

    let whole = run(&config, &[stream]);
    let pieces = run(&config, &chunks);
    assert_eq!(pieces.0, whole.0, "the chunking changed the frames");
    assert_eq!(pieces.1, whole.1, "the chunking changed the statistics");
});
