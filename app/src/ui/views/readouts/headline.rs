//! # Readouts: Headline
//!
//! A value as the large text of a card: short, with as many decimals as its
//! size calls for.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/readouts/headline.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`headline`] | fn | a value as a short headline number: `22.0`, `605.2`, `2,840`, `0.75` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Value`] |
//! | Used by | [`super::card`]; [`super::figure`] (the widest number a gauge can show) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use octant_origin::Value;

/// Returns a value as a short headline number: a float with as many decimals
/// as its rounded size allows (two while the whole part has one digit, one
/// while it has up to three, none beyond), and thousands grouped by commas.
/// Any other value reads as its text.
///
/// The precision follows the **rounded** magnitude, so `9.996` reads `10.0`
/// rather than `10.00`, and `999.96` reads `1,000`.
pub(crate) fn headline(value: Value<'_>) -> String {
    match value {
        Value::Float(number) if number.is_finite() => {
            group_thousands(without_negative_zero(&headline_digits(number)))
        }
        Value::Float(number) => number.to_string(),
        Value::Integer(number) => group_thousands(&number.to_string()),
        Value::Boolean(flag) => flag.to_string(),
        Value::State { label, .. } | Value::Text(label) => label.to_owned(),
    }
}

/// Returns `number` with as many decimals as its rounded size allows. Each
/// candidate is judged by the text it actually rounds to, so a boundary case
/// such as `9.995` (stored as `9.99499…`) gets exactly the decimals its
/// displayed digits call for.
fn headline_digits(number: f64) -> String {
    /// Digits before the decimal point of a formatted number.
    fn whole_digits(text: &str) -> usize {
        let unsigned = text.trim_start_matches('-');
        unsigned.find('.').unwrap_or(unsigned.len())
    }
    let two = format!("{number:.2}");
    if whole_digits(&two) < 2 {
        return two;
    }
    let one = format!("{number:.1}");
    if whole_digits(&one) < 4 {
        return one;
    }
    format!("{number:.0}")
}

/// Drops the sign of a number that rounded to zero: `"-0.00"` → `"0.00"`.
fn without_negative_zero(text: &str) -> &str {
    match text.strip_prefix('-') {
        Some(rest) if rest.chars().all(|character| matches!(character, '0' | '.')) => rest,
        _ => text,
    }
}

/// Inserts a comma between every three digits of the whole part of a
/// formatted number: `"-12840.5"` → `"-12,840.5"`.
fn group_thousands(text: &str) -> String {
    let (sign, unsigned) = text
        .strip_prefix('-')
        .map_or(("", text), |rest| ("-", rest));
    let (whole, fraction) = unsigned
        .split_once('.')
        .map_or((unsigned, None), |(whole, fraction)| {
            (whole, Some(fraction))
        });
    let mut grouped = String::with_capacity(text.len() + whole.len() / 3);
    grouped.push_str(sign);
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    if let Some(fraction) = fraction {
        grouped.push('.');
        grouped.push_str(fraction);
    }
    grouped
}
