//! # Workspace File: Saved Parts
//!
//! The parts of a workspace document that differ from what the app holds, in
//! the form the file has them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/workspace_file/saved.rs` | Persistence | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`SavedSource`] | struct | a recording: its name, its paths and its offset |
//! | [`SavedDifference`] | struct | a difference between two channels, as its definition |
//! | [`SavedChannel`] | struct | how a channel is drawn, and the limits the user gave it |
//! | [`SavedLimits`], [`SavedBounds`] | struct | those limits; [`SavedLimits::of`] and [`SavedLimits::to_set`] go to and from a [`LimitSet`] |
//! | [`SavedRange`] | struct | a time range |
//!
//! A key is left out where its value is the default, so a file says only what the
//! user changed.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`LimitSet`], [`LineWidth`], [`Rgb`]; [`ChannelId`], [`Limits`], [`Timestamp`]; `serde` |
//! | Used by | [`super`]; the state, which keeps what a workspace names and has not loaded |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::limits::LimitSet;
use crate::state::state_levels::StateLevels;
use crate::state::{LineWidth, Rgb};
use octant_origin::{ChannelId, LimitLevel, Limits, Timestamp};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// One open recording.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SavedSource {
    /// The first segment of its channel ids, which reloading must reuse.
    pub(crate) name: String,
    /// Where the file was, with forward slashes.
    pub(crate) path: String,
    /// Where the file is relative to the workspace file's folder, when it
    /// lies under it or in a sibling folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) relative_path: Option<String>,
    /// How far the views show it from its own times, in nanoseconds; absent
    /// when 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub(crate) offset_ns: i64,
}

/// Returns whether `value` is 0, for leaving an unset offset out of the file.
#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
fn is_zero(value: &i64) -> bool {
    *value == 0
}

/// A difference between two channels, as a workspace keeps it: the
/// definition `{"difference": [a, b]}` and the channel that shows it, never
/// the values, which are computed again when the workspace opens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SavedDifference {
    /// The channel taken from and the channel taken away.
    pub(crate) difference: [ChannelId; 2],
    /// The channel of the derived source that shows it, which the saved
    /// views and colors name; absent in a definition that never had one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) id: Option<ChannelId>,
}

/// How one channel is colored.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedChannel {
    /// The channel.
    pub(crate) id: ChannelId,
    /// Its trace color index.
    pub(crate) trace: usize,
    /// Its line width; absent when normal.
    #[serde(default, skip_serializing_if = "is_normal")]
    pub(crate) width: LineWidth,
    /// A color the user picked instead of the palette's, as `"#rrggbb"`;
    /// absent when the palette's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) color: Option<Rgb>,
    /// Whether its trace is drawn dashed (the second run of a comparison);
    /// absent when not.
    #[serde(default, skip_serializing_if = "is_false")]
    pub(crate) dashed: bool,
    /// The limits and range the user set in place of the source's; absent
    /// when the source's stand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) limits: Option<SavedLimits>,
    /// The states of an on/off or state channel whose entering is a warning, by
    /// name; absent when none is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) warning_states: Vec<String>,
    /// Those whose entering is an alarm.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) alarm_states: Vec<String>,
}

/// Returns the levels of the states of `channel`, as the user set them. A state
/// in both lists of a hand-edited file is an alarm.
pub(crate) fn state_levels(channel: &SavedChannel) -> StateLevels {
    let mut levels = StateLevels::default();
    for (states, level) in [
        (&channel.warning_states, LimitLevel::Warning),
        (&channel.alarm_states, LimitLevel::Alarm),
    ] {
        for state in states {
            levels.set(state, level);
        }
    }
    levels
}

/// Whether `value` is false, which is not written.
#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
fn is_false(value: &bool) -> bool {
    !*value
}

/// Whether `width` is the default, which is not written.
// `skip_serializing_if` passes a reference.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_normal(width: &LineWidth) -> bool {
    *width == LineWidth::Normal
}

/// A low and a high bound, either of which may be absent.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedBounds {
    /// The low bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) low: Option<f64>,
    /// The high bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) high: Option<f64>,
}

/// The limits and range of a channel, as the user set them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedLimits {
    /// The warning limits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) warning: Option<SavedBounds>,
    /// The alarm limits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) alarm: Option<SavedBounds>,
    /// The range of a gauge or bar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) range: Option<SavedBounds>,
    /// How long a value is outside before there is an alert, nanoseconds;
    /// absent when 0.
    #[serde(default, skip_serializing_if = "is_none_long")]
    pub(crate) hold_ns: u64,
}

/// Returns whether `nanos` is 0, which is not written.
#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
fn is_none_long(nanos: &u64) -> bool {
    *nanos == 0
}

impl SavedLimits {
    /// Returns the saved form of `set`.
    pub(crate) fn of(set: &LimitSet) -> Self {
        let bounds = |limits: Option<Limits>| {
            limits.map(|limits| SavedBounds {
                low: limits.low(),
                high: limits.high(),
            })
        };
        Self {
            warning: bounds(set.warning),
            alarm: bounds(set.alarm),
            range: bounds(set.range),
            hold_ns: u64::try_from(set.hold.as_nanos()).unwrap_or(u64::MAX),
        }
    }

    /// Returns the set this reads as, or `None` when it is not one a channel
    /// may have (a hand-edited file).
    pub(crate) fn to_set(self) -> Option<LimitSet> {
        let limits = |saved: Option<SavedBounds>| match saved {
            None => Ok(None),
            Some(bounds) => Limits::new(bounds.low, bounds.high).map(Some),
        };
        let set = LimitSet {
            warning: limits(self.warning).ok()?,
            alarm: limits(self.alarm).ok()?,
            range: limits(self.range).ok()?,
            hold: Duration::from_nanos(self.hold_ns),
        };
        set.check().ok().map(|()| set)
    }
}

/// A time range, in nanoseconds since the Unix epoch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SavedRange {
    /// The start.
    pub(crate) start: Timestamp,
    /// The end.
    pub(crate) end: Timestamp,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_workspace_file_with_limits_a_channel_may_not_have_opens_with_the_sources() {
        let bounds = |low, high| Some(SavedBounds { low, high });
        // An alarm inside the warning, a range with one end, and a bound of NaN.
        for saved in [
            SavedLimits {
                warning: bounds(None, Some(50.0)),
                alarm: bounds(None, Some(40.0)),
                ..SavedLimits::default()
            },
            SavedLimits {
                range: bounds(Some(0.0), None),
                ..SavedLimits::default()
            },
            SavedLimits {
                warning: bounds(Some(f64::NAN), None),
                ..SavedLimits::default()
            },
            SavedLimits {
                warning: bounds(Some(9.0), Some(1.0)),
                ..SavedLimits::default()
            },
        ] {
            assert_eq!(saved.to_set(), None, "{saved:?}");
        }
        assert!(SavedLimits {
            warning: bounds(Some(1.0), Some(5.0)),
            alarm: bounds(Some(0.0), Some(6.0)),
            range: bounds(Some(-1.0), Some(7.0)),
            hold_ns: 5_000_000_000,
        }
        .to_set()
        .is_some());
    }
}
