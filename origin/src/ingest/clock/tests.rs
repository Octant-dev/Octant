//! # Tests of the Clocks
//!
//! What the tests of the clocks share: milliseconds, and a jitter that is the
//! same each time.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/clock/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `ms` | fn | a time in milliseconds |
//! | `Rng` | struct | random numbers from a seed, and an exponential jitter of them |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::HostClock`] and the clocks beside it |
//! | Used by | the test files beside this one |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod diagnostics;
mod host;
mod spread;
mod timeline;

use super::*;

/// Returns the time `count` milliseconds after 1970.
fn ms(count: i64) -> Timestamp {
    Timestamp::from_nanos(count * 1_000_000)
}

/// A seeded xorshift generator of numbers in (0, 1].
struct Rng(u64);

impl Rng {
    /// The next number.
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let fraction = (self.0 >> 11) as f64 / (1_u64 << 53) as f64;
        fraction.max(f64::MIN_POSITIVE)
    }

    /// An exponential jitter of the given mean, in nanoseconds.
    #[allow(clippy::cast_possible_truncation, reason = "a test's jitter")]
    fn exponential(&mut self, mean_ns: f64) -> i64 {
        (-mean_ns * self.unit().ln()) as i64
    }
}
