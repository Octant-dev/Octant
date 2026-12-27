//! # Tests of the Pace of a Simulator
//!
//! Lines come at the rate, a read never waits long, and settings out of range
//! are refused.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/simulator/tests/pace.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | the wall clock and the settings |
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
fn settings_out_of_range_are_refused_with_a_message() {
    for config in [
        SimulatorConfig {
            rate_hz: 0,
            ..SimulatorConfig::default()
        },
        SimulatorConfig {
            rate_hz: MAX_RATE_HZ + 1,
            ..SimulatorConfig::default()
        },
        SimulatorConfig {
            channels: 0,
            ..SimulatorConfig::default()
        },
        SimulatorConfig {
            channels: MAX_CHANNELS + 1,
            ..SimulatorConfig::default()
        },
    ] {
        let message = Simulator::new(config).unwrap_err();
        assert!(message.contains("between"), "{message}");
    }
}

#[test]
fn a_read_with_nothing_due_is_a_timeout() {
    let mut simulator = Simulator::new(SimulatorConfig {
        rate_hz: 1,
        ..SimulatorConfig::default()
    })
    .unwrap();
    let mut buffer = [0_u8; 64];
    // The header, then a one-line clump that is a second away.
    assert!(matches!(simulator.read(&mut buffer), Ok(Read::Bytes(_))));
    assert_eq!(simulator.read(&mut buffer).unwrap(), Read::Timeout);
}

/// LLR-415: a read with nothing due returns within `READ_TIMEOUT`. A
/// wall-clock bound, so it runs in release mode on a quiet machine, not in
/// the gate.
#[test]
#[ignore = "timing: run in release mode"]
fn a_read_with_nothing_due_returns_within_the_timeout() {
    let mut simulator = Simulator::new(SimulatorConfig {
        rate_hz: 1,
        ..SimulatorConfig::default()
    })
    .unwrap();
    let mut buffer = [0_u8; 64];
    assert!(matches!(simulator.read(&mut buffer), Ok(Read::Bytes(_))));
    let before = Instant::now();
    assert_eq!(simulator.read(&mut buffer).unwrap(), Read::Timeout);
    let waited = before.elapsed();
    eprintln!(
        "the read waited {waited:?} (bound {:?})",
        crate::ingest::source::READ_TIMEOUT
    );
    assert!(waited < crate::ingest::source::READ_TIMEOUT);
}

#[test]
fn lines_come_at_the_rate_on_the_wall_clock() {
    let mut simulator = Simulator::new(SimulatorConfig {
        rate_hz: 1_000,
        channels: 1,
        header: false,
        line_limit: Some(50),
        ..SimulatorConfig::default()
    })
    .unwrap();
    let mut buffer = [0_u8; 4096];
    let before = Instant::now();
    while simulator.read(&mut buffer).unwrap() != Read::End {}
    // 50 lines at 1 000 a second are 50 ms: not instant (a floor with
    // generous slack, not a measurement).
    assert!(before.elapsed() >= Duration::from_millis(30));
}
