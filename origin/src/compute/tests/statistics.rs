//! # Statistics: Tests
//!
//! The statistics of a number channel equal a scan of its samples by the
//! definition, over any range, on both sides of a chunk boundary, and after the
//! channel grew or lost its front.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/compute/tests/statistics.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | against the naive scan; means worked by hand; range ends, gaps and `NaN`s; what has no statistics |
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
use crate::column::CHUNK;
use crate::compute::{statistics, Moments, Statistics};
use crate::lod::BLOCK;
use crate::sums::clip;
use crate::{Channel, ChannelData, DataView, TimeRange, Timestamp};
use proptest::prelude::*;

/// Compares the standard deviations through their squares, to 1e-9 of the
/// mean of the squares: the time-weighted one subtracts two nearly equal
/// numbers, so its error is that of the squares, not its own size.
fn close_spread(a: Moments, b: Moments) -> bool {
    (a.std_dev * a.std_dev - b.std_dev * b.std_dev).abs() <= 1e-9 * a.rms * a.rms + 1e-12
}

fn same_moments(a: Moments, b: Moments) -> bool {
    close(a.mean, b.mean) && close(a.rms, b.rms) && close_spread(a, b)
}

/// The statistics by the definition, sample by sample and interval by
/// interval, with no index.
fn naive(channel: &Channel, range: &TimeRange) -> Option<Statistics> {
    let DataView::Float(values) = channel.data() else {
        return None;
    };
    let times = channel.times();
    let (from, to) = (*range.start(), *range.end());
    let inside: Vec<f64> = times
        .iter()
        .zip(values)
        .filter(|(time, value)| **time >= from && **time <= to && !value.is_nan())
        .map(|(_, value)| *value)
        .collect();
    if inside.is_empty() {
        return None;
    }
    let count = inside.len() as f64;
    let mean = inside.iter().sum::<f64>() / count;
    let m2: f64 = inside.iter().map(|value| (value - mean).powi(2)).sum();
    let variance = m2 / count;
    let (mut duration, mut area, mut area_squared) = (0.0, 0.0, 0.0);
    for index in 0..times.len().saturating_sub(1) {
        let (t0, t1) = (times[index], times[index + 1]);
        let gap = channel.gaps().iter().any(|gap| gap.0 == t0 && gap.1 == t1);
        let (cut_from, cut_to) = (t0.max(from), t1.min(to));
        if gap || cut_to <= cut_from {
            continue;
        }
        if let Some((d, a, q)) = clip(
            (t0, values[index]),
            (t1, values[index + 1]),
            (cut_from, cut_to),
        ) {
            duration += d;
            area += a;
            area_squared += q;
        }
    }
    let by_time = (duration > 0.0).then(|| {
        let mean = area / duration;
        let mean_square = area_squared / duration;
        Moments {
            mean,
            rms: mean_square.sqrt(),
            std_dev: (mean_square - mean * mean).max(0.0).sqrt(),
        }
    });
    Some(Statistics {
        samples: inside.len() as u64,
        min: inside.iter().copied().fold(f64::INFINITY, f64::min),
        max: inside.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        by_sample: Moments {
            mean,
            rms: (mean * mean + variance).sqrt(),
            std_dev: variance.sqrt(),
        },
        by_time,
    })
}

