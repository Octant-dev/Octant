//! # Level of Detail: Tests
//!
//! Tests of what is drawn of a channel at a width in pixels, against scans of
//! its samples and against the same worked out another way.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/lod/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | points and breaks; runs and busy stretches; the indexes against linear scans; the cursor against the views, bit for bit |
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
#![allow(
    clippy::float_cmp,
    clippy::cast_lossless,
    reason = "test data is built by formatting, and compared exactly"
)]

use super::min_max::scan;
use super::reader::SNAP_BLOCKS;
use super::*;
use crate::column::CHUNK;
use crate::{Channel, ChannelId, TimeRange};
use proptest::prelude::*;
use std::time::Duration;

fn at(ms: u64) -> Timestamp {
    Timestamp::UNIX_EPOCH + Duration::from_millis(ms)
}

fn channel(values: &[f64]) -> Channel {
    Channel::float(
        ChannelId::parse("t/x").unwrap(),
        values.iter().enumerate().map(|(i, &v)| (at(i as u64), v)),
    )
}

/// A 1 ms channel over `0..100_000` ms with the stretches `holes` (start
/// inclusive, end exclusive, in ms) left out.
fn channel_with_holes(holes: &[(u64, u64)]) -> Channel {
    Channel::float(
        ChannelId::parse("t/x").unwrap(),
        (0..100_000_u64)
            .filter(|ms| !holes.iter().any(|(from, to)| (*from..*to).contains(ms)))
            .map(|ms| (at(ms), ms as f64)),
    )
}

#[test]
fn raw_samples_break_between_the_two_samples_of_a_gap() {
    let channel = Channel::float(
        ChannelId::parse("t/x").unwrap(),
        (0..10_u64).chain(100..110).map(|ms| (at(ms), ms as f64)),
    );
    let trace = visible_points(&channel, &(at(0)..=at(109)), 1_000);
    assert!(!trace.decimated);
    assert_eq!(
        trace.breaks,
        [10],
        "between the sample at 9 and the one at 100"
    );
    assert_eq!(trace.points[9].time, at(9));
    assert_eq!(trace.points[10].time, at(100));
    // A view of only one side has no break; the neighbour outside the
    // range is a point too, so a view that touches the gap has it.
    let left = visible_points(&channel, &(at(0)..=at(5)), 1_000);
    assert!(left.breaks.is_empty());
    let edge = visible_points(&channel, &(at(5)..=at(50)), 1_000);
    assert_eq!(
        edge.breaks.len(),
        1,
        "the line to the sample after the gap is cut"
    );
}

#[test]
fn a_channel_without_gaps_has_no_breaks() {
    let channel = channel_with_holes(&[]);
    for width in [100, 10_000, 1_000_000] {
        assert!(visible_points(&channel, &(at(0)..=at(99_999)), width)
            .breaks
            .is_empty());
    }
}

#[test]
fn decimated_columns_break_exactly_where_a_gap_is_a_column_wide() {
    // A 20 s gap and an 8 ms one (both over 5 x the 1 ms interval).
    let channel = channel_with_holes(&[(40_000, 60_000), (10_000, 10_007)]);
    assert_eq!(channel.gaps().len(), 2);
    for width in [100, 10_000] {
        let trace = visible_points(&channel, &(at(0)..=at(99_999)), width);
        assert!(trace.decimated, "{width}");
        // 1 s columns and 10 ms columns: only the 20 s gap is wide enough.
        assert_eq!(trace.breaks.len(), 1, "width {width}: {:?}", trace.breaks);
        let at_gap = trace.breaks[0];
        assert!(trace.points[at_gap - 1].time < at(40_000), "{width}");
        // The column of the first sample after the gap (its edge may be
        // snapped to a block, a few samples later).
        assert!(
            trace.points[at_gap].time >= at(60_000) && trace.points[at_gap].time < at(61_100),
            "{width}"
        );
    }
    // Raw samples are one per column or finer: both gaps are wide enough.
    let raw = visible_points(&channel, &(at(9_990)..=at(10_020)), 1_000);
    assert!(!raw.decimated);
    assert_eq!(raw.breaks.len(), 1);
    assert_eq!(raw.points[raw.breaks[0]].time, at(10_007));
}

