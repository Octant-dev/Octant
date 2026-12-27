//! # The Values of a Column
//!
//! What the cells of a column hold, and the values read from them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/csv/values.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `Kind` | enum | booleans, integers, floats or text |
//! | `Tally` | struct | how many cells read as what, and the kind that makes |
//! | `Values` | enum | the values read: `push` a cell, `append` the next piece of the file, `into_data` for the channel |
//! | `Texts` | struct | text values, a code each while few of them are distinct |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ChannelData`] |
//! | Used by | `layout.rs`, `parse.rs`, `channels.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::ChannelData;
use std::collections::HashMap;

/// Most distinct values a text column may have to become a state channel.
const MAX_STATES: usize = 64;

/// A numeric column stays numeric while at most one sample cell in this many
/// is unreadable.
const BAD_CELL_SHARE: usize = 20;

/// What one value column holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// `true`/`false`.
    Boolean,
    /// Integers.
    Integer,
    /// Numbers.
    Float,
    /// Anything else.
    Text,
}

/// How many of a column's cells read as what.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Tally {
    /// `true` or `false`.
    booleans: usize,
    /// Integers.
    integers: usize,
    /// Other numbers.
    floats: usize,
    /// Anything else.
    texts: usize,
}

impl Tally {
    /// Counts a cell; an empty one says nothing.
    pub(super) fn add(&mut self, cell: &str) {
        if cell.is_empty() {
            return;
        }
        let count = if parse_bool(cell).is_some() {
            &mut self.booleans
        } else if cell.parse::<i64>().is_ok() {
            &mut self.integers
        } else if cell.parse::<f64>().is_ok() {
            &mut self.floats
        } else {
            &mut self.texts
        };
        *count += 1;
    }

    /// Returns how many cells were counted.
    fn total(self) -> usize {
        self.booleans + self.integers + self.floats + self.texts
    }

    /// Whether no cell was counted.
    pub(super) fn is_empty(self) -> bool {
        self.total() == 0
    }

    /// Returns what a column of these cells holds; a column with no cell holds
    /// numbers.
    ///
    /// A few unreadable cells (at most one in [`BAD_CELL_SHARE`]) do not turn a
    /// numeric or boolean column into text: they are bad cells instead.
    pub(super) fn kind(self) -> Kind {
        if self.texts * BAD_CELL_SHARE > self.total() {
            return Kind::Text;
        }
        match (self.booleans, self.integers, self.floats) {
            (0, 0, _) => Kind::Float,
            (_, 0, 0) => Kind::Boolean,
            (0, _, 0) => Kind::Integer,
            (0, _, _) => Kind::Float,
            _ => Kind::Text,
        }
    }
}

