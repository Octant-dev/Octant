//! # Devices: Reading
//!
//! Reads the text of a device file into the device it describes. What is wrong
//! is said with the line and the column of the key at fault, and an unknown key
//! is an error, so a typo is never ignored.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/devices/read.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`read_device`] | fn | text into a checked [`ValidDevice`], or a [`DeviceFileError`] with its line and column |
//! | [`device_name`] | fn | the name a device file's text gives, also when the rest of it cannot be read |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::ingest` (the device and its rules); `toml`, `serde`; [`super::binary`] (messages), [`super::detail`] (what a channel says of itself) |
//! | Used by | [`super::folder`], [`super::remember`]; [`crate::files`] (the name of a recording's device) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{binary, detail, error_at, DeviceFileError, FORMAT_VERSION};
use octant_origin::ingest::{
    ChannelRule, ChannelSpec, DecoderSpec, DeviceError, DeviceMatch, DeviceSpec, FrameMode,
    HostTime, LinesSpec, Parity, SerialSettings, StopBits, TcpConfig, TimeSource, TimeUnit,
    ValidDevice,
};
use serde::Deserialize;
use std::net::IpAddr;
use std::ops::Range;
use toml::{Spanned, Value};

/// The error of the parser, with its place.
fn parse_error(text: &str, error: &toml::de::Error) -> DeviceFileError {
    error_at(text, error.span().as_ref(), error.message())
}

/// Only the version, read before the rest.
#[derive(Deserialize)]
struct Head {
    /// The format version.
    #[serde(rename = "octant-device")]
    version: Option<Spanned<i64>>,
}

/// The file as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    /// The format version (checked on its own first).
    #[serde(rename = "octant-device")]
    _version: Spanned<i64>,
    /// The device's name.
    name: Spanned<String>,
    /// How a port or socket is recognised.
    #[serde(rename = "match")]
    matcher: Option<MatchDocument>,
    /// The serial settings.
    serial: Option<SerialDocument>,
    /// How frames are cut.
    framing: Option<FramingDocument>,
    /// Whether host time is smoothed.
    host_time: Option<Spanned<String>>,
    /// The text decoder.
    lines: Option<LinesDocument>,
    /// The binary message.
    message: Option<Vec<binary::MessageDocument>>,
}

/// The `[match]` table.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MatchDocument {
    /// A USB device.
    usb: Option<Spanned<UsbDocument>>,
    /// A port by name.
    port: Option<Spanned<String>>,
    /// A UDP port, or a table with the sender.
    udp: Option<Spanned<Value>>,
    /// The address of a device that listens.
    tcp: Option<Spanned<TcpDocument>>,
}

/// A TCP match.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TcpDocument {
    /// The device's name or IP address.
    host: String,
    /// The port it listens on.
    port: Spanned<i64>,
}

/// A USB match.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UsbDocument {
    /// The vendor id.
    vendor: Spanned<i64>,
    /// The product id.
    product: Spanned<i64>,
    /// The serial number.
    serial: Option<Spanned<String>>,
}

/// The `[serial]` table.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SerialDocument {
    /// The baud rate.
    baud: Option<Spanned<i64>>,
    /// The data bits.
    data_bits: Option<Spanned<i64>>,
    /// `none`, `even` or `odd`.
    parity: Option<Spanned<String>>,
    /// 1 or 2.
    stop_bits: Option<Spanned<i64>>,
}

/// The `[framing]` table.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FramingDocument {
    /// `delimiter`, `fixed` or `marker`.
    mode: Option<Spanned<String>>,
    /// The delimiter: text, or a list of bytes.
    delimiter: Option<Spanned<Value>>,
    /// The marker: a list of bytes.
    marker: Option<Spanned<Value>>,
    /// A fixed or marked frame's whole length.
    length: Option<Spanned<i64>>,
    /// Where the id byte is, for `marker-by-id`.
    id_offset: Option<Spanned<i64>>,
    /// The longest frame.
    max_frame: Option<Spanned<i64>>,
    /// Whether the partial first line is thrown away.
    skip_first_partial: Option<Spanned<bool>>,
}

/// The `[lines]` table.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LinesDocument {
    /// The byte between fields.
    delimiter: Option<Spanned<Value>>,
    /// `"host"`, or `{ column = 0, unit = "ms" }`.
    time: Option<Spanned<Value>>,
    /// The channels.
    channels: Option<Vec<ChannelDocument>>,
}

/// One channel of `[lines]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChannelDocument {
    /// The name.
    name: Spanned<String>,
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
}

