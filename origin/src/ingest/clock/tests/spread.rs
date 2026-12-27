//! # Tests of the Lines of a Read
//!
//! The interval learned from the reads and the times it gives to their lines.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/clock/tests/spread.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | steady reads, pauses, new rates, and any reads at all |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ArrivalSpread`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use proptest::prelude::*;

/// Feeds reads of `(arrival in ms, lines)` and returns every read's times.
fn spread_reads(reads: &[(i64, usize)]) -> Vec<Vec<Timestamp>> {
    let mut spread = ArrivalSpread::default();
    reads
        .iter()
        .map(|(arrival, lines)| {
            let mut times = Vec::new();
            spread.times(ms(*arrival), *lines, &mut times);
            times
        })
        .collect()
}

#[test]
fn five_lines_every_50_ms_are_spread_10_ms_apart_ending_at_each_arrival() {
    let reads: Vec<(i64, usize)> = (0..10).map(|n| (n * 50, 5)).collect();
    let times = spread_reads(&reads);
    assert_eq!(
        times[0],
        vec![ms(0); 5],
        "the first read has no interval yet"
    );
    for (n, read) in times.iter().enumerate().skip(1) {
        let arrival = i64::try_from(n).unwrap() * 50;
        assert_eq!(read.len(), 5);
        assert_eq!(
            *read.last().unwrap(),
            ms(arrival),
            "the last line is the arrival"
        );
        for pair in read.windows(2) {
            let step = pair[1].as_nanos() - pair[0].as_nanos();
            assert!((step - 10_000_000).abs() <= 1_000, "step {step}");
        }
    }
    let all: Vec<Timestamp> = times.into_iter().skip(1).flatten().collect();
    assert!(
        all.windows(2).all(|pair| pair[0] < pair[1]),
        "strictly increasing across reads"
    );
}

#[test]
fn one_line_every_10_ms_keeps_its_spacing() {
    let reads: Vec<(i64, usize)> = (0..20).map(|n| (n * 10, 1)).collect();
    let times = spread_reads(&reads);
    for (n, read) in times.iter().enumerate() {
        assert_eq!(read, &vec![ms(i64::try_from(n).unwrap() * 10)]);
    }
}

#[test]
fn a_two_second_pause_does_not_stretch_the_estimate() {
    let mut reads: Vec<(i64, usize)> = (0..10).map(|n| (n * 50, 5)).collect();
    reads.push((450 + 2_000, 5));
    reads.push((450 + 2_050, 5));
    let times = spread_reads(&reads);
    let after_pause = &times[10];
    let step = after_pause[1].as_nanos() - after_pause[0].as_nanos();
    assert!(
        (step - 10_000_000).abs() <= 1_000,
        "step after the pause {step}"
    );
    let next = &times[11];
    let step = next[1].as_nanos() - next[0].as_nanos();
    assert!(
        (step - 10_000_000).abs() <= 1_000,
        "and the read after it {step}"
    );
}

#[test]
fn reads_that_arrive_faster_than_the_interval_stay_ordered_and_causal() {
    // An interval of 10 ms is learned, then reads of 5 lines every 5 ms.
    let mut reads: Vec<(i64, usize)> = (0..40).map(|n| (n * 50, 5)).collect();
    reads.extend((1..=6).map(|n| (1_950 + n * 5, 5)));
    let times = spread_reads(&reads);
    let mut previous = None;
    for (read, (arrival, _)) in times.iter().zip(&reads).skip(1) {
        for time in read {
            assert!(*time <= ms(*arrival), "{time:?} after its read {arrival}");
            assert!(
                previous.is_none_or(|p| p < *time),
                "{previous:?} then {time:?}"
            );
            previous = Some(*time);
        }
        assert_eq!(*read.last().unwrap(), ms(*arrival));
    }
}

/// The steps between consecutive times of the reads from `skip` on.
fn steps_from(times: &[Vec<Timestamp>], skip: usize) -> Vec<i64> {
    let all: Vec<Timestamp> = times.iter().skip(skip).flatten().copied().collect();
    all.windows(2)
        .map(|pair| pair[1].as_nanos() - pair[0].as_nanos())
        .collect()
}

