//! # Typed values
//!
//! The one rule that turns the numbers a device sends into a channel's typed
//! values, so that a live session and its recording give the same channel from
//! the same numbers: [`convert`] takes a [`ChannelKind`], times and `f64`
//! values and returns the typed data, the times kept and how many values the
//! kind does not allow.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/convert.rs` | Core | Arturo de los Rios | 2026-12-02 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`convert`] | fn | numbers into the data of a [`ChannelKind`], leaving out what it does not allow |
//! | [`Converted`] | struct | the times kept, the typed data and the count of values left out |
//!
//! ## Design
//!
//! - **`Number`** keeps every value as a float.
//! - **`Boolean`** takes exactly `0.0` (false) and `1.0` (true); anything else
//!   is left out.
//! - **`State`** takes an integer from 0 to 255 as its code. A code past the
//!   labels the kind holds makes the labels `#3`, `#4`, ... up to it; codes
//!   never move, so labels only grow. A value that is not an integer, is
//!   negative, is not a number or is above 255 is left out.
//! - **A rejected value is left out with its time;** it is never stored as a
//!   default, so the channel holds only what the device said.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::channel_meta::ChannelKind`], [`crate::ChannelData`], [`crate::Timestamp`] |
//! | Used by | the app's live door (live channels) and the recording reader |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::{ChannelData, ChannelKind, Timestamp};
use std::sync::Arc;

/// The most labels a state channel holds: a code is 0 to 255.
pub const MAX_STATE_CODES: usize = 256;

/// What [`convert`] makes of a batch.
#[derive(Clone, Debug, PartialEq)]
pub struct Converted {
    /// The times of the values kept, in the order given.
    pub times: Vec<Timestamp>,
    /// The values kept. For a state, its labels are the kind's, grown when a
    /// code went past them.
    pub data: ChannelData,
    /// How many values the kind does not allow, left out.
    pub rejected: u64,
}

/// Turns `values`, at `times`, into the data of a channel of `kind`.
///
/// `times` and `values` are the same length.
#[must_use]
pub fn convert(kind: &ChannelKind, times: &[Timestamp], values: Vec<f64>) -> Converted {
    match kind {
        ChannelKind::Number => Converted {
            times: times.to_vec(),
            data: ChannelData::Float(values),
            rejected: 0,
        },
        ChannelKind::Boolean => {
            let mut kept_times = Vec::with_capacity(times.len());
            let mut kept = Vec::with_capacity(values.len());
            for (time, value) in times.iter().zip(&values) {
                #[allow(clippy::float_cmp, reason = "exactly 0 and 1 are the two values")]
                let flag = if *value == 0.0 {
                    false
                } else if *value == 1.0 {
                    true
                } else {
                    continue;
                };
                kept_times.push(*time);
                kept.push(flag);
            }
            let rejected = (values.len() - kept.len()) as u64;
            Converted {
                times: kept_times,
                data: ChannelData::Boolean(kept),
                rejected,
            }
        }
        ChannelKind::State(labels) => {
            let mut kept_times = Vec::with_capacity(times.len());
            let mut codes = Vec::with_capacity(values.len());
            for (time, value) in times.iter().zip(&values) {
                let Some(code) = state_code(*value) else {
                    continue;
                };
                kept_times.push(*time);
                codes.push(code);
            }
            let rejected = (values.len() - codes.len()) as u64;
            let labels = grown(labels, codes.iter().copied().max());
            Converted {
                times: kept_times,
                data: ChannelData::State { codes, labels },
                rejected,
            }
        }
    }
}

/// Returns the code `value` names, if it is an integer from 0 to 255.
fn state_code(value: f64) -> Option<u32> {
    if value.fract() != 0.0 || !(0.0..=255.0).contains(&value) {
        return None;
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "an integer from 0 to 255"
    )]
    Some(value as u32)
}