#[test]
fn no_unbroken_segment_straddles_a_gap_a_column_wide_at_any_zoom() {
    let holes = [(10_000, 14_000), (40_000, 40_500), (70_000, 90_000)];
    let channel = channel_with_holes(&holes);
    assert_eq!(channel.gaps().len(), 3);
    let mut seen_a_break = false;
    for step in 0..20_u64 {
        // From the whole recording down to a 100 ms window at the end of
        // the second gap, and at several pixel widths.
        let span = 100_000_u64 >> step.min(10);
        let from = 40_400_u64.min(100_000 - span.min(100_000));
        let range = at(from)..=at(from + span.max(100) - 1);
        for width in [37, 500, 4_000] {
            let trace = visible_points(&channel, &range, width);
            let column =
                i128::from(range.end().as_nanos() - range.start().as_nanos()) / width as i128;
            seen_a_break |= !trace.breaks.is_empty();
            for (index, pair) in trace.points.windows(2).enumerate() {
                if trace.breaks.contains(&(index + 1)) {
                    continue;
                }
                for gap in channel.gaps() {
                    let wide = i128::from(gap.1.as_nanos() - gap.0.as_nanos()) >= column.max(1);
                    assert!(
                        !(wide && pair[0].time <= gap.0 && gap.1 <= pair[1].time),
                        "step {step} width {width}: segment {:?}..{:?} crosses the gap {gap:?}",
                        pair[0].time,
                        pair[1].time
                    );
                }
            }
        }
    }
    assert!(seen_a_break, "the zooms did reach the gaps");
}
#[test]
fn nan_is_ignored_and_all_nan_has_no_extremes() {
    let values = [f64::NAN, 3.0, f64::NAN, -1.0];
    let index = MinMaxIndex::build(&values);
    assert_eq!(index.range(&values, 0..4), Some((-1.0, 3.0)));
    assert_eq!(index.range(&values, 0..1), None);
    assert_eq!(
        index.range(&values, 2..99),
        Some((-1.0, -1.0)),
        "end is clamped"
    );
}

#[test]
fn small_ranges_return_raw_samples_with_neighbours() {
    let channel = channel(&[0.0, 1.0, 2.0, 3.0, 4.0]);
    let trace = visible_points(&channel, &(at(1)..=at(3)), 100);
    assert!(!trace.decimated);
    assert_eq!(trace.samples, 3);
    let times: Vec<_> = trace.points.iter().map(|p| p.time).collect();
    assert_eq!(times, [at(0), at(1), at(2), at(3), at(4)]);
}

#[test]
fn text_channels_have_no_trace() {
    let text = Channel::text(ChannelId::parse("t/x").unwrap(), [(at(0), "a".to_owned())]);
    assert_eq!(
        visible_points(&text, &(at(0)..=at(1)), 10),
        VisibleTrace::default()
    );
}

#[test]
fn decimated_columns_keep_every_extreme() {
    let values: Vec<f64> = (0..10_000).map(|i| ((i * 7919) % 1000) as f64).collect();
    let channel = channel(&values);
    let trace = visible_points(&channel, &(at(0)..=at(9_999)), 100);
    assert!(trace.decimated);
    let min = trace
        .points
        .iter()
        .map(|p| p.min)
        .fold(f64::INFINITY, f64::min);
    let max = trace
        .points
        .iter()
        .map(|p| p.max)
        .fold(f64::NEG_INFINITY, f64::max);
    assert_eq!((min, max), (0.0, 999.0));
}

/// Checks a decimated trace's interior against a linear scan of `values`:
/// the same extremes, strictly increasing times, at most `width` columns.
fn assert_decimation_matches_scan(
    trace: &VisibleTrace,
    inside: std::ops::Range<usize>,
    values: &[f64],
    width: usize,
) {
    let interior = &trace.points[usize::from(inside.start > 0)
        ..trace.points.len() - usize::from(inside.end < values.len())];
    let min = interior.iter().map(|p| p.min).fold(f64::INFINITY, f64::min);
    let max = interior
        .iter()
        .map(|p| p.max)
        .fold(f64::NEG_INFINITY, f64::max);
    assert_eq!((min, max), scan(&values[inside]));
    assert!(interior.len() <= width);
    assert!(interior.windows(2).all(|pair| pair[0].time < pair[1].time));
}

