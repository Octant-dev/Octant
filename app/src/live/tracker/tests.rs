//! # Link Tracker Tests
//!
//! When a link is connecting, receiving and stale, and the rate it shows.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/live/tracker/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | the tests | `#[test]` fns | named for what they show, each traced by an LLR in `requirements/` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`]; the live module's `testing` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::live::testing::{arrival, secs};

#[test]
fn a_link_with_no_sample_is_connecting_with_a_zero_rate() {
    let mut tracker = Tracker::default();
    let now = Instant::now();
    let health = tracker.health(now);
    assert_eq!(health.state, LinkState::Connecting);
    assert_eq!(health.rate.to_bits(), 0.0_f64.to_bits());
    assert!(!tracker.receiving(now));
}

#[test]
fn silence_makes_a_link_stale_after_two_seconds_and_a_batch_revives_it() {
    let mut tracker = Tracker::default();
    let start = Instant::now();
    tracker.on_samples(start, &arrival(0, 10, 10_000_000));
    assert_eq!(tracker.health(start).state, LinkState::Receiving);
    assert_eq!(
        tracker.health(start + secs(1.9)).state,
        LinkState::Receiving,
        "1.9 s of silence is still receiving"
    );
    assert_eq!(tracker.health(start + secs(2.1)).state, LinkState::Stale);
    tracker.on_samples(start + secs(2.2), &arrival(1_000_000_000, 10, 10_000_000));
    assert_eq!(
        tracker.health(start + secs(2.2)).state,
        LinkState::Receiving
    );
}

#[test]
fn a_slow_source_is_stale_after_five_of_its_intervals() {
    // One sample every 500 ms: five intervals are 2.5 s.
    let mut tracker = Tracker::default();
    let start = Instant::now();
    for n in 0..6 {
        tracker.on_samples(
            start + secs(0.5 * f64::from(n)),
            &arrival(i64::from(n) * 500_000_000, 1, 1),
        );
    }
    let last = start + secs(2.5);
    assert_eq!(tracker.health(last + secs(2.4)).state, LinkState::Receiving);
    assert_eq!(tracker.health(last + secs(2.6)).state, LinkState::Stale);
    // A fast source (20 Hz) is stale at the two seconds.
    let mut fast = Tracker::default();
    for n in 0..40 {
        fast.on_samples(
            start + secs(0.05 * f64::from(n)),
            &arrival(i64::from(n) * 50_000_000, 1, 1),
        );
    }
    let end = start + secs(0.05 * 39.0);
    assert_eq!(fast.health(end + secs(1.9)).state, LinkState::Receiving);
    assert_eq!(fast.health(end + secs(2.1)).state, LinkState::Stale);
}

#[test]
fn the_stale_time_is_capped_at_ten_seconds() {
    let mut tracker = Tracker::default();
    let start = Instant::now();
    // One sample a minute.
    for n in 0..4 {
        tracker.on_samples(
            start + secs(60.0 * f64::from(n)),
            &arrival(i64::from(n) * 60_000_000_000, 1, 1),
        );
    }
    let last = start + secs(180.0);
    assert_eq!(tracker.health(last + secs(9.9)).state, LinkState::Receiving);
    assert_eq!(tracker.health(last + secs(10.1)).state, LinkState::Stale);
}

#[test]
fn a_thousand_samples_a_second_read_as_one_kilohertz() {
    let mut tracker = Tracker::default();
    let start = Instant::now();
    // Ten-millisecond clumps of ten samples, for three seconds.
    for tick in 0..300_i64 {
        tracker.on_samples(
            start + Duration::from_millis(u64::try_from(tick).unwrap() * 10),
            &arrival(tick * 10_000_000, 10, 1_000_000),
        );
    }
    let health = tracker.health(start + secs(2.99));
    assert!((health.rate - 1_000.0).abs() < 100.0, "{}", health.rate);
    assert_eq!(health.state, LinkState::Receiving);
}

#[test]
fn hostile_clocks_and_batches_give_no_panic_and_no_negative_rate() {
    let mut tracker = Tracker::default();
    let start = Instant::now() + secs(100.0);
    tracker.on_samples(start, &arrival(1_000, 5, 10));
    // A clock that goes backwards.
    let before = start.checked_sub(secs(50.0)).unwrap();
    let health = tracker.health(before);
    assert!(health.rate >= 0.0 && health.rate.is_finite());
    assert_eq!(health.state, LinkState::Receiving);
    // An empty batch, one with no times, and times that run backwards.
    tracker.on_samples(start, &[]);
    tracker.on_samples(
        start,
        &[ChannelSamples {
            channel: 0,
            times: Vec::new(),
            values: Vec::new(),
        }],
    );
    tracker.on_samples(start, &arrival(i64::MAX - 5, 5, 1));
    tracker.on_samples(start, &arrival(i64::MIN, 5, 1));
    let health = tracker.health(start + secs(1.0));
    assert!(health.rate >= 0.0 && health.rate.is_finite());
    // Huge gaps do not overflow the stale time.
    assert!(tracker.stale_after() <= STALE_CAP);
}