/// Where the keys a rule of the core can break are in the file.
#[derive(Default)]
struct Spans {
    /// The device's name.
    name: Option<Range<usize>>,
    /// The USB serial number.
    usb_serial: Option<Range<usize>>,
    /// The port of a port match.
    port: Option<Range<usize>>,
    /// The UDP match.
    udp: Option<Range<usize>>,
    /// The TCP match.
    tcp: Option<Range<usize>>,
    /// The baud rate.
    baud: Option<Range<usize>>,
    /// The data bits.
    data_bits: Option<Range<usize>>,
    /// The framing mode, or the table's first key.
    framing: Option<Range<usize>>,
    /// The field delimiter.
    delimiter: Option<Range<usize>>,
    /// Each channel's name, label and unit.
    channels: Vec<[Option<Range<usize>>; 3]>,
    /// Where the keys of a binary message are.
    binary: binary::BinarySpans,
}

/// Returns the name the device file `text` gives its device. Only the name is
/// read, so that a recording made with another Octant's device file has one too.
pub(crate) fn device_name(text: &str) -> Option<String> {
    /// The one key wanted.
    #[derive(Deserialize)]
    struct Named {
        /// The device's name.
        name: String,
    }
    toml::from_str::<Named>(text).ok().map(|named| named.name)
}

/// Reads a device file.
///
/// # Errors
///
/// Returns what is wrong and, when it can, where: a syntax error, an unknown
/// key, a value of the wrong type or out of range, a format version above
/// [`FORMAT_VERSION`], or a rule of the core the device breaks.
pub(crate) fn read_device(text: &str) -> Result<ValidDevice, DeviceFileError> {
    let head: Head = toml::from_str(text).map_err(|error| parse_error(text, &error))?;
    let Some(version) = head.version else {
        return Err(error_at(
            text,
            None,
            "the file has no `octant-device = 1` line, so it is not a device file",
        ));
    };
    if *version.get_ref() > FORMAT_VERSION {
        return Err(error_at(
            text,
            Some(&version.span()),
            format!(
                "this device file is format version {}, made by a newer Octant; this one reads version {FORMAT_VERSION}",
                version.get_ref()
            ),
        ));
    }
    if *version.get_ref() != FORMAT_VERSION {
        return Err(error_at(
            text,
            Some(&version.span()),
            format!("`octant-device` must be {FORMAT_VERSION}"),
        ));
    }
    let document: Document = toml::from_str(text).map_err(|error| parse_error(text, &error))?;
    let mut spans = Spans {
        name: Some(document.name.span()),
        ..Spans::default()
    };
    build(text, document, &mut spans)?
        .validate()
        .map_err(|error| rule_error(text, &spans, &error))
}

/// Builds the spec from the document, collecting the spans.
fn build(text: &str, document: Document, spans: &mut Spans) -> Result<DeviceSpec, DeviceFileError> {
    let mut spec = DeviceSpec::lines(document.name.into_inner());
    if let Some(matcher) = document.matcher {
        spec.matcher = Some(read_match(text, matcher, spans)?);
    }
    if let Some(serial) = document.serial {
        spec.serial = Some(read_serial(text, &serial, spans)?);
    }
    if matches!(
        spec.matcher,
        Some(DeviceMatch::Udp { .. } | DeviceMatch::Tcp(_))
    ) {
        // A datagram and a TCP connection start at a line start: no partial
        // first line.
        spec.framing.skip_first_partial = false;
    }
    if let Some(framing) = document.framing {
        read_framing(text, &framing, &mut spec, spans)?;
    }
    if let Some(host_time) = document.host_time {
        spec.host_time = match host_time.get_ref().as_str() {
            "smoothed" => HostTime::Smoothed,
            "arrival" => HostTime::Arrival,
            other => {
                return Err(error_at(
                    text,
                    Some(&host_time.span()),
                    format!("`host_time` is \"smoothed\" or \"arrival\", not \"{other}\""),
                ))
            }
        };
    }
    if let (Some(_), Some(_)) = (&document.lines, &document.message) {
        return Err(error_at(
            text,
            spans.name.as_ref(),
            "a device is read as `[lines]` or as `[[message]]`, not both",
        ));
    }
    if let Some(lines) = document.lines {
        spec.decoder = DecoderSpec::Lines(read_lines(text, lines, spans)?);
    }
    if let Some(messages) = document.message {
        let binary = binary::read_messages(text, messages, &mut spans.binary)?;
        if let FrameMode::MarkerById { lengths, .. } = &mut spec.framing.mode {
            // The messages decide the id table; a message that breaks a rule
            // is reported by the check of the whole device below.
            if let Ok(table) = binary.id_table() {
                *lengths = table;
            }
        }
        spec.decoder = DecoderSpec::Binary(binary);
    }
    Ok(spec)
}

