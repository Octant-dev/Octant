//! # Channel Tests: Gaps
//!
//! What counts as a gap, and how the list of them follows a channel that grows,
//! loses its front or changes its rate.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/channel/tests/gaps.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | the rule; the list after appends, trims and changes of rate |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `super::support`; `proptest` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::support::{append, at, channel_of};
use crate::channel::gaps::{gaps_over, median_interval, Counts, MEDIAN_WINDOW};
use crate::channel::{find_gaps, Channel, ChannelData};
use crate::{ChannelId, Timestamp};
use proptest::prelude::*;

#[test]
fn a_gap_longer_than_five_median_intervals_is_found() {
    let at = |seconds: i64| Timestamp::from_nanos(seconds * 1_000_000_000);
    // One sample a second, then nothing from 10 s to 17 s.
    let mut seconds: Vec<i64> = (0..=10).collect();
    seconds.extend(17..=20);
    let times: Vec<Timestamp> = seconds.iter().map(|s| at(*s)).collect();
    assert_eq!(median_interval(&times), Some(1_000_000_000));
    assert_eq!(find_gaps(&times), vec![(at(10), at(17))]);
    // Exactly five intervals is not a gap; just over is.
    assert!(find_gaps(&[at(0), at(1), at(2), at(3), at(8)]).is_empty());
    assert_eq!(find_gaps(&[at(0), at(1), at(2), at(3), at(9)]).len(), 1);
}

#[test]
fn no_median_means_no_gaps() {
    let at = |seconds: i64| Timestamp::from_nanos(seconds * 1_000_000_000);
    assert_eq!(median_interval(&[]), None);
    assert_eq!(median_interval(&[at(1)]), None);
    assert_eq!(
        median_interval(&[at(1), at(1)]),
        None,
        "no positive interval"
    );
    assert!(
        find_gaps(&[at(0), at(100)]).is_empty(),
        "one interval is its own median"
    );
}

#[test]
fn a_channel_caches_its_gaps_and_knows_its_state_labels() {
    let at = |seconds: i64| Timestamp::from_nanos(seconds * 1_000_000_000);
    let times = [0, 1, 2, 3, 4, 50].map(at);
    let flag = Channel::boolean(
        ChannelId::parse("a/f").unwrap(),
        times.iter().map(|time| (*time, true)),
    );
    assert_eq!(flag.gaps(), &[(at(4), at(50))]);
    assert!(flag.state_labels().is_none());
    let state = Channel::state(
        ChannelId::parse("a/s").unwrap(),
        vec!["IDLE".into(), "RUN".into()],
        [(at(0), 0), (at(1), 1)],
    )
    .unwrap();
    assert_eq!(state.state_labels().map(<[String]>::len), Some(2));
}

#[test]
fn a_channel_has_a_value_except_in_a_gap_before_its_first_sample_and_after_its_last() {
    let at = |nanos: i64| Timestamp::from_nanos(nanos);
    // Samples every 10, with a gap from 100 to 200 (and 200 to 210 normal).
    let times: Vec<Timestamp> = (0..=10)
        .map(|n| at(n * 10))
        .chain((20..=30).map(|n| at(n * 10)))
        .collect();
    let values: Vec<f64> = (0..times.len()).map(|n| n as f64).collect();
    let id = ChannelId::parse("s/a").unwrap();
    let channel = Channel::new(id, times, ChannelData::Float(values)).unwrap();
    assert_eq!(
        channel.gaps(),
        [(at(100), at(200))],
        "the gap the rule reads"
    );
    assert!(channel.has_value_at(at(50)), "an ordinary time");
    assert!(
        channel.has_value_at(at(100)),
        "a gap's first edge is a sample"
    );
    assert!(
        channel.has_value_at(at(200)),
        "a gap's last edge is a sample"
    );
    assert!(!channel.has_value_at(at(101)), "just inside");
    assert!(!channel.has_value_at(at(150)), "inside");
    assert!(!channel.has_value_at(at(199)), "just inside");
    assert!(!channel.has_value_at(at(-1)), "before the first sample");
    assert!(channel.has_value_at(at(0)), "at the first sample");
    assert!(channel.has_value_at(at(300)), "at the last sample");
    assert!(!channel.has_value_at(at(301)), "after the last sample");
    // A channel without gaps, and an empty one.
    let steady = Channel::float(
        ChannelId::parse("s/b").unwrap(),
        (0..5).map(|n| (at(n * 10), 1.0)),
    );
    assert!(steady.gaps().is_empty());
    assert!(steady.has_value_at(at(25)) && !steady.has_value_at(at(41)));
    let empty = Channel::float(
        ChannelId::parse("s/c").unwrap(),
        std::iter::empty::<(Timestamp, f64)>(),
    );
    assert!(!empty.has_value_at(at(0)));
}