/// Parses `true`/`false`, ignoring case.
fn parse_bool(cell: &str) -> Option<bool> {
    if cell.eq_ignore_ascii_case("true") {
        Some(true)
    } else if cell.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// The values read from a column.
#[derive(Debug)]
pub(super) enum Values {
    /// Boolean values.
    Boolean(Vec<bool>),
    /// Integer values.
    Integer(Vec<i64>),
    /// Float values.
    Float(Vec<f64>),
    /// Text values, interned while there are few distinct ones.
    Text(Texts),
}

impl Values {
    /// No values, of a column of `kind`.
    pub(super) fn new(kind: Kind) -> Self {
        match kind {
            Kind::Boolean => Self::Boolean(Vec::new()),
            Kind::Integer => Self::Integer(Vec::new()),
            Kind::Float => Self::Float(Vec::new()),
            Kind::Text => Self::Text(Texts::default()),
        }
    }

    /// Appends the value in `cell`; returns `false` when it holds none of the
    /// column's kind. A number with decimals makes integers floats.
    pub(super) fn push(&mut self, cell: &str) -> bool {
        match self {
            Self::Boolean(values) => parse_bool(cell).map(|value| values.push(value)).is_some(),
            Self::Integer(values) => {
                if let Ok(value) = cell.parse() {
                    values.push(value);
                    return true;
                }
                if cell.parse::<f64>().is_err() {
                    return false;
                }
                self.widen();
                self.push(cell)
            }
            Self::Float(values) => cell.parse().map(|value| values.push(value)).is_ok(),
            Self::Text(texts) => {
                texts.push(cell);
                true
            }
        }
    }

    /// Turns integers into floats.
    fn widen(&mut self) {
        if let Self::Integer(values) = self {
            *self = Self::Float(values.iter().map(|&value| value as f64).collect());
        }
    }

    /// Appends the values of the same column in the next piece of the file,
    /// which may have been widened when these were not, and the other way
    /// around.
    pub(super) fn append(&mut self, mut next: Self) {
        match (&*self, &next) {
            (Self::Integer(_), Self::Float(_)) => self.widen(),
            (Self::Float(_), Self::Integer(_)) => next.widen(),
            _ => {}
        }
        match (self, next) {
            (Self::Boolean(values), Self::Boolean(next)) => values.extend(next),
            (Self::Integer(values), Self::Integer(next)) => values.extend(next),
            (Self::Float(values), Self::Float(next)) => values.extend(next),
            (Self::Text(texts), Self::Text(next)) => texts.append(next),
            _ => debug_assert!(false, "every piece has the same column kinds"),
        }
    }

    /// Returns the values as a channel holds them, text that repeats enough as
    /// states.
    pub(super) fn into_data(self) -> ChannelData {
        match self {
            Self::Boolean(values) => ChannelData::Boolean(values),
            Self::Integer(values) => ChannelData::Integer(values),
            Self::Float(values) => ChannelData::Float(values),
            Self::Text(texts) => texts.into_data(),
        }
    }
}

/// Text values: a code each while there are at most [`MAX_STATES`] distinct
/// ones, and whole strings after that.
#[derive(Debug, Default)]
pub(super) struct Texts {
    /// Distinct values in first-seen order.
    labels: Vec<String>,
    /// Code of each label.
    lookup: HashMap<String, u32>,
    /// One code per value, while interned.
    codes: Vec<u32>,
    /// Every value, once there are too many distinct ones to intern.
    raw: Option<Vec<String>>,
}

impl Texts {
    /// Appends one value.
    fn push(&mut self, text: &str) {
        if let Some(raw) = &mut self.raw {
            raw.push(text.to_owned());
        } else if let Some(&code) = self.lookup.get(text) {
            self.codes.push(code);
        } else if self.labels.len() < MAX_STATES {
            let code = u32::try_from(self.labels.len()).unwrap_or(u32::MAX);
            self.labels.push(text.to_owned());
            self.lookup.insert(text.to_owned(), code);
            self.codes.push(code);
        } else {
            self.expanded().push(text.to_owned());
        }
    }

    /// Returns the values as whole strings, which they are from now on.
    fn expanded(&mut self) -> &mut Vec<String> {
        let (labels, codes) = (&self.labels, std::mem::take(&mut self.codes));
        self.raw.get_or_insert_with(|| {
            let texts = codes.into_iter().map(|code| labels[code as usize].clone());
            texts.collect()
        })
    }

    /// Appends the values of `next`, whose codes are of its own labels.
    fn append(&mut self, mut next: Self) {
        if self.raw.is_some() || next.raw.is_some() {
            let more = std::mem::take(next.expanded());
            self.expanded().extend(more);
            return;
        }
        for code in next.codes {
            self.push(&next.labels[code as usize]);
        }
    }

    /// Returns the values as states when there are at least twice as many as
    /// distinct ones, else as text.
    fn into_data(mut self) -> ChannelData {
        if self.raw.is_none() && self.codes.len() >= 2 * self.labels.len() {
            return ChannelData::State {
                codes: self.codes,
                labels: self.labels.into(),
            };
        }
        ChannelData::Text(std::mem::take(self.expanded()))
    }
}
