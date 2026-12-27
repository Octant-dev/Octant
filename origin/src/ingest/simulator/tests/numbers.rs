//! # Tests of the Simulated Lines
//!
//! Each value is what its seed, channel and line say, and the lines are those
//! of the profile.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/simulator/tests/numbers.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | values, names and headers |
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

#[test]
fn the_same_seed_gives_the_same_lines_and_another_seed_does_not() {
    let first = all_text(limited(500), 4096);
    assert_eq!(first, all_text(limited(500), 7), "any buffer size");
    let other = SimulatorConfig {
        seed: 2,
        ..limited(500)
    };
    assert_ne!(first, all_text(other, 4096));
}

#[test]
fn every_line_holds_the_pure_value_of_each_channel() {
    let text = all_text(limited(300), 4096);
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("temperature,pressure,flow"));
    let mut count = 0_u64;
    for (index, line) in lines.enumerate() {
        let values: Vec<f64> = line.split(',').map(|v| v.parse().unwrap()).collect();
        assert_eq!(values.len(), 3);
        for (channel, value) in values.iter().enumerate() {
            assert_eq!(
                value.to_bits(),
                simulated_value(1, channel, index as u64).to_bits()
            );
        }
        count += 1;
    }
    assert_eq!(count, 300);
}

#[test]
fn channels_differ_and_values_are_finite() {
    for line in 0..1_000 {
        let values: Vec<f64> = (0..MAX_CHANNELS)
            .map(|channel| simulated_value(9, channel, line))
            .collect();
        assert!(values.iter().all(|v| v.is_finite()));
        assert!(values
            .windows(2)
            .all(|pair| pair[0].to_bits() != pair[1].to_bits()));
    }
}

#[test]
fn names_are_the_four_then_numbered() {
    assert_eq!(channel_name(0), "temperature");
    assert_eq!(channel_name(3), "vibration");
    assert_eq!(channel_name(4), "ch5");
    assert_eq!(channel_name(63), "ch64");
}

#[test]
fn the_reference_profile_reads_as_the_boards_header_and_lines() {
    let config = SimulatorConfig {
        profile: Profile::Reference,
        seed: 5,
        ..limited(30)
    };
    let expected: String = std::iter::once(reference::header())
        .chain((0..30).map(|n| reference::line(5, n, MAX_RATE_HZ)))
        .collect();
    assert_eq!(all_text(config, 4096), expected);
    assert_eq!(all_text(config, 5), expected, "any buffer size");
    let bare = SimulatorConfig {
        header: false,
        ..config
    };
    assert!(all_text(bare, 4096).starts_with("0,0,"), "no header line");
}

#[test]
fn the_header_can_be_left_out() {
    let config = SimulatorConfig {
        header: false,
        ..limited(2)
    };
    let text = all_text(config, 4096);
    assert_eq!(text.lines().count(), 2);
    assert!(text
        .lines()
        .next()
        .unwrap()
        .starts_with(&format!("{}", simulated_value(1, 0, 0))));
}