#[test]
fn long_reads_are_learned_from_whatever_the_first_two_reads_said() {
    // 20 lines a read every 50 ms (2.5 ms a line); the first two reads
    // 30 ms apart gave a first estimate of 1.5 ms.
    let mut reads = vec![(0, 20), (30, 20)];
    reads.extend((0..40).map(|n| (80 + n * 50, 20)));
    let times = spread_reads(&reads);
    let steps = steps_from(&times, 3);
    assert!(
        steps.iter().all(|step| (step - 2_500_000).abs() <= 1_000),
        "{steps:?}"
    );
    let flat: Vec<Timestamp> = times.iter().skip(3).flatten().copied().collect();
    assert!(crate::channel::find_gaps(&flat).is_empty());
}

#[test]
fn reads_of_one_and_thirty_lines_at_a_steady_rate_give_one_interval() {
    // 1 kHz: 1 line, then 30 lines, alternately.
    let mut reads = Vec::new();
    let mut at = 0;
    for read in 0..40 {
        let lines = if read % 2 == 0 { 1 } else { 30 };
        at += i64::try_from(lines).unwrap();
        reads.push((at, lines));
    }
    let times = spread_reads(&reads);
    let steps = steps_from(&times, 10);
    assert!(
        steps.iter().all(|step| (step - 1_000_000).abs() <= 1_000),
        "{steps:?}"
    );
    let flat: Vec<Timestamp> = times.iter().skip(10).flatten().copied().collect();
    assert!(crate::channel::find_gaps(&flat).is_empty());
}

#[test]
fn a_lasting_slowdown_is_learned_after_a_few_pauses() {
    // 5 lines every 50 ms, then 5 lines every second.
    let mut reads: Vec<(i64, usize)> = (0..20).map(|n| (n * 50, 5)).collect();
    reads.extend((1..=8).map(|n| (950 + n * 1_000, 5)));
    let times = spread_reads(&reads);
    let slow_from = 20;
    // After SPREAD_RELEARN pauses (the slow reads 1 to 3) the third one
    // restarts the estimates, so from the fourth slow read the steps are
    // 200 ms.
    let steps = steps_from(
        &times,
        slow_from + usize::try_from(SPREAD_RELEARN).unwrap() + 1,
    );
    assert!(!steps.is_empty());
    assert!(
        steps.iter().all(|step| (step - 200_000_000).abs() <= 1_000),
        "{steps:?}"
    );
}

#[test]
fn one_pause_is_not_a_change_of_rate_but_three_in_a_row_are() {
    let mut spread = ArrivalSpread::default();
    let mut times = Vec::new();
    for n in 0..10 {
        spread.times(ms(n * 50), 5, &mut times);
    }
    let learned = spread.interval();
    spread.times(ms(2_450), 5, &mut times);
    assert_eq!(spread.interval(), learned, "one pause changes nothing");
    // A normal read ends the run of pauses: the next two are not three.
    spread.times(ms(2_500), 5, &mut times);
    spread.times(ms(4_500), 5, &mut times);
    spread.times(ms(6_500), 5, &mut times);
    assert_eq!((spread.interval(), spread.generation()), (learned, 0));
    spread.times(ms(8_500), 5, &mut times);
    assert_eq!(spread.generation(), 1, "the third in a row is a new rate");
    assert_eq!(spread.interval(), Some(400_000_000));
}

#[test]
fn a_read_with_no_line_gives_none_and_does_not_count() {
    let mut spread = ArrivalSpread::default();
    let mut times = Vec::new();
    spread.times(ms(5), 0, &mut times);
    assert!(times.is_empty());
    spread.times(ms(10), 1, &mut times);
    assert_eq!(times, [ms(10)]);
}

proptest! {
    /// Whatever the reads, times never decrease and none is after the
    /// arrival of its read; the last line has the arrival.
    #[test]
    fn spread_times_are_ordered_and_causal(
        reads in proptest::collection::vec((1_i64..2_000, 1_usize..30), 1..60),
    ) {
        let mut spread = ArrivalSpread::default();
        let mut arrival = 0;
        let mut previous: Option<Timestamp> = None;
        for (step, lines) in reads {
            arrival += step * 1_000_000;
            let mut times = Vec::new();
            spread.times(Timestamp::from_nanos(arrival), lines, &mut times);
            prop_assert_eq!(times.len(), lines);
            prop_assert_eq!(*times.last().unwrap(), Timestamp::from_nanos(arrival));
            for time in times {
                prop_assert!(time <= Timestamp::from_nanos(arrival));
                prop_assert!(previous.is_none_or(|p| p <= time));
                previous = Some(time);
            }
        }
    }
}
