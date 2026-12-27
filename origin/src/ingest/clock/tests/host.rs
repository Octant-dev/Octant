//! # Tests of the Host Clock
//!
//! That a stamp is the wall time at the anchor plus the time elapsed.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/clock/tests/host.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | stamps before, at and after the anchor |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`HostClock`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use proptest::prelude::*;
use std::time::Duration;

#[test]
fn a_stamp_is_the_anchor_plus_the_time_elapsed() {
    let start = Instant::now();
    let clock = HostClock::anchored(UNIX_EPOCH + Duration::from_secs(1_000), start);
    assert_eq!(clock.stamp(start), Timestamp::from_nanos(1_000_000_000_000));
    assert_eq!(
        clock.stamp(start + Duration::from_millis(1_500)),
        Timestamp::from_nanos(1_001_500_000_000)
    );
}

#[test]
fn an_instant_before_the_anchor_gives_the_anchor() {
    let earlier = Instant::now();
    let start = earlier + Duration::from_secs(5);
    let clock = HostClock::anchored(UNIX_EPOCH + Duration::from_secs(7), start);
    assert_eq!(clock.stamp(earlier), clock.stamp(start));
    assert_eq!(clock.stamp(start), Timestamp::from_nanos(7_000_000_000));
}

#[test]
fn a_wall_time_before_the_epoch_is_negative() {
    let start = Instant::now();
    let clock = HostClock::anchored(UNIX_EPOCH - Duration::from_secs(2), start);
    assert_eq!(clock.stamp(start), Timestamp::from_nanos(-2_000_000_000));
}

proptest! {
    /// Whatever wall time the clock is anchored at (a wall clock stepped
    /// back leaves an earlier anchor for a later clock), stamps of
    /// increasing instants never decrease.
    #[test]
    fn stamps_never_decrease(
        wall in 0_u64..4_000_000_000,
        mut offsets in proptest::collection::vec(0_u64..10_000_000, 1..40),
    ) {
        let start = Instant::now();
        let clock = HostClock::anchored(UNIX_EPOCH + Duration::from_secs(wall), start);
        offsets.sort_unstable();
        let stamps: Vec<Timestamp> = offsets
            .iter()
            .map(|offset| clock.stamp(start + Duration::from_micros(*offset)))
            .collect();
        prop_assert!(stamps.is_sorted());
    }
}