/// Reads an integer `value` into `T`, or says it is out of range.
fn integer<T: TryFrom<i64>>(
    text: &str,
    value: &Spanned<i64>,
    what: &str,
) -> Result<T, DeviceFileError> {
    T::try_from(*value.get_ref()).map_err(|_| {
        error_at(
            text,
            Some(&value.span()),
            format!("{what} {} is out of range", value.get_ref()),
        )
    })
}

/// Reads the `[match]` table: exactly one of `usb`, `port`, `udp` and `tcp`.
fn read_match(
    text: &str,
    matcher: MatchDocument,
    spans: &mut Spans,
) -> Result<DeviceMatch, DeviceFileError> {
    match (matcher.usb, matcher.port, matcher.udp, matcher.tcp) {
        (Some(usb), None, None, None) => {
            let usb = usb.into_inner();
            spans.usb_serial = usb.serial.as_ref().map(Spanned::span);
            Ok(DeviceMatch::Usb {
                vendor: integer(text, &usb.vendor, "the vendor id")?,
                product: integer(text, &usb.product, "the product id")?,
                serial: usb.serial.map(Spanned::into_inner),
            })
        }
        (None, Some(port), None, None) => {
            spans.port = Some(port.span());
            Ok(DeviceMatch::Port(port.into_inner()))
        }
        (None, None, Some(udp), None) => {
            spans.udp = Some(udp.span());
            read_udp(text, &udp)
        }
        (None, None, None, Some(tcp)) => {
            spans.tcp = Some(tcp.span());
            let tcp = tcp.into_inner();
            Ok(DeviceMatch::Tcp(TcpConfig {
                port: integer(text, &tcp.port, "the TCP port")?,
                host: tcp.host,
            }))
        }
        _ => Err(error_at(
            text,
            None,
            "`[match]` needs exactly one of `usb`, `port`, `udp` and `tcp`",
        )),
    }
}

/// Reads `udp = 5000` or `udp = { port = 5000, sender = "10.0.0.2" }`.
fn read_udp(text: &str, udp: &Spanned<Value>) -> Result<DeviceMatch, DeviceFileError> {
    let wrong = |what: String| error_at(text, Some(&udp.span()), what);
    let (port, sender) = match udp.get_ref() {
        Value::Integer(port) => (*port, None),
        Value::Table(table) => {
            let port = table
                .get("port")
                .and_then(Value::as_integer)
                .ok_or_else(|| wrong("`udp` needs a `port` number".to_owned()))?;
            let sender = match table.get("sender") {
                None => None,
                Some(Value::String(address)) => Some(
                    address
                        .parse::<IpAddr>()
                        .map_err(|_| wrong(format!("`{address}` is not an IP address")))?,
                ),
                Some(_) => return Err(wrong("`sender` is an IP address in quotes".to_owned())),
            };
            let known = |key: &&String| matches!(key.as_str(), "port" | "sender");
            if let Some(key) = table.keys().find(|key| !known(key)) {
                return Err(wrong(format!("unknown key `{key}` in `udp`")));
            }
            (port, sender)
        }
        _ => {
            return Err(wrong(
                "`udp` is a port number, or `{ port = 5000, sender = \"10.0.0.2\" }`".to_owned(),
            ))
        }
    };
    let port =
        u16::try_from(port).map_err(|_| wrong(format!("the UDP port {port} is out of range")))?;
    Ok(DeviceMatch::Udp { port, sender })
}

/// Reads the `[serial]` table; what is absent is 115200 8N1.
fn read_serial(
    text: &str,
    serial: &SerialDocument,
    spans: &mut Spans,
) -> Result<SerialSettings, DeviceFileError> {
    let mut settings = SerialSettings::default();
    if let Some(baud) = &serial.baud {
        spans.baud = Some(baud.span());
        settings.baud = integer(text, baud, "the baud rate")?;
    }
    if let Some(bits) = &serial.data_bits {
        spans.data_bits = Some(bits.span());
        settings.data_bits = integer(text, bits, "the data bits")?;
    }
    if let Some(parity) = &serial.parity {
        settings.parity = match parity.get_ref().as_str() {
            "none" => Parity::None,
            "even" => Parity::Even,
            "odd" => Parity::Odd,
            other => {
                return Err(error_at(
                    text,
                    Some(&parity.span()),
                    format!("`parity` is \"none\", \"even\" or \"odd\", not \"{other}\""),
                ))
            }
        };
    }
    if let Some(stop) = &serial.stop_bits {
        settings.stop_bits = match stop.get_ref() {
            1 => StopBits::One,
            2 => StopBits::Two,
            other => {
                return Err(error_at(
                    text,
                    Some(&stop.span()),
                    format!("`stop_bits` is 1 or 2, not {other}"),
                ))
            }
        };
    }
    Ok(settings)
}

