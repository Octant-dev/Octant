//! # Binary messages in a device file
//!
//! The `[[message]]` tables of a device file: one fixed-length binary message
//! with its byte order, time, checksum and fields (`docs/DEVICE-FORMAT.md`),
//! read into the core's [`BinarySpec`] with the position of each key a rule of
//! the core can name, and written back so that it reads as the same spec.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/devices/binary.rs` | Entry | Arturo de los Rios | 2026-11-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`MessageDocument`] | struct | one `[[message]]` table as the parser gives it |
//! | [`BinarySpans`] | struct | where the keys a rule of the core can name are |
//! | [`read_messages`] | fn | the tables into a [`BinarySpec`] |
//! | [`rule_span`] | fn | the place of a binary rule of the core in the file |
//! | [`write_messages`] | fn | a [`BinarySpec`] as `[[message]]` tables |
//!
//! ## Design
//!
//! - **Keys.** `id`, `length`, `endian` (`"little"` default, `"big"`), `time`
//!   (`"host"`, or `{ field = "t_us", unit = "us" }`), `checksum` (`{ kind,
//!   over = "frame" | [start, end], at = "end" | n }`) and `fields`, a list of
//!   `{ name, type, offset?, scale?, add?, label?, unit? }`, `{ name, type,
//!   bits = { armed = 0 } }` or `{ skip = n }`. `add` is added after the scale,
//!   so a value is `raw * scale + add`. Unknown keys are errors.
//! - **Bits** are read in the order of their bit then name, and written in that
//!   order, so a file round-trips.
//! - **Numbers** of `scale` and `add` are written with the shortest text that
//!   reads back as the same `f64`.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::ingest` (the binary spec types); the parent [`super`] (errors with places, `quote`) |
//! | Used by | [`super`] (`read_device`, `write_device`) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::write::quote;
use super::{error_at, DeviceFileError};
use octant_origin::ingest::{
    BinarySpec, BitSpec, ChecksumKind, ChecksumRange, ChecksumSpec, DeviceError, Endian, FieldSpec,
    FieldType, MessageRule, MessageSpec, MessageTime, TimeUnit,
};
use serde::Deserialize;
use std::fmt::Write as _;
use std::ops::Range;
use toml::{Spanned, Value};

/// One `[[message]]` table.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MessageDocument {
    /// The id that tells the message from others.
    id: Option<Spanned<i64>>,
    /// The frame's length.
    length: Option<Spanned<i64>>,
    /// `little` or `big`.
    endian: Option<Spanned<String>>,
    /// `"host"` or `{ field, unit }`.
    time: Option<Spanned<Value>>,
    /// `{ kind, over, at }`.
    checksum: Option<Spanned<Value>>,
    /// The fields.
    fields: Vec<FieldDocument>,
}

/// One entry of `fields`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FieldDocument {
    /// The name.
    name: Option<Spanned<String>>,
    /// The type, such as `u16`.
    #[serde(rename = "type")]
    ty: Option<Spanned<String>>,
    /// Where it starts.
    offset: Option<Spanned<i64>>,
    /// The scale.
    scale: Option<Spanned<Value>>,
    /// What is added after the scale.
    add: Option<Spanned<Value>>,
    /// The label.
    label: Option<Spanned<String>>,
    /// The unit.
    unit: Option<Spanned<String>>,
    /// `"number"` (the default), `"boolean"` or `"state"`.
    kind: Option<Spanned<String>>,
    /// The labels of a state, the code being the position.
    states: Option<Spanned<Vec<String>>>,
    /// `{ warning = { low, high }, alarm = { low, high } }`.
    limits: Option<Spanned<Value>>,
    /// `[min, max]`.
    range: Option<Spanned<Value>>,
    /// The named bits.
    bits: Option<Spanned<Value>>,
    /// Padding.
    skip: Option<Spanned<i64>>,
}

/// Where the keys a rule of the core can name are.
#[derive(Default)]
pub(super) struct BinarySpans {
    /// The first message table's first key, or the table.
    message: Option<Range<usize>>,
    /// The length.
    length: Option<Range<usize>>,
    /// The time.
    time: Option<Range<usize>>,
    /// The checksum.
    checksum: Option<Range<usize>>,
    /// The name of each value or bits field, by name.
    fields: Vec<(String, Range<usize>)>,
    /// A span for each channel in order: the field's name (or its bits).
    channels: Vec<Option<Range<usize>>>,
}

