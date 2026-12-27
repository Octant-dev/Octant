//! # The Time Column
//!
//! Which column holds the times of the rows, how they are written, and reading
//! them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/csv/times.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `Times` | struct | where the times are and how they are written: `of` tells it from the headers and the first cells, `read` reads the time of a row |
//! | [`TimeFormat`] | enum | how the times are written: `of` tells it from a header and a cell, `read` reads a cell |
//! | `Name` | struct | a header as its words and the unit after them |
//! | `over_midnights` | fn | times of day alone, each put on its day |
//! | `time_column` | fn | the position of the time column among the headers |
//!
//! ## Design
//!
//! Loggers and spreadsheets often write the date and the time of day in two
//! columns. The date alone is a time too, the midnight, so such a file would open
//! with every row of a day at the same time: the two are read as one.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `iso8601.rs`, `text.rs`, [`Timestamp`], [`TimeUnit`] |
//! | Used by | `layout.rs`, `parse.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::iso8601::{parse_date, parse_iso8601, parse_time_of_day, DAY};
use super::text::Dialect;
use crate::{TimeUnit, Timestamp};
use std::borrow::Cow;

/// Where the times of the rows are, and how they are written.
#[derive(Clone, Copy, Debug)]
pub(super) struct Times {
    /// Position of the time column; of the date when the time of day is apart.
    column: usize,
    /// Position of the time of day, when it is in a column of its own.
    time_of_day: Option<usize>,
    /// How the times are written.
    pub(super) format: TimeFormat,
}

impl Times {
    /// Returns the times of the file with these column `headers`, whose first
    /// cells that are not empty are `firsts`.
    pub(super) fn of(headers: &[String], firsts: &[String]) -> Self {
        let column = time_column(headers);
        let format = TimeFormat::of(&headers[column], &firsts[column]);
        // Another column that is a time by its name and holds what is missing.
        let other = |holds: fn(&str) -> Option<i64>| {
            [Name::is_time, Name::has_time].iter().find_map(|rule| {
                (0..headers.len()).find(|&position| {
                    position != column
                        && rule(&Name::of(&headers[position]))
                        && holds(&firsts[position]).is_some()
                })
            })
        };
        let apart = if parse_date(&firsts[column]).is_some() {
            other(parse_time_of_day).map(|time_of_day| (column, time_of_day))
        } else if parse_time_of_day(&firsts[column]).is_some() {
            other(parse_date).map(|date| (date, column))
        } else {
            None
        };
        match apart {
            Some((date, time_of_day)) => Self {
                column: date,
                time_of_day: Some(time_of_day),
                format: TimeFormat::Iso8601,
            },
            None => Self {
                column,
                time_of_day: None,
                format,
            },
        }
    }

    /// Whether the column at `position` holds times, not values.
    pub(super) fn holds(&self, position: usize) -> bool {
        position == self.column || Some(position) == self.time_of_day
    }

    /// Returns the header of the time column, or of the two.
    pub(super) fn name(&self, headers: &[String]) -> String {
        let name = &headers[self.column];
        self.time_of_day.map_or_else(
            || name.clone(),
            |time_of_day| format!("{name} and {}", headers[time_of_day]),
        )
    }

