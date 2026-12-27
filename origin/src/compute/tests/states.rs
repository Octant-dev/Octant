//! # State Statistics: Tests
//!
//! The time in each state equals a count of every nanosecond, and the edges are
//! the entries.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/compute/tests/states.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | on/off and state channels worked by hand; against a walk over the cells |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::super`]; `proptest` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{close, id, ms};
use crate::compute::states::{seconds, Walk};
use crate::compute::{boolean_statistics, state_statistics, StateShare};
use crate::{Channel, Timestamp};
use proptest::prelude::*;
use std::collections::BTreeMap;

/// A boolean channel with the values `on` at the times (ms).
fn flag(samples: &[(i64, bool)]) -> Channel {
    Channel::boolean(id(), samples.iter().map(|&(time, on)| (ms(time), on)))
}

#[test]
fn booleans_give_the_time_true_and_the_rising_edges() {
    // Off 0..10, on 10..30, off 30..40, on 40..50 (the last sample).
    let channel = flag(&[
        (0, false),
        (5, false),
        (10, true),
        (20, true),
        (30, false),
        (40, true),
        (50, true),
    ]);
    let all = boolean_statistics(&channel, &(ms(0)..=ms(50))).unwrap();
    assert_eq!(all.rising_edges, 2);
    assert!(close(all.true_time, 0.030));
    assert!(close(all.covered, 0.050));
    assert!(close(all.share_true, 0.6));
    // An edge at the range's first instant is counted; a value already
    // true when the range starts is not an entry.
    let from_edge = boolean_statistics(&channel, &(ms(10)..=ms(35))).unwrap();
    assert_eq!(from_edge.rising_edges, 1);
    let already_on = boolean_statistics(&channel, &(ms(15)..=ms(35))).unwrap();
    assert_eq!(already_on.rising_edges, 0);
    assert!(close(already_on.true_time, 0.015));
}

#[test]
fn a_gap_across_a_state_counts_no_time_and_a_state_entered_twice_counts_twice() {
    // States 0, 1, 0, 1; a 100 ms gap sits inside the second 0.
    let channel = Channel::state(
        id(),
        vec!["idle".into(), "run".into()],
        [
            (ms(0), 0),
            (ms(1), 0),
            (ms(2), 0),
            (ms(3), 1),
            (ms(4), 1),
            (ms(5), 0),
            (ms(105), 0),
            (ms(106), 1),
            (ms(107), 1),
        ],
    )
    .unwrap();
    assert_eq!(channel.gaps().len(), 1);
    let found = state_statistics(&channel, &(ms(0)..=ms(107))).unwrap();
    let get = |code| *found.states.iter().find(|s| s.code == code).unwrap();
    // idle: 0..3, then 5..106 less the gap 5..105; run: 3..5 and 106..107.
    assert!(close(get(0).seconds, 0.004), "{found:?}");
    assert_eq!(get(0).entries, 1);
    assert!(close(get(1).seconds, 0.003), "{found:?}");
    assert_eq!(get(1).entries, 2);
    assert!(close(
        found.covered,
        0.003 + 0.003 + 0.001 + 0.0 - 0.001 + 0.001
    ));
    assert_eq!(boolean_statistics(&channel, &(ms(0)..=ms(1))), None);
}

/// The times of a walk, by counting nanosecond cells one at a time.
fn walked(channel: &Channel, from: i64, to: i64) -> Option<Walk> {
    let times = channel.times();
    let (first, last) = (times.first()?.as_nanos(), times.last()?.as_nanos());
    let (start, end) = (from.max(first), to.min(last));
    if start > end {
        return None;
    }
    let transitions = channel.transitions();
    let mut codes: BTreeMap<u32, (i128, usize)> = BTreeMap::new();
    let mut covered = 0_i128;
    for cell in start..end {
        let holding = transitions
            .iter()
            .rev()
            .find(|transition| transition.at.as_nanos() <= cell)?;
        let in_gap = channel
            .gaps()
            .iter()
            .any(|gap| gap.0.as_nanos() <= cell && cell < gap.1.as_nanos());
        if !in_gap {
            covered += 1;
            codes.entry(holding.code).or_default().0 += 1;
        }
    }
    for transition in transitions.iter().skip(1) {
        let at = transition.at.as_nanos();
        if at >= start && at <= end {
            codes.entry(transition.code).or_default().1 += 1;
        }
    }
    Some(Walk { covered, codes })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// Times and entries equal a walk that counts every nanosecond cell.
    #[test]
    fn state_statistics_equal_a_walk_over_the_cells(
        steps in proptest::collection::vec((prop_oneof![Just(1_i64), Just(2), Just(3), Just(60)], 0..4_u32), 1..120),
        a in 0..=1000_i64,
        b in 0..=1000_i64,
    ) {
        let mut time = 0;
        let samples: Vec<(Timestamp, u32)> = steps
            .iter()
            .map(|&(step, code)| {
                time += step;
                (Timestamp::from_nanos(time), code)
            })
            .collect();
        let labels = (0..4).map(|n| format!("s{n}")).collect();
        let channel = Channel::state(id(), labels, samples).unwrap();
        let end = time + 10;
        let (from, to) = ((end * a.min(b)) / 1000 - 5, (end * a.max(b)) / 1000);
        let found = state_statistics(&channel, &(Timestamp::from_nanos(from)..=Timestamp::from_nanos(to)));
        match (found, walked(&channel, from, to)) {
            (None, None) => {}
            (Some(found), Some(Walk { covered, codes })) => {
                prop_assert_eq!(found.covered, seconds(covered));
                let expected: Vec<StateShare> = codes
                    .iter()
                    .map(|(&code, &(nanos, entries))| StateShare { code, seconds: seconds(nanos), entries })
                    .collect();
                prop_assert_eq!(found.states, expected);
            }
            (found, walked) => prop_assert!(false, "{found:?} against {walked:?}"),
        }
    }
}