/// Reads an `f64` out of an integer or a float.
fn number(text: &str, value: &Spanned<Value>, what: &str) -> Result<f64, DeviceFileError> {
    match value.get_ref() {
        Value::Float(number) => Ok(*number),
        Value::Integer(number) => Ok(*number as f64),
        _ => Err(error_at(
            text,
            Some(&value.span()),
            format!("`{what}` is a number"),
        )),
    }
}

/// Reads a whole number into `usize`.
fn index(text: &str, value: &Spanned<i64>, what: &str) -> Result<usize, DeviceFileError> {
    usize::try_from(*value.get_ref()).map_err(|_| {
        error_at(
            text,
            Some(&value.span()),
            format!("`{what}` is a whole number from 0, not {}", value.get_ref()),
        )
    })
}

/// Reads the type `word` of a field.
fn field_type(text: &str, word: &Spanned<String>) -> Result<FieldType, DeviceFileError> {
    Ok(match word.get_ref().as_str() {
        "u8" => FieldType::U8,
        "i8" => FieldType::I8,
        "u16" => FieldType::U16,
        "i16" => FieldType::I16,
        "u32" => FieldType::U32,
        "i32" => FieldType::I32,
        "u64" => FieldType::U64,
        "i64" => FieldType::I64,
        "f32" => FieldType::F32,
        "f64" => FieldType::F64,
        other => {
            return Err(error_at(
                text,
                Some(&word.span()),
                format!(
                    "the type is u8, i8, u16, i16, u32, i32, u64, i64, f32 or f64, not \"{other}\""
                ),
            ))
        }
    })
}

/// Reads the tables of `messages` into a spec, noting positions in `spans`.
///
/// # Errors
///
/// Returns the first key that is wrong, with its place.
pub(super) fn read_messages(
    text: &str,
    messages: Vec<MessageDocument>,
    spans: &mut BinarySpans,
) -> Result<BinarySpec, DeviceFileError> {
    let mut specs = Vec::new();
    for message in messages {
        specs.push(read_message(text, message, spans)?);
    }
    spans.message = spans.fields.first().map(|(_, span)| span.clone());
    Ok(BinarySpec { messages: specs })
}

/// Reads one table.
fn read_message(
    text: &str,
    message: MessageDocument,
    spans: &mut BinarySpans,
) -> Result<MessageSpec, DeviceFileError> {
    let id = message
        .id
        .as_ref()
        .map(|id| {
            u8::try_from(*id.get_ref())
                .map_err(|_| error_at(text, Some(&id.span()), "`id` is from 0 to 255"))
        })
        .transpose()?;
    spans.length = message.length.as_ref().map(Spanned::span);
    let length = message
        .length
        .as_ref()
        .map(|length| index(text, length, "length"))
        .transpose()?;
    let endian = match message
        .endian
        .as_ref()
        .map(|word| (word.get_ref().as_str(), word))
    {
        None | Some(("little", _)) => Endian::Little,
        Some(("big", _)) => Endian::Big,
        Some((other, word)) => {
            return Err(error_at(
                text,
                Some(&word.span()),
                format!("`endian` is \"little\" or \"big\", not \"{other}\""),
            ))
        }
    };
    let time = match &message.time {
        None => MessageTime::Host,
        Some(value) => {
            spans.time = Some(value.span());
            read_time(text, value)?
        }
    };
    let checksum = match &message.checksum {
        None => None,
        Some(value) => {
            spans.checksum = Some(value.span());
            Some(read_checksum(text, value)?)
        }
    };
    let mut fields = Vec::new();
    for field in message.fields {
        fields.push(read_field(text, field, spans)?);
    }
    Ok(MessageSpec {
        id,
        length,
        endian,
        time,
        checksum,
        fields,
    })
}

