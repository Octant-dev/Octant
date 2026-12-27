//! # Devices: Writing
//!
//! Writes a device as a commented file. Every setting is written explicitly, so
//! that the file reads back as the same device.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/devices/write.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`write_device`] | fn | a [`ValidDevice`] as a commented file that reads back as the same device |
//! | [`quote`] | fn | a text as a TOML string |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::ingest` (the device); [`super::binary`] (messages), [`super::detail`] (what a channel says of itself) |
//! | Used by | [`super::remember`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{binary, detail, FORMAT_VERSION};
use octant_origin::ingest::{
    DecoderSpec, DeviceMatch, FrameMode, FramerConfig, HostTime, LinesSpec, Parity, SerialSettings,
    StopBits, TimeSource, ValidDevice,
};
use std::fmt::Write as _;

/// Quotes `text` as a TOML basic string.
pub(super) fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if control.is_control() => {
                let _ = write!(out, "\\u{:04X}", u32::from(control));
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Writes `bytes` as quoted text when they are text, else as a list of
/// bytes.
fn bytes_value(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => quote(text),
        Err(_) => list(bytes),
    }
}

/// Writes `bytes` as a list: `[0xAA, 0x55]`.
fn list(bytes: &[u8]) -> String {
    let items: Vec<String> = bytes.iter().map(|byte| format!("0x{byte:02X}")).collect();
    format!("[{}]", items.join(", "))
}

/// Writes `device` as a device file with a comment for each section; it reads
/// back as the same device.
#[must_use]
pub(crate) fn write_device(device: &ValidDevice) -> String {
    let spec = device.spec();
    let mut out = String::new();
    out.push_str("# An Octant device file. The format is described in docs/DEVICE-FORMAT.md.\n");
    let _ = writeln!(out, "octant-device = {FORMAT_VERSION}");
    let _ = writeln!(out, "name = {}", quote(&spec.name));
    let host_time = match spec.host_time {
        HostTime::Smoothed => "smoothed",
        HostTime::Arrival => "arrival",
    };
    out.push_str("# Whether the times of host-timed lines are smoothed (\"smoothed\") or the arrival (\"arrival\").\n");
    let _ = writeln!(out, "host_time = \"{host_time}\"");
    if let Some(matcher) = &spec.matcher {
        write_match(&mut out, matcher);
    }
    if let Some(serial) = spec.serial {
        write_serial(&mut out, serial);
    }
    write_framing(&mut out, &spec.framing);
    match &spec.decoder {
        DecoderSpec::Lines(lines) => write_lines(&mut out, lines),
        DecoderSpec::Binary(binary) => binary::write_messages(&mut out, binary),
        _ => {}
    }
    out
}

/// Writes the `[match]` table.
fn write_match(out: &mut String, matcher: &DeviceMatch) {
    out.push_str("\n# How a port or socket is recognised as this device.\n[match]\n");
    match matcher {
        DeviceMatch::Usb {
            vendor,
            product,
            serial,
        } => {
            let _ = write!(
                out,
                "usb = {{ vendor = 0x{vendor:04X}, product = 0x{product:04X}"
            );
            if let Some(serial) = serial {
                let _ = write!(out, ", serial = {}", quote(serial));
            }
            out.push_str(" }\n");
        }
        DeviceMatch::Port(port) => {
            let _ = writeln!(out, "port = {}", quote(port));
        }
        DeviceMatch::Udp { port, sender: None } => {
            let _ = writeln!(out, "udp = {port}");
        }
        DeviceMatch::Udp {
            port,
            sender: Some(sender),
        } => {
            let _ = writeln!(
                out,
                "udp = {{ port = {port}, sender = {} }}",
                quote(&sender.to_string())
            );
        }
        DeviceMatch::Tcp(address) => {
            let _ = writeln!(
                out,
                "tcp = {{ host = {}, port = {} }}",
                quote(&address.host),
                address.port
            );
        }
    }
}

/// Writes the `[serial]` table.
fn write_serial(out: &mut String, serial: SerialSettings) {
    let parity = match serial.parity {
        Parity::None => "none",
        Parity::Even => "even",
        Parity::Odd => "odd",
    };
    let stop = match serial.stop_bits {
        StopBits::One => 1,
        StopBits::Two => 2,
    };
    out.push_str("\n# Serial port settings.\n[serial]\n");
    let _ = writeln!(out, "baud = {}", serial.baud);
    let _ = writeln!(out, "data_bits = {}", serial.data_bits);
    let _ = writeln!(out, "parity = \"{parity}\"");
    let _ = writeln!(out, "stop_bits = {stop}");
}

/// Writes the `[framing]` table.
fn write_framing(out: &mut String, framing: &FramerConfig) {
    out.push_str("\n# How the byte stream is cut into frames.\n[framing]\n");
    match &framing.mode {
        FrameMode::Delimiter(delimiter) => {
            out.push_str("mode = \"delimiter\"\n");
            let _ = writeln!(out, "delimiter = {}", bytes_value(delimiter));
        }
        FrameMode::FixedLength(length) => {
            out.push_str("mode = \"fixed\"\n");
            let _ = writeln!(out, "length = {length}");
        }
        FrameMode::StartMarker { marker, length } => {
            out.push_str("mode = \"marker\"\n");
            let _ = writeln!(out, "marker = {}", list(marker));
            let _ = writeln!(out, "length = {length}");
        }
        FrameMode::MarkerById {
            marker, id_offset, ..
        } => {
            out.push_str("mode = \"marker-by-id\"\n");
            let _ = writeln!(out, "marker = {}", list(marker));
            let _ = writeln!(out, "id_offset = {id_offset}");
        }
    }
    let _ = writeln!(out, "max_frame = {}", framing.max_frame);
    let _ = writeln!(out, "skip_first_partial = {}", framing.skip_first_partial);
}

/// Writes the `[lines]` table.
fn write_lines(out: &mut String, lines: &LinesSpec) {
    out.push_str("\n# Lines of numbers separated by a delimiter.\n[lines]\n");
    if lines.delimiter.is_ascii() {
        let _ = writeln!(
            out,
            "delimiter = {}",
            quote(&char::from(lines.delimiter).to_string())
        );
    } else {
        let _ = writeln!(out, "delimiter = {}", lines.delimiter);
    }
    match lines.time {
        TimeSource::Host => out.push_str("time = \"host\"\n"),
        TimeSource::Column(unit) => {
            let unit = unit.symbol();
            let _ = writeln!(out, "time = {{ column = 0, unit = \"{unit}\" }}");
        }
    }
    if !lines.channels.is_empty() {
        out.push_str(
            "# The channels in the order of a line, not counting a time column.\nchannels = [\n",
        );
        for channel in &lines.channels {
            let _ = write!(out, "  {{ name = {}", quote(&channel.name));
            if let Some(label) = &channel.label {
                let _ = write!(out, ", label = {}", quote(label));
            }
            if let Some(unit) = &channel.unit {
                let _ = write!(out, ", unit = {}", quote(unit));
            }
            detail::write_detail(out, &channel.detail);
            out.push_str(" },\n");
        }
        out.push_str("]\n");
    }
}

#[cfg(test)]
mod tests;
