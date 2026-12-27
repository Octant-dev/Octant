//! # Channels of a Device
//!
//! What a device file says of a channel, the rules it must keep, and what comes
//! of it: an id, a label, a unit and a description.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/device/channel.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ChannelSpec`] | struct | a channel by name, label, unit and detail |
//! | [`ChannelDetail`], [`KindSpec`] | struct, enum | what a channel is beyond its name: a number, on/off or a state (with its labels), and a number's warning and alarm limits and display range |
//! | [`MAX_STATES`], [`MAX_STATE_LABEL`] | const | the most labels of a state, and the longest one |
//! | [`ChannelRule`] | enum | the rule a channel broke, with a sentence |
//! | `resolve_names` | fn | the ids, labels and units of the channels of a device |
//! | `describe`, `is_valid_description` | fn | what each channel is; whether a description read from a recording could come from a device file |
//!
//! ## Design
//!
//! Each channel's id is its name made a segment by [`crate::naming`]. Two names that
//! make one segment (`Temp` and `temp`) are refused rather than silently suffixed,
//! since a device file fixes ids and a silent `_2` would hide a typo. The label is
//! the given label, or the name.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::naming`]; [`crate::channel_meta`] |
//! | Used by | [`super::DeviceSpec::validate`]; [`crate::ingest::binary_decoder`]; [`crate::ingest::recording`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::DeviceError;
use crate::channel_meta::{ChannelDescription, ChannelKind, Limits};
use crate::convert::MAX_STATE_CODES;
use crate::ingest::line_decoder::{ChannelNames, MAX_FIELDS, MAX_NAME_LEN};
use std::fmt;
use std::sync::Arc;

/// The most states a state channel may name.
pub const MAX_STATES: usize = MAX_STATE_CODES;

/// The longest state label, in characters.
pub const MAX_STATE_LABEL: usize = 64;

/// What a channel's values mean, as a device file says it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KindSpec {
    /// Numbers (the default).
    #[default]
    Number,
    /// On or off: 0 or 1.
    Boolean,
    /// One of the named states of [`ChannelDetail::states`].
    State,
}

/// What a device says a channel is beyond its name: its kind, the labels of a
/// state, the two limit levels and the display range. Nothing set means a
/// plain number.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelDetail {
    /// What the values mean.
    pub kind: KindSpec,
    /// The labels of a [`KindSpec::State`], the code being the position.
    pub states: Vec<String>,
    /// The warning limits, for a number.
    pub warning: Option<Limits>,
    /// The alarm limits, for a number.
    pub alarm: Option<Limits>,
    /// The display range, for a number: both bounds.
    pub range: Option<Limits>,
}

// A detail that has been validated holds only finite bounds, so equality is
// reflexive for every detail the reader accepts.
impl Eq for ChannelDetail {}

impl ChannelDetail {
    /// Returns the detail of an on/off channel.
    #[must_use]
    pub fn boolean() -> Self {
        Self {
            kind: KindSpec::Boolean,
            ..Self::default()
        }
    }
}

/// One channel a device sends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelSpec {
    /// The name; its id is this made a segment by the naming rule.
    pub name: String,
    /// What a person reads; the name when `None`.
    pub label: Option<String>,
    /// The unit, if there is one.
    pub unit: Option<String>,
    /// The kind, states, limits and range.
    pub detail: ChannelDetail,
}

impl ChannelSpec {
    /// Returns a channel called `name` with no label of its own and no unit.
    #[must_use]
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: None,
            unit: None,
            detail: ChannelDetail::default(),
        }
    }
}

/// The rule a channel of a device broke; [`DeviceError::Channel`] says which
/// channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChannelRule {
    /// A channel's name is empty.
    EmptyName,
    /// A channel's name is longer than the naming rule allows.
    NameTooLong {
        /// Its length in characters.
        length: usize,
    },
    /// A channel's label is given and empty.
    EmptyLabel,
    /// A channel's label is too long.
    LabelTooLong {
        /// Its length in characters.
        length: usize,
    },
    /// A channel's unit is given and empty.
    EmptyUnit,
    /// A channel's unit is too long.
    UnitTooLong {
        /// Its length in characters.
        length: usize,
    },
    /// A channel gives `states` and is not a state.
    StatesOnNonState,
    /// A state channel gives no labels.
    StateWithoutLabels,
    /// A state channel gives more labels than a code can name.
    TooManyStates {
        /// How many it gave.
        count: usize,
    },
    /// A state label is empty.
    EmptyStateLabel,
    /// A state label is too long.
    StateLabelTooLong {
        /// Its length in characters.
        length: usize,
    },
    /// Two state labels of one channel are the same.
    DuplicateStateLabel {
        /// The label.
        label: String,
    },
    /// A state label has the form `#3`, which is how a code with no label is
    /// named.
    GeneratedStateLabel {
        /// The label.
        label: String,
    },
    /// An on/off or state channel gives limits or a range.
    LimitsOnNonNumber,
    /// An alarm limit lies inside the warning limit on the same side.
    AlarmInsideWarning,
    /// A range lacks a bound, or its min is not below its max.
    RangeNotAscending,
    /// A limit or range bound is not a finite number.
    LimitNotFinite,
}