/// Reads `time = "host"` or `time = { field, unit }`.
fn read_time(text: &str, value: &Spanned<Value>) -> Result<MessageTime, DeviceFileError> {
    let wrong = |what: &str| error_at(text, Some(&value.span()), what.to_owned());
    match value.get_ref() {
        Value::String(word) if word == "host" => Ok(MessageTime::Host),
        Value::Table(table) => {
            if let Some(key) = table
                .keys()
                .find(|key| !matches!(key.as_str(), "field" | "unit"))
            {
                return Err(wrong(&format!("unknown key `{key}` in `time`")));
            }
            let Some(name) = table.get("field").and_then(Value::as_str) else {
                return Err(wrong("`time` needs the name of a `field`"));
            };
            let Some(unit) = table
                .get("unit")
                .and_then(Value::as_str)
                .and_then(TimeUnit::from_symbol)
            else {
                return Err(wrong("the time `unit` is \"s\", \"ms\", \"us\" or \"ns\""));
            };
            Ok(MessageTime::Field {
                name: name.to_owned(),
                unit,
            })
        }
        _ => Err(wrong(
            "`time` is \"host\", or `{ field = \"t_us\", unit = \"us\" }`",
        )),
    }
}

/// Reads `checksum = { kind, over, at }`.
fn read_checksum(text: &str, value: &Spanned<Value>) -> Result<ChecksumSpec, DeviceFileError> {
    let wrong = |what: &str| error_at(text, Some(&value.span()), what.to_owned());
    let Value::Table(table) = value.get_ref() else {
        return Err(wrong("`checksum` is `{ kind = \"crc16-ccitt\" }`"));
    };
    if let Some(key) = table
        .keys()
        .find(|key| !matches!(key.as_str(), "kind" | "over" | "at"))
    {
        return Err(wrong(&format!("unknown key `{key}` in `checksum`")));
    }
    let kind = match table.get("kind").and_then(Value::as_str) {
        Some("sum8") => ChecksumKind::Sum8,
        Some("xor8") => ChecksumKind::Xor8,
        Some("crc16-ccitt") => ChecksumKind::Crc16Ccitt,
        Some("crc16-modbus") => ChecksumKind::Crc16Modbus,
        Some("crc32") => ChecksumKind::Crc32,
        _ => {
            return Err(wrong(
                "the checksum `kind` is \"sum8\", \"xor8\", \"crc16-ccitt\", \"crc16-modbus\" or \"crc32\"",
            ))
        }
    };
    let over = match table.get("over") {
        None => ChecksumRange::BeforeChecksum,
        Some(Value::String(word)) if word == "frame" => ChecksumRange::BeforeChecksum,
        Some(Value::Array(bounds)) => match bounds.as_slice() {
            [Value::Integer(start), Value::Integer(end)] => ChecksumRange::Bytes {
                start: usize::try_from(*start)
                    .map_err(|_| wrong("`over` is `[start, end]` from 0"))?,
                end: usize::try_from(*end).map_err(|_| wrong("`over` is `[start, end]` from 0"))?,
            },
            _ => return Err(wrong("`over` is \"frame\", or `[start, end]` byte numbers")),
        },
        Some(_) => return Err(wrong("`over` is \"frame\", or `[start, end]` byte numbers")),
    };
    let at = match table.get("at") {
        None => None,
        Some(Value::String(word)) if word == "end" => None,
        Some(Value::Integer(at)) => Some(
            usize::try_from(*at).map_err(|_| wrong("`at` is \"end\", or a byte number from 0"))?,
        ),
        Some(_) => return Err(wrong("`at` is \"end\", or a byte number")),
    };
    Ok(ChecksumSpec { kind, over, at })
}

