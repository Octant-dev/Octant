//! # Plot Text
//!
//! How the plot writes numbers and times: values in a lane's gutter, the
//! lowest and highest values of a short lane, times on the time axis and in
//! the header. Pure: text in, text out.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/text.rs` | UI views | Arturo de los Rios | 2026-11-14 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`value_text`] | fn | a value as the gutter shows it: `21.46`, `3`, `true`, `BURN` |
//! | [`number_with_unit`] | fn | a number and its unit, `21.46 bar`; an em dash for one that is not finite |
//! | [`time_text`] | fn | a time to the nanosecond, as the tables write it: `0.250`, `2.000000007` |
//! | [`axis_seconds`] | fn | a time on the axis: `12 s`, `1.5 s`, `0.025 s` |
//! | [`header_decimals`], [`header_seconds`] | fn | the header's precision for a visible span, and a time at that precision |
//! | [`delta_seconds`] | fn | a signed time difference at the header's precision: `1.250 s`, `−0.500 s` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Value`] from `octant_origin`; `std::time::Duration` |
//! | Used by | [`super::overlay`], [`super::grouped`]; the Timeline and the table headers |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use octant_origin::{Timestamp, Value};
use std::time::Duration;

/// Most decimals any plot text shows.
const MAX_DECIMALS: f64 = 6.0;
/// Significant digits the header keeps of the visible span, less one.
const HEADER_DIGITS: f64 = 3.0;

/// Returns a value as the gutter shows it.
pub(crate) fn value_text(value: Value<'_>) -> String {
    match value {
        Value::Float(number) => number_text(number),
        Value::Integer(number) => number.to_string(),
        Value::Boolean(flag) => flag.to_string(),
        Value::State { label, .. } | Value::Text(label) => label.to_owned(),
    }
}

/// Returns a number with the decimals that matter for its size.
pub(crate) fn number_text(number: f64) -> String {
    let size = number.abs();
    if size >= 1_000.0 {
        format!("{number:.0}")
    } else if size >= 10.0 {
        format!("{number:.2}")
    } else {
        format!("{number:.3}")
    }
}

/// Returns `number` with `unit` after it, if there is one; an em dash when it
/// is not finite.
pub(crate) fn number_with_unit(number: f64, unit: Option<&str>) -> String {
    if !number.is_finite() {
        return "\u{2014}".to_owned();
    }
    let text = number_text(number);
    match unit {
        Some(unit) if !unit.is_empty() => format!("{text} {unit}"),
        _ => text,
    }
}

/// Returns the time `time` as a table writes it: seconds from `origin`, with the
/// nanoseconds it needs, at least three decimals.
pub(crate) fn time_text(time: Timestamp, origin: Timestamp) -> String {
    let nanos = i128::from(time.as_nanos()) - i128::from(origin.as_nanos());
    let sign = if nanos < 0 { "-" } else { "" };
    let size = nanos.unsigned_abs();
    let mut fraction = format!("{:09}", size % 1_000_000_000);
    while fraction.len() > 3 && fraction.ends_with('0') {
        fraction.pop();
    }
    format!("{sign}{}.{fraction}", size / 1_000_000_000)
}

/// Returns a time since the start as the axis shows it: `12 s`, `1.5 s`,
/// `0.025 s`.
pub(crate) fn axis_seconds(since: Duration) -> String {
    let text = format!("{:.6}", since.as_secs_f64());
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{text} s")
}

/// Returns the decimals the header shows for a visible `span`: enough for
/// about four significant digits of it, at most six. It changes only when
/// zooming crosses a power of ten, not every frame.
pub(crate) fn header_decimals(span: Duration) -> usize {
    let seconds = span.as_secs_f64();
    if seconds <= 0.0 {
        return 6;
    }
    // At most a handful of decimals.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let decimals = (HEADER_DIGITS - seconds.log10().floor()).clamp(0.0, MAX_DECIMALS) as usize;
    decimals
}

/// Returns a time in seconds with `decimals` decimals: `12.500 s`.
pub(crate) fn header_seconds(since: Duration, decimals: usize) -> String {
    format!("{:.decimals$} s", since.as_secs_f64())
}

/// Returns a signed difference in nanoseconds in seconds with `decimals`
/// decimals; a negative one starts with a minus sign (U+2212).
pub(crate) fn delta_seconds(nanos: i128, decimals: usize) -> String {
    let size = Duration::from_nanos(u64::try_from(nanos.unsigned_abs()).unwrap_or(u64::MAX));
    let sign = if nanos < 0 { "\u{2212}" } else { "" };
    format!("{sign}{}", header_seconds(size, decimals))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_difference_keeps_its_sign() {
        assert_eq!(delta_seconds(1_250_000_000, 3), "1.250 s");
        assert_eq!(delta_seconds(-500_000_000, 3), "\u{2212}0.500 s");
        assert_eq!(delta_seconds(0, 3), "0.000 s");
    }

    #[test]
    fn values_read_well() {
        assert_eq!(number_text(1234.6), "1235");
        assert_eq!(number_text(21.456), "21.46");
        assert_eq!(number_text(1.2), "1.200");
        assert_eq!(value_text(Value::Boolean(true)), "true");
        assert_eq!(value_text(Value::Integer(-4)), "-4");
    }

    #[test]
    fn axis_times_drop_trailing_zeros() {
        assert_eq!(axis_seconds(Duration::from_millis(1_500)), "1.5 s");
        assert_eq!(axis_seconds(Duration::from_secs(12)), "12 s");
        assert_eq!(axis_seconds(Duration::from_millis(25)), "0.025 s");
    }

    #[test]
    fn the_header_keeps_its_precision_within_a_power_of_ten() {
        assert_eq!(header_decimals(Duration::from_secs(60)), 2);
        assert_eq!(
            header_decimals(Duration::from_secs(45)),
            2,
            "same decade, same decimals"
        );
        assert_eq!(header_decimals(Duration::from_millis(49)), 5);
        assert_eq!(header_decimals(Duration::from_secs(5_000)), 0);
        assert_eq!(header_decimals(Duration::ZERO), 6);
        assert_eq!(header_seconds(Duration::from_millis(12_500), 3), "12.500 s");
    }

    #[test]
    fn a_time_is_seconds_from_the_start_with_the_decimals_it_needs() {
        let start = Timestamp::from_nanos(1_000_000_000);
        assert_eq!(time_text(start, start), "0.000");
        assert_eq!(
            time_text(Timestamp::from_nanos(1_250_000_000), start),
            "0.250"
        );
        assert_eq!(
            time_text(Timestamp::from_nanos(3_000_000_007), start),
            "2.000000007"
        );
        assert_eq!(
            time_text(Timestamp::from_nanos(2_500_000), start),
            "-0.9975"
        );
        assert_eq!(
            time_text(Timestamp::from_nanos(61_000_000_000), start),
            "60.000"
        );
    }
}
