//! # Channel Data
//!
//! The value column of a channel in its three forms: as it is handed over, as
//! it is stored, and as it is read.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/channel/data.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ChannelData`] | enum | what a channel is built or appended from: one vector per value type |
//! | `StoredData` | enum | what it holds: one [`Column`] per value type, in the chunks of its time column |
//! | [`DataView`] | enum | what the readers see: one [`Samples`] view per value type, which borrows the channel and copies nothing |
//!
//! ## Design
//!
//! The three have the same five variants, so whatever is done alike for each is
//! written once, with `with_values!`; what depends on the type of the values is a
//! `match`.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::column`]; [`Value`], [`ValueType`] |
//! | Used by | [`super::Channel`]; [`crate::lod::Numeric`] (reads the stored column); whoever builds a channel or reads its values |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::ChannelError;
use crate::column::{Column, Samples};
use crate::{Value, ValueType};
use std::sync::Arc;

/// Evaluates an expression with a name bound to the values of a column,
/// whatever their type: the codes, for states.
macro_rules! with_values {
    ($column:expr, $values:ident => $body:expr) => {
        match $column {
            Self::Float($values) => $body,
            Self::Integer($values) => $body,
            Self::Boolean($values) => $body,
            Self::State { codes: $values, .. } => $body,
            Self::Text($values) => $body,
        }
    };
}

/// A channel's value column: one vector per value type.
#[derive(Clone, Debug, PartialEq)]
pub enum ChannelData {
    /// Floating-point measurements.
    Float(Vec<f64>),
    /// Signed integers.
    Integer(Vec<i64>),
    /// True/false flags.
    Boolean(Vec<bool>),
    /// Named states: each code indexes `labels`.
    State {
        /// One code per sample.
        codes: Vec<u32>,
        /// The state names, shared by every sample.
        labels: Arc<[String]>,
    },
    /// Free text.
    Text(Vec<String>),
}

impl ChannelData {
    /// Returns the number of values.
    #[must_use]
    pub fn len(&self) -> usize {
        with_values!(self, values => values.len())
    }

    /// Returns `true` when there are no values.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns the type of every value in the column.
    #[must_use]
    pub fn value_type(&self) -> ValueType {
        match self {
            Self::Float(_) => ValueType::Float,
            Self::Integer(_) => ValueType::Integer,
            Self::Boolean(_) => ValueType::Boolean,
            Self::State { .. } => ValueType::State,
            Self::Text(_) => ValueType::Text,
        }
    }

    /// Refuses the column when it does not hold one value for each of
    /// `times`.
    pub(super) fn check_len(&self, times: usize) -> Result<(), ChannelError> {
        let values = self.len();
        if times == values {
            Ok(())
        } else {
            Err(ChannelError::LengthMismatch { times, values })
        }
    }

    /// Refuses a state column with a code that has no label, naming the first.
    pub(super) fn check_codes(&self) -> Result<(), ChannelError> {
        let Self::State { codes, labels } = self else {
            return Ok(());
        };
        let labels = labels.len();
        let unlabeled = |code: &&u32| usize::try_from(**code).map_or(true, |index| index >= labels);
        match codes.iter().find(unlabeled) {
            Some(&code) => Err(ChannelError::StateCodeOutOfRange { code, labels }),
            None => Ok(()),
        }
    }

    /// Reorders the column so that position `i` holds the value previously
    /// at `order[i]`. `order` must be a permutation of `0..len`.
    pub(super) fn permute(&mut self, order: &[usize]) {
        /// Reorders one vector by `order`.
        fn apply<T: Clone>(values: &mut Vec<T>, order: &[usize]) {
            *values = order.iter().map(|&index| values[index].clone()).collect();
        }
        with_values!(self, values => apply(values, order));
    }
}