#[test]
fn a_range_wider_than_i64_nanoseconds_decimates() {
    let mut times = vec![Timestamp::MIN];
    times.extend((0..5_000).map(|i| Timestamp::from_nanos(i * 1_000)));
    times.push(Timestamp::MAX);
    let values: Vec<f64> = (0..times.len())
        .map(|i| ((i * 7919) % 1000) as f64)
        .collect();
    let channel = Channel::float(
        ChannelId::parse("t/x").unwrap(),
        times.iter().copied().zip(values.iter().copied()),
    );
    let range = Timestamp::MIN..=Timestamp::MAX;
    let trace = visible_points(&channel, &range, 100);
    assert!(trace.decimated);
    assert_eq!(trace.samples, values.len());
    assert_decimation_matches_scan(&trace, channel.range_in(&range), &values, 100);
}

#[test]
fn integer_and_boolean_channels_are_plotted_as_numbers() {
    let id = ChannelId::parse("t/x").unwrap();
    let flags = Channel::boolean(id.clone(), [(at(0), false), (at(1), true)]);
    let trace = visible_points(&flags, &(at(0)..=at(1)), 10);
    assert_eq!(trace.points[1].max, 1.0);
    let counts = Channel::integer(id, [(at(0), -4)]);
    assert_eq!(
        visible_points(&counts, &(at(0)..=at(1)), 10).points[0].min,
        -4.0
    );
}

/// A state channel with the `(time in ms, code)` samples, `codes` states.
fn states(samples: &[(u64, u32)], codes: u32) -> Channel {
    Channel::state(
        ChannelId::parse("t/s").unwrap(),
        (0..codes).map(|code| format!("S{code}")).collect(),
        samples.iter().map(|(ms, code)| (at(*ms), *code)),
    )
    .unwrap()
}

/// `runs_in` with the gaps cut out, the slow way.
fn naive(channel: &Channel, range: &TimeRange) -> Vec<(Timestamp, Timestamp, u32)> {
    let mut out = Vec::new();
    for run in channel.runs_in(range) {
        let mut from = run.from;
        for (start, end) in channel.gaps() {
            if *end > run.from && *start < run.to {
                if *start > from {
                    out.push((from, *start, run.code));
                }
                from = from.max(*end);
            }
        }
        if from < run.to {
            out.push((from, run.to, run.code));
        }
    }
    out
}

#[test]
fn without_a_crowded_column_the_runs_are_those_of_runs_in_minus_the_gaps() {
    // A change every 100 ms for 50 s, then a gap, then more.
    let mut samples: Vec<(u64, u32)> = (0..500).map(|n| (n * 100, (n % 3) as u32)).collect();
    samples.extend((600..700).map(|n| (n * 100, (n % 3) as u32)));
    let channel = states(&samples, 3);
    assert!(!channel.gaps().is_empty());
    // 1 000 columns over 70 s: 70 ms each, so one transition at most.
    let range = at(0)..=at(69_900);
    let visible = visible_runs(&channel, &range, 1_000);
    assert!(visible
        .pieces
        .iter()
        .all(|piece| matches!(piece, RunPiece::Run(_))));
    let got: Vec<_> = visible
        .pieces
        .iter()
        .map(|piece| match piece {
            RunPiece::Run(run) => (run.from, run.to, run.code),
            RunPiece::Dense { .. } => unreachable!(),
        })
        .collect();
    assert_eq!(got, naive(&channel, &range));
}

#[test]
fn a_million_transitions_make_a_bounded_number_of_pieces_quickly() {
    let samples: Vec<(u64, u32)> = (0..1_000_000).map(|n| (n, (n % 5) as u32)).collect();
    let channel = states(&samples, 5);
    let range = at(0)..=at(999_999);
    let visible = visible_runs(&channel, &range, 1_000);
    assert!(
        visible.pieces.len() <= 2 * 1_000 + 2,
        "{}",
        visible.pieces.len()
    );
    // Every column is crowded and holds all five states.
    assert!(visible.pieces.iter().all(|piece| matches!(
        piece,
        RunPiece::Dense { codes, .. } if codes == &[0, 1, 2, 3, 4]
    )));
    assert_eq!(visible.pieces.len(), 1, "equal neighbours merge");
}