    /// Reads the time of the row with these `fields`, if it has one.
    pub(super) fn read(&self, dialect: Dialect, fields: &[Cow<'_, str>]) -> Option<Timestamp> {
        let cell = dialect.cell(fields.get(self.column)?);
        let Some(time_of_day) = self.time_of_day else {
            return self.format.read(&cell);
        };
        let time_of_day = parse_time_of_day(&dialect.cell(fields.get(time_of_day)?))?;
        let nanos = parse_date(&cell)?.checked_add(time_of_day)?;
        Some(Timestamp::from_nanos(nanos))
    }
}

/// Returns the unit that `word`, in lower case, is a name of.
fn unit_named(word: &str) -> Option<TimeUnit> {
    match word {
        "s" | "sec" | "secs" | "second" | "seconds" => Some(TimeUnit::Seconds),
        "ms" | "msec" | "millis" | "millisecond" | "milliseconds" => Some(TimeUnit::Milliseconds),
        // The micro sign and the Greek letter look the same.
        "us" | "µs" | "μs" | "usec" | "micros" | "microsecond" | "microseconds" => {
            Some(TimeUnit::Microseconds)
        }
        "ns" | "nsec" | "nanos" | "nanosecond" | "nanoseconds" => Some(TimeUnit::Nanoseconds),
        _ => None,
    }
}

/// Returns the unit that an integer time is of by its size, as a time since
/// 1970; anything else is seconds.
fn unit_of_size(time: &str) -> TimeUnit {
    match time.parse::<i64>().map_or(0, i64::unsigned_abs) {
        100_000_000_000_000_000.. => TimeUnit::Nanoseconds,
        100_000_000_000_000.. => TimeUnit::Microseconds,
        100_000_000_000.. => TimeUnit::Milliseconds,
        _ => TimeUnit::Seconds,
    }
}

/// How the time column was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeFormat {
    /// Numbers of a unit since the Unix epoch. Relative times (starting near
    /// zero) are read the same way and so start at the epoch.
    Number(TimeUnit),
    /// ISO 8601 date and time, UTC unless an offset is given.
    Iso8601,
    /// A time of day with no date, such as `14:03:22`: from the midnight
    /// before the first row, which stands at the Unix epoch.
    TimeOfDay,
}

impl TimeFormat {
    /// Returns how the times of a column are written, from its header and its
    /// first cell that is not empty (empty when there is none).
    fn of(header: &str, first: &str) -> Self {
        if first.parse::<f64>().is_err() && parse_iso8601(first).is_some() {
            return Self::Iso8601;
        }
        if parse_time_of_day(first).is_some() {
            return Self::TimeOfDay;
        }
        let named = Name::of(header).unit;
        Self::Number(named.unwrap_or_else(|| unit_of_size(first)))
    }

    /// Reads the time in `cell`, if it is one.
    pub(super) fn read(self, cell: &str) -> Option<Timestamp> {
        match self {
            Self::Number(unit) => scaled(cell, unit.nanos()).map(Timestamp::from_nanos),
            Self::Iso8601 => parse_iso8601(cell),
            Self::TimeOfDay => parse_time_of_day(cell).map(Timestamp::from_nanos),
        }
    }
}

/// Puts `times`, times of day in the order of their rows, each on its day: one
/// that is more than half a day before the one above it is the next day's, and
/// one that is as much after it, the day before's.
pub(super) fn over_midnights(times: &mut [Timestamp]) {
    let (mut days, mut above) = (0_i64, None);
    for time in times {
        let in_day = time.as_nanos();
        let step = above.map_or(0, |above| in_day - above);
        if step < -DAY / 2 {
            days += 1;
        } else if step > DAY / 2 {
            days -= 1;
        }
        above = Some(in_day);
        *time = Timestamp::from_nanos(days.saturating_mul(DAY).saturating_add(in_day));
    }
}

/// A column header as its words, in lower case, and the unit it ends with.
///
/// A word ends at anything but a letter or a digit, and before a capital that
/// follows a small letter: `time_ms`, `t [ms]`, `time (ms)` and `TimeMS` all
/// end with a word that is a unit.
struct Name {
    /// The words, without the unit.
    words: Vec<String>,
    /// The unit, when the last of several words is one.
    unit: Option<TimeUnit>,
}

impl Name {
    /// Splits `header` into its words.
    fn of(header: &str) -> Self {
        let mut words = vec![String::new()];
        let mut after_small = false;
        for character in header.chars() {
            if !character.is_alphanumeric() || (after_small && character.is_uppercase()) {
                words.push(String::new());
            }
            if let (true, Some(word)) = (character.is_alphanumeric(), words.last_mut()) {
                word.extend(character.to_lowercase());
            }
            after_small = character.is_lowercase();
        }
        words.retain(|word| !word.is_empty());
        let last = words.last().filter(|_| words.len() > 1);
        let unit = last.and_then(|word| unit_named(word));
        if unit.is_some() {
            words.pop();
        }
        Self { words, unit }
    }

