//! # Device file: what a channel is
//!
//! Reads and writes the keys that say what a channel is beyond its name:
//! `kind`, `states`, `limits` and `range`. They are the same under a lines
//! device's `[[lines.channels]]` entries and a binary device's value fields,
//! so both read and write them here.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/devices/detail.rs` | Entry | Arturo de los Rios | 2026-12-02 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`read_detail`] | fn | the four keys into a [`ChannelDetail`], or an error at the key at fault |
//! | [`write_detail`] | fn | a [`ChannelDetail`] as the keys to append to an inline table, only those that are set |
//!
//! ## Design
//!
//! - **Only what is set is written,** so a file without these keys is written
//!   as before and an older file reads as before.
//! - **Reading checks the shape, the core checks the meaning.** A key of the
//!   wrong type, an unknown level or a bound that is not a number is refused
//!   here with its place; an alarm inside its warning, a state list that is
//!   too long and the other rules of a channel are the core's
//!   ([`octant_origin::ingest::DeviceError`]).
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::ingest::ChannelDetail`, `octant_origin::Limits`; `toml` |
//! | Used by | [`super`] (lines channels), [`super::binary`] (value fields) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::write::quote;
use super::{error_at, DeviceFileError};
use octant_origin::ingest::{ChannelDetail, KindSpec};
use octant_origin::Limits;
use std::fmt::Write as _;
use toml::{Spanned, Value};

/// The four keys of a channel, as the file gave them.
pub(super) struct DetailKeys<'a> {
    /// `kind`: `"number"`, `"boolean"` or `"state"`.
    pub(super) kind: Option<&'a Spanned<String>>,
    /// `states`: the labels of a state.
    pub(super) states: Option<&'a Spanned<Vec<String>>>,
    /// `limits`: `{ warning = { low, high }, alarm = { low, high } }`.
    pub(super) limits: Option<&'a Spanned<Value>>,
    /// `range`: `[min, max]`.
    pub(super) range: Option<&'a Spanned<Value>>,
}

/// Reads what a channel is from its keys.
///
/// # Errors
///
/// Returns the key at fault and what is wrong with it.
pub(super) fn read_detail(
    text: &str,
    keys: &DetailKeys<'_>,
) -> Result<ChannelDetail, DeviceFileError> {
    let mut detail = ChannelDetail::default();
    if let Some(kind) = keys.kind {
        detail.kind = match kind.get_ref().as_str() {
            "number" => KindSpec::Number,
            "boolean" => KindSpec::Boolean,
            "state" => KindSpec::State,
            other => {
                return Err(error_at(
                    text,
                    Some(&kind.span()),
                    format!("`kind` is \"number\", \"boolean\" or \"state\", not \"{other}\""),
                ))
            }
        };
    }
    if let Some(states) = keys.states {
        detail.states.clone_from(states.get_ref());
    }
    if let Some(limits) = keys.limits {
        read_levels(text, limits, &mut detail)?;
    }
    if let Some(range) = keys.range {
        detail.range = Some(read_range(text, range)?);
    }
    Ok(detail)
}

/// Reads `limits = { warning = { low, high }, alarm = { low, high } }`.
fn read_levels(
    text: &str,
    limits: &Spanned<Value>,
    detail: &mut ChannelDetail,
) -> Result<(), DeviceFileError> {
    let wrong = |what: String| error_at(text, Some(&limits.span()), what);
    let Value::Table(table) = limits.get_ref() else {
        return Err(wrong(
            "`limits` is `{ warning = { high = 5000 }, alarm = { high = 20000 } }`".to_owned(),
        ));
    };
    if let Some(key) = table
        .keys()
        .find(|key| !matches!(key.as_str(), "warning" | "alarm"))
    {
        return Err(wrong(format!(
            "unknown key `{key}` in `limits`: the levels are `warning` and `alarm`"
        )));
    }
    for (level, slot) in [
        ("warning", &mut detail.warning),
        ("alarm", &mut detail.alarm),
    ] {
        if let Some(value) = table.get(level) {
            *slot = Some(read_bounds(value, level).map_err(wrong)?);
        }
    }
    Ok(())
}

/// Reads one level, `{ low = 1, high = 5 }`, each bound optional.
fn read_bounds(value: &Value, level: &str) -> Result<Limits, String> {
    let Value::Table(table) = value else {
        return Err(format!("`{level}` is `{{ low = 1, high = 5 }}`"));
    };
    if let Some(key) = table
        .keys()
        .find(|key| !matches!(key.as_str(), "low" | "high"))
    {
        return Err(format!("unknown key `{key}` in `{level}`"));
    }
    let bound = |name: &str| match table.get(name) {
        None => Ok(None),
        Some(value) => number(value)
            .map(Some)
            .ok_or_else(|| format!("`{name}` of `{level}` is a number")),
    };
    Limits::new(bound("low")?, bound("high")?)
        .map_err(|_| format!("`{level}` needs numbers with low not above high"))
}

/// Reads `range = [min, max]`.
fn read_range(text: &str, range: &Spanned<Value>) -> Result<Limits, DeviceFileError> {
    let wrong = |what: &str| error_at(text, Some(&range.span()), what.to_owned());
    let Value::Array(items) = range.get_ref() else {
        return Err(wrong("`range` is `[min, max]`"));
    };
    let [min, max] = items.as_slice() else {
        return Err(wrong("`range` is `[min, max]`: two numbers"));
    };
    let (Some(min), Some(max)) = (number(min), number(max)) else {
        return Err(wrong("`range` is `[min, max]`: two numbers"));
    };
    // The core gives the rule; a range is given here with both bounds.
    Limits::new(Some(min), Some(max)).map_err(|_| wrong("`range` needs a min below its max"))
}

/// Returns a TOML number as an `f64`.
fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Integer(number) => Some(*number as f64),
        Value::Float(number) => Some(*number),
        _ => None,
    }
}

/// Returns `value` as TOML text that reads back as the same `f64`.
fn float_text(value: f64) -> String {
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_owned();
    }
    format!("{value:?}")
}

/// Writes one level: `{ low = 1.0, high = 5.0 }`, with the bounds that are
/// set.
fn level_text(limits: &Limits) -> String {
    let mut parts = Vec::new();
    if let Some(low) = limits.low() {
        parts.push(format!("low = {}", float_text(low)));
    }
    if let Some(high) = limits.high() {
        parts.push(format!("high = {}", float_text(high)));
    }
    format!("{{ {} }}", parts.join(", "))
}

/// Appends the keys of `detail` that are set to the inline table in `out`:
/// each as `, key = value`.
pub(super) fn write_detail(out: &mut String, detail: &ChannelDetail) {
    match detail.kind {
        KindSpec::Number => {}
        KindSpec::Boolean => out.push_str(", kind = \"boolean\""),
        KindSpec::State => out.push_str(", kind = \"state\""),
    }
    if !detail.states.is_empty() {
        let labels: Vec<String> = detail.states.iter().map(|label| quote(label)).collect();
        let _ = write!(out, ", states = [{}]", labels.join(", "));
    }
    let mut levels = Vec::new();
    if let Some(warning) = &detail.warning {
        levels.push(format!("warning = {}", level_text(warning)));
    }
    if let Some(alarm) = &detail.alarm {
        levels.push(format!("alarm = {}", level_text(alarm)));
    }
    if !levels.is_empty() {
        let _ = write!(out, ", limits = {{ {} }}", levels.join(", "));
    }
    if let Some(range) = &detail.range {
        if let (Some(min), Some(max)) = (range.low(), range.high()) {
            let _ = write!(out, ", range = [{}, {}]", float_text(min), float_text(max));
        }
    }
}