/// Reads a list of bytes: `[0xAA, 0x55]`.
fn byte_list(text: &str, value: &Spanned<Value>, what: &str) -> Result<Vec<u8>, DeviceFileError> {
    let wrong = || {
        error_at(
            text,
            Some(&value.span()),
            format!("{what} is text, or a list of byte values from 0 to 255"),
        )
    };
    match value.get_ref() {
        Value::String(string) => Ok(string.as_bytes().to_vec()),
        Value::Array(items) => items
            .iter()
            .map(|item| {
                item.as_integer()
                    .and_then(|number| u8::try_from(number).ok())
                    .ok_or_else(wrong)
            })
            .collect(),
        _ => Err(wrong()),
    }
}

/// Reads the `[framing]` table into `spec`.
fn read_framing(
    text: &str,
    framing: &FramingDocument,
    spec: &mut DeviceSpec,
    spans: &mut Spans,
) -> Result<(), DeviceFileError> {
    spans.framing = framing.mode.as_ref().map(Spanned::span);
    if let Some(max) = &framing.max_frame {
        spec.framing.max_frame = integer(text, max, "the longest frame")?;
    }
    if let Some(skip) = &framing.skip_first_partial {
        spec.framing.skip_first_partial = *skip.get_ref();
    }
    let mode = framing
        .mode
        .as_ref()
        .map_or("delimiter", |mode| mode.get_ref().as_str());
    let mode_error = |what: &str| {
        error_at(
            text,
            framing.mode.as_ref().map(Spanned::span).as_ref(),
            what.to_owned(),
        )
    };
    let length = || -> Result<usize, DeviceFileError> {
        framing
            .length
            .as_ref()
            .ok_or_else(|| mode_error(&format!("the \"{mode}\" mode needs a `length`")))
            .and_then(|length| integer(text, length, "the frame length"))
    };
    spec.framing.mode = match mode {
        "delimiter" => match &framing.delimiter {
            Some(delimiter) => FrameMode::Delimiter(byte_list(text, delimiter, "`delimiter`")?),
            None => FrameMode::Delimiter(b"\n".to_vec()),
        },
        "fixed" => FrameMode::FixedLength(length()?),
        "marker" => {
            let Some(marker) = &framing.marker else {
                return Err(mode_error("the \"marker\" mode needs a `marker`"));
            };
            FrameMode::StartMarker {
                marker: byte_list(text, marker, "`marker`")?,
                length: length()?,
            }
        }
        "marker-by-id" => {
            let Some(marker) = &framing.marker else {
                return Err(mode_error("the \"marker-by-id\" mode needs a `marker`"));
            };
            let marker = byte_list(text, marker, "`marker`")?;
            let id_offset = match &framing.id_offset {
                Some(offset) => integer(text, offset, "the id offset")?,
                None => marker.len(),
            };
            // The id table is the messages' ids with their lengths: it is
            // filled in once the messages are read.
            FrameMode::MarkerById {
                marker,
                id_offset,
                lengths: Vec::new(),
            }
        }
        other => {
            return Err(mode_error(&format!(
            "`mode` is \"delimiter\", \"fixed\", \"marker\" or \"marker-by-id\", not \"{other}\""
        )))
        }
    };
    Ok(())
}

