//! # Limits
//!
//! What a numeric channel's limits and range are: the warning and alarm limits,
//! how long a value has to be outside them for an alert, and the range a gauge
//! or bar spans, as the source says them or as the user
//! set them in the workspace. The one place that answers what level a value is
//! at, which every card, plot and table asks.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/limits.rs` | State | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`LimitSet`] | struct | the warning limits, the alarm limits, the hold time and the range of one channel |
//! | [`LimitSet::of_meta`] | fn | what a source says |
//! | [`LimitSet::level`] | fn | [`LimitLevel`] of a value: [`octant_origin::limit_level`] over the set |
//! | [`LimitSet::bounds`] | fn | every set bound with its level, for the lines and the ticks |
//! | [`LimitSet::card_range`] | fn | the range a gauge or bar spans, by the rule below |
//! | [`LimitSet::check`] | fn | whether a set is one a channel may have |
//! | [`LimitSet::from_text`] | fn | a set from the seven fields of the editor, or the first reason one is refused |
//! | [`LimitField`], [`LimitError`] | enum, struct | a field of the editor, and a reason under it |
//! | [`format_bound`] | fn | a bound as the editor shows it |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`octant_origin::ChannelMeta`], [`Limits`], [`LimitLevel`] |
//! | Used by | [`super::AppState`] (`SetChannelLimits`, `limits_of`), [`super::ChannelDisplay`] (the override), the readouts, the plots, the table and the XY view, the Selection panel, the workspace file |
//!
//! ## The range rule
//!
//! A gauge or bar spans, in this order: the channel's `range`; else its outer
//! limits, the alarm limits when both sides are set, else the warning limits
//! when both are; else the least and greatest value the channel has held, when
//! they differ. A channel with none of these has no range and stays a number.
//!
//! ## Overrides
//!
//! A set the user made in the workspace replaces the source's whole set (an
//! empty field is no bound), so what a card and a plot show is one set, never a
//! mix. Removing it brings back the source's.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use octant_origin::{limit_level, ChannelMeta, LimitLevel, Limits};
use std::time::Duration;

/// The limits and the range of one channel. Each part may be absent.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LimitSet {
    /// Outside these a value is at warning.
    pub(crate) warning: Option<Limits>,
    /// Outside these a value is at alarm; they lie beyond the warning limits.
    pub(crate) alarm: Option<Limits>,
    /// What a gauge or bar spans: both bounds.
    pub(crate) range: Option<Limits>,
    /// How long a value has to be outside before there is an alert. The color of
    /// a value is that of its level at once.
    pub(crate) hold: Duration,
}

/// The longest hold time, seconds: a day.
pub(crate) const LONGEST_HOLD: f64 = 86_400.0;

/// One of the seven fields of the limits editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LimitField {
    /// The lowest value before a warning.
    WarningLow,
    /// The highest value before a warning.
    WarningHigh,
    /// The lowest value before an alarm.
    AlarmLow,
    /// The highest value before an alarm.
    AlarmHigh,
    /// The low end of the range.
    RangeMin,
    /// The high end of the range.
    RangeMax,
    /// How long a value is outside before there is an alert, seconds.
    Hold,
}

impl LimitField {
    /// Every field, in the order the editor shows them.
    pub(crate) const ALL: [Self; 7] = [
        Self::WarningLow,
        Self::WarningHigh,
        Self::AlarmLow,
        Self::AlarmHigh,
        Self::RangeMin,
        Self::RangeMax,
        Self::Hold,
    ];

    /// Returns the field's place in [`Self::ALL`].
    pub(crate) fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|field| *field == self)
            .unwrap_or(0)
    }
}

/// Why the limits typed are refused, and under which field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LimitError {
    /// The field the reason goes under.
    pub(crate) field: LimitField,
    /// The reason, in a sentence.
    pub(crate) reason: &'static str,
}

/// Reason: a field holds text that is not a finite number.
pub(crate) const NOT_A_NUMBER: &str = "Not a number";
/// Reason: a pair of bounds is the wrong way round.
pub(crate) const LOW_ABOVE_HIGH: &str = "Must not be below the low bound";
/// Reason: an alarm low bound above the warning low bound.
pub(crate) const ALARM_LOW_INSIDE: &str = "The alarm low must not be above the warning low";
/// Reason: an alarm high bound below the warning high bound.
pub(crate) const ALARM_HIGH_INSIDE: &str = "The alarm high must not be below the warning high";
/// Reason: a range with one end only.
pub(crate) const RANGE_NEEDS_BOTH: &str = "Give both the min and the max, or neither";
/// Reason: a range whose min is not below its max.
pub(crate) const MIN_NOT_BELOW_MAX: &str = "The min must be below the max";
/// Reason: a hold time below zero or beyond [`LONGEST_HOLD`].
pub(crate) const HOLD_OUT_OF_RANGE: &str = "Give seconds, from 0 to 86400";

impl LimitSet {
    /// Returns what the source of a channel says of its limits and range.
    pub(crate) fn of_meta(meta: &ChannelMeta) -> Self {
        Self {
            warning: meta.warning,
            alarm: meta.alarm,
            range: meta.range,
            hold: Duration::ZERO,
        }
    }

    /// Returns the level of `value`.
    pub(crate) fn level(&self, value: f64) -> LimitLevel {
        limit_level(value, self.warning.as_ref(), self.alarm.as_ref())
    }

    /// Returns each set bound of the warning and alarm limits, with its level,
    /// lowest first: where the lines and the ticks go.
    pub(crate) fn bounds(&self) -> Vec<(f64, LimitLevel)> {
        let mut bounds = Vec::new();
        for (limits, level) in [
            (self.warning, LimitLevel::Warning),
            (self.alarm, LimitLevel::Alarm),
        ] {
            if let Some(limits) = limits {
                bounds.extend(limits.low().map(|low| (low, level)));
                bounds.extend(limits.high().map(|high| (high, level)));
            }
        }
        bounds.sort_by(|a, b| a.0.total_cmp(&b.0));
        bounds
    }

