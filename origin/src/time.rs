//! # Time
//!
//! Defines [`Timestamp`], an absolute point in time, [`TimeRange`], the
//! inclusive range between two of them, and [`TimeUnit`], the unit of a time
//! written as a number. Lengths of time stay [`Duration`]s.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/time.rs` | Core | Arturo de los Rios | 2026-10-31 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Timestamp`] | struct | nanoseconds since the Unix epoch, signed (1678–2262) |
//! | [`Timestamp::UNIX_EPOCH`], [`Timestamp::MIN`], [`Timestamp::MAX`] | const | fixed points |
//! | [`Timestamp::from_nanos`], [`Timestamp::as_nanos`] | fn | raw conversion |
//! | [`Timestamp::saturating_from_nanos`] | fn | from `i128` nanoseconds, clamped to the range |
//! | [`Timestamp::saturating_add`], [`Timestamp::saturating_sub`] | fn | move by a `Duration`, clamped to the range |
//! | [`Timestamp::checked_add`], [`Timestamp::checked_sub`] | fn | move by a `Duration` of any length, `None` only when the result is outside the range |
//! | [`Timestamp::duration_since`] | fn | `self − earlier`, or zero when `earlier` is later |
//! | [`Timestamp::abs_diff`] | fn | distance between two timestamps |
//! | `Add<Duration>`, `Sub<Duration>` | trait impls | saturating, like the methods |
//! | [`TimeRange`] | type alias | `RangeInclusive<Timestamp>` |
//! | [`TimeUnit`] | enum | seconds to nanoseconds: the length and the symbol of each |
//!
//! With the `serde` feature, a timestamp (de)serializes as its integer
//! nanoseconds, and a [`TimeRange`] as `{ "start": …, "end": … }`.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std`; `serde` (optional feature) |
//! | Used by | [`crate::channel`] (sample times), [`crate::channel_set`] (extent), [`crate::time_window`] (extent, visible range, cursor), [`crate::lod`] (range queries); in the app: the plot's time scale, lanes and header, and the `SetVisibleRange` intent |
//!
//! ## Model
//!
//! A timestamp is an absolute instant; a duration is a length. Mixing them
//! is only allowed where it means something:
//!
//! ```mermaid
//! flowchart LR
//!     t1["Timestamp"] -- "± Duration" --> t2["Timestamp"]
//!     t2 -- "duration_since(t1)" --> d["Duration"]
//!     t1 & t2 -- "..=" --> r["TimeRange"]
//! ```
//!
//! Data recorded without a wall clock is placed relative to
//! [`Timestamp::UNIX_EPOCH`], so "2 s from the start" is simply
//! `UNIX_EPOCH + 2 s`. No operation panics or wraps: the operators and the
//! `saturating_` functions clamp to [`Timestamp::MIN`] and
//! [`Timestamp::MAX`], and the `checked_` functions return `None` when the
//! result is outside them.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::ops::{Add, RangeInclusive, Sub};
use std::time::Duration;

/// An inclusive range of [`Timestamp`]s.
pub type TimeRange = RangeInclusive<Timestamp>;

/// An absolute point in time: signed nanoseconds since the Unix epoch
/// (1970-01-01T00:00:00Z).
///
/// The `i64` range covers the years 1678 to 2262 at nanosecond resolution.
///
/// # Examples
///
/// ```
/// use octant_origin::Timestamp;
/// use std::time::Duration;
///
/// let start = Timestamp::UNIX_EPOCH + Duration::from_secs(2);
/// let later = start + Duration::from_millis(500);
/// assert_eq!(later.duration_since(start), Duration::from_millis(500));
/// assert_eq!(start.duration_since(later), Duration::ZERO, "never negative");
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(transparent)
)]
pub struct Timestamp(i64);

impl Timestamp {
    /// 1970-01-01T00:00:00Z, the zero point; also where data without a wall
    /// clock starts.
    pub const UNIX_EPOCH: Self = Self(0);
    /// The earliest representable instant.
    pub const MIN: Self = Self(i64::MIN);
    /// The latest representable instant.
    pub const MAX: Self = Self(i64::MAX);

    /// Creates a timestamp `nanos` nanoseconds after the epoch (before it when
    /// negative).
    #[must_use]
    pub const fn from_nanos(nanos: i64) -> Self {
        Self(nanos)
    }

    /// Creates a timestamp `nanos` nanoseconds after the epoch, saturating at
    /// [`Timestamp::MIN`] and [`Timestamp::MAX`] when `nanos` is out of range.
    ///
    /// # Examples
    ///
    /// ```
    /// use octant_origin::Timestamp;
    ///
    /// assert_eq!(Timestamp::saturating_from_nanos(5), Timestamp::from_nanos(5));
    /// assert_eq!(Timestamp::saturating_from_nanos(i128::MAX), Timestamp::MAX);
    /// assert_eq!(Timestamp::saturating_from_nanos(i128::MIN), Timestamp::MIN);
    /// ```
    #[must_use]
    pub fn saturating_from_nanos(nanos: i128) -> Self {
        // Clamped to the `i64` range first, so the conversion cannot fail.
        let clamped = nanos.clamp(i128::from(i64::MIN), i128::from(i64::MAX));
        Self(i64::try_from(clamped).unwrap_or_default())
    }

