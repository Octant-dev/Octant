//! # Compute: Tests
//!
//! The channels and the tolerance the tests of the statistics and of the pairs
//! share.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/compute/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `samples`, `channel_of`, `range_of` | fn | random channels with gaps and `NaN`s, and random ranges of them |
//! | `close` | fn | whether two results agree to rounding |
//! | `statistics`, `states`, `pairs` | modules | the tests of each file |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`]; `proptest` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod pairs;
mod states;
mod statistics;

use crate::{Channel, ChannelId, TimeRange, Timestamp};
use proptest::prelude::*;

/// A millisecond time.
fn ms(value: i64) -> Timestamp {
    Timestamp::from_nanos(value * 1_000_000)
}

fn id() -> ChannelId {
    ChannelId::parse("t/x").unwrap()
}

/// Whether `a` and `b` agree to the tolerance the property tests use: 1e-9
/// of the larger, plus 1e-12 for values near zero. The sums add up to a
/// few thousand terms of at most a few hundred, so the order they are
/// added in changes a result by about 1e-13, and the tree adds them in
/// another order than a scan does.
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()) + 1e-12
}

/// Samples for a channel: steps of 0, 1, 2 or 40 ms (a gap), values with
/// an occasional `NaN`.
fn samples() -> impl Strategy<Value = Vec<(i64, f64)>> {
    proptest::collection::vec(
        (
            prop_oneof![Just(0_i64), Just(1), Just(2), Just(40)],
            prop_oneof![
                9 => -100.0..100.0_f64,
                1 => Just(f64::NAN),
            ],
        ),
        0..2_500,
    )
    .prop_map(|steps| {
        let mut time = 0;
        steps
            .into_iter()
            .map(|(step, value)| {
                time += step;
                (time, value)
            })
            .collect()
    })
}

fn channel_of(samples: &[(i64, f64)]) -> Channel {
    Channel::float(id(), samples.iter().map(|&(time, value)| (ms(time), value)))
}

/// A range of milliseconds, taken as permille of the span plus a margin,
/// so that it can start and end in blocks, in gaps and outside the data.
fn range_of(samples: &[(i64, f64)], a: u32, b: u32) -> TimeRange {
    let end = samples.last().map_or(10, |sample| sample.0) + 20;
    let at = |permille: u32| ms(-10 + (end + 10) * i64::from(permille) / 1000);
    at(a.min(b))..=at(a.max(b))
}