    /// Returns the range a gauge or bar spans, by the range rule above, given
    /// the least and greatest value the channel has held; `None` when there is
    /// none.
    pub(crate) fn card_range(&self, seen: Option<(f64, f64)>) -> Option<(f64, f64)> {
        let both = |limits: Option<Limits>| {
            limits
                .and_then(|limits| limits.low().zip(limits.high()))
                .filter(|(low, high)| low < high)
        };
        both(self.range)
            .or_else(|| both(self.alarm))
            .or_else(|| both(self.warning))
            .or_else(|| {
                seen.filter(|(low, high)| low.is_finite() && high.is_finite() && low < high)
            })
    }

    /// Checks that this is a set a channel may have: the alarm limits lie
    /// beyond the warning limits on each side, the range has both ends with the
    /// min below the max, and the hold time is a day at most.
    ///
    /// # Errors
    ///
    /// The first [`LimitError`] found.
    pub(crate) fn check(&self) -> Result<(), LimitError> {
        let error = |field, reason| Err(LimitError { field, reason });
        if let (Some(warning), Some(alarm)) = (self.warning, self.alarm) {
            if warning
                .low()
                .zip(alarm.low())
                .is_some_and(|(warning, alarm)| alarm > warning)
            {
                return error(LimitField::AlarmLow, ALARM_LOW_INSIDE);
            }
            if warning
                .high()
                .zip(alarm.high())
                .is_some_and(|(warning, alarm)| alarm < warning)
            {
                return error(LimitField::AlarmHigh, ALARM_HIGH_INSIDE);
            }
        }
        if let Some(range) = self.range {
            match (range.low(), range.high()) {
                (Some(low), Some(high)) if low.is_finite() && high.is_finite() => {
                    if low >= high {
                        return error(LimitField::RangeMax, MIN_NOT_BELOW_MAX);
                    }
                }
                (None, Some(_)) => return error(LimitField::RangeMin, RANGE_NEEDS_BOTH),
                _ => return error(LimitField::RangeMax, RANGE_NEEDS_BOTH),
            }
        }
        if self.hold.as_secs_f64() > LONGEST_HOLD {
            return error(LimitField::Hold, HOLD_OUT_OF_RANGE);
        }
        Ok(())
    }

    /// Reads a set from the texts of the seven editor fields, in the order of
    /// [`LimitField::ALL`]. An empty text is no bound.
    ///
    /// # Errors
    ///
    /// The first [`LimitError`]: a text that is not a finite number, a pair the
    /// wrong way round, or what [`Self::check`] refuses.
    pub(crate) fn from_text(texts: &[&str; 7]) -> Result<Self, LimitError> {
        let mut numbers = [None; 7];
        for field in LimitField::ALL {
            let text = texts[field.index()].trim();
            if text.is_empty() {
                continue;
            }
            match text.parse::<f64>() {
                Ok(number) if number.is_finite() => numbers[field.index()] = Some(number),
                _ => {
                    return Err(LimitError {
                        field,
                        reason: NOT_A_NUMBER,
                    })
                }
            }
        }
        let pair = |low: LimitField, high: LimitField| {
            let (lo, hi) = (numbers[low.index()], numbers[high.index()]);
            if lo.is_none() && hi.is_none() {
                return Ok(None);
            }
            Limits::new(lo, hi).map(Some).map_err(|_| LimitError {
                field: high,
                reason: LOW_ABOVE_HIGH,
            })
        };
        let warning = pair(LimitField::WarningLow, LimitField::WarningHigh)?;
        let alarm = pair(LimitField::AlarmLow, LimitField::AlarmHigh)?;
        // A range is read as typed; `check` says what is wrong with it.
        let range = match (
            numbers[LimitField::RangeMin.index()],
            numbers[LimitField::RangeMax.index()],
        ) {
            (None, None) => None,
            (min, max) => Some(Limits::new(min, max).map_err(|_| LimitError {
                field: LimitField::RangeMax,
                reason: MIN_NOT_BELOW_MAX,
            })?),
        };
        let hold = numbers[LimitField::Hold.index()].unwrap_or(0.0);
        if !(0.0..=LONGEST_HOLD).contains(&hold) {
            return Err(LimitError {
                field: LimitField::Hold,
                reason: HOLD_OUT_OF_RANGE,
            });
        }
        let set = Self {
            warning,
            alarm,
            range,
            hold: Duration::from_secs_f64(hold),
        };
        set.check()?;
        Ok(set)
    }

    /// Returns the seven texts of the editor for this set, in the order of
    /// [`LimitField::ALL`].
    pub(crate) fn texts(self) -> [String; 7] {
        let bound = |bound: Option<f64>| bound.map(format_bound).unwrap_or_default();
        let (warning, alarm, range) = (self.warning, self.alarm, self.range);
        [
            bound(warning.and_then(|limits| limits.low())),
            bound(warning.and_then(|limits| limits.high())),
            bound(alarm.and_then(|limits| limits.low())),
            bound(alarm.and_then(|limits| limits.high())),
            bound(range.and_then(|limits| limits.low())),
            bound(range.and_then(|limits| limits.high())),
            bound(Some(self.hold.as_secs_f64()).filter(|hold| *hold > 0.0)),
        ]
    }
}

/// Returns `bound` as the editor shows it: the shortest text that reads back
/// the same number.
pub(crate) fn format_bound(bound: f64) -> String {
    format!("{bound}")
}

#[cfg(test)]
mod tests;
