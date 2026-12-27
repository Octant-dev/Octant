//! # Pairs: Tests
//!
//! The pairs of two channels, and their difference, equal an interpolation by
//! the definition.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/compute/tests/pairs.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | the difference against the definition; equal and shifted channels; the pairs of a range and in parts; both worked by hand |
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

use super::{channel_of, close, id, ms, range_of, samples};
use crate::compute::{difference, PairCursor};
use crate::{Channel, DataView, TimeRange, Timestamp};
use proptest::prelude::*;

/// The pairs of two channels, as three columns.
#[derive(Default)]
struct Pairs {
    /// The index of each pair's sample in `x`.
    index: Vec<usize>,
    /// The values of `x`.
    x: Vec<f64>,
    /// The values of `y`.
    y: Vec<f64>,
}

impl Pairs {
    /// Takes in one pair.
    fn push(&mut self, index: usize, x: f64, y: f64) {
        self.index.push(index);
        self.x.push(x);
        self.y.push(y);
    }
}

/// The pairs of `x` and `y` over `range`, walked at once.
fn pair(x: &Channel, y: &Channel, y_offset_ns: i64, range: &TimeRange) -> Pairs {
    let mut pairs = Pairs::default();
    let mut cursor = PairCursor::new(x, y, y_offset_ns, range);
    let visit = |index, x, y| pairs.push(index, x, y);
    assert!(cursor.run((x, y), usize::MAX, visit), "walked to the end");
    pairs
}

/// The values of `a − b` by the definition: for each sample of `a`, the
/// first sample of `b` at the wanted time, else the line between its
/// neighbours, with nothing outside `b`, across its gaps or where a
/// number is missing.
fn naive_difference(a: &Channel, b: &Channel, offset_ms: i64) -> Vec<f64> {
    let (DataView::Float(av), DataView::Float(bv)) = (a.data(), b.data()) else {
        panic!("float channels");
    };
    let bt = b.times();
    a.times()
        .iter()
        .zip(av)
        .map(|(time, a_value)| {
            let wanted = time.as_nanos() - offset_ms * 1_000_000;
            if let Some(at) = bt.iter().position(|t| t.as_nanos() == wanted) {
                return a_value - bv[at];
            }
            let before = bt.iter().rposition(|t| t.as_nanos() < wanted);
            let after = bt.iter().position(|t| t.as_nanos() > wanted);
            let (Some(before), Some(after)) = (before, after) else {
                return f64::NAN;
            };
            if b.gaps()
                .iter()
                .any(|gap| gap.0 == bt[before] && gap.1 == bt[after])
            {
                return f64::NAN;
            }
            let share = (wanted - bt[before].as_nanos()) as f64
                / (bt[after].as_nanos() - bt[before].as_nanos()) as f64;
            a_value - (bv[before] + (bv[after] - bv[before]) * share)
        })
        .collect()
}

/// `samples` with the first of each time only: two samples at one time
/// are two answers for one question.
fn distinct(mut samples: Vec<(i64, f64)>) -> Vec<(i64, f64)> {
    samples.dedup_by_key(|sample| sample.0);
    samples
}