/// Reads one entry of `fields`.
fn read_field(
    text: &str,
    field: FieldDocument,
    spans: &mut BinarySpans,
) -> Result<FieldSpec, DeviceFileError> {
    if let Some(skip) = &field.skip {
        if field.name.is_some() || field.ty.is_some() || field.bits.is_some() {
            return Err(error_at(
                text,
                Some(&skip.span()),
                "a `skip` entry has no other keys",
            ));
        }
        return Ok(FieldSpec::Skip(index(text, skip, "skip")?));
    }
    let (Some(name), Some(ty)) = (&field.name, &field.ty) else {
        let place = field
            .name
            .as_ref()
            .map(Spanned::span)
            .or(field.ty.as_ref().map(Spanned::span));
        return Err(error_at(
            text,
            place.as_ref(),
            "a field needs a `name` and a `type`, or is `{ skip = n }`",
        ));
    };
    let ty_value = field_type(text, ty)?;
    let offset = field
        .offset
        .as_ref()
        .map(|offset| index(text, offset, "offset"))
        .transpose()?;
    spans.fields.push((name.get_ref().clone(), name.span()));
    if let Some(bits) = &field.bits {
        let Value::Table(table) = bits.get_ref() else {
            return Err(error_at(
                text,
                Some(&bits.span()),
                "`bits` is `{ armed = 0, fault = 1 }`",
            ));
        };
        let mut named = Vec::new();
        for (bit_name, bit) in table {
            let Some(bit) = bit.as_integer().and_then(|bit| u8::try_from(bit).ok()) else {
                return Err(error_at(
                    text,
                    Some(&bits.span()),
                    format!("the bit `{bit_name}` is a number from 0 to 255"),
                ));
            };
            named.push(BitSpec {
                name: bit_name.clone(),
                bit,
            });
        }
        named.sort_by(|a, b| a.bit.cmp(&b.bit).then_with(|| a.name.cmp(&b.name)));
        for _ in &named {
            spans.channels.push(Some(bits.span()));
        }
        return Ok(FieldSpec::Bits {
            name: name.get_ref().clone(),
            ty: ty_value,
            offset,
            bits: named,
        });
    }
    let scale = match &field.scale {
        Some(value) => number(text, value, "scale")?,
        None => 1.0,
    };
    let add = match &field.add {
        Some(value) => number(text, value, "add")?,
        None => 0.0,
    };
    spans.channels.push(Some(name.span()));
    let detail = super::detail::read_detail(
        text,
        &super::detail::DetailKeys {
            kind: field.kind.as_ref(),
            states: field.states.as_ref(),
            limits: field.limits.as_ref(),
            range: field.range.as_ref(),
        },
    )?;
    Ok(FieldSpec::Value {
        name: name.get_ref().clone(),
        ty: ty_value,
        offset,
        scale,
        add,
        label: field.label.map(Spanned::into_inner),
        unit: field.unit.map(Spanned::into_inner),
        detail,
    })
}

/// Returns the place in the file of a binary rule of the core, when it has one.
pub(super) fn rule_span(spans: &BinarySpans, error: &DeviceError) -> Option<Range<usize>> {
    // The place of the first field of a name, or of the one after it.
    let field = |name: &String, before: usize| {
        let mut named = spans.fields.iter().filter(|(field, _)| field == name);
        named.nth(before).map(|(_, span)| span.clone())
    };
    let rule = match error {
        DeviceError::Message(rule) => rule,
        DeviceError::Channel { index, .. }
        | DeviceError::DuplicateChannel { second: index, .. } => {
            return spans.channels.get(*index).cloned().flatten();
        }
        DeviceError::NoMessages
        | DeviceError::MessageNeedsId { .. }
        | DeviceError::DuplicateMessageId { .. } => return spans.message.clone(),
        _ => return None,
    };
    match rule {
        MessageRule::LengthZero => spans.length.clone(),
        MessageRule::FieldsOverlap { second: name, .. }
        | MessageRule::FieldPastLength { field: name, .. }
        | MessageRule::BitPastWidth { field: name, .. }
        | MessageRule::BitsOnFloat { field: name }
        | MessageRule::BitsEmpty { field: name }
        | MessageRule::ScaleNotFinite { field: name } => field(name, 0),
        MessageRule::DuplicateFieldName { name } => field(name, 1),
        MessageRule::NoSuchTimeField { .. }
        | MessageRule::TimeFieldNotInteger { .. }
        | MessageRule::TimeFieldScaled { .. } => spans.time.clone(),
        MessageRule::ChecksumOutsideFrame { .. }
        | MessageRule::ChecksumOverlapsField { .. }
        | MessageRule::ChecksumRangeInvalid { .. } => spans.checksum.clone(),
        MessageRule::EmptyFieldName | MessageRule::NoChannels => spans.message.clone(),
    }
}