/// Reads the `[lines]` table.
fn read_lines(
    text: &str,
    lines: LinesDocument,
    spans: &mut Spans,
) -> Result<LinesSpec, DeviceFileError> {
    let mut spec = LinesSpec::default();
    if let Some(delimiter) = &lines.delimiter {
        spans.delimiter = Some(delimiter.span());
        spec.delimiter = match delimiter.get_ref() {
            Value::String(string) if string.len() == 1 => string.as_bytes()[0],
            Value::Integer(number) if u8::try_from(*number).is_ok() => {
                u8::try_from(*number).unwrap_or(b',')
            }
            _ => {
                return Err(error_at(
                    text,
                    Some(&delimiter.span()),
                    "`delimiter` is one character in quotes, such as \",\"",
                ))
            }
        };
    }
    if let Some(time) = &lines.time {
        spec.time = read_time(text, time)?;
    }
    for channel in lines.channels.unwrap_or_default() {
        spans.channels.push([
            Some(channel.name.span()),
            channel.label.as_ref().map(Spanned::span),
            channel.unit.as_ref().map(Spanned::span),
        ]);
        let detail = detail::read_detail(
            text,
            &detail::DetailKeys {
                kind: channel.kind.as_ref(),
                states: channel.states.as_ref(),
                limits: channel.limits.as_ref(),
                range: channel.range.as_ref(),
            },
        )?;
        spec.channels.push(ChannelSpec {
            name: channel.name.into_inner(),
            label: channel.label.map(Spanned::into_inner),
            unit: channel.unit.map(Spanned::into_inner),
            detail,
        });
    }
    Ok(spec)
}

/// Reads `time = "host"` or `time = { column = 0, unit = "ms" }`.
fn read_time(text: &str, time: &Spanned<Value>) -> Result<TimeSource, DeviceFileError> {
    let wrong = |what: &str| error_at(text, Some(&time.span()), what.to_owned());
    match time.get_ref() {
        Value::String(word) if word == "host" => Ok(TimeSource::Host),
        Value::Table(table) => {
            if let Some(key) = table
                .keys()
                .find(|key| !matches!(key.as_str(), "column" | "unit"))
            {
                return Err(wrong(&format!("unknown key `{key}` in `time`")));
            }
            if table.get("column").and_then(Value::as_integer) != Some(0) {
                return Err(wrong("the time column is the first field: `column = 0`"));
            }
            let unit = table.get("unit").and_then(Value::as_str);
            let unit = unit
                .and_then(TimeUnit::from_symbol)
                .ok_or_else(|| wrong("the time `unit` is \"s\", \"ms\", \"us\" or \"ns\""))?;
            Ok(TimeSource::Column(unit))
        }
        _ => Err(wrong(
            "`time` is \"host\", or `{ column = 0, unit = \"ms\" }`",
        )),
    }
}

/// Maps a rule of the core to the key it came from.
fn rule_error(text: &str, spans: &Spans, error: &DeviceError) -> DeviceFileError {
    if spans.channels.is_empty() {
        if let Some(span) = binary::rule_span(&spans.binary, error) {
            return error_at(text, Some(&span), error.to_string());
        }
    }
    let channel = |index: usize, field: usize| {
        spans
            .channels
            .get(index)
            .and_then(|spans| spans[field].clone().or_else(|| spans[0].clone()))
    };
    let span = match error {
        DeviceError::EmptyName | DeviceError::NameTooLong { .. } => spans.name.clone(),
        DeviceError::Channel { index, rule } => channel(
            *index,
            match rule {
                ChannelRule::EmptyLabel | ChannelRule::LabelTooLong { .. } => 1,
                ChannelRule::EmptyUnit | ChannelRule::UnitTooLong { .. } => 2,
                _ => 0,
            },
        ),
        DeviceError::DuplicateChannel { second, .. } => channel(*second, 0),
        DeviceError::TooManyChannels { .. } => {
            spans.channels.first().and_then(|first| first[0].clone())
        }
        DeviceError::DelimiterInFraming { .. } => spans.delimiter.clone().or(spans.framing.clone()),
        DeviceError::Framing(_)
        | DeviceError::BinaryNeedsLengthFraming
        | DeviceError::ManyMessagesNeedIdFraming
        | DeviceError::IdTableMismatch
        | DeviceError::FrameLengthMismatch { .. } => spans.framing.clone(),
        DeviceError::BaudOutOfRange { .. } => spans.baud.clone(),
        DeviceError::DataBitsOutOfRange { .. } => spans.data_bits.clone(),
        DeviceError::EmptyUsbSerial => spans.usb_serial.clone(),
        DeviceError::EmptyPortName => spans.port.clone(),
        DeviceError::ZeroUdpPort => spans.udp.clone(),
        DeviceError::BadTcpAddress => spans.tcp.clone(),
        // The rules of messages, which have had their place looked up.
        DeviceError::NoMessages
        | DeviceError::MessageNeedsId { .. }
        | DeviceError::DuplicateMessageId { .. }
        | DeviceError::Message(_) => None,
    };
    error_at(text, span.as_ref(), error.to_string())
}

#[cfg(test)]
mod tests;
