//! # Channel Metadata
//!
//! Defines [`ChannelMeta`], what is known about a channel beyond its samples,
//! [`Limits`], a range of values, [`ChannelKind`], what a channel's values
//! mean, and [`ChannelDescription`], what a device says one of its channels is.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/channel_meta.rs` | Core | Arturo de los Rios | 2026-10-31 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ChannelMeta`] | struct | unit, description, warning and alarm limits and display range; all optional |
//! | [`Limits`] | struct | optional low and high bounds, `low <= high` |
//! | [`Limits::new`] | fn | validates the bounds |
//! | [`Limits::range`] | fn | a display range: both bounds, finite, `min < max` |
//! | [`ChannelKind`] | enum | `Number` (the default), `Boolean`, or `State` with its labels |
//! | [`ChannelDescription`] | struct | a device channel's kind, limits and range |
//! | [`Limits::contains`] | fn | `true` when a value is within both bounds |
//! | [`InvalidLimits`] | struct | error for a low bound above the high bound, or a `NaN` bound |
//! | [`LimitLevel`] | enum | `Normal`, `Warning` or `Alarm`: how far out a value is |
//! | [`limit_level`] | fn | the one limit check: a value against the warning and alarm limits |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std` only |
//! | Used by | [`crate::channel`] (each channel carries one), [`crate::csv`] (sets it per column); not used by the app yet |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::fmt;
use std::sync::Arc;

/// What is known about a channel beyond its samples. Every field is optional.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelMeta {
    /// Display unit of every value, such as `"bar"` or `"°C"`.
    pub unit: Option<String>,
    /// What the channel measures, in a sentence.
    pub description: Option<String>,
    /// The warning limits: a value outside them is worth a look.
    pub warning: Option<Limits>,
    /// The alarm limits: a value outside them is out of bounds. On each
    /// side they lie beyond the warning limits.
    pub alarm: Option<Limits>,
    /// The range a gauge or a bar spans: both bounds, `min < max`.
    pub range: Option<Limits>,
}

/// What a channel's values mean.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ChannelKind {
    /// Numbers.
    #[default]
    Number,
    /// On or off: 0 or 1.
    Boolean,
    /// One of a list of named states; the code is the position in the list.
    State(Arc<[String]>),
}

/// What a device says one of its channels is: the kind, the two limit levels
/// and the display range. A device file gives one per channel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelDescription {
    /// What the values mean.
    pub kind: ChannelKind,
    /// The warning limits.
    pub warning: Option<Limits>,
    /// The alarm limits.
    pub alarm: Option<Limits>,
    /// The display range.
    pub range: Option<Limits>,
}

// A description that has been validated holds only finite bounds, so equality
// is reflexive for every description a device gives.
impl Eq for ChannelDescription {}

/// The range a channel's values are expected to stay in. Either bound may be
/// absent.
///
/// # Examples
///
/// ```
/// use octant_origin::Limits;
///
/// let limits = Limits::new(Some(0.0), Some(30.0)).unwrap();
/// assert!(limits.contains(24.3));
/// assert!(!limits.contains(31.0));
/// assert!(Limits::new(Some(5.0), Some(1.0)).is_err());
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// Lowest expected value, inclusive.
    low: Option<f64>,
    /// Highest expected value, inclusive.
    high: Option<f64>,
}

impl Limits {
    /// Creates limits from optional bounds.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidLimits`] when a bound is `NaN`, or when `low` is
    /// above `high`.
    pub fn new(low: Option<f64>, high: Option<f64>) -> Result<Self, InvalidLimits> {
        let is_nan = |bound: Option<f64>| bound.is_some_and(f64::is_nan);
        if is_nan(low) || is_nan(high) {
            return Err(InvalidLimits);
        }
        if let (Some(low), Some(high)) = (low, high) {
            if low > high {
                return Err(InvalidLimits);
            }
        }
        Ok(Self { low, high })
    }

    /// Creates a display range: both bounds, finite, `min < max`.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidLimits`] when a bound is not finite or `min` is not
    /// below `max`.
    pub fn range(min: f64, max: f64) -> Result<Self, InvalidLimits> {
        if !min.is_finite() || !max.is_finite() || min >= max {
            return Err(InvalidLimits);
        }
        Ok(Self {
            low: Some(min),
            high: Some(max),
        })
    }

    /// Returns the lowest expected value, if bounded below.
    #[must_use]
    pub fn low(&self) -> Option<f64> {
        self.low
    }

    /// Returns the highest expected value, if bounded above.
    #[must_use]
    pub fn high(&self) -> Option<f64> {
        self.high
    }

    /// Returns `true` when `value` is within both bounds (inclusive). `NaN`
    /// is never within limits.
    #[must_use]
    pub fn contains(&self, value: f64) -> bool {
        !value.is_nan()
            && self.low.is_none_or(|low| value >= low)
            && self.high.is_none_or(|high| value <= high)
    }
}

/// How far out of its limits a value is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum LimitLevel {
    /// Inside the warning limits, or no limit says otherwise.
    #[default]
    Normal,
    /// Outside the warning limits.
    Warning,
    /// Outside the alarm limits.
    Alarm,
}

