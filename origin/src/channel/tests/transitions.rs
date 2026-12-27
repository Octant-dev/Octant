//! # Channel Tests: Transitions
//!
//! The changes and the runs of an on/off or state channel are its samples' own
//! values.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/channel/tests/transitions.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | the changes and the runs against scans of the samples |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `super`; `proptest` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{at, id, labels};
use crate::channel::{Channel, StateRun};
use crate::{Timestamp, Value};
use proptest::prelude::*;

/// The times of the changes into `code`, by scanning the samples: every
/// sample after the first whose value is `code` and whose previous one's
/// is not.
fn naive_changes_into(channel: &Channel, code: u32) -> Vec<Timestamp> {
    let code_at = |index: usize| match channel.value(index).unwrap() {
        Value::Boolean(on) => u32::from(on),
        Value::State { code, .. } => code,
        other => panic!("{other:?}"),
    };
    (1..channel.len())
        .filter(|&index| code_at(index) == code && code_at(index - 1) != code)
        .map(|index| channel.times()[index])
        .collect()
}

proptest! {
    /// The changes into a value equal a scan of the samples, for an on/off
    /// and a state channel and every value, before and after the oldest
    /// samples are dropped: the first sample is never a change.
    #[test]
    fn transitions_to_matches_a_scan_of_the_samples(
        states in any::<bool>(),
        codes in proptest::collection::vec(0_u32..3, 1..200),
        dropped in 0_usize..200,
    ) {
        let samples = codes
            .iter()
            .enumerate()
            .map(|(index, code)| (at(index as u64), if states { *code } else { *code % 2 }));
        let mut channel = if states {
            Channel::state(id(), labels(), samples).unwrap()
        } else {
            Channel::boolean(id(), samples.map(|(time, code)| (time, code == 1)))
        };
        for round in 0..2 {
            for code in 0..3_u32 {
                prop_assert_eq!(channel.transitions_to(code), naive_changes_into(&channel, code), "round {} code {}", round, code);
            }
            channel.drop_front(dropped);
        }
    }

    /// The runs of an on/off or state channel are its samples' own values:
    /// every sample in the range reads its run's value, runs touch end to
    /// start, neighbours differ, and any range gives the same runs where
    /// they overlap: what zooming must keep.
    #[test]
    fn runs_hold_the_samples_values_at_any_range(
        states in any::<bool>(),
        samples in proptest::collection::vec((0_u64..200, 0_u32..4), 1..64),
        start in 0_u64..200,
        length in 0_u64..200,
    ) {
        let channel = if states {
            let labels = ["IDLE", "BURN", "WARN", "SAFE"].map(String::from).to_vec();
            Channel::state(id(), labels, samples.iter().map(|&(t, c)| (at(t), c))).unwrap()
        } else {
            Channel::boolean(id(), samples.iter().map(|&(t, c)| (at(t), c % 2 == 1)))
        };
        let code_at = |time: Timestamp| match channel.value_at_or_before(time) {
            Some((_, Value::Boolean(on))) => Some(u32::from(on)),
            Some((_, Value::State { code, .. })) => Some(code),
            _ => None,
        };
        let range = at(start)..=at(start + length);
        let runs = channel.runs_in(&range);
        for pair in runs.windows(2) {
            prop_assert_eq!(pair[0].to, pair[1].from, "contiguous");
            prop_assert_ne!(pair[0].code, pair[1].code, "neighbours differ");
        }
        for run in &runs {
            prop_assert_eq!(code_at(run.from), Some(run.code), "{:?}", run);
        }
        for (time, _) in channel.samples_in(&range) {
            let holding = runs.iter().rev().find(|run| run.from <= time);
            prop_assert_eq!(holding.map(|run| run.code), code_at(time), "{:?}", time);
        }
        // The whole recording's runs, cut to the range, are these runs.
        let everything = channel.runs_in(&(at(0)..=at(400)));
        let count = everything.len();
        // A run covers [from, to), and the last one also its end (the last
        // sample): one ending where the range starts is out, but for the last.
        let cut: Vec<StateRun> = everything
            .into_iter()
            .enumerate()
            .filter(|(index, run)| {
                let last = *index + 1 == count;
                run.from <= *range.end()
                    && (run.to > *range.start() || (last && run.to >= *range.start()))
            })
            .map(|(_, run)| run)
            .collect();
        prop_assert_eq!(cut, runs);
    }
}
