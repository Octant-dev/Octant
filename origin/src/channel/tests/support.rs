//! # Channel Tests: Support
//!
//! The channels that the tests of a growing and a trimmed channel start from,
//! and the check that one answers as another.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/channel/tests/support.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `at`, `id`, `labels` | fn | a time in seconds; the id and the state names of every channel here |
//! | `data_of`, `channel_of`, `append` | fn | a value column, a channel and a batch from bytes, of any of four kinds |
//! | `warm`, `grow` | fn | builds every cache; a channel grown batch by batch with its caches built |
//! | `samples`, `batch`, `boundary_run`, `long_samples` | fn | samples: any, seeded, across a chunk boundary, and long |
//! | `assert_same`, `assert_same_statistics`, `assert_snapped_same` | fn | two channels answer every query alike |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`]; [`crate::lod`], [`crate::compute`]; `proptest` |
//! | Used by | the tests of [`crate::channel`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::channel::{Channel, ChannelData, ChannelError};
use crate::column::CHUNK;
use crate::compute::{boolean_statistics, state_statistics, statistics, Moments};
use crate::lod::{visible_points, visible_runs};
use crate::{ChannelId, Timestamp};
use proptest::prelude::*;
use proptest::test_runner::TestCaseError;
use std::sync::Arc;
use std::time::Duration;

pub(super) fn at(seconds: u64) -> Timestamp {
    Timestamp::UNIX_EPOCH + Duration::from_secs(seconds)
}

pub(super) fn id() -> ChannelId {
    ChannelId::parse("test/live").unwrap()
}

pub(super) fn labels() -> Arc<[String]> {
    ["A", "B", "C"].map(str::to_owned).to_vec().into()
}

/// The value column of kind `kind` (0 float, 1 integer, 2 boolean, else
/// state) from raw bytes.
pub(super) fn data_of(kind: u8, values: &[u8]) -> ChannelData {
    match kind {
        0 => ChannelData::Float(values.iter().map(|&v| f64::from(v) * 0.5 - 20.0).collect()),
        1 => ChannelData::Integer(values.iter().map(|&v| i64::from(v) - 100).collect()),
        2 => ChannelData::Boolean(values.iter().map(|&v| v % 2 == 0).collect()),
        _ => ChannelData::State {
            codes: values.iter().map(|&v| u32::from(v % 3)).collect(),
            labels: labels(),
        },
    }
}

/// A channel of kind `kind` over `samples` (seconds, byte).
pub(super) fn channel_of(kind: u8, samples: &[(u64, u8)]) -> Channel {
    let times = samples.iter().map(|&(t, _)| at(t)).collect();
    let bytes: Vec<u8> = samples.iter().map(|&(_, v)| v).collect();
    Channel::new(id(), times, data_of(kind, &bytes)).unwrap()
}

/// Appends `samples` to `channel` as one batch.
pub(super) fn append(
    channel: &mut Channel,
    kind: u8,
    samples: &[(u64, u8)],
) -> Result<(), ChannelError> {
    let times: Vec<Timestamp> = samples.iter().map(|&(t, _)| at(t)).collect();
    let bytes: Vec<u8> = samples.iter().map(|&(_, v)| v).collect();
    channel.append(&times, data_of(kind, &bytes))
}

/// Builds every cache of `channel`.
pub(super) fn warm(channel: &Channel) {
    let _ = (
        channel.numeric(),
        channel.gaps(),
        channel.transitions(),
        channel.code_index(),
    );
}

/// Appends `samples` in batches of the given sizes (cycled), with the
/// caches built before each append.
pub(super) fn grow(kind: u8, samples: &[(u64, u8)], sizes: &[usize]) -> Channel {
    let mut grown = channel_of(kind, &[]);
    let mut rest = samples;
    let mut sizes = sizes.iter().copied().cycle();
    while !rest.is_empty() {
        let take = sizes.next().unwrap_or(1).min(rest.len());
        warm(&grown);
        append(&mut grown, kind, &rest[..take]).unwrap();
        rest = &rest[take..];
    }
    grown
}

/// Ascending samples: a step of 0 (equal times), 1, 2 or 40 seconds.
pub(super) fn samples() -> impl Strategy<Value = Vec<(u64, u8)>> {
    proptest::collection::vec(
        (
            prop_oneof![2 => Just(0_u64), 6 => Just(1_u64), 2 => Just(2_u64), 1 => Just(40_u64)],
            any::<u8>(),
        ),
        0..400,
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

/// `count` samples after `*time`, from `seed`, with steps of 0, 1, 2 or
/// 40 seconds as [`samples`] has them, advancing `*time` to the last.
pub(super) fn batch(seed: u64, count: usize, time: &mut u64) -> Vec<(u64, u8)> {
    let mut state = seed | 1;
    (0..count)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            *time += match (state >> 33) % 11 {
                0..=1 => 0,
                2..=7 => 1,
                8..=9 => 2,
                _ => 40,
            };
            (*time, (state >> 56) as u8)
        })
        .collect()
}

