//! # Values
//!
//! Defines [`ValueType`], the kinds of value a channel can hold, and
//! [`Value`], a borrowed view of one sample's value.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/value.rs` | Core | Arturo de los Rios | 2026-10-31 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ValueType`] | enum | `Float`, `Integer`, `Boolean`, `State`, `Text` |
//! | [`Value`] | enum | one value, borrowed from its channel; `Copy` |
//! | [`Value::value_type`] | fn | the value's [`ValueType`] |
//! | [`Value::as_f64`] | fn | the value as a plottable number, if it has one |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std` only |
//! | Used by | [`crate::channel`] (typed storage and queries); in the app: the plot's value text (`plot/text.rs`) |
//!
//! ## Types
//!
//! | Type | Holds | Typical channel | As a number |
//! |---|---|---|---|
//! | `Float` | `f64` | pressure, temperature | itself |
//! | `Integer` | `i64` | counters, RPM, raw ADC | itself, as `f64` |
//! | `Boolean` | `bool` | valve open, interlock ok | `0.0` or `1.0` |
//! | `State` | a code into a fixed label list | `IDLE` · `PURGE` · `RUN` | the code |
//! | `Text` | a string | log lines, operator notes | none |
//!
//! Formatting values for display is a frontend concern; the core only gives
//! the value and its type.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

/// The kind of value a channel holds; every sample of a channel has the
/// same type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValueType {
    /// A floating-point measurement.
    Float,
    /// A signed integer.
    Integer,
    /// A true/false flag.
    Boolean,
    /// One of a fixed set of named states.
    State,
    /// Free text.
    Text,
}

/// One sample's value, borrowed from its channel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value<'a> {
    /// A floating-point measurement.
    Float(f64),
    /// A signed integer.
    Integer(i64),
    /// A true/false flag.
    Boolean(bool),
    /// A named state.
    State {
        /// Index into the channel's state labels.
        code: u32,
        /// The state's label.
        label: &'a str,
    },
    /// Free text.
    Text(&'a str),
}

impl Value<'_> {
    /// Returns this value's type.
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

    /// Returns the value as a number for plotting: floats and integers as
    /// themselves, booleans as `0.0` / `1.0`, states as their code. Text has
    /// no numeric value.
    ///
    /// Integers beyond 2^53 lose precision as `f64`, which is acceptable for
    /// plotting.
    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Self::Float(value) => Some(value),
            Self::Integer(value) => Some(value as f64),
            Self::Boolean(value) => Some(if value { 1.0 } else { 0.0 }),
            Self::State { code, .. } => Some(f64::from(code)),
            Self::Text(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_reports_its_type() {
        assert_eq!(Value::Float(1.5).value_type(), ValueType::Float);
        assert_eq!(Value::Integer(-3).value_type(), ValueType::Integer);
        assert_eq!(Value::Boolean(true).value_type(), ValueType::Boolean);
        assert_eq!(
            Value::State {
                code: 1,
                label: "RUN"
            }
            .value_type(),
            ValueType::State
        );
        assert_eq!(Value::Text("note").value_type(), ValueType::Text);
    }

    #[test]
    fn numeric_values_convert_and_text_does_not() {
        assert_eq!(Value::Float(1.5).as_f64(), Some(1.5));
        assert_eq!(Value::Integer(-3).as_f64(), Some(-3.0));
        assert_eq!(Value::Boolean(true).as_f64(), Some(1.0));
        assert_eq!(Value::Boolean(false).as_f64(), Some(0.0));
        assert_eq!(
            Value::State {
                code: 2,
                label: "PURGE"
            }
            .as_f64(),
            Some(2.0)
        );
        assert_eq!(Value::Text("note").as_f64(), None);
    }
}
