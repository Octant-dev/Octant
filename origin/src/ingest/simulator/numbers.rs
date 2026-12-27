//! # Simulated Numbers
//!
//! The lines of numbered channels a simulator makes up, each value a pure
//! function of where it is.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/simulator/numbers.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`simulated_value`], [`channel_name`] | fn | the value of a channel at a line, and its name |
//! | `header`, `push_line` | fn | the lines themselves |
//! | `noise_bits` | fn | pseudo-random bits that depend only on what they are for |
//!
//! ## Design
//!
//! A value is the sum of a sine whose period depends on the channel (so the
//! channels differ), a level that depends on the channel (so they do not overlap)
//! and a small xorshift noise.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std` only |
//! | Used by | [`super::Simulator`]; [`mod@crate::ingest::reference`] (the noise) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::io::Write as _;

/// The names of the first channels; later ones are `ch5`, `ch6`, ...
const NAMES: [&str; 4] = ["temperature", "pressure", "flow", "vibration"];

/// Returns the name of channel `channel` (counting from 0).
#[must_use]
pub fn channel_name(channel: usize) -> String {
    NAMES
        .get(channel)
        .map_or_else(|| format!("ch{}", channel + 1), |name| (*name).to_owned())
}

/// Returns the value of channel `channel` at line `line` (both counting from
/// 0) for `seed`: a pure function, so a test can recompute what it receives.
#[must_use]
pub fn simulated_value(seed: u64, channel: usize, line: u64) -> f64 {
    let period = 150 + 97 * (channel as u64 % 64);
    let angle = std::f64::consts::TAU * (line % period) as f64 / period as f64;
    let level = 10.0 * (channel + 1) as f64;
    let noise = (noise_bits(seed, channel, line) >> 11) as f64 / (1_u64 << 53) as f64;
    level + (channel + 1) as f64 * angle.sin() + 0.05 * (noise - 0.5)
}

/// Returns 64 pseudo-random bits that depend on all three arguments.
pub(in crate::ingest) fn noise_bits(seed: u64, channel: usize, line: u64) -> u64 {
    let mut state = seed
        ^ (channel as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ line.wrapping_mul(0xD1B5_4A32_D192_ED03)
        | 1;
    for _ in 0..3 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
    }
    state
}

/// Returns the line that names the first `channels` channels.
pub(super) fn header(channels: usize) -> String {
    let names: Vec<String> = (0..channels).map(channel_name).collect();
    names.join(",") + "\n"
}

/// Adds line `line` of `channels` channels to `bytes`.
pub(super) fn push_line(bytes: &mut Vec<u8>, seed: u64, channels: usize, line: u64) {
    for channel in 0..channels {
        if channel > 0 {
            bytes.push(b',');
        }
        // Writing to a Vec cannot fail.
        let _ = write!(bytes, "{}", simulated_value(seed, channel, line));
    }
    bytes.push(b'\n');
}