#[test]
fn a_steady_state_after_the_crowded_columns_is_a_run_not_part_of_the_busy_stretch() {
    // A change every millisecond for 60 s, then `true` until 72 s.
    // (Sampled every millisecond throughout, so there is no gap.)
    let samples: Vec<(u64, u32)> = (0..=72_000)
        .map(|n| (n, if n < 60_000 { (n % 2) as u32 } else { 1 }))
        .collect();
    let channel = states(&samples, 2);
    let visible = visible_runs(&channel, &(at(0)..=at(120_000)), 1_000);
    let (last_dense, after) = {
        let index = visible
            .pieces
            .iter()
            .rposition(|piece| matches!(piece, RunPiece::Dense { .. }))
            .expect("a dense piece");
        (&visible.pieces[index], visible.pieces.get(index + 1))
    };
    // 1 000 columns over 120 s are 120 ms each.
    assert!(
        last_dense.to() <= at(60_240),
        "the busy stretch ends at its last crowded column: {last_dense:?}"
    );
    let Some(RunPiece::Run(run)) = after else {
        panic!("a run follows the busy stretch: {after:?}");
    };
    assert_eq!(run.code, 1);
    assert!(run.from <= at(60_240) && run.to == at(72_000), "{run:?}");
}

#[test]
fn codes_of_64_and_more_are_found_by_scanning() {
    let samples: Vec<(u64, u32)> = (0..300).map(|n| (n, (n % 70) as u32)).collect();
    let channel = states(&samples, 70);
    let visible = visible_runs(&channel, &(at(0)..=at(299)), 10);
    let codes: Vec<u32> = visible
        .pieces
        .iter()
        .filter_map(|piece| match piece {
            RunPiece::Dense { codes, .. } => Some(codes.clone()),
            RunPiece::Run(_) => None,
        })
        .flatten()
        .collect();
    assert!(codes.contains(&69) && codes.contains(&0), "{codes:?}");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Pieces are ordered and apart; with the gaps they cover the data in
    /// the range; every transition in it is a run boundary or inside a dense
    /// piece naming its code.
    #[test]
    fn visible_runs_are_ordered_cover_the_data_and_name_every_transition(
        steps in proptest::collection::vec((1_u64..400, 0_u32..6), 2..300),
        skips in proptest::collection::vec(0_usize..300, 0..3),
        from in 0_u64..20_000,
        span in 1_u64..40_000,
        width in 1_usize..200,
    ) {
        let mut time = 0;
        let mut samples = Vec::new();
        for (index, (step, code)) in steps.iter().enumerate() {
            time += if skips.contains(&index) { step * 400 } else { *step };
            samples.push((time, *code));
        }
        let channel = states(&samples, 6);
        let range = at(from)..=at(from + span);
        let visible = visible_runs(&channel, &range, width);
        for pair in visible.pieces.windows(2) {
            prop_assert!(pair[0].to() <= pair[1].from(), "overlap {pair:?}");
        }
        for piece in &visible.pieces {
            prop_assert!(piece.from() <= piece.to());
            for (start, end) in channel.gaps() {
                prop_assert!(piece.to() <= *start || piece.from() >= *end, "in a gap");
            }
        }
        // A busy stretch ends within a column of the last transition it covers.
        let column = (range.end().as_nanos() - range.start().as_nanos()) / i64::try_from(width).unwrap_or(1) + 1;
        for piece in &visible.pieces {
            if let RunPiece::Dense { from, to, .. } = piece {
                let last = channel
                    .transitions()
                    .iter()
                    .filter(|t| t.at >= *from && t.at <= *to)
                    .map(|t| t.at)
                    .max();
                if let Some(last) = last {
                    prop_assert!(
                        to.as_nanos() - last.as_nanos() <= column,
                        "dense piece runs on: {piece:?} past {last:?}"
                    );
                }
            }
        }
        // Every transition in the range is where a run starts, or named by a dense piece.
        for transition in channel.transitions() {
            if transition.at < *range.start() || transition.at > *range.end() {
                continue;
            }
            if channel.gaps().iter().any(|(s, e)| transition.at >= *s && transition.at < *e) {
                continue;
            }
            // A change at the very last sample holds for no time.
            if Some(&transition.at) == channel.times().last() {
                continue;
            }
            let covered = visible.pieces.iter().any(|piece| match piece {
                RunPiece::Run(run) => run.from == transition.at && run.code == transition.code,
                RunPiece::Dense { from, to, codes } => {
                    *from <= transition.at && transition.at <= *to && codes.contains(&transition.code)
                }
            });
            prop_assert!(covered, "transition {transition:?} not covered");
        }
    }
}

