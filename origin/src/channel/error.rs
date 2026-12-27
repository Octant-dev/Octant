//! # Channel Errors
//!
//! Why a channel refuses columns, a batch or a list of labels, in words a user
//! can read.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/channel/error.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ChannelError`] | enum | why columns, an appended batch or new state labels were rejected |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ValueType`]; `std` |
//! | Used by | [`super::Channel`]: every function that takes columns, a batch or labels |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::convert::MAX_STATE_CODES;
use crate::ValueType;
use std::fmt;

/// Why a channel's columns were rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelError {
    /// The time and value columns differ in length.
    LengthMismatch {
        /// Number of times.
        times: usize,
        /// Number of values.
        values: usize,
    },
    /// A state code does not index the label list.
    StateCodeOutOfRange {
        /// The offending code.
        code: u32,
        /// How many labels there are.
        labels: usize,
    },
    /// A time column is not in ascending order: a shared one, or an appended
    /// batch that is not, or that starts before the channel's last time.
    UnsortedTimes,
    /// An appended batch's value type, or its state labels, differ from the
    /// channel's.
    TypeMismatch {
        /// The channel's value type.
        expected: ValueType,
        /// The batch's value type.
        found: ValueType,
    },
    /// New state labels do not begin with the channel's own, or the channel
    /// is not a state, or there would be more than [`MAX_STATE_CODES`].
    StateLabelsNotExtended,
}

impl fmt::Display for ChannelError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LengthMismatch { times, values } => {
                write!(formatter, "{times} times but {values} values")
            }
            Self::StateCodeOutOfRange { code, labels } => {
                write!(
                    formatter,
                    "state code {code} has no label (there are {labels})"
                )
            }
            Self::UnsortedTimes => formatter.write_str("the times are not in order"),
            Self::TypeMismatch { expected, found } => {
                write!(
                    formatter,
                    "expected {expected:?} values (with the channel's labels), found {found:?}"
                )
            }
            Self::StateLabelsNotExtended => write!(
                formatter,
                "the new state labels must begin with the channel's own, at most {MAX_STATE_CODES} in all"
            ),
        }
    }
}

impl std::error::Error for ChannelError {}