/// A channel's value column as it is stored: one [`Column`] per value type,
/// in the chunks of the channel's time column, for states with the labels.
/// [`ChannelData`] is what a channel is built or appended from; this is what
/// it holds.
#[derive(Clone, Debug)]
pub(crate) enum StoredData {
    /// Floating-point measurements.
    Float(Column<f64>),
    /// Signed integers.
    Integer(Column<i64>),
    /// True/false flags.
    Boolean(Column<bool>),
    /// Named states: each code indexes `labels`.
    State {
        /// One code per sample.
        codes: Column<u32>,
        /// The state names, shared by every sample.
        labels: Arc<[String]>,
    },
    /// Free text.
    Text(Column<String>),
}

impl StoredData {
    /// Stores `data` in chunks that line up with a time column whose first
    /// chunk has had `head` samples dropped: the dropped places hold a
    /// default value nobody reads. With no head the vectors are the chunks,
    /// or are cut into them.
    pub(super) fn new(data: ChannelData, head: usize) -> Self {
        /// Stores one vector.
        fn column<T: Clone + Default>(values: Vec<T>, head: usize) -> Column<T> {
            if head == 0 {
                Column::from_vec(values)
            } else {
                Column::with_head(head, values)
            }
        }
        match data {
            ChannelData::Float(values) => Self::Float(column(values, head)),
            ChannelData::Integer(values) => Self::Integer(column(values, head)),
            ChannelData::Boolean(values) => Self::Boolean(column(values, head)),
            ChannelData::State { codes, labels } => Self::State {
                codes: column(codes, head),
                labels,
            },
            ChannelData::Text(values) => Self::Text(column(values, head)),
        }
    }

    /// Returns the type of every value in the column.
    pub(super) fn value_type(&self) -> ValueType {
        self.view().value_type()
    }

    /// Returns the column as a view.
    pub(super) fn view(&self) -> DataView<'_> {
        match self {
            Self::Float(values) => DataView::Float(values.view()),
            Self::Integer(values) => DataView::Integer(values.view()),
            Self::Boolean(values) => DataView::Boolean(values.view()),
            Self::State { codes, labels } => DataView::State {
                codes: codes.view(),
                labels,
            },
            Self::Text(values) => DataView::Text(values.view()),
        }
    }

    /// Returns the value at `index`, if in bounds.
    pub(super) fn get(&self, index: usize) -> Option<Value<'_>> {
        self.view().get(index)
    }

    /// Returns whether `other` can be appended to this column: the same value
    /// type, and for states the same labels.
    pub(super) fn accepts(&self, other: &ChannelData) -> bool {
        match (self, other) {
            (Self::State { labels, .. }, ChannelData::State { labels: theirs, .. }) => {
                Arc::ptr_eq(labels, theirs) || labels == theirs
            }
            _ => self.value_type() == other.value_type(),
        }
    }

    /// Appends the values of `other`, which [`StoredData::accepts`] took.
    pub(super) fn extend(&mut self, other: ChannelData) {
        match (self, other) {
            (Self::Float(values), ChannelData::Float(more)) => values.extend_from_slice(&more),
            (Self::Integer(values), ChannelData::Integer(more)) => values.extend_from_slice(&more),
            (Self::Boolean(values), ChannelData::Boolean(more)) => values.extend_from_slice(&more),
            (Self::State { codes, .. }, ChannelData::State { codes: more, .. }) => {
                codes.extend_from_slice(&more);
            }
            (Self::Text(values), ChannelData::Text(more)) => values.extend_iter(more),
            _ => {}
        }
    }

    /// Drops the first `count` values: no value moves.
    pub(super) fn drop_front(&mut self, count: usize) {
        with_values!(self, values => values.drop_front(count));
    }

    /// Reserves the open chunk of the column whole.
    pub(super) fn reserve_open_chunk(&mut self) {
        with_values!(self, values => values.reserve_open_chunk());
    }

    /// Returns the bytes of the largest allocation of the column.
    pub(super) fn largest_chunk_bytes(&self) -> usize {
        with_values!(self, values => values.largest_chunk_bytes())
    }

    /// Returns the bytes the column has room for.
    pub(super) fn capacity_bytes(&self) -> usize {
        with_values!(self, values => values.capacity_bytes())
    }

    /// Returns the bytes the values take, with the state names or the texts.
    pub(super) fn used_bytes(&self) -> usize {
        let names = match self {
            Self::State { labels, .. } => labels.iter().map(String::len).sum(),
            Self::Text(values) => values.view().iter().map(String::len).sum(),
            _ => 0,
        };
        with_values!(self, values => values.used_bytes()) + names
    }
}