/// 100 samples with 50 intervals of 1 s then 49 of 10 s (median 1 s,
/// so 49 gaps), its gaps built.
fn drifting() -> Channel {
    let mut samples: Vec<(u64, u8)> = (0..=50).map(|n| (n, 0)).collect();
    samples.extend((1..=49).map(|n| (50 + 10 * n, 0)));
    let channel = channel_of(0, &samples);
    assert_eq!(channel.gaps().len(), 49);
    channel
}

/// A float channel of `count` samples `step` seconds apart from `start`,
/// its gaps built.
fn steady(start: u64, count: u64, step: u64) -> Channel {
    let samples: Vec<(u64, u8)> = (0..count).map(|n| (start + n * step, 0)).collect();
    let channel = channel_of(0, &samples);
    assert!(channel.gaps().is_empty());
    channel
}

/// Trims `channel` to its newest `window` samples, give or take a block,
/// as `trim_to` did before it let go of whole chunks only: the tests of
/// the gaps follow a window of a few thousand samples, a fraction of a
/// chunk, which `trim_to` would never trim.
fn trim_to_window(channel: &mut Channel, window: usize) {
    let spare = channel.len().saturating_sub(window);
    channel.drop_front(spare);
}

/// The whole-list rebuilds the gap list counted.
fn rebuilds(channel: &Channel) -> usize {
    channel.gaps.get().expect("built").rebuilds
}

#[test]
fn a_gap_in_appended_data_shows_at_once_against_the_stored_median() {
    let mut channel = channel_of(0, &(0..100).map(|n| (n, 0)).collect::<Vec<_>>());
    assert!(channel.gaps().is_empty());
    append(&mut channel, 0, &[(101, 0), (200, 0)]).unwrap();
    assert_eq!(channel.gaps(), [(at(101), at(200))]);
}

#[test]
fn the_median_is_considered_again_after_25_percent_of_the_length_is_appended() {
    let step_ten = |from: u64, count: u64| -> Vec<(u64, u8)> {
        (1..=count).map(|n| (540 + from + 10 * n, 0)).collect()
    };
    let mut channel = drifting();
    // 120 samples: below the 125 that is 25 % more than 100, so the
    // median (1 s) is kept and every 10 s interval is a gap.
    append(&mut channel, 0, &step_ten(0, 20)).unwrap();
    assert_eq!(channel.len(), 120);
    assert_eq!(channel.gaps().len(), 69);
    assert!(
        find_gaps(channel.times()).is_empty(),
        "the exact list has none"
    );
    // 135 samples: 35 appended, 25 % of the length, so the median is
    // considered again, found to have changed by more than a factor of
    // 2, and the list is judged again and is exact.
    append(&mut channel, 0, &step_ten(200, 15)).unwrap();
    assert_eq!(channel.gaps(), find_gaps(channel.times()));
    assert!(channel.gaps().is_empty());
}

#[test]
fn below_64_samples_the_median_is_kept_despite_growth() {
    // 8 samples: 4 intervals of 1 s, then 3 of 10 s (median 1 s).
    let mut samples: Vec<(u64, u8)> = (0..=4).map(|n| (n, 0)).collect();
    samples.extend((1..=3).map(|n| (4 + 10 * n, 0)));
    let mut channel = channel_of(0, &samples);
    assert_eq!(channel.gaps().len(), 3);
    append(
        &mut channel,
        0,
        &(1..=4).map(|n| (34 + 10 * n, 0)).collect::<Vec<_>>(),
    )
    .unwrap();
    assert_eq!(channel.len(), 12);
    assert_eq!(
        channel.gaps().len(),
        7,
        "stale: judged against the old median"
    );
    channel.refresh_gaps();
    assert!(channel.gaps().is_empty());
}