    /// Whether the header is a time and nothing else: `time_ms`, `Date Time`,
    /// `Timestamp (UTC)`.
    fn is_time(&self) -> bool {
        !self.words.is_empty() && self.words.iter().all(|word| is_time_word(word))
    }

    /// Whether the header is `t`.
    fn is_t(&self) -> bool {
        self.words == ["t"]
    }

    /// Whether one of its words is a time: `Elapsed Time`, `cpu_time`.
    fn has_time(&self) -> bool {
        self.words.iter().any(|word| is_time_word(word))
    }

    /// Whether one of its words is made with one: `uptime`, `unixtime`.
    fn has_time_in_a_word(&self) -> bool {
        let made_with = |word: &String| word.contains("time") || word.starts_with("date");
        self.words.iter().any(made_with)
    }
}

/// Whether `word`, in lower case, is a word for a time.
fn is_time_word(word: &str) -> bool {
    matches!(word, "time" | "timestamp" | "date" | "datetime" | "utc")
}

/// Returns the position of the time column: the first whose header is a time,
/// else is `t`, else has a word that is a time, else has a word made with one;
/// else the first column.
fn time_column(headers: &[String]) -> usize {
    const RULES: [fn(&Name) -> bool; 4] = [
        Name::is_time,
        Name::is_t,
        Name::has_time,
        Name::has_time_in_a_word,
    ];
    let names: Vec<Name> = headers.iter().map(|header| Name::of(header)).collect();
    let mut found = RULES.iter().filter_map(|rule| names.iter().position(rule));
    found.next().unwrap_or(0)
}

/// Parses a decimal number of `unit`-nanosecond units exactly, to nanoseconds:
/// an optional sign, digits, and an optional point with digits; digits past a
/// nanosecond are dropped. Falls back to `f64` for exponent notation. Returns
/// `None` for any other character, or when the value is outside the `i64`
/// nanoseconds of a [`Timestamp`].
fn scaled(text: &str, unit: i64) -> Option<i64> {
    if text.contains(['e', 'E']) {
        return rounded(text.parse::<f64>().ok()? * unit as f64);
    }
    let (negative, digits) = match text.as_bytes() {
        [b'-', digits @ ..] => (true, digits),
        [b'+', digits @ ..] | digits => (false, digits),
    };
    let point = digits.iter().position(|&byte| byte == b'.');
    let (whole, fraction) = match point {
        Some(point) => (&digits[..point], &digits[point + 1..]),
        None => (digits, &[][..]),
    };
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    if !whole.iter().chain(fraction).all(u8::is_ascii_digit) {
        return None;
    }
    // In `i128`, so `-9223372036854775808` fits before its sign is applied.
    let units = whole.iter().try_fold(0_i128, |sum, byte| {
        sum.checked_mul(10)?.checked_add(i128::from(byte - b'0'))
    })?;
    let mut place = i128::from(unit);
    let mut nanos = units.checked_mul(place)?;
    for byte in fraction {
        place /= 10;
        if place == 0 {
            break;
        }
        nanos += i128::from(byte - b'0') * place;
    }
    i64::try_from(if negative { -nanos } else { nanos }).ok()
}

/// Returns `nanos` rounded to a whole number, if it is one that an `i64`
/// holds.
fn rounded(nanos: f64) -> Option<i64> {
    // 2^63, exact as an f64: an i64 is in [-2^63, 2^63).
    const LIMIT: f64 = 9_223_372_036_854_775_808.0;
    let nanos = nanos.round();
    #[allow(
        clippy::cast_possible_truncation,
        reason = "in range, and rounded: the cast is exact"
    )]
    (-LIMIT..LIMIT).contains(&nanos).then_some(nanos as i64)
}