impl fmt::Display for ChannelRule {
    /// Writes what follows "channel 3 ".
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyName => formatter.write_str("has no name"),
            Self::NameTooLong { length } => write!(formatter, "has a name of {length} characters, more than the {MAX_NAME_LEN} allowed"),
            Self::EmptyLabel => formatter.write_str("has an empty label"),
            Self::LabelTooLong { length } => write!(formatter, "has a label of {length} characters, more than the {MAX_NAME_LEN} allowed"),
            Self::EmptyUnit => formatter.write_str("has an empty unit"),
            Self::UnitTooLong { length } => write!(formatter, "has a unit of {length} characters, more than the {MAX_NAME_LEN} allowed"),
            Self::StatesOnNonState => formatter.write_str("gives states but is not a state"),
            Self::StateWithoutLabels => formatter.write_str("is a state and gives no states"),
            Self::TooManyStates { count } => write!(formatter, "gives {count} states, more than the {MAX_STATES} allowed"),
            Self::EmptyStateLabel => formatter.write_str("has an empty state label"),
            Self::StateLabelTooLong { length } => write!(formatter, "has a state label of {length} characters, more than the {MAX_STATE_LABEL} allowed"),
            Self::DuplicateStateLabel { label } => write!(formatter, "names the state `{label}` twice"),
            Self::GeneratedStateLabel { label } => write!(formatter, "names a state `{label}`, a `#` and a number, which is how a state with no name is shown"),
            Self::LimitsOnNonNumber => formatter.write_str("is on/off or a state and cannot have limits or a range"),
            Self::AlarmInsideWarning => formatter.write_str("has an alarm limit inside its warning limit"),
            Self::RangeNotAscending => formatter.write_str("has a range that needs a min below its max"),
            Self::LimitNotFinite => formatter.write_str("has a limit or range bound that is not a finite number"),
        }
    }
}

impl ChannelRule {
    /// Returns the error of the channel at `index`.
    pub(super) fn at(self, index: usize) -> DeviceError {
        DeviceError::Channel { index, rule: self }
    }
}

/// Checks the channels `channels` of a device whose lines have `time_fields`
/// fields that are not channels (0 or 1), and resolves their ids, labels and
/// units.
pub(crate) fn resolve_names(
    channels: &[ChannelSpec],
    time_fields: usize,
) -> Result<ChannelNames, DeviceError> {
    let most = MAX_FIELDS - time_fields;
    if channels.len() > most {
        return Err(DeviceError::TooManyChannels {
            count: channels.len(),
            most,
        });
    }
    let mut resolved = ChannelNames::default();
    for (index, channel) in channels.iter().enumerate() {
        check_name(&channel.name).map_err(|rule| rule.at(index))?;
        let id = crate::naming::segment(&channel.name);
        if let Some(first) = resolved.names.iter().position(|taken| *taken == id) {
            return Err(DeviceError::DuplicateChannel {
                first,
                second: index,
                id,
            });
        }
        let label = label_of(channel).map_err(|rule| rule.at(index))?;
        let unit = unit_of(channel).map_err(|rule| rule.at(index))?;
        resolved.names.push(id);
        resolved.labels.push(label);
        resolved.units.push(unit);
    }
    Ok(resolved)
}

/// Checks the name of a channel.
fn check_name(name: &str) -> Result<(), ChannelRule> {
    let length = name.chars().count();
    if name.trim().is_empty() {
        Err(ChannelRule::EmptyName)
    } else if length > MAX_NAME_LEN {
        Err(ChannelRule::NameTooLong { length })
    } else {
        Ok(())
    }
}

/// Returns the label of `channel`: the one given, or its name.
fn label_of(channel: &ChannelSpec) -> Result<String, ChannelRule> {
    let label = channel.label.as_ref().unwrap_or(&channel.name).trim();
    let length = label.chars().count();
    if label.is_empty() {
        Err(ChannelRule::EmptyLabel)
    } else if length > MAX_NAME_LEN {
        Err(ChannelRule::LabelTooLong { length })
    } else {
        Ok(label.to_owned())
    }
}

