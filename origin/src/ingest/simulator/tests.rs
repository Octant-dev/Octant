//! # Tests of the Simulator
//!
//! What the tests of the simulator share.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/simulator/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `all_bytes`, `all_text` | fn | all that a simulator makes |
//! | `limited` | fn | settings for some lines |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::Simulator`] |
//! | Used by | the test files beside this one |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod binary;
mod numbers;
mod pace;

use super::*;

/// Reads a simulator to its end, `buffer_size` bytes at a time.
fn all_bytes(config: SimulatorConfig, buffer_size: usize) -> Vec<u8> {
    let mut simulator = Simulator::new(config).unwrap();
    let mut buffer = vec![0_u8; buffer_size];
    let mut bytes = Vec::new();
    loop {
        match simulator.read(&mut buffer).unwrap() {
            Read::Bytes(count) => bytes.extend_from_slice(&buffer[..count]),
            Read::End => return bytes,
            Read::Timeout | Read::Datagram { .. } => {}
        }
    }
}

/// [`all_bytes`] as text.
fn all_text(config: SimulatorConfig, buffer_size: usize) -> String {
    String::from_utf8(all_bytes(config, buffer_size)).unwrap()
}

/// Three channels as fast as they come, for `lines` lines.
fn limited(lines: u64) -> SimulatorConfig {
    SimulatorConfig {
        rate_hz: MAX_RATE_HZ,
        channels: 3,
        line_limit: Some(lines),
        ..SimulatorConfig::default()
    }
}