    /// Returns the nanoseconds since the epoch.
    #[must_use]
    pub const fn as_nanos(self) -> i64 {
        self.0
    }

    /// Returns `self + duration`, or `None` past [`Timestamp::MAX`]. Done in
    /// `i128`, so a duration longer than `i64::MAX` nanoseconds still moves a
    /// timestamp whose result is in range.
    #[must_use]
    pub fn checked_add(self, duration: Duration) -> Option<Self> {
        let nanos = i128::try_from(duration.as_nanos()).ok()?;
        let moved = i128::from(self.0).checked_add(nanos)?;
        i64::try_from(moved).ok().map(Self)
    }

    /// Returns `self − duration`, or `None` before [`Timestamp::MIN`]. Done in
    /// `i128`, like [`Timestamp::checked_add`].
    #[must_use]
    pub fn checked_sub(self, duration: Duration) -> Option<Self> {
        let nanos = i128::try_from(duration.as_nanos()).ok()?;
        let moved = i128::from(self.0).checked_sub(nanos)?;
        i64::try_from(moved).ok().map(Self)
    }

    /// Returns `self + duration`, clamped to [`Timestamp::MAX`].
    #[must_use]
    pub fn saturating_add(self, duration: Duration) -> Self {
        self.checked_add(duration).unwrap_or(Self::MAX)
    }

    /// Returns `self − duration`, clamped to [`Timestamp::MIN`].
    #[must_use]
    pub fn saturating_sub(self, duration: Duration) -> Self {
        self.checked_sub(duration).unwrap_or(Self::MIN)
    }

    /// Returns how long after `earlier` this timestamp is, or
    /// [`Duration::ZERO`] when `earlier` is actually later.
    #[must_use]
    pub fn duration_since(self, earlier: Self) -> Duration {
        if self <= earlier {
            Duration::ZERO
        } else {
            self.abs_diff(earlier)
        }
    }

    /// Returns the distance between `self` and `other`, in either order.
    #[must_use]
    pub fn abs_diff(self, other: Self) -> Duration {
        Duration::from_nanos(self.0.abs_diff(other.0))
    }
}

impl Add<Duration> for Timestamp {
    type Output = Self;

    /// Saturating: see [`Timestamp::saturating_add`].
    fn add(self, duration: Duration) -> Self {
        self.saturating_add(duration)
    }
}

impl Sub<Duration> for Timestamp {
    type Output = Self;

    /// Saturating: see [`Timestamp::saturating_sub`].
    fn sub(self, duration: Duration) -> Self {
        self.saturating_sub(duration)
    }
}

/// The unit of a time that a file or a device writes as a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeUnit {
    /// Seconds.
    Seconds,
    /// Milliseconds.
    Milliseconds,
    /// Microseconds.
    Microseconds,
    /// Nanoseconds.
    Nanoseconds,
}

impl TimeUnit {
    /// The units, the longest first.
    pub const ALL: [Self; 4] = [
        Self::Seconds,
        Self::Milliseconds,
        Self::Microseconds,
        Self::Nanoseconds,
    ];

    /// Returns how many nanoseconds the unit is.
    #[must_use]
    pub const fn nanos(self) -> i64 {
        match self {
            Self::Seconds => 1_000_000_000,
            Self::Milliseconds => 1_000_000,
            Self::Microseconds => 1_000,
            Self::Nanoseconds => 1,
        }
    }