#[test]
fn a_channel_with_no_median_yet_recomputes_its_gaps() {
    let mut channel = channel_of(0, &[(0, 0)]);
    assert!(channel.gaps().is_empty());
    append(&mut channel, 0, &[(1, 0), (2, 0), (3, 0), (4, 0), (200, 0)]).unwrap();
    assert_eq!(channel.gaps(), [(at(4), at(200))]);
    assert_eq!(channel.gaps(), find_gaps(channel.times()));
}

#[test]
fn a_channel_with_no_median_looks_only_at_what_is_appended() {
    let equal = |count: u64| -> Vec<(u64, u8)> { (0..count).map(|_| (5, 0)).collect() };
    let mut channel = channel_of(0, &equal(100_000));
    assert!(channel.gaps().is_empty());
    assert_eq!(channel.gaps.get().unwrap().median, None);
    for _ in 0..50 {
        append(&mut channel, 0, &equal(512)).unwrap();
        trim_to_window(&mut channel, 100_000);
    }
    assert_eq!(rebuilds(&channel), 0);
    assert!(channel.gaps().is_empty());
    // A first distinct time is one build, and the list is exact.
    append(&mut channel, 0, &[(9, 0)]).unwrap();
    assert_eq!(rebuilds(&channel), 1);
    assert_eq!(channel.gaps(), find_gaps(channel.times()));
    assert!(channel.gaps.get().unwrap().median.is_some());
}

#[test]
fn a_live_cycle_at_a_steady_rate_never_judges_the_whole_list_again() {
    const WINDOW: usize = 4_096;
    let window = WINDOW as u64;
    let mut channel = steady(0, window, 1);
    let mut next = window;
    for _ in 0..50 {
        let batch: Vec<(u64, u8)> = (next..next + window / 8).map(|n| (n, 0)).collect();
        next += window / 8;
        append(&mut channel, 0, &batch).unwrap();
        trim_to_window(&mut channel, WINDOW);
    }
    assert_eq!(rebuilds(&channel), 0);
    assert!(channel.gaps().is_empty());
}

#[test]
fn a_change_of_rate_of_4x_judges_the_whole_list_once() {
    const WINDOW: usize = 4_096;
    let window = WINDOW as u64;
    let mut channel = steady(0, window, 1);
    let mut at_second = window;
    for _ in 0..40 {
        let batch: Vec<(u64, u8)> = (0..window / 8).map(|n| (at_second + 4 * n, 0)).collect();
        at_second += 4 * (window / 8);
        append(&mut channel, 0, &batch).unwrap();
        trim_to_window(&mut channel, WINDOW);
    }
    assert_eq!(rebuilds(&channel), 1);
    assert!(channel.gaps().is_empty(), "4 s is the rate now, not a gap");
}

#[test]
fn the_median_is_taken_over_the_newest_intervals_only() {
    let count = MEDIAN_WINDOW as u64 + 10_000;
    let mut channel = steady(0, count, 1);
    // The channel's old half is slow; the newest `MEDIAN_WINDOW` are fast.
    let newest = count - 1;
    let fast: Vec<(u64, u8)> = (1..=MEDIAN_WINDOW as u64 + 1)
        .map(|n| (newest + n * 100, 0))
        .collect();
    append(&mut channel, 0, &fast[..fast.len() / 2]).unwrap();
    append(&mut channel, 0, &fast[fast.len() / 2..]).unwrap();
    let list = channel.gaps.get().unwrap();
    assert_eq!(list.median, Some(at(100).as_nanos()));
    assert!(rebuilds(&channel) >= 1);
}