proptest! {
    /// The index agrees with a linear scan for every range.
    #[test]
    fn index_matches_a_linear_scan(
        values in proptest::collection::vec(-1.0e6_f64..1.0e6, 0..400),
        start in 0_usize..400,
        length in 0_usize..400,
    ) {
        let index = MinMaxIndex::build(&values);
        let end = (start + length).min(values.len());
        let start = start.min(end);
        let expected = (start < end).then(|| scan(&values[start..end]));
        prop_assert_eq!(index.range(&values, start..end), expected);
    }

    /// Decimated columns cover every sample in the range exactly once: the
    /// overall extremes of the columns equal those of the range.
    #[test]
    fn decimation_preserves_range_extremes(
        values in proptest::collection::vec(-1.0e3_f64..1.0e3, 1..2_000),
        width in 1_usize..64,
        from in 0_u64..2_000,
        length in 0_u64..2_000,
    ) {
        let channel = channel(&values);
        let range = at(from)..=at(from + length);
        let inside = channel.range_in(&range);
        let trace = visible_points(&channel, &range, width);
        prop_assume!(trace.decimated);
        let interior = &trace.points[usize::from(inside.start > 0)
            ..trace.points.len() - usize::from(inside.end < values.len())];
        let min = interior.iter().map(|p| p.min).fold(f64::INFINITY, f64::min);
        let max = interior.iter().map(|p| p.max).fold(f64::NEG_INFINITY, f64::max);
        prop_assert_eq!((min, max), scan(&values[inside]));
        prop_assert!(interior.len() <= width);
        prop_assert!(interior.windows(2).all(|pair| pair[0].time < pair[1].time));
    }

    /// Any ordered `i64` range over any sorted times neither panics nor
    /// loses an extreme.
    #[test]
    fn decimation_survives_the_full_time_range(
        mut times in proptest::collection::vec(any::<i64>(), 1..2_000),
        all_values in proptest::collection::vec(-1.0e3_f64..1.0e3, 2_000),
        width in 1_usize..64,
        a in any::<i64>(),
        b in any::<i64>(),
    ) {
        times.sort_unstable();
        times.dedup();
        let values = &all_values[..times.len()];
        let channel = Channel::float(
            ChannelId::parse("t/x").unwrap(),
            times
                .iter()
                .map(|&t| Timestamp::from_nanos(t))
                .zip(values.iter().copied()),
        );
        let range = Timestamp::from_nanos(a.min(b))..=Timestamp::from_nanos(a.max(b));
        let inside = channel.range_in(&range);
        let trace = visible_points(&channel, &range, width);
        prop_assume!(trace.decimated);
        assert_decimation_matches_scan(&trace, inside, values, width);
    }
}

/// `visible_points` as it was written before the chunk cursor: every
/// column read through the views, whatever chunk it is in. The reference
/// the cursor's points are compared with, bit for bit.
fn visible_points_by_views(
    channel: &Channel,
    range: &TimeRange,
    pixel_width: usize,
) -> VisibleTrace {
    let Some(numeric) = channel.numeric() else {
        return VisibleTrace::default();
    };
    let values = numeric.values(channel);
    let times = channel.times();
    let inside = channel.range_in(range);
    let samples = inside.len();
    let columns = pixel_width.max(1);
    let (start, end) = (range.start().as_nanos(), range.end().as_nanos());
    if samples <= 2 * columns {
        let first = inside.start.saturating_sub(1);
        let last = (inside.end + 1).min(times.len());
        let points: Vec<TracePoint> = (first..last)
            .map(|index| TracePoint::sample(times[index], values[index]))
            .collect();
        let breaks = trace_breaks(channel, &points, start, end, columns);
        return VisibleTrace {
            points,
            decimated: false,
            samples,
            breaks,
        };
    }
    let mut points = Vec::with_capacity(columns + 2);
    if inside.start > 0 {
        let before = inside.start - 1;
        points.push(TracePoint::sample(times[before], values[before]));
    }
    let snap = samples / columns >= SNAP_BLOCKS * BLOCK;
    let mut lower = inside.start;
    for column in 0..columns {
        let boundary = column_boundary(start, end, column, columns);
        let upper = if column + 1 == columns {
            inside.end
        } else if snap {
            let block = numeric.block_gallop(lower.div_ceil(BLOCK), boundary);
            (block * BLOCK).clamp(lower, inside.end)
        } else {
            gallop_over(times.range(lower..inside.end), boundary) + lower
        };
        if upper > lower {
            if let Some((min, max)) = numeric.index().range(values, lower..upper) {
                points.push(TracePoint {
                    time: times[lower],
                    first: values[lower],
                    last: values[upper - 1],
                    min,
                    max,
                });
            }
        }
        lower = upper;
    }
    if inside.end < times.len() {
        points.push(TracePoint::sample(times[inside.end], values[inside.end]));
    }
    let breaks = trace_breaks(channel, &points, start, end, columns);
    VisibleTrace {
        points,
        decimated: true,
        samples,
        breaks,
    }
}