/// Steady one-second samples of `len`, with a gap of 40 s across the
/// boundary between the first and the second chunk when `gap`.
pub(super) fn boundary_run(len: usize, gap: bool) -> Vec<(u64, u8)> {
    let mut time = 0;
    (0..len)
        .map(|n| {
            time += if gap && n == CHUNK { 40 } else { 1 };
            (time, u8::try_from(n * 37 % 251).unwrap())
        })
        .collect()
}

/// A float column of `len` pseudo-random values from `seed`, at one
/// second a sample.
pub(super) fn long_samples(len: usize, seed: u64) -> Vec<(u64, u8)> {
    let mut state = seed | 1;
    (0..len)
        .map(|n| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (n as u64, (state >> 56) as u8)
        })
        .collect()
}

/// Returns the time at a share, in permille, of the span of `channel`, or
/// `None` when it has no samples.
fn permilles(channel: &Channel) -> Option<impl Fn(usize) -> Timestamp> {
    let span = channel.time_span()?;
    let (first, last) = (span.start().as_nanos(), span.end().as_nanos());
    Some(move |share: usize| {
        Timestamp::from_nanos(first + (last - first) / 1000 * i64::try_from(share).unwrap())
    })
}

/// Checks that `grown`, once its gaps are exact, answers every query as
/// `built` does. `probes` are `(from, to, pixels)`, the times in
/// permille of the channel's span.
pub(super) fn assert_same(
    grown: &mut Channel,
    built: &Channel,
    probes: &[(usize, usize, usize)],
) -> Result<(), TestCaseError> {
    grown.refresh_gaps();
    prop_assert_eq!(&*grown, built);
    prop_assert_eq!(grown.transitions(), built.transitions());
    prop_assert_eq!(grown.gaps(), built.gaps());
    let Some(permille) = permilles(built) else {
        return Ok(());
    };
    for &(a, b, pixels) in probes {
        let (a, b) = (a.min(b), a.max(b));
        let range = permille(a)..=permille(b);
        prop_assert_eq!(grown.runs_in(&range), built.runs_in(&range));
        prop_assert_eq!(
            visible_points(grown, &range, pixels),
            visible_points(built, &range, pixels)
        );
        prop_assert_eq!(
            visible_runs(grown, &range, pixels),
            visible_runs(built, &range, pixels)
        );
        prop_assert_eq!(
            grown.value_at_or_before(permille(a)),
            built.value_at_or_before(permille(a))
        );
        if let (Some(left), Some(right)) = (grown.numeric(), built.numeric()) {
            let len = built.len();
            let (from, to) = (len * a / 1000, len * b / 1000);
            prop_assert_eq!(
                left.index().range(left.values(grown), from..to),
                right.index().range(right.values(built), from..to)
            );
        }
    }
    Ok(())
}

/// Checks that the statistics of `grown` equal those of `built` over
/// `probes`: exact for the counts, extremes and times, to a tolerance for
/// the sums the chunks merge in another order than one scan adds them.
pub(super) fn assert_same_statistics(
    grown: &Channel,
    built: &Channel,
    probes: &[(usize, usize, usize)],
) -> Result<(), TestCaseError> {
    let Some(permille) = permilles(built) else {
        return Ok(());
    };
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-9 * a.abs().max(b.abs()) + 1e-9;
    let same = |a: Moments, b: Moments| close(a.mean, b.mean) && close(a.rms, b.rms);
    for &(a, b, _) in probes {
        let (a, b) = (a.min(b), a.max(b));
        let range = permille(a)..=permille(b);
        match (statistics(grown, &range), statistics(built, &range)) {
            (Some(x), Some(y)) => {
                prop_assert_eq!((x.samples, x.min, x.max), (y.samples, y.min, y.max));
                prop_assert!(same(x.by_sample, y.by_sample), "{:?} against {:?}", x, y);
                // A duration of a few nanoseconds is zero to one and not the other.
                if let (Some(p), Some(q)) = (x.by_time, y.by_time) {
                    prop_assert!(same(p, q), "{:?} against {:?}", x, y);
                }
            }
            (x, y) => prop_assert_eq!(x, y),
        }
        prop_assert_eq!(
            boolean_statistics(grown, &range),
            boolean_statistics(built, &range)
        );
        prop_assert_eq!(
            state_statistics(grown, &range),
            state_statistics(built, &range)
        );
    }
    Ok(())
}

/// Checks that `grown` equals `built` and that `visible_points` agrees
/// over the probes.
pub(super) fn assert_snapped_same(
    grown: &Channel,
    built: &Channel,
    probes: &[(usize, usize, usize)],
) -> Result<(), TestCaseError> {
    prop_assert_eq!(grown, built);
    let Some(permille) = permilles(built) else {
        return Ok(());
    };
    for &(a, b, pixels) in probes {
        let range = permille(a.min(b))..=permille(a.max(b));
        prop_assert_eq!(
            visible_points(grown, &range, pixels),
            visible_points(built, &range, pixels)
        );
    }
    Ok(())
}