#[test]
fn refresh_gaps_is_exact_at_once() {
    let mut channel = drifting();
    append(
        &mut channel,
        0,
        &(1..=20).map(|n| (540 + 10 * n, 0)).collect::<Vec<_>>(),
    )
    .unwrap();
    assert_eq!(channel.gaps().len(), 69);
    channel.refresh_gaps();
    assert_eq!(channel.gaps(), find_gaps(channel.times()));
    // Unbuilt gaps stay unbuilt and are exact on first use.
    let mut fresh = channel_of(0, &[(0, 0), (1, 0)]);
    fresh.refresh_gaps();
    append(&mut fresh, 0, &[(2, 0), (100, 0)]).unwrap();
    assert_eq!(fresh.gaps(), find_gaps(fresh.times()));
}

#[test]
fn the_gaps_before_the_cut_go_with_it() {
    let mut times: Vec<u64> = (0..=40).collect();
    times.extend(300..=360);
    times.extend(700..=730);
    let samples: Vec<(u64, u8)> = times.iter().map(|&t| (t, 0)).collect();
    let mut channel = channel_of(0, &samples);
    assert_eq!(channel.gaps(), [(at(40), at(300)), (at(360), at(700))]);
    assert_eq!(channel.drop_front(64), 64);
    assert_eq!(channel.gaps(), [(at(360), at(700))]);
    channel.refresh_gaps();
    assert_eq!(channel.gaps(), find_gaps(channel.times()));
}

#[test]
fn a_gap_that_starts_at_the_new_first_sample_survives_a_trim() {
    // 0..=32 a second apart, then a jump to 100 and on: the gap starts
    // at sample 32, which is the first to remain after one block goes.
    let mut samples: Vec<(u64, u8)> = (0..=32).map(|n| (n, 0)).collect();
    samples.extend((100..140).map(|n| (n, 0)));
    let mut channel = channel_of(0, &samples);
    assert_eq!(channel.gaps().len(), 1);
    assert_eq!(channel.drop_front(32), 32);
    assert_eq!(channel.times()[0], at(32));
    assert_eq!(channel.gaps().len(), 1, "the gap at the first sample stays");
    assert_eq!(channel.gaps(), find_gaps(channel.times()));
}

proptest! {
    /// Counting says what finding the median would.
    #[test]
    fn the_counts_contradict_a_median_exactly_when_the_intervals_have_another(
        steps in proptest::collection::vec(0_u64..12, 0..60),
        stored in 1_u64..12,
    ) {
        let mut seconds = 0;
        let samples: Vec<(u64, u8)> = std::iter::once(&0)
            .chain(&steps)
            .map(|step| { seconds += step; (seconds, 0) })
            .collect();
        let channel = channel_of(0, &samples);
        let stored = at(stored).as_nanos() - at(0).as_nanos();
        let other = median_interval(channel.times())
            .is_some_and(|median| median * 2 < stored || median > stored * 2);
        prop_assert_eq!(Counts::of(channel.times(), stored).contradict(), other);
    }

    /// After any appends and trims the gaps are the whole channel judged
    /// against the median the list stores: the incremental updates lose
    /// nothing against that median.
    #[test]
    fn the_gaps_are_the_channel_judged_against_the_stored_median(
        steps in proptest::collection::vec(0_u64..40, 70..400),
        ops in proptest::collection::vec((any::<bool>(), 1_usize..120), 1..25),
    ) {
        let mut seconds = 0;
        let mut stamp = |step: &u64| { seconds += step; (seconds, 0_u8) };
        let first: Vec<(u64, u8)> = steps.iter().take(70).map(&mut stamp).collect();
        let mut channel = channel_of(0, &first);
        let _ = channel.gaps();
        let mut rest = steps.iter().skip(70);
        for (grow, count) in ops {
            if grow {
                let batch: Vec<(u64, u8)> = rest.by_ref().take(count).map(&mut stamp).collect();
                append(&mut channel, 0, &batch).unwrap();
            } else {
                trim_to_window(&mut channel, count);
            }
            let list = channel.gaps.get().unwrap();
            prop_assert_eq!(&list.gaps, &gaps_over(channel.times(), list.median));
        }
    }
}
