//! # ISO 8601 Date-Times
//!
//! Reads a written date and time as a [`Timestamp`].
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/csv/iso8601.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`parse_iso8601`] | fn | `2026-11-08T14:03:22.125Z` to a [`Timestamp`] |
//! | `parse_date`, `parse_time_of_day` | fn | `2026-11-08` and `14:03:22.125Z` alone, in nanoseconds |
//!
//! ## Design
//!
//! The text is taken from the front, a field at a time, each checked for its range
//! as it is taken; what is left when the last one was taken must be nothing.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Timestamp`] |
//! | Used by | `times.rs`; `fuzz/fuzz_targets/iso8601.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::Timestamp;

/// Nanoseconds in a second.
const SECOND: i64 = 1_000_000_000;

/// Nanoseconds in a day.
pub(super) const DAY: i64 = 86_400 * SECOND;

/// Parses ISO 8601 date-times: `YYYY-MM-DD`, then `T` or a space,
/// `HH:MM[:SS[.fraction]]`, then optionally `Z` or `±HH[:MM]`. Without an
/// offset the time is taken as UTC.
///
/// # Examples
///
/// ```
/// use octant_origin::csv::parse_iso8601;
///
/// let time = parse_iso8601("1970-01-02T00:00:01.5Z").unwrap();
/// assert_eq!(time.as_nanos(), 86_401_500_000_000);
/// assert_eq!(parse_iso8601("1970-01-01T01:00:00+01:00").unwrap().as_nanos(), 0);
/// assert!(parse_iso8601("yesterday").is_none());
/// ```
#[must_use]
pub fn parse_iso8601(text: &str) -> Option<Timestamp> {
    let mut left = Left(text.as_bytes());
    let mut nanos = left.date()?.checked_mul(DAY)?;
    if !left.is_empty() {
        left.one_of(b"T ")?;
        nanos = nanos.checked_add(left.time_of_day()? - left.offset()?)?;
    }
    left.is_empty().then(|| Timestamp::from_nanos(nanos))
}

/// Parses a date alone, `YYYY-MM-DD`: the nanoseconds from 1970 to its
/// midnight in UTC.
pub(super) fn parse_date(text: &str) -> Option<i64> {
    let mut left = Left(text.as_bytes());
    let days = left.date()?;
    left.is_empty().then(|| days.checked_mul(DAY))?
}

/// Parses a time of day alone, `HH:MM[:SS[.fraction]]` and optionally its
/// offset: the nanoseconds from the midnight of its date in UTC.
pub(super) fn parse_time_of_day(text: &str) -> Option<i64> {
    let mut left = Left(text.as_bytes());
    let nanos = left.time_of_day()? - left.offset()?;
    left.is_empty().then_some(nanos)
}

/// What is left to read of a date-time.
struct Left<'a>(&'a [u8]);

impl Left<'_> {
    /// Whether everything was read.
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Takes the next byte if it is one of `these`.
    fn one_of(&mut self, these: &[u8]) -> Option<u8> {
        let (first, rest) = self.0.split_first()?;
        these.contains(first).then(|| {
            self.0 = rest;
            *first
        })
    }

    /// Takes the next digit.
    fn digit(&mut self) -> Option<i64> {
        self.one_of(b"0123456789")
            .map(|digit| i64::from(digit - b'0'))
    }

    /// Takes a number of `digits` digits that is at most `most`.
    fn number(&mut self, digits: usize, most: i64) -> Option<i64> {
        let number = (0..digits).try_fold(0, |number, _| Some(number * 10 + self.digit()?))?;
        (number <= most).then_some(number)
    }

    /// Takes a date, as days since 1970-01-01.
    fn date(&mut self) -> Option<i64> {
        let year = self.number(4, 9_999)?;
        self.one_of(b"-")?;
        let month = self.number(2, 12)?;
        self.one_of(b"-")?;
        let day = self.number(2, days_in_month(year, month))?;
        (month > 0 && day > 0).then(|| days_from_civil(year, month, day))
    }

    /// Takes a time of day, in nanoseconds; its seconds may be left out.
    fn time_of_day(&mut self) -> Option<i64> {
        let hours = self.number(2, 23)?;
        self.one_of(b":")?;
        let minutes = self.number(2, 59)?;
        let mut nanos = (hours * 60 + minutes) * 60 * SECOND;
        if self.one_of(b":").is_some() {
            // A leap second is the second after 59.
            nanos += self.number(2, 60)? * SECOND;
            if self.one_of(b".,").is_some() {
                nanos += self.fraction()?;
            }
        }
        Some(nanos)
    }

    /// Takes the digits after the point of a second, in nanoseconds; those
    /// past a nanosecond are dropped.
    fn fraction(&mut self) -> Option<i64> {
        let mut place = SECOND / 10;
        let mut nanos = self.digit()? * place;
        while let Some(digit) = self.digit() {
            place /= 10;
            nanos += digit * place;
        }
        Some(nanos)
    }

    /// Takes the offset from UTC, in nanoseconds: `Z` or nothing, or a sign
    /// with `HH`, `HHMM` or `HH:MM`.
    fn offset(&mut self) -> Option<i64> {
        if self.is_empty() || self.one_of(b"Zz").is_some() {
            return Some(0);
        }
        let sign = if self.one_of(b"+-")? == b'-' { -1 } else { 1 };
        let mut minutes = self.number(2, 23)? * 60;
        if !self.is_empty() {
            self.one_of(b":");
            minutes += self.number(2, 59)?;
        }
        Some(sign * minutes * 60 * SECOND)
    }
}

/// Days in `month` (1 to 12) of `year`, in the proleptic Gregorian calendar.
fn days_in_month(year: i64, month: i64) -> i64 {
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days from 1970-01-01 to a proleptic Gregorian date (Howard Hinnant's
/// algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}