/// Returns how far out of its limits `value` is: [`LimitLevel::Alarm`] when it
/// is outside the `alarm` limits, else [`LimitLevel::Warning`] when it is
/// outside the `warning` limits, else [`LimitLevel::Normal`]. A bound that is
/// not set limits nothing on its side, limits are inclusive, and `NaN` is
/// normal: it is no reading, not a bad one.
///
/// # Examples
///
/// ```
/// use octant_origin::{limit_level, LimitLevel, Limits};
///
/// let warning = Limits::new(Some(0.0), Some(30.0)).unwrap();
/// let alarm = Limits::new(Some(-5.0), Some(40.0)).unwrap();
/// assert_eq!(limit_level(20.0, Some(&warning), Some(&alarm)), LimitLevel::Normal);
/// assert_eq!(limit_level(35.0, Some(&warning), Some(&alarm)), LimitLevel::Warning);
/// assert_eq!(limit_level(41.0, Some(&warning), Some(&alarm)), LimitLevel::Alarm);
/// ```
#[must_use]
pub fn limit_level(value: f64, warning: Option<&Limits>, alarm: Option<&Limits>) -> LimitLevel {
    if value.is_nan() {
        return LimitLevel::Normal;
    }
    let outside = |limits: Option<&Limits>| limits.is_some_and(|limits| !limits.contains(value));
    if outside(alarm) {
        LimitLevel::Alarm
    } else if outside(warning) {
        LimitLevel::Warning
    } else {
        LimitLevel::Normal
    }
}

/// Limits whose low bound is above the high bound, or with a `NaN` bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidLimits;

impl fmt::Display for InvalidLimits {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("limits must be numbers with low <= high")
    }
}

impl std::error::Error for InvalidLimits {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_check_by_side_level_missing_bound_and_nan() {
        let limits = |low, high| Some(Limits::new(low, high).unwrap());
        let warning = limits(Some(10.0), Some(20.0));
        let alarm = limits(Some(0.0), Some(30.0));
        // value, warning, alarm, level
        let table = [
            (15.0, warning, alarm, LimitLevel::Normal),
            (10.0, warning, alarm, LimitLevel::Normal),
            (20.0, warning, alarm, LimitLevel::Normal),
            (9.9, warning, alarm, LimitLevel::Warning),
            (20.1, warning, alarm, LimitLevel::Warning),
            (0.0, warning, alarm, LimitLevel::Warning),
            (30.0, warning, alarm, LimitLevel::Warning),
            (-0.1, warning, alarm, LimitLevel::Alarm),
            (30.1, warning, alarm, LimitLevel::Alarm),
            // No limits at all.
            (1e300, None, None, LimitLevel::Normal),
            // One level only.
            (25.0, warning, None, LimitLevel::Warning),
            (25.0, None, alarm, LimitLevel::Normal),
            (35.0, None, alarm, LimitLevel::Alarm),
            // A missing bound limits nothing on its side.
            (-1e300, limits(None, Some(20.0)), None, LimitLevel::Normal),
            (21.0, limits(None, Some(20.0)), None, LimitLevel::Warning),
            (9.0, limits(Some(10.0), None), None, LimitLevel::Warning),
            (1e300, limits(Some(10.0), None), None, LimitLevel::Normal),
            // The alarm is the stronger level even with no warning.
            (-1.0, None, alarm, LimitLevel::Alarm),
        ];
        for (value, warning, alarm, level) in table {
            assert_eq!(
                limit_level(value, warning.as_ref(), alarm.as_ref()),
                level,
                "{value} against {warning:?} and {alarm:?}"
            );
        }
        // NaN is no reading: normal against anything.
        assert_eq!(
            limit_level(f64::NAN, warning.as_ref(), alarm.as_ref()),
            LimitLevel::Normal
        );
        assert!(
            LimitLevel::Alarm > LimitLevel::Warning && LimitLevel::Warning > LimitLevel::Normal
        );
    }

    #[test]
    fn metadata_defaults_to_nothing_known() {
        let meta = ChannelMeta::default();
        assert_eq!(meta.unit, None);
        assert_eq!(meta.description, None);
        assert_eq!(meta.warning, None);
        assert_eq!(meta.alarm, None);
        assert_eq!(meta.range, None);
    }

    #[test]
    fn bounds_are_inclusive_and_either_may_be_absent() {
        let both = Limits::new(Some(0.0), Some(10.0)).unwrap();
        assert!(both.contains(0.0) && both.contains(10.0));
        assert!(!both.contains(-0.1) && !both.contains(10.1));
        let above_only = Limits::new(Some(0.0), None).unwrap();
        assert!(above_only.contains(1e300));
        let unbounded = Limits::new(None, None).unwrap();
        assert!(unbounded.contains(-1e300));
        assert_eq!(both.low(), Some(0.0));
        assert_eq!(both.high(), Some(10.0));
    }

    #[test]
    fn inverted_or_nan_bounds_are_rejected() {
        assert_eq!(Limits::new(Some(2.0), Some(1.0)), Err(InvalidLimits));
        assert_eq!(Limits::new(Some(f64::NAN), None), Err(InvalidLimits));
        assert!(
            Limits::new(Some(1.0), Some(1.0)).is_ok(),
            "a single point is valid"
        );
    }

    #[test]
    fn a_range_has_two_finite_bounds_with_min_below_max() {
        let range = Limits::range(0.0, 30_000.0).unwrap();
        assert_eq!((range.low(), range.high()), (Some(0.0), Some(30_000.0)));
        assert_eq!(Limits::range(1.0, 1.0), Err(InvalidLimits));
        assert_eq!(Limits::range(2.0, 1.0), Err(InvalidLimits));
        assert_eq!(Limits::range(0.0, f64::INFINITY), Err(InvalidLimits));
        assert_eq!(Limits::range(f64::NAN, 1.0), Err(InvalidLimits));
    }

    #[test]
    fn a_channel_is_a_number_unless_it_says_otherwise() {
        assert_eq!(ChannelKind::default(), ChannelKind::Number);
        let description = ChannelDescription::default();
        assert_eq!(description.kind, ChannelKind::Number);
        assert_eq!(description.warning, None);
    }

    #[test]
    fn nan_values_are_never_within_limits() {
        assert!(!Limits::new(None, None).unwrap().contains(f64::NAN));
    }
}