/// Writes `binary` as `[[message]]` tables.
pub(super) fn write_messages(out: &mut String, binary: &BinarySpec) {
    for message in &binary.messages {
        out.push_str("\n# A fixed-length binary message; offsets count from the first byte of the frame.\n[[message]]\n");
        if let Some(id) = message.id {
            let _ = writeln!(out, "id = {id}");
        }
        if let Some(length) = message.length {
            let _ = writeln!(out, "length = {length}");
        }
        let endian = match message.endian {
            Endian::Little => "little",
            Endian::Big => "big",
        };
        let _ = writeln!(out, "endian = \"{endian}\"");
        match &message.time {
            MessageTime::Host => out.push_str("time = \"host\"\n"),
            MessageTime::Field { name, unit } => {
                let unit = unit.symbol();
                let _ = writeln!(
                    out,
                    "time = {{ field = {}, unit = \"{unit}\" }}",
                    quote(name)
                );
            }
        }
        if let Some(checksum) = &message.checksum {
            let kind = match checksum.kind {
                ChecksumKind::Sum8 => "sum8",
                ChecksumKind::Xor8 => "xor8",
                ChecksumKind::Crc16Ccitt => "crc16-ccitt",
                ChecksumKind::Crc16Modbus => "crc16-modbus",
                ChecksumKind::Crc32 => "crc32",
            };
            let over = match checksum.over {
                ChecksumRange::BeforeChecksum => "\"frame\"".to_owned(),
                ChecksumRange::Bytes { start, end } => format!("[{start}, {end}]"),
            };
            let at = checksum
                .at
                .map_or_else(|| "\"end\"".to_owned(), |at| at.to_string());
            let _ = writeln!(
                out,
                "checksum = {{ kind = \"{kind}\", over = {over}, at = {at} }}"
            );
        }
        out.push_str("fields = [\n");
        for field in &message.fields {
            out.push_str("  ");
            out.push_str(&write_field(field));
            out.push_str(",\n");
        }
        out.push_str("]\n");
    }
}

/// Returns `ty` as the word of the file.
fn type_word(ty: FieldType) -> &'static str {
    match ty {
        FieldType::U8 => "u8",
        FieldType::I8 => "i8",
        FieldType::U16 => "u16",
        FieldType::I16 => "i16",
        FieldType::U32 => "u32",
        FieldType::I32 => "i32",
        FieldType::U64 => "u64",
        FieldType::I64 => "i64",
        FieldType::F32 => "f32",
        FieldType::F64 => "f64",
    }
}

/// Returns `value` as TOML text that reads back as the same `f64`.
fn float_text(value: f64) -> String {
    format!("{value:?}")
}

/// Writes one field as an inline table.
fn write_field(field: &FieldSpec) -> String {
    match field {
        FieldSpec::Skip(count) => format!("{{ skip = {count} }}"),
        FieldSpec::Bits {
            name,
            ty,
            offset,
            bits,
        } => {
            let mut text = format!("{{ name = {}, type = \"{}\"", quote(name), type_word(*ty));
            if let Some(offset) = offset {
                let _ = write!(text, ", offset = {offset}");
            }
            let mut sorted: Vec<&BitSpec> = bits.iter().collect();
            sorted.sort_by(|a, b| a.bit.cmp(&b.bit).then_with(|| a.name.cmp(&b.name)));
            let named: Vec<String> = sorted
                .iter()
                .map(|bit| format!("{} = {}", quote(&bit.name), bit.bit))
                .collect();
            let _ = write!(text, ", bits = {{ {} }} }}", named.join(", "));
            text
        }
        FieldSpec::Value {
            name,
            ty,
            offset,
            scale,
            add,
            label,
            unit,
            detail,
        } => {
            let mut text = format!("{{ name = {}, type = \"{}\"", quote(name), type_word(*ty));
            if let Some(offset) = offset {
                let _ = write!(text, ", offset = {offset}");
            }
            if (*scale - 1.0).abs() > 0.0 || scale.is_nan() {
                let _ = write!(text, ", scale = {}", float_text(*scale));
            }
            if *add != 0.0 || add.is_nan() {
                let _ = write!(text, ", add = {}", float_text(*add));
            }
            if let Some(label) = label {
                let _ = write!(text, ", label = {}", quote(label));
            }
            if let Some(unit) = unit {
                let _ = write!(text, ", unit = {}", quote(unit));
            }
            super::detail::write_detail(&mut text, detail);
            text.push_str(" }");
            text
        }
    }
}