    /// Returns the unit's symbol in letters that every file can hold: `s`,
    /// `ms`, `us` or `ns`.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Seconds => "s",
            Self::Milliseconds => "ms",
            Self::Microseconds => "us",
            Self::Nanoseconds => "ns",
        }
    }

    /// Returns the unit whose [`symbol`](Self::symbol) is `symbol`.
    ///
    /// # Examples
    ///
    /// ```
    /// use octant_origin::TimeUnit;
    ///
    /// assert_eq!(TimeUnit::from_symbol("us"), Some(TimeUnit::Microseconds));
    /// assert_eq!(TimeUnit::from_symbol("min"), None);
    /// ```
    #[must_use]
    pub fn from_symbol(symbol: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|unit| unit.symbol() == symbol)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// 2026-10-31T00:00:00Z.
    const RECENT: Timestamp = Timestamp::from_nanos(1_793_404_800_000_000_000);

    #[test]
    fn a_timestamp_saturates_at_both_ends() {
        assert_eq!(
            Timestamp::saturating_from_nanos(7),
            Timestamp::from_nanos(7)
        );
        assert_eq!(
            Timestamp::saturating_from_nanos(-7),
            Timestamp::from_nanos(-7)
        );
        assert_eq!(
            Timestamp::saturating_from_nanos(i128::from(i64::MAX) + 1),
            Timestamp::MAX
        );
        assert_eq!(
            Timestamp::saturating_from_nanos(i128::from(i64::MIN) - 1),
            Timestamp::MIN
        );
    }

    #[test]
    fn epoch_is_zero_and_the_default() {
        assert_eq!(Timestamp::UNIX_EPOCH.as_nanos(), 0);
        assert_eq!(Timestamp::default(), Timestamp::UNIX_EPOCH);
    }

    #[test]
    fn adding_and_subtracting_durations_moves_by_exactly_that_much() {
        let later = RECENT + Duration::from_millis(1_500);
        assert_eq!(later.as_nanos() - RECENT.as_nanos(), 1_500_000_000);
        assert_eq!(later - Duration::from_millis(1_500), RECENT);
    }

    #[test]
    fn timestamps_before_the_epoch_are_negative() {
        let before = Timestamp::UNIX_EPOCH - Duration::from_secs(1);
        assert_eq!(before.as_nanos(), -1_000_000_000);
        assert!(before < Timestamp::UNIX_EPOCH);
    }

    #[test]
    fn arithmetic_saturates_at_the_ends_of_the_range() {
        assert_eq!(Timestamp::MAX + Duration::from_nanos(1), Timestamp::MAX);
        assert_eq!(Timestamp::MIN - Duration::from_nanos(1), Timestamp::MIN);
        assert_eq!(Timestamp::MAX.checked_add(Duration::from_nanos(1)), None);
        assert_eq!(Timestamp::MIN.checked_sub(Duration::from_nanos(1)), None);
        assert_eq!(Timestamp::UNIX_EPOCH.checked_add(Duration::MAX), None);
        assert_eq!(Timestamp::UNIX_EPOCH + Duration::MAX, Timestamp::MAX);
    }

    #[test]
    fn a_duration_longer_than_i64_nanoseconds_moves_a_timestamp_in_range() {
        let half = Duration::from_nanos(1_u64 << 63);
        assert_eq!(
            Timestamp::MIN.checked_add(half),
            Some(Timestamp::UNIX_EPOCH)
        );
        assert_eq!(
            Timestamp::MAX.checked_sub(half),
            Some(Timestamp::from_nanos(-1))
        );
        assert_eq!(Timestamp::MIN + half, Timestamp::UNIX_EPOCH);
        assert_eq!(Timestamp::MAX - half, Timestamp::from_nanos(-1));
        let whole = Duration::from_nanos(u64::MAX);
        assert_eq!(Timestamp::MIN.checked_add(whole), Some(Timestamp::MAX));
        assert_eq!(Timestamp::MAX.checked_sub(whole), Some(Timestamp::MIN));
        assert_eq!(Timestamp::UNIX_EPOCH.checked_add(half), None);
        assert_eq!(Timestamp::UNIX_EPOCH.checked_sub(whole), None);
    }

    #[test]
    fn duration_since_is_never_negative() {
        let later = RECENT + Duration::from_secs(3);
        assert_eq!(later.duration_since(RECENT), Duration::from_secs(3));
        assert_eq!(RECENT.duration_since(later), Duration::ZERO);
        assert_eq!(RECENT.abs_diff(later), Duration::from_secs(3));
        assert_eq!(
            Timestamp::MAX.duration_since(Timestamp::MIN),
            Duration::from_nanos(u64::MAX)
        );
    }

    #[cfg(feature = "serde")]
    #[test]
    fn timestamps_serialize_as_integer_nanoseconds() {
        assert_eq!(
            serde_json::to_string(&RECENT).unwrap(),
            "1793404800000000000"
        );
        let range: TimeRange = serde_json::from_str(r#"{"start":1,"end":2}"#).unwrap();
        assert_eq!(range, Timestamp::from_nanos(1)..=Timestamp::from_nanos(2));
    }

    proptest! {
        /// Moving forward and back by the same duration returns to the start,
        /// whenever neither step saturates.
        #[test]
        fn add_then_sub_round_trips(nanos in any::<i64>(), step in 0_u64..u64::MAX / 4) {
            let start = Timestamp::from_nanos(nanos);
            let step = Duration::from_nanos(step);
            if let Some(moved) = start.checked_add(step) {
                prop_assert_eq!(moved - step, start);
                prop_assert_eq!(moved.duration_since(start), step);
            }
        }

        /// `duration_since` agrees with `abs_diff` when ordered and is zero
        /// otherwise.
        #[test]
        fn duration_since_matches_abs_diff(a in any::<i64>(), b in any::<i64>()) {
            let (a, b) = (Timestamp::from_nanos(a), Timestamp::from_nanos(b));
            if a >= b {
                prop_assert_eq!(a.duration_since(b), a.abs_diff(b));
            } else {
                prop_assert_eq!(a.duration_since(b), Duration::ZERO);
            }
        }
    }

    #[test]
    fn a_unit_is_found_by_its_symbol_and_each_is_a_thousand_of_the_next() {
        for unit in TimeUnit::ALL {
            assert_eq!(TimeUnit::from_symbol(unit.symbol()), Some(unit));
        }
        for pair in TimeUnit::ALL.windows(2) {
            assert_eq!(pair[0].nanos(), 1_000 * pair[1].nanos());
        }
        assert_eq!(TimeUnit::from_symbol("min"), None);
    }
}
