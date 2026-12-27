//! # Statistics of an On/Off or State Channel
//!
//! How long a channel held each of its values over a time range, and how often
//! it went into each.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/compute/states.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`boolean_statistics`], [`BooleanStatistics`] | fn, struct | the time true and the rising edges of an on/off channel |
//! | [`state_statistics`], [`StateStatistics`], [`StateShare`] | fn, struct | the time in each state of a state channel, and how often it was entered |
//!
//! ## Design
//!
//! **States and booleans** hold their value until the next transition, so
//! their times come from the transitions inside the range and the segments
//! they cut, in integer nanoseconds; gaps count no time. A state already on
//! when the range starts is not entered; a transition at the range's first
//! instant is.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`] (transitions, gaps) |
//! | Used by | [`crate::compute`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::{Channel, DataView, TimeRange, Timestamp};
use std::collections::BTreeMap;

/// What an on/off channel holds over a time range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BooleanStatistics {
    /// The seconds the range holds, gaps left out.
    pub covered: f64,
    /// The seconds the channel was true in it.
    pub true_time: f64,
    /// The share of the covered time that it was true; 0 when none is covered.
    pub share_true: f64,
    /// How many times it went from false to true inside the range.
    pub rising_edges: usize,
}

/// The time in one state, and how often it was entered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StateShare {
    /// The state's code.
    pub code: u32,
    /// The seconds in it.
    pub seconds: f64,
    /// The times it was entered inside the range.
    pub entries: usize,
}

/// What a state channel holds over a time range.
#[derive(Clone, Debug, PartialEq)]
pub struct StateStatistics {
    /// The seconds the range holds, gaps left out.
    pub covered: f64,
    /// The states that were in the range or entered in it, by code.
    pub states: Vec<StateShare>,
}

/// The time in each code, in nanoseconds, with the times it was entered, and
/// the nanoseconds covered.
#[derive(Debug)]
pub(super) struct Walk {
    /// The nanoseconds the range holds, gaps left out.
    pub(super) covered: i128,
    /// For each code: its nanoseconds and its entries.
    pub(super) codes: BTreeMap<u32, (i128, usize)>,
}

/// Walks the transitions of an on/off or state channel over `range`.
fn walk(channel: &Channel, range: &TimeRange) -> Option<Walk> {
    let times = channel.times();
    let (first, last) = (*times.first()?, *times.last()?);
    let transitions = channel.transitions();
    let gaps = channel.gaps();
    let start = (*range.start()).max(first);
    let end = (*range.end()).min(last);
    if start > end || transitions.is_empty() {
        return None;
    }
    let nanos = |time: Timestamp| i128::from(time.as_nanos());
    let mut walk = Walk {
        covered: 0,
        codes: BTreeMap::new(),
    };
    let current = transitions
        .partition_point(|transition| transition.at <= start)
        .saturating_sub(1);
    for (index, transition) in transitions.iter().enumerate().skip(current) {
        if transition.at > end {
            break;
        }
        if index > 0 && transition.at >= start {
            walk.codes.entry(transition.code).or_default().1 += 1;
        }
        let from = transition.at.max(start);
        let to = transitions
            .get(index + 1)
            .map_or(last, |next| next.at)
            .min(end);
        if to <= from {
            continue;
        }
        let mut length = nanos(to) - nanos(from);
        let skip = gaps.partition_point(|gap| gap.1 <= from);
        for gap in gaps[skip..].iter().take_while(|gap| gap.0 < to) {
            length -= nanos(gap.1.min(to)) - nanos(gap.0.max(from));
        }
        if length > 0 {
            walk.covered += length;
            walk.codes.entry(transition.code).or_default().0 += length;
        }
    }
    Some(walk)
}

/// Converts nanoseconds to seconds.
pub(super) fn seconds(nanos: i128) -> f64 {
    nanos as f64 / 1e9
}

/// Returns the time true and the rising edges of the on/off channel `channel`
/// over `range`, or `None` for another type or a range outside its samples.
#[must_use]
pub fn boolean_statistics(channel: &Channel, range: &TimeRange) -> Option<BooleanStatistics> {
    if !matches!(channel.data(), DataView::Boolean(_)) {
        return None;
    }
    let walk = walk(channel, range)?;
    let (true_nanos, rising_edges) = walk.codes.get(&1).copied().unwrap_or_default();
    let covered = seconds(walk.covered);
    Some(BooleanStatistics {
        covered,
        true_time: seconds(true_nanos),
        share_true: if walk.covered > 0 {
            true_nanos as f64 / walk.covered as f64
        } else {
            0.0
        },
        rising_edges,
    })
}

/// Returns the time in each state of the state channel `channel` over
/// `range`, or `None` for another type or a range outside its samples.
#[must_use]
pub fn state_statistics(channel: &Channel, range: &TimeRange) -> Option<StateStatistics> {
    if !matches!(channel.data(), DataView::State { .. }) {
        return None;
    }
    let walk = walk(channel, range)?;
    Some(StateStatistics {
        covered: seconds(walk.covered),
        states: walk
            .codes
            .iter()
            .map(|(&code, &(nanos, entries))| StateShare {
                code,
                seconds: seconds(nanos),
                entries,
            })
            .collect(),
    })
}