/// A trace as bits, so that `NaN`s and the sign of a zero count.
fn trace_bits(trace: &VisibleTrace) -> Vec<u64> {
    let mut bits = vec![u64::from(trace.decimated), trace.samples as u64];
    bits.extend(trace.breaks.iter().map(|&at| at as u64));
    for point in &trace.points {
        bits.extend([
            u64::from_ne_bytes(point.time.as_nanos().to_ne_bytes()),
            point.first.to_bits(),
            point.last.to_bits(),
            point.min.to_bits(),
            point.max.to_bits(),
        ]);
    }
    bits
}

/// A value of a test channel: numbers of both signs, zeros of both signs,
/// and `NaN`.
fn test_value(code: u8, number: f64) -> f64 {
    match code {
        0 => f64::NAN,
        1 => 0.0,
        2 => -0.0,
        _ => number,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// The points of a chunked channel, with its head dropped, read in
    /// several batches, with `NaN`s, gaps, equal times and zeros of both
    /// signs, equal bit for bit those read through the views, at widths
    /// that put columns inside a chunk, across one and over several.
    #[test]
    fn visible_points_equal_the_views_bit_for_bit(
        length in prop_oneof![
            Just(CHUNK - 1), Just(CHUNK), Just(CHUNK + 1), Just(2 * CHUNK - 1),
            Just(2 * CHUNK), Just(2 * CHUNK + 1), Just(3 * CHUNK + 17), 100_usize..30_000,
        ],
        steps in proptest::collection::vec(
            prop_oneof![5 => Just(1_i64), 1 => Just(0_i64), 1 => 2_i64..40, 1 => Just(5_000_i64)],
            64,
        ),
        codes in proptest::collection::vec((0_u8..12, -1.0e3_f64..1.0e3), 64),
        dropped in 0_usize..1_000,
        split in 0_usize..30_000,
        prebuilt in any::<bool>(),
        width in prop_oneof![1_usize..4, Just(7), Just(50), Just(1_000), Just(5_000), 1_usize..9_000],
        from in 0_i64..=1_000,
        to in 0_i64..=1_000,
    ) {
        let mut time = 0_i64;
        let samples: Vec<(Timestamp, f64)> = (0..length)
            .map(|n| {
                time += steps[n % steps.len()];
                let (code, number) = codes[(n * 7 + n / 64) % codes.len()];
                (Timestamp::from_nanos(time), test_value(code, number))
            })
            .collect();
        let split = split.min(length);
        let mut channel = Channel::float(
            ChannelId::parse("t/x").unwrap(),
            samples[..split].iter().copied(),
        );
        if prebuilt {
            let _ = channel.numeric();
        }
        let (times, values): (Vec<_>, Vec<_>) = samples[split..].iter().copied().unzip();
        prop_assume!(times.first().is_none_or(|first| {
            samples[..split].last().is_none_or(|last| last.0 <= *first)
        }));
        channel.append(&times, crate::ChannelData::Float(values)).unwrap();
        let _ = channel.numeric();
        channel.drop_front(dropped.min(length) / BLOCK * BLOCK);
        let first = channel.times().first().map_or(0, |t| t.as_nanos());
        let last = channel.times().last().map_or(0, |t| t.as_nanos());
        let span = last - first;
        let (a, b) = (from.min(to), from.max(to));
        let range = Timestamp::from_nanos(first + span / 1_000 * a)
            ..=Timestamp::from_nanos(first + span / 1_000 * b);
        for range in [range, Timestamp::from_nanos(first)..=Timestamp::from_nanos(last)] {
            prop_assert_eq!(
                trace_bits(&visible_points(&channel, &range, width)),
                trace_bits(&visible_points_by_views(&channel, &range, width)),
            );
        }
    }
}