fn values_of(channel: &Channel) -> Vec<f64> {
    match channel.data() {
        DataView::Float(values) => values.to_vec(),
        _ => panic!("a float channel"),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// The difference equals the definition for random channels, offsets,
    /// gaps and `NaN`s.
    #[test]
    fn the_difference_equals_a_naive_interpolation(
        a in samples(),
        b in samples(),
        offset in -300..=300_i64,
    ) {
        let (a, b) = (channel_of(&a), channel_of(&b));
        let found = values_of(&difference(&a, &b, offset * 1_000_000));
        let wanted = naive_difference(&a, &b, offset);
        prop_assert_eq!(found.len(), wanted.len());
        for (index, (found, wanted)) in found.iter().zip(&wanted).enumerate() {
            let agree = (found.is_nan() && wanted.is_nan()) || close(*found, *wanted);
            prop_assert!(agree, "at {}: {} against {}", index, found, wanted);
        }
    }

    /// Identical channels at offset 0 differ by exactly 0.0 wherever a
    /// number is.
    #[test]
    fn identical_channels_differ_by_exactly_zero(a in samples()) {
        let channel = channel_of(&distinct(a));
        let found = values_of(&difference(&channel, &channel, 0));
        for (found, own) in found.iter().zip(values_of(&channel)) {
            if own.is_nan() {
                prop_assert!(found.is_nan());
            } else {
                prop_assert_eq!(found.to_bits(), 0.0_f64.to_bits());
            }
        }
    }

    /// A channel shifted by `d` and read at offset `-d` differs from the
    /// original by exactly 0.0 wherever the times line up.
    #[test]
    fn a_shifted_copy_read_at_the_opposite_offset_differs_by_exactly_zero(
        a in samples(),
        shift in -500..=500_i64,
    ) {
        let a = distinct(a);
        let original = channel_of(&a);
        let moved: Vec<(i64, f64)> = a.iter().map(|&(time, value)| (time + shift, value)).collect();
        let copy = channel_of(&moved);
        let found = values_of(&difference(&original, &copy, -shift * 1_000_000));
        for (found, own) in found.iter().zip(values_of(&original)) {
            if !own.is_nan() {
                prop_assert_eq!(found.to_bits(), 0.0_f64.to_bits());
            }
        }
    }

    /// There is no value where `b` has no samples on both sides, nor
    /// across one of its gaps.
    #[test]
    fn there_is_no_value_outside_the_span_of_b_or_across_its_gaps(
        a in samples(),
        b in samples(),
        offset in -300..=300_i64,
    ) {
        let (a, b) = (channel_of(&a), channel_of(&b));
        let found = values_of(&difference(&a, &b, offset * 1_000_000));
        let (Some(first), Some(last)) = (b.times().first(), b.times().last()) else {
            prop_assert!(found.iter().all(|value| value.is_nan()));
            return Ok(());
        };
        for (time, value) in a.times().iter().zip(&found) {
            let wanted = time.as_nanos() - offset * 1_000_000;
            if wanted < first.as_nanos() || wanted > last.as_nanos() {
                prop_assert!(value.is_nan(), "outside b at {}", wanted);
            }
            let inside_a_gap = b
                .gaps()
                .iter()
                .any(|gap| wanted > gap.0.as_nanos() && wanted < gap.1.as_nanos());
            if inside_a_gap {
                prop_assert!(value.is_nan(), "inside a gap of b at {}", wanted);
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// The pairs are exactly what the difference used: the same samples of
    /// `a`, and `a − b` of each pair is the difference's value; where the
    /// difference holds `NaN` there is no pair.
    #[test]
    fn the_pairs_are_the_ones_the_difference_used(
        a in samples(),
        b in samples(),
        offset in -300..=300_i64,
    ) {
        let (a, b) = (channel_of(&a), channel_of(&b));
        let offset = offset * 1_000_000;
        let all = Timestamp::MIN..=Timestamp::MAX;
        let pairs = pair(&a, &b, offset, &all);
        let difference = values_of(&difference(&a, &b, offset));
        let mut seen = vec![false; difference.len()];
        for ((index, x), y) in pairs.index.iter().zip(&pairs.x).zip(&pairs.y) {
            prop_assert!(!y.is_nan() && !x.is_nan());
            prop_assert_eq!((x - y).to_bits(), difference[*index].to_bits());
            prop_assert_eq!(*x, values_of(&a)[*index]);
            seen[*index] = true;
        }
        for (index, value) in difference.iter().enumerate() {
            prop_assert!(seen[index] || value.is_nan(), "a value with no pair at {}", index);
        }
        prop_assert!(pairs.index.windows(2).all(|w| w[0] < w[1]), "in order");
    }

    /// A range keeps the pairs at the times of `x` inside it, and no
    /// others: the pairs of the range are those of all time that lie in it.
    #[test]
    fn a_range_keeps_only_the_pairs_at_x_times_inside_it(
        a in samples(),
        b in samples(),
        offset in -300..=300_i64,
        from in 0..=1000_u32,
        to in 0..=1000_u32,
    ) {
        let range = range_of(&a, from, to);
        let (a, b) = (channel_of(&a), channel_of(&b));
        let offset = offset * 1_000_000;
        let all = pair(&a, &b, offset, &(Timestamp::MIN..=Timestamp::MAX));
        let some = pair(&a, &b, offset, &range);
        let wanted: Vec<usize> = all
            .index
            .iter()
            .copied()
            .filter(|index| range.contains(&a.times()[*index]))
            .collect();
        prop_assert_eq!(&some.index, &wanted);
        for (kept, index) in some.index.iter().enumerate() {
            let at = all.index.iter().position(|other| other == index).unwrap();
            prop_assert_eq!(some.x[kept].to_bits(), all.x[at].to_bits());
            prop_assert_eq!(some.y[kept].to_bits(), all.y[at].to_bits());
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Walking the pairs in parts of any size gives the pairs of one walk.
    #[test]
    fn pairs_walked_in_parts_are_the_pairs_walked_at_once(
        a in samples(),
        b in samples(),
        offset in -300..=300_i64,
        part in 1..400_usize,
        from in 0..=1000_u32,
        to in 0..=1000_u32,
    ) {
        let range = range_of(&a, from, to);
        let (a, b) = (channel_of(&a), channel_of(&b));
        let offset = offset * 1_000_000;
        let whole = pair(&a, &b, offset, &range);
        let mut parts = Pairs::default();
        let mut cursor = PairCursor::new(&a, &b, offset, &range);
        loop {
            let before = cursor.remaining();
            let done = cursor.run((&a, &b), part, |index, x, y| {
                parts.index.push(index);
                parts.x.push(x);
                parts.y.push(y);
            });
            prop_assert!(done || cursor.remaining() < before, "it moves on");
            if done {
                break;
            }
        }
        prop_assert_eq!(parts.index, whole.index);
        prop_assert_eq!(parts.x.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), whole.x.iter().map(|v| v.to_bits()).collect::<Vec<_>>());
        prop_assert_eq!(parts.y.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), whole.y.iter().map(|v| v.to_bits()).collect::<Vec<_>>());
    }
}

#[test]
fn pairs_are_worked_by_hand_and_a_channel_that_is_not_a_number_makes_none() {
    let x = Channel::float(
        id(),
        [
            (ms(0), 1.0),
            (ms(10), 2.0),
            (ms(20), f64::NAN),
            (ms(30), 4.0),
        ],
    );
    let y = Channel::integer(id(), [(ms(0), 10), (ms(20), 30), (ms(40), 50)]);
    let found = pair(&x, &y, 0, &(ms(0)..=ms(30)));
    // At 10 y is read between 10 and 30; the NaN of x makes none at 20; at
    // 30 it is read between 30 and 50.
    assert_eq!(found.index, [0, 1, 3]);
    assert_eq!(found.x, [1.0, 2.0, 4.0]);
    assert_eq!(found.y, [10.0, 20.0, 40.0]);
    // Shown 10 ms later, y at 10 is the one recorded at 0.
    assert_eq!(pair(&x, &y, 10_000_000, &(ms(10)..=ms(10))).y, [10.0]);
    // Only the range.
    assert_eq!(pair(&x, &y, 0, &(ms(5)..=ms(15))).index, [1]);
    let flags = Channel::boolean(id(), [(ms(0), true), (ms(10), false)]);
    assert!(pair(&x, &flags, 0, &(ms(0)..=ms(30))).index.is_empty());
    assert!(pair(&flags, &y, 0, &(ms(0)..=ms(30))).index.is_empty());
}

#[test]
fn a_difference_is_worked_by_hand() {
    let a = Channel::float(id(), [(ms(0), 1.0), (ms(10), 2.0), (ms(20), 3.0)]).with_unit("bar");
    let b = Channel::float(id(), [(ms(0), 0.0), (ms(20), 10.0)]);
    let same = difference(&a, &b, 0);
    assert_eq!(values_of(&same), [1.0, -3.0, -7.0]);
    assert_eq!(same.times(), a.times(), "the times of a, exactly");
    assert_eq!(same.unit(), Some("bar"));
    assert_eq!(same.id(), a.id());
    // B shown 5 ms later: at 0 ms it has not begun; at 10 ms it reads its
    // own 5 ms, 5.0 / 2 = 2.5, and at 20 ms its own 15 ms, 7.5.
    let later = difference(&a, &b, 5_000_000);
    let found = values_of(&later);
    assert!(found[0].is_nan());
    assert_eq!(found[1..], [-0.5, -4.5]);
    // B shown 5 ms earlier: its own 25 ms is past its end.
    let earlier = values_of(&difference(&a, &b, -5_000_000));
    assert_eq!(earlier[..2], [1.0 - 2.5, 2.0 - 7.5]);
    assert!(earlier[2].is_nan());
}

#[test]
fn a_gap_of_b_a_nan_and_a_channel_that_is_not_a_number_leave_no_value() {
    let a = Channel::float(id(), (0..60).map(|n| (ms(n * 10), 1.0)));
    // B has samples every 10 ms, a hole from 100 to 400 ms, and a NaN.
    let b = Channel::float(
        id(),
        (0..60)
            .filter(|n| !(11..40).contains(n))
            .map(|n| (ms(n * 10), if n == 3 { f64::NAN } else { 0.5 })),
    );
    let found = values_of(&difference(&a, &b, 0));
    assert_eq!(found[10], 0.5, "a sample of b at the time");
    assert!(found[11..40].iter().all(|v| v.is_nan()), "in the gap");
    assert!(found[3].is_nan(), "b is NaN");
    assert_eq!(found[40], 0.5);
    let flags = Channel::boolean(id(), [(ms(0), true), (ms(10), false)]);
    assert!(values_of(&difference(&a, &flags, 0))
        .iter()
        .all(|v| v.is_nan()));
    assert!(
        values_of(&difference(&flags, &a, 0)).is_empty()
            || values_of(&difference(&flags, &a, 0))
                .iter()
                .all(|v| v.is_nan())
    );
}

#[test]
fn integer_channels_are_numbers_too() {
    let a = Channel::integer(id(), [(ms(0), 5), (ms(10), 7)]);
    let b = Channel::integer(id(), [(ms(0), 2), (ms(20), 6)]);
    assert_eq!(values_of(&difference(&a, &b, 0)), [3.0, 7.0 - 4.0]);
}