/// A channel's value column as the readers see it: one [`Samples`] view per
/// value type, and for states the labels. Made by [`super::Channel::data`]; it
/// borrows the channel and copies nothing.
#[derive(Clone, Copy, Debug)]
pub enum DataView<'a> {
    /// Floating-point measurements.
    Float(Samples<'a, f64>),
    /// Signed integers.
    Integer(Samples<'a, i64>),
    /// True/false flags.
    Boolean(Samples<'a, bool>),
    /// Named states: each code indexes `labels`.
    State {
        /// One code per sample.
        codes: Samples<'a, u32>,
        /// The state names, shared by every sample.
        labels: &'a Arc<[String]>,
    },
    /// Free text.
    Text(Samples<'a, String>),
}

impl<'a> DataView<'a> {
    /// Returns the number of values.
    #[must_use]
    pub fn len(&self) -> usize {
        with_values!(self, values => values.len())
    }

    /// Returns `true` when there are no values.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns the type of every value in the column.
    #[must_use]
    pub fn value_type(&self) -> ValueType {
        match self {
            Self::Float(_) => ValueType::Float,
            Self::Integer(_) => ValueType::Integer,
            Self::Boolean(_) => ValueType::Boolean,
            Self::State { .. } => ValueType::State,
            Self::Text(_) => ValueType::Text,
        }
    }

    /// Returns the value at `index`, if in bounds.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<Value<'a>> {
        match self {
            Self::Float(values) => values.get(index).copied().map(Value::Float),
            Self::Integer(values) => values.get(index).copied().map(Value::Integer),
            Self::Boolean(values) => values.get(index).copied().map(Value::Boolean),
            Self::State { codes, labels } => {
                let code = *codes.get(index)?;
                let label = labels.get(usize::try_from(code).ok()?)?;
                Some(Value::State { code, label })
            }
            Self::Text(values) => values.get(index).map(|text| Value::Text(text)),
        }
    }

    /// Copies the values into an owned [`ChannelData`], for a reader that
    /// builds another channel from them.
    #[must_use]
    pub fn to_data(&self) -> ChannelData {
        match self {
            Self::Float(values) => ChannelData::Float(values.to_vec()),
            Self::Integer(values) => ChannelData::Integer(values.to_vec()),
            Self::Boolean(values) => ChannelData::Boolean(values.to_vec()),
            Self::State { codes, labels } => ChannelData::State {
                codes: codes.to_vec(),
                labels: Arc::clone(labels),
            },
            Self::Text(values) => ChannelData::Text(values.to_vec()),
        }
    }
}

impl PartialEq<ChannelData> for DataView<'_> {
    fn eq(&self, other: &ChannelData) -> bool {
        match (self, other) {
            (Self::Float(values), ChannelData::Float(other)) => *values == other[..],
            (Self::Integer(values), ChannelData::Integer(other)) => *values == other[..],
            (Self::Boolean(values), ChannelData::Boolean(other)) => *values == other[..],
            (
                Self::State { codes, labels },
                ChannelData::State {
                    codes: other,
                    labels: other_labels,
                },
            ) => *codes == other[..] && labels == &other_labels,
            (Self::Text(values), ChannelData::Text(other)) => *values == other[..],
            _ => false,
        }
    }
}

impl PartialEq for DataView<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Float(values), Self::Float(other)) => values == other,
            (Self::Integer(values), Self::Integer(other)) => values == other,
            (Self::Boolean(values), Self::Boolean(other)) => values == other,
            (
                Self::State { codes, labels },
                Self::State {
                    codes: other,
                    labels: other_labels,
                },
            ) => codes == other && labels == other_labels,
            (Self::Text(values), Self::Text(other)) => values == other,
            _ => false,
        }
    }
}

impl PartialEq<&ChannelData> for DataView<'_> {
    fn eq(&self, other: &&ChannelData) -> bool {
        *self == **other
    }
}