/// Returns the unit of `channel`, if one is given.
fn unit_of(channel: &ChannelSpec) -> Result<Option<String>, ChannelRule> {
    let Some(unit) = channel.unit.as_deref().map(str::trim) else {
        return Ok(None);
    };
    let length = unit.chars().count();
    if unit.is_empty() {
        Err(ChannelRule::EmptyUnit)
    } else if length > MAX_NAME_LEN {
        Err(ChannelRule::UnitTooLong { length })
    } else {
        Ok(Some(unit.to_owned()))
    }
}

/// Checks what each channel of `channels` says it is and gives one
/// description for each, in order.
pub(super) fn describe(channels: &[ChannelSpec]) -> Result<Vec<ChannelDescription>, DeviceError> {
    let describe = |(index, channel): (usize, &ChannelSpec)| {
        describe_one(&channel.detail).map_err(|rule| rule.at(index))
    };
    channels.iter().enumerate().map(describe).collect()
}

/// Returns whether a description read from elsewhere (a recording) is one a
/// device file could give: the same checks, so that a replay never shows what
/// a device file would have refused.
#[must_use]
pub(crate) fn is_valid_description(description: &ChannelDescription) -> bool {
    let detail = ChannelDetail {
        kind: match description.kind {
            ChannelKind::Number => KindSpec::Number,
            ChannelKind::Boolean => KindSpec::Boolean,
            ChannelKind::State(_) => KindSpec::State,
        },
        states: match &description.kind {
            ChannelKind::State(labels) => labels.to_vec(),
            _ => Vec::new(),
        },
        warning: description.warning,
        alarm: description.alarm,
        range: description.range,
    };
    describe_one(&detail).is_ok()
}

/// Checks what a channel says it is and describes it.
fn describe_one(detail: &ChannelDetail) -> Result<ChannelDescription, ChannelRule> {
    if detail.kind != KindSpec::State && !detail.states.is_empty() {
        return Err(ChannelRule::StatesOnNonState);
    }
    let kind = match detail.kind {
        KindSpec::Number => ChannelKind::Number,
        KindSpec::Boolean => ChannelKind::Boolean,
        KindSpec::State => {
            check_states(&detail.states)?;
            ChannelKind::State(Arc::from(detail.states.clone()))
        }
    };
    let levels = [detail.warning, detail.alarm, detail.range];
    if detail.kind != KindSpec::Number && levels.iter().any(Option::is_some) {
        return Err(ChannelRule::LimitsOnNonNumber);
    }
    for limits in levels.into_iter().flatten() {
        let finite = |bound: Option<f64>| bound.is_none_or(f64::is_finite);
        if !finite(limits.low()) || !finite(limits.high()) {
            return Err(ChannelRule::LimitNotFinite);
        }
    }
    if let (Some(warning), Some(alarm)) = (detail.warning, detail.alarm) {
        let low_inside = matches!((alarm.low(), warning.low()), (Some(a), Some(w)) if a > w);
        let high_inside = matches!((alarm.high(), warning.high()), (Some(a), Some(w)) if a < w);
        if low_inside || high_inside {
            return Err(ChannelRule::AlarmInsideWarning);
        }
    }
    if let Some(range) = detail.range {
        let (Some(min), Some(max)) = (range.low(), range.high()) else {
            return Err(ChannelRule::RangeNotAscending);
        };
        if min >= max {
            return Err(ChannelRule::RangeNotAscending);
        }
    }
    Ok(ChannelDescription {
        kind,
        warning: detail.warning,
        alarm: detail.alarm,
        range: detail.range,
    })
}

/// Checks the labels of a state channel.
fn check_states(states: &[String]) -> Result<(), ChannelRule> {
    if states.is_empty() {
        return Err(ChannelRule::StateWithoutLabels);
    }
    if states.len() > MAX_STATES {
        return Err(ChannelRule::TooManyStates {
            count: states.len(),
        });
    }
    for (place, label) in states.iter().enumerate() {
        if label.trim().is_empty() {
            return Err(ChannelRule::EmptyStateLabel);
        }
        let length = label.chars().count();
        if length > MAX_STATE_LABEL {
            return Err(ChannelRule::StateLabelTooLong { length });
        }
        if is_generated_label(label) {
            return Err(ChannelRule::GeneratedStateLabel {
                label: label.clone(),
            });
        }
        if states[..place].contains(label) {
            return Err(ChannelRule::DuplicateStateLabel {
                label: label.clone(),
            });
        }
    }
    Ok(())
}

/// Returns whether `label` is `#` and digits, the form the labels a state
/// channel grows to a code with no name take (`#3`).
fn is_generated_label(label: &str) -> bool {
    label.strip_prefix('#').is_some_and(|digits| {
        !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
    })
}