/// Returns `labels`, with `#n` labels added up to the code `highest`.
fn grown(labels: &Arc<[String]>, highest: Option<u32>) -> Arc<[String]> {
    let Some(highest) = highest else {
        return Arc::clone(labels);
    };
    let wanted = (highest as usize + 1).min(MAX_STATE_CODES);
    if wanted <= labels.len() {
        return Arc::clone(labels);
    }
    let mut more: Vec<String> = labels.to_vec();
    more.extend((labels.len()..wanted).map(|code| format!("#{code}")));
    more.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::Strategy;

    fn at(nanos: i64) -> Timestamp {
        Timestamp::from_nanos(nanos)
    }

    fn states(labels: &[&str]) -> ChannelKind {
        ChannelKind::State(labels.iter().map(|label| (*label).to_owned()).collect())
    }

    #[test]
    fn a_number_keeps_every_value() {
        let made = convert(&ChannelKind::Number, &[at(1), at(2)], vec![1.5, f64::NAN]);
        assert_eq!(made.times, [at(1), at(2)]);
        assert_eq!(made.rejected, 0);
        let ChannelData::Float(values) = made.data else {
            panic!("floats");
        };
        assert!((values[0] - 1.5).abs() < f64::EPSILON);
        assert!(values[1].is_nan());
    }

    #[test]
    fn a_boolean_takes_exactly_zero_and_one() {
        let times: Vec<Timestamp> = (0..6).map(at).collect();
        let made = convert(
            &ChannelKind::Boolean,
            &times,
            vec![0.0, 1.0, 3.0, 0.5, -1.0, f64::NAN],
        );
        assert_eq!(made.times, [at(0), at(1)]);
        assert_eq!(made.data, ChannelData::Boolean(vec![false, true]));
        assert_eq!(made.rejected, 4);
    }

    #[test]
    fn a_state_code_past_the_labels_grows_them_and_nothing_moves() {
        let times: Vec<Timestamp> = (0..5).map(at).collect();
        let made = convert(
            &states(&["IDLE", "MASKED", "BUSY"]),
            &times,
            vec![0.0, 1.0, 2.0, 0.0, 7.0],
        );
        let ChannelData::State { codes, labels } = made.data else {
            panic!("a state");
        };
        assert_eq!(codes, [0, 1, 2, 0, 7]);
        assert_eq!(
            &labels[..],
            ["IDLE", "MASKED", "BUSY", "#3", "#4", "#5", "#6", "#7"]
        );
        assert_eq!(made.rejected, 0);
    }

    #[test]
    fn a_state_leaves_out_what_is_not_a_code() {
        let times: Vec<Timestamp> = (0..6).map(at).collect();
        let made = convert(
            &states(&["A", "B"]),
            &times,
            vec![1.0, 1.5, -1.0, f64::NAN, 256.0, 255.0],
        );
        assert_eq!(made.times, [at(0), at(5)]);
        assert_eq!(made.rejected, 4);
        let ChannelData::State { codes, labels } = made.data else {
            panic!("a state");
        };
        assert_eq!(codes, [1, 255]);
        assert_eq!(labels.len(), 256);
        assert_eq!(&labels[2], "#2");
    }

    proptest::proptest! {
        /// Any kind and any values: what is kept and what is left out are all
        /// that was given, the times stay in order, and a state code is below
        /// the label count.
        #[test]
        fn kept_plus_rejected_is_given_and_codes_have_labels(
            kind in 0_u8..3,
            values in proptest::collection::vec(
                proptest::prop_oneof![
                    proptest::num::f64::ANY,
                    (-3_i32..300).prop_map(f64::from),
                    proptest::strategy::Just(0.0),
                    proptest::strategy::Just(1.0),
                ],
                0..200,
            ),
        ) {
            let kind = match kind {
                0 => ChannelKind::Number,
                1 => ChannelKind::Boolean,
                _ => states(&["A", "B", "C"]),
            };
            let times: Vec<Timestamp> = (0..i64::try_from(values.len()).unwrap()).map(at).collect();
            let given = values.len();
            let made = convert(&kind, &times, values);
            proptest::prop_assert_eq!(made.data.len() as u64 + made.rejected, given as u64);
            proptest::prop_assert_eq!(made.times.len(), made.data.len());
            proptest::prop_assert!(made.times.is_sorted());
            if let ChannelData::State { codes, labels } = &made.data {
                proptest::prop_assert!(codes.iter().all(|code| (*code as usize) < labels.len()));
                proptest::prop_assert!(labels.len() <= MAX_STATE_CODES);
            }
        }
    }
}