fn same(a: Option<Statistics>, b: Option<Statistics>) -> Result<(), String> {
    let (Some(a), Some(b)) = (a, b) else {
        return if a.is_none() && b.is_none() {
            Ok(())
        } else {
            Err(format!("{a:?} against {b:?}"))
        };
    };
    let by_time = match (a.by_time, b.by_time) {
        (Some(x), Some(y)) => same_moments(x, y),
        (None, None) => true,
        // A duration of a few nanoseconds is zero to one and not to the
        // other: they agree to what a float can tell apart.
        (Some(x), None) | (None, Some(x)) => x.rms.is_nan() || a.samples == 1,
    };
    if a.samples == b.samples
        && a.min == b.min
        && a.max == b.max
        && same_moments(a.by_sample, b.by_sample)
        && by_time
    {
        Ok(())
    } else {
        Err(format!("{a:?} against {b:?}"))
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// The answers equal a naive scan over any range of any channel.
    #[test]
    fn statistics_equal_a_naive_scan(samples in samples(), a in 0..=1000_u32, b in 0..=1000_u32) {
        let channel = channel_of(&samples);
        let range = range_of(&samples, a, b);
        if let Err(message) = same(statistics(&channel, &range), naive(&channel, &range)) {
            return Err(TestCaseError::fail(message));
        }
    }

    /// A channel grown in pieces, and one that lost its front, answer as
    /// one built whole from the samples that remain.
    #[test]
    fn statistics_after_extend_and_drop_front_equal_a_fresh_build(
        samples in samples(),
        cut in 0..=1000_u32,
        drop in 0..=8_usize,
        a in 0..=1000_u32,
        b in 0..=1000_u32,
    ) {
        let split = samples.len() * cut as usize / 1000;
        let mut grown = channel_of(&samples[..split]);
        let _ = (grown.numeric(), grown.gaps());
        for piece in samples[split..].chunks(97) {
            let times: Vec<Timestamp> = piece.iter().map(|&(time, _)| ms(time)).collect();
            let values = piece.iter().map(|&(_, value)| value).collect();
            grown.append(&times, ChannelData::Float(values)).unwrap();
        }
        grown.refresh_gaps();
        let dropped = grown.drop_front(drop * BLOCK);
        grown.refresh_gaps();
        let fresh = channel_of(&samples[dropped..]);
        let range = range_of(&samples, a, b);
        if let Err(message) = same(statistics(&grown, &range), statistics(&fresh, &range)) {
            return Err(TestCaseError::fail(message));
        }
    }
}

/// One sample a millisecond, from a small repeating shape, with a gap of
/// 40 ms and/or a `NaN` on either side of the boundary between the first
/// and the second chunk (between samples `CHUNK - 1` and `CHUNK`).
fn boundary_samples(len: usize, gap: bool, nan: bool) -> Vec<(i64, f64)> {
    let mut time = 0;
    (0..len)
        .map(|n| {
            if n > 0 {
                time += if gap && n == CHUNK { 40 } else { 1 };
            }
            let value = if nan && (n == CHUNK - 1 || n == CHUNK) {
                f64::NAN
            } else {
                f64::from(u32::try_from(n * 37 % 101).unwrap()) - 50.0
            };
            (time, value)
        })
        .collect()
}

/// The channel of `samples` built whole, and the channel of the same
/// samples built without the last one, its caches warmed, and the last
/// one appended alone.
fn two_ways(samples: &[(i64, f64)]) -> [Channel; 2] {
    let whole = channel_of(samples);
    let (last, before) = samples.split_last().unwrap();
    let mut grown = channel_of(before);
    let _ = (grown.numeric(), grown.gaps());
    grown
        .append(&[ms(last.0)], ChannelData::Float(vec![last.1]))
        .unwrap();
    [whole, grown]
}

/// The ranges of a run of `len` samples that matter at a chunk boundary:
/// all of it, the stretch around the boundary, starting in the first
/// chunk and ending in the second, and one inside a single chunk.
fn boundary_ranges(samples: &[(i64, f64)]) -> Vec<TimeRange> {
    let len = samples.len();
    let (first, last) = (samples[0].0, samples[len - 1].0);
    let span = |from: usize, to: usize| ms(samples[from].0)..=ms(samples[to.min(len - 1)].0);
    let mut ranges = vec![
        ms(first)..=ms(last),
        span(10, len.saturating_sub(10).max(11)),
    ];
    if len > CHUNK {
        ranges.push(span(CHUNK - BLOCK, CHUNK + BLOCK));
        ranges.push(span(CHUNK - 1, CHUNK));
        ranges.push(span(BLOCK + 3, CHUNK + BLOCK + 3));
        ranges.push(span(0, CHUNK));
        ranges.push(span(0, CHUNK - 1));
    }
    ranges.push(span(BLOCK, 4 * BLOCK + 5));
    ranges
}

#[test]
fn statistics_across_a_chunk_boundary_equal_a_naive_scan() {
    for (gap, nan) in [(false, false), (true, false), (false, true), (true, true)] {
        for len in [
            CHUNK - 1,
            CHUNK,
            CHUNK + 1,
            CHUNK + BLOCK + 1,
            2 * CHUNK,
            2 * CHUNK + 1,
        ] {
            let samples = boundary_samples(len, gap, nan);
            for (way, channel) in two_ways(&samples).iter().enumerate() {
                for range in boundary_ranges(&samples) {
                    if let Err(message) = same(statistics(channel, &range), naive(channel, &range))
                    {
                        panic!(
                            "{len} samples, gap {gap}, NaN {nan}, built {way}, range {range:?}: {message}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn gaps_near_and_far_apart_count_as_a_naive_scan_counts_them() {
    // Gaps beside each other, in one block, a few blocks on and chunks on: the
    // search for the next starts where the last one was.
    let before = [
        40, 41, 50, 63, 64, 65, 200, 1_000, 1_031, 9_000, 9_001, 30_000,
    ];
    let mut time = 0;
    let samples: Vec<(i64, f64)> = (0..40_000)
        .map(|n| {
            time += if before.contains(&n) { 50 } else { 1 };
            (time, f64::from(n % 97) - 40.0)
        })
        .collect();
    for channel in two_ways(&samples) {
        assert_eq!(channel.gaps().len(), before.len());
        for (low, high) in [(0, 39_999), (41, 9_000), (45, 1_020), (1_031, 29_999)] {
            let range = ms(samples[low].0)..=ms(samples[high].0);
            same(statistics(&channel, &range), naive(&channel, &range)).unwrap();
        }
    }
}

#[test]
fn a_full_chunk_closes_its_last_block_when_the_next_sample_arrives() {
    let samples = boundary_samples(CHUNK + 1, false, false);
    let mut channel = channel_of(&samples[..CHUNK]);
    let numeric = channel.numeric().unwrap();
    assert_eq!(
        numeric.sums().blocks(),
        CHUNK / BLOCK - 1,
        "the last block of a full chunk waits for the sample after it"
    );
    let _ = channel.gaps();
    channel
        .append(
            &[ms(samples[CHUNK].0)],
            ChannelData::Float(vec![samples[CHUNK].1]),
        )
        .unwrap();
    let numeric = channel.numeric().unwrap();
    assert_eq!(numeric.sums().blocks(), CHUNK / BLOCK, "now it is complete");
    assert_eq!(numeric.sums().held_blocks(), CHUNK / BLOCK);
    // Its sums hold the interval to the first sample of the next chunk.
    let last_block = numeric.sums().blocks_sums(CHUNK / BLOCK - 1..CHUNK / BLOCK);
    assert_eq!(last_block.count, BLOCK as u64);
    assert!((last_block.duration - BLOCK as f64 * 1e-3).abs() < 1e-12);
}

#[test]
fn evenly_spaced_samples_have_the_same_mean_by_time_and_by_sample() {
    // 1 002 samples 10 ms apart: the ends are the mean and what lies
    // between adds up to the mean, so the trapezoid rule, which weighs
    // the ends by a half, gives the arithmetic mean exactly.
    let values: Vec<f64> = (0..1_002)
        .map(|n| match n {
            0 | 1_001 => 50.0,
            n if n % 2 == 1 => 50.0 + f64::from(n % 17),
            n => 50.0 - f64::from((n - 1) % 17),
        })
        .collect();
    let channel = Channel::float(
        id(),
        values
            .iter()
            .enumerate()
            .map(|(n, &v)| (ms(n as i64 * 10), v)),
    );
    let found = statistics(&channel, &(ms(0)..=ms(10_010))).unwrap();
    assert!(close(found.by_sample.mean, 50.0), "{found:?}");
    assert!(close(found.by_time.unwrap().mean, 50.0), "{found:?}");
}

#[test]
fn on_any_even_sampling_the_two_means_differ_by_at_most_the_ends_over_the_count() {
    // The trapezoid rule weighs the two end samples by a half, so the
    // means differ by at most (|first| + |last| + 2 |mean|) / (2 (n - 1)).
    let channel = Channel::float(
        id(),
        (0..1_000).map(|n| (ms(n * 10), ((n * 37) % 101) as f64)),
    );
    let found = statistics(&channel, &(ms(0)..=ms(9_990))).unwrap();
    let bound = (0.0 + 36.0 + 2.0 * found.by_sample.mean.abs()) / (2.0 * 999.0);
    assert!(
        (found.by_time.unwrap().mean - found.by_sample.mean).abs() <= bound,
        "{found:?}"
    );
}

#[test]
fn uneven_samples_differ_and_the_time_mean_is_worked_out() {
    // 0 at 0 s, 10 at 1 s, 10 at 3 s: by sample (0 + 10 + 10) / 3; by time
    // the trapezoids (0 + 10) / 2 · 1 s and (10 + 10) / 2 · 2 s, 25 over 3 s.
    let channel = Channel::float(id(), [(ms(0), 0.0), (ms(1_000), 10.0), (ms(3_000), 10.0)]);
    let found = statistics(&channel, &(ms(0)..=ms(3_000))).unwrap();
    assert!(close(found.by_sample.mean, 20.0 / 3.0));
    assert!(close(found.by_time.unwrap().mean, 25.0 / 3.0));
}

#[test]
fn a_range_end_inside_an_interval_cuts_the_trapezoid_by_interpolation() {
    // A ramp from 0 to 10 over 10 s, cut at 2 s and 6 s: values 2 to 6,
    // the mean 4.
    // Samples inside the cut give it by-sample figures too.
    let channel = Channel::float(
        id(),
        [
            (ms(0), 0.0),
            (ms(3_000), 3.0),
            (ms(5_000), 5.0),
            (ms(10_000), 10.0),
        ],
    );
    let found = statistics(&channel, &(ms(2_000)..=ms(6_000))).unwrap();
    assert_eq!(found.samples, 2);
    assert!(close(found.by_time.unwrap().mean, 4.0), "{found:?}");
}

#[test]
fn a_gap_counts_no_time_and_a_range_end_inside_it_cuts_nothing() {
    // 1 at 0..3 ms, a 90 ms gap, then 3 from 93 ms.
    let channel = Channel::float(
        id(),
        [
            (ms(0), 1.0),
            (ms(1), 1.0),
            (ms(2), 1.0),
            (ms(3), 1.0),
            (ms(93), 3.0),
            (ms(94), 3.0),
            (ms(95), 3.0),
        ],
    );
    assert_eq!(channel.gaps().len(), 1);
    let found = statistics(&channel, &(ms(0)..=ms(95))).unwrap();
    // 3 ms at 1, then from 93 to 95 at 3, nothing for the gap.
    assert!(
        close(found.by_time.unwrap().mean, (3.0 + 6.0) / 5.0),
        "{found:?}"
    );
    // A range that starts inside the gap holds only the later part.
    let later = statistics(&channel, &(ms(50)..=ms(95))).unwrap();
    assert!(close(later.by_time.unwrap().mean, 3.0), "{later:?}");
}

#[test]
fn nan_breaks_the_trapezoid_on_both_sides_and_is_not_counted() {
    let channel = Channel::float(
        id(),
        [
            (ms(0), 2.0),
            (ms(1_000), f64::NAN),
            (ms(2_000), 4.0),
            (ms(3_000), 4.0),
        ],
    );
    let found = statistics(&channel, &(ms(0)..=ms(3_000))).unwrap();
    assert_eq!(found.samples, 3);
    // Only the last interval has area: 4 over 1 s.
    assert!(close(found.by_time.unwrap().mean, 4.0), "{found:?}");
    assert!(close(found.by_sample.mean, 10.0 / 3.0));
}

#[test]
fn one_sample_has_no_time_and_an_empty_range_no_statistics() {
    let channel = Channel::float(id(), [(ms(0), 5.0), (ms(10), 7.0)]);
    let one = statistics(&channel, &(ms(0)..=ms(0))).unwrap();
    assert_eq!(one.by_time, None);
    assert_eq!(one.by_sample.mean, 5.0);
    assert_eq!(statistics(&channel, &(ms(1)..=ms(9))), None);
    assert_eq!(statistics(&channel, &(ms(5)..=ms(2))), None);
    assert_eq!(
        statistics(&Channel::float(id(), []), &(ms(0)..=ms(9))),
        None
    );
}

#[test]
fn a_text_or_state_channel_has_no_number_statistics() {
    let state = Channel::state(id(), vec!["a".into()], [(ms(0), 0), (ms(1), 0)]).unwrap();
    assert_eq!(statistics(&state, &(ms(0)..=ms(1))), None);
}
