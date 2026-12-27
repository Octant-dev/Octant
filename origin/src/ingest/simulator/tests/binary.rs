//! # Tests of the Simulated Binary Device
//!
//! The device reads the frames whole, and one message never moves the times of
//! the other.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/simulator/tests/binary.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | frames, counters and times |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Simulator`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::ingest::decoder::FrameDecoder;
use crate::ingest::{Framer, FramerStats, LineDecoderConfig, LineStats};

/// The bytes a binary simulator makes for `lines` fast frames.
fn binary_bytes(lines: u64, rate_hz: u32) -> Vec<u8> {
    let config = SimulatorConfig {
        profile: Profile::Binary,
        rate_hz,
        line_limit: Some(lines),
        ..SimulatorConfig::default()
    };
    all_bytes(config, 997)
}

/// Decodes `bytes` as the binary simulator's device: the samples
/// (channel, time, value bits), the decoder's counters and the framer's.
fn decoded(bytes: &[u8]) -> (Vec<(usize, i64, u64)>, LineStats, FramerStats) {
    let device = binary_device();
    let mut framer = Framer::new(&device.spec().framing).unwrap();
    let mut decoder = FrameDecoder::new(LineDecoderConfig::default(), Some(&device));
    let mut out = Vec::new();
    framer.push(bytes, |frame| {
        decoder.decode(frame, crate::Timestamp::from_nanos(5_000_000_000), &mut out);
    });
    let samples = out
        .iter()
        .map(|sample| {
            (
                sample.channel,
                sample.time.as_nanos(),
                sample.value.to_bits(),
            )
        })
        .collect();
    (samples, decoder.stats(), framer.stats())
}

#[test]
fn the_binary_simulator_makes_frames_its_device_decodes_whole() {
    let (samples, stats, framer) = decoded(&binary_bytes(100, 1_000));
    // 100 fast frames of three channels and 10 slow ones of four.
    assert_eq!((stats.lines, framer.frames_out), (110, 110));
    assert_eq!(
        (
            stats.bad_checksums,
            stats.short_frames,
            stats.bad_lines,
            framer.unknown_ids
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(stats.samples, 100 * 3 + 10 * 4);
    assert_eq!(samples.len(), 340);
    let device = binary_device();
    let layout = device.layout().unwrap();
    assert_eq!(
        layout.names,
        [
            "sine_a",
            "sine_b",
            "counter",
            "ready",
            "fault",
            "charging",
            "temperature"
        ]
    );
    assert_eq!(layout.units[0].as_deref(), Some("V"));
    assert_eq!(layout.units[6].as_deref(), Some("C"));
    // The counter counts, and the first sine starts at 0.
    let counter: Vec<f64> = samples
        .iter()
        .filter(|(channel, _, _)| *channel == 2)
        .map(|(_, _, bits)| f64::from_bits(*bits))
        .collect();
    assert_eq!(counter, (0..100).map(f64::from).collect::<Vec<_>>());
    let first_sine = samples
        .iter()
        .find(|(channel, _, _)| *channel == 0)
        .unwrap();
    assert!(f64::from_bits(first_sine.2).abs() < 1e-9);
}

#[test]
fn a_slow_frame_never_shifts_the_times_of_the_fast_channels() {
    let bytes = binary_bytes(100, 1_000);
    // The same stream without its slow frames.
    let mut fast_only = Vec::new();
    let mut framer = Framer::new(&binary_device().spec().framing).unwrap();
    framer.push(&bytes, |frame| {
        if frame.len() == 19 {
            fast_only.extend_from_slice(frame);
        }
    });
    let both = decoded(&bytes).0;
    let alone = decoded(&fast_only).0;
    let fast = |samples: &[(usize, i64, u64)]| -> Vec<(usize, i64, u64)> {
        samples
            .iter()
            .copied()
            .filter(|(channel, _, _)| *channel < 3)
            .collect()
    };
    assert_eq!(fast(&both), fast(&alone), "the same times and values");
    assert_eq!(fast(&both).len(), 300);
    // The slow channels carry the device times of their own frames.
    let slow_times: Vec<i64> = both
        .iter()
        .filter(|(channel, _, _)| *channel == 6)
        .map(|(_, time, _)| *time)
        .collect();
    assert_eq!(slow_times.len(), 10);
    assert!(slow_times
        .windows(2)
        .all(|pair| pair[1] - pair[0] == 10_000_000));
}
