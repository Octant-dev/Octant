//! # Numbers
//!
//! How counts, sizes and durations read as text: counts with thin-space
//! thousands (`1 000 000`), file sizes (`12.4 MB`), durations
//! (`3 min 20 s`), and nouns that agree with their count (`1 row`,
//! `2 rows`). Pure `std`, so the state's messages and the interface write
//! numbers the same way.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/numbers.rs` | Shared | Arturo de los Rios | 2026-11-19 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`count`] | fn | `1234567` → `1 234 567`, grouped by a narrow no-break space |
//! | [`counted`] | fn | `(2, "row", "rows")` → `2 rows` |
//! | [`bytes`] | fn | `12_400_000` → `12.4 MB` |
//! | [`duration`] | fn | `200 s` → `3 min 20 s` |
//! | [`rounded_duration`] | fn | an estimate of a duration in one unit: `40 s`, `13 min`, `13 h`, `3 days` |
//! | [`rate`] | fn | samples a second: `250` → `250 Hz`, `1000` → `1.0 kHz`, `2.5e6` → `2.5 MHz`; anything not a positive number reads `0 Hz` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std::time::Duration` |
//! | Used by | [`crate::ui::format`] (re-exports all five); [`crate::state::loading`] and [`crate::workspace_file`] (counts in refusals); [`crate::state::AppState`] (channels left out of a full plot) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::time::Duration;

/// Separates thousands: a narrow no-break space, so a count never wraps.
const GROUP_SEPARATOR: char = '\u{202F}';

/// How many of something there are, in the width whoever counted keeps it in.
pub(crate) trait Amount: Copy {
    /// Returns the amount in the widest of them.
    fn amount(self) -> u64;
}

impl Amount for u64 {
    fn amount(self) -> u64 {
        self
    }
}

impl Amount for usize {
    fn amount(self) -> u64 {
        self as u64
    }
}

/// Returns `value` with its digits in groups of three: `1 234 567`.
pub(crate) fn count(value: impl Amount) -> String {
    let digits = value.amount().to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3 * 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(GROUP_SEPARATOR);
        }
        grouped.push(digit);
    }
    grouped
}

/// Returns `value` and the noun that agrees with it: `1 row`, `2 rows`.
pub(crate) fn counted(value: impl Amount, one: &str, many: &str) -> String {
    let noun = if value.amount() == 1 { one } else { many };
    format!("{} {noun}", count(value))
}

/// Returns a file size in decimal units: `512 B`, `1.5 kB`, `12.4 MB`,
/// `1.2 GB`.
pub(crate) fn bytes(value: u64) -> String {
    const UNITS: [(u64, &str); 3] = [(1_000_000_000, "GB"), (1_000_000, "MB"), (1_000, "kB")];
    for (size, unit) in UNITS {
        if value >= size {
            // Sizes stay far below 2^53, so the conversion is exact enough
            // for one decimal.
            let scaled = value as f64 / size as f64;
            return format!("{scaled:.1} {unit}");
        }
    }
    format!("{value} B")
}

/// Returns a duration to the precision that matters for its size:
/// `850 ms`, `12.5 s`, `3 min 20 s`, `2 h 5 min`.
pub(crate) fn duration(value: Duration) -> String {
    let seconds = value.as_secs();
    if seconds >= 3_600 {
        format!("{} h {} min", seconds / 3_600, seconds % 3_600 / 60)
    } else if seconds >= 60 {
        format!("{} min {} s", seconds / 60, seconds % 60)
    } else if value >= Duration::from_secs(1) {
        format!("{:.1} s", value.as_secs_f64())
    } else {
        format!("{} ms", value.as_millis())
    }
}

/// Returns a duration rounded to its one most significant unit, for a
/// figure that is only an estimate: `40 s`, `13 min`, `13 h`, `3 days`. A
/// duration under a second reads `under 1 s`.
pub(crate) fn rounded_duration(value: Duration) -> String {
    let seconds = value.as_secs_f64();
    if seconds < 1.0 {
        "under 1 s".to_owned()
    } else if seconds < 60.0 {
        format!("{seconds:.0} s")
    } else if seconds < 3_600.0 {
        format!("{:.0} min", seconds / 60.0)
    } else if seconds < 172_800.0 {
        format!("{:.0} h", seconds / 3_600.0)
    } else {
        format!("{:.0} days", seconds / 86_400.0)
    }
}

/// Returns a rate in samples a second: `250 Hz`, `1.0 kHz`, `2.5 MHz`. A
/// value that is not a positive finite number reads `0 Hz`.
pub(crate) fn rate(value: f64) -> String {
    if !value.is_finite() || value <= 0.0 {
        "0 Hz".to_owned()
    } else if value < 1_000.0 {
        format!("{value:.0} Hz")
    } else if value < 1_000_000.0 {
        format!("{:.1} kHz", value / 1_000.0)
    } else {
        format!("{:.1} MHz", value / 1_000_000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_read_in_hertz_kilohertz_and_megahertz_and_never_as_nonsense() {
        assert_eq!(rate(250.0), "250 Hz");
        assert_eq!(rate(1_000.0), "1.0 kHz");
        assert_eq!(rate(10_400.0), "10.4 kHz");
        assert_eq!(rate(2_500_000.0), "2.5 MHz");
        for odd in [0.0, -3.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(rate(odd), "0 Hz", "{odd}");
        }
    }

    #[test]
    fn counts_are_grouped_by_thousands() {
        assert_eq!(count(0_usize), "0");
        assert_eq!(count(999_usize), "999");
        assert_eq!(count(1_000_usize), "1\u{202F}000");
        assert_eq!(count(1_234_567_usize), "1\u{202F}234\u{202F}567");
    }

    #[test]
    fn nouns_agree_with_their_count() {
        assert_eq!(counted(1_u64, "row", "rows"), "1 row");
        assert_eq!(counted(0_usize, "row", "rows"), "0 rows");
        assert_eq!(counted(2_000_usize, "row", "rows"), "2\u{202F}000 rows");
    }

    #[test]
    fn sizes_use_decimal_units() {
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(1_500), "1.5 kB");
        assert_eq!(bytes(12_400_000), "12.4 MB");
        assert_eq!(bytes(1_200_000_000), "1.2 GB");
    }

    #[test]
    fn durations_keep_the_precision_that_matters() {
        assert_eq!(duration(Duration::from_millis(850)), "850 ms");
        assert_eq!(duration(Duration::from_millis(12_500)), "12.5 s");
        assert_eq!(duration(Duration::from_secs(200)), "3 min 20 s");
        assert_eq!(duration(Duration::from_mins(125)), "2 h 5 min");
    }

    #[test]
    fn a_rounded_duration_names_one_unit() {
        assert_eq!(rounded_duration(Duration::from_millis(400)), "under 1 s");
        assert_eq!(rounded_duration(Duration::from_secs(40)), "40 s");
        assert_eq!(
            rounded_duration(Duration::from_secs(13 * 60 + 20)),
            "13 min"
        );
        assert_eq!(
            rounded_duration(Duration::from_secs(13 * 3_600 + 1_700)),
            "13 h"
        );
        assert_eq!(rounded_duration(Duration::from_hours(47)), "47 h");
        assert_eq!(rounded_duration(Duration::from_hours(80)), "3 days");
    }
}
