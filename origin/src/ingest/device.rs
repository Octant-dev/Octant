//! # Device model
//!
//! Describes one device the way a person would: how to recognise it, how to
//! open it, how its bytes are cut and read, and what its channels are called.
//! A [`DeviceSpec`] is plain data with no text format in it (the app reads and
//! writes the device file); [`DeviceSpec::validate`] checks every rule a file
//! can break and gives a [`ValidDevice`], the only thing the reader accepts.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/device.rs` | Core | Arturo de los Rios | 2026-11-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`DeviceSpec`] | struct | name, [`DeviceMatch`], [`SerialSettings`], framing, [`DecoderSpec`], [`HostTime`]; [`DeviceSpec::lines`] (the serial defaults), [`DeviceSpec::validate`] |
//! | [`DeviceMatch`] | enum | how a port or socket is recognised: USB vendor, product and serial number; a port name; a UDP port and sender |
//! | [`SerialSettings`] | struct | baud, data bits, parity and stop bits, without a port; [`SerialSettings::config`] gives a [`SerialConfig`] |
//! | [`DecoderSpec`], [`LinesSpec`], [`ChannelSpec`] | enum, structs | how frames are read: `Lines` of delimited numbers, with time from the host or a column and, if wanted, the channels by name, label and unit; or `Binary` messages ([`BinarySpec`]) |
//! | [`ChannelDetail`], [`KindSpec`] | struct, enum | what a channel is beyond its name: a number, on/off or a state (with its labels), and a number's warning and alarm limits and display range; [`MAX_STATES`], [`MAX_STATE_LABEL`] bound the labels |
//! | [`BinarySpec`], [`MessageSpec`], [`FieldSpec`], [`FieldType`], [`BitSpec`], [`Endian`], [`MessageTime`], [`ChecksumSpec`], [`ChecksumKind`], [`ChecksumRange`] | structs, enums | a binary device's messages: id, length, byte order, time, checksum and typed fields |
//! | [`HostTime`] | enum | `Smoothed` (default) or `Arrival`: whether the times of a host-timed source are smoothed |
//! | [`ValidDevice`] | struct | a checked device: [`spec`](ValidDevice::spec), the resolved channel [`layout`](ValidDevice::layout), what each channel [`descriptions`](ValidDevice::descriptions) are, [`decoder_config`](ValidDevice::decoder_config) |
//! | [`DeviceError`], [`ChannelRule`], [`MessageRule`] | enum | the rule a spec broke, with a sentence: of the device, of one of its channels, of one of its messages |
//! | [`MAX_DEVICE_NAME`] | const | the longest device name, in characters: 128 |
//!
//! ## Design
//!
//! - **Validation is the one door.** [`ValidDevice`] has no public
//!   constructor but [`DeviceSpec::validate`], and its fields are private, so
//!   what the reader builds a framer and a decoder from has been checked: the
//!   framer settings (through [`Framer::new`](super::Framer::new)), the field delimiter against the
//!   frame delimiter, the channels' names, labels and units, the serial
//!   settings, and the match.
//! - **Channels are the data fields.** [`LinesSpec::channels`] lists the
//!   channels of a line in order; when the time comes from a column, that first
//!   field is not a channel and is not in the list. An empty list means the
//!   channels are learned from the stream, as before.
//! - **The enum grows.** [`DecoderSpec`] is `#[non_exhaustive]`: the binary
//!   decoder is a new variant, and code outside the crate must have a fallback
//!   arm.
//!
//! | File | Holds |
//! |---|---|
//! | `device.rs` | the device as described: match, serial settings, framing, decoder |
//! | `device/channel.rs` | its channels, and their rules |
//! | `device/message.rs` | its binary messages, and their rules |
//! | `device/valid.rs` | the check, and the checked device |
//! | `device/error.rs` | the rule that was broken |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::binary_decoder`] (a binary device's plan), [`super::framer`], [`super::line_decoder`], [`super::serial`], [`crate::naming`] |
//! | Used by | [`super::live`] (`LiveConfig::from_device`), `app/src/live.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod channel;
mod error;
mod message;
#[cfg(test)]
mod tests;
mod valid;

pub(crate) use channel::{is_valid_description, resolve_names};
pub use channel::{ChannelDetail, ChannelRule, ChannelSpec, KindSpec, MAX_STATES, MAX_STATE_LABEL};
pub use error::DeviceError;
pub use message::{
    BinarySpec, BitSpec, ChecksumKind, ChecksumRange, ChecksumSpec, Endian, FieldSpec, FieldType,
    MessageRule, MessageSpec, MessageTime,
};
pub use valid::ValidDevice;

use super::framer::FramerConfig;
use super::line_decoder::TimeSource;
use super::serial::{Parity, PortInfo, SerialConfig, StopBits, DEFAULT_BAUD};
use super::tcp::TcpConfig;
use std::net::IpAddr;

/// The longest device name, in characters.
pub const MAX_DEVICE_NAME: usize = 128;

/// The fastest baud rate a device may ask for.
const MAX_BAUD: u32 = 4_000_000;

/// A device as described, not yet checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceSpec {
    /// The device's name, 1 to [`MAX_DEVICE_NAME`] characters.
    pub name: String,
    /// How a port or socket is recognised, if it is to be.
    pub matcher: Option<DeviceMatch>,
    /// The serial settings; 115200 8N1 when `None`.
    pub serial: Option<SerialSettings>,
    /// How the byte stream is cut into frames.
    pub framing: FramerConfig,
    /// How a frame is read.
    pub decoder: DecoderSpec,
    /// Whether host time is smoothed.
    pub host_time: HostTime,
}

impl DeviceSpec {
    /// Returns a text device called `name` with the settings of a serial
    /// source: lines ending in a line feed, comma-separated, stamped with the
    /// host clock, the partial first line thrown away, and channels learned
    /// from the stream.
    #[must_use]
    pub fn lines(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            matcher: None,
            serial: None,
            framing: FramerConfig {
                skip_first_partial: true,
                ..FramerConfig::default()
            },
            decoder: DecoderSpec::Lines(LinesSpec::default()),
            host_time: HostTime::default(),
        }
    }
}

/// How a port or a socket is recognised as this device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceMatch {
    /// A USB device: its ids, and its serial number to tell two boards of one
    /// model apart.
    Usb {
        /// The vendor id.
        vendor: u16,
        /// The product id.
        product: u16,
        /// The serial number, when the match must name one board.
        serial: Option<String>,
    },
    /// A port by name (`COM5`, `/dev/ttyACM0`).
    Port(String),
    /// A UDP source by local port, and the sender's address when given.
    Udp {
        /// The local port.
        port: u16,
        /// The only IP address accepted, if given.
        sender: Option<IpAddr>,
    },
    /// A device that listens on a TCP port, by its address.
    Tcp(TcpConfig),
}

impl DeviceMatch {
    /// Returns whether the serial port `port` is this device: a USB match
    /// needs the vendor and product to be equal and, when it names a serial
    /// number, that too; a port match needs the name to be equal. A UDP
    /// or TCP match is never a serial port.
    #[must_use]
    pub fn matches(&self, port: &PortInfo) -> bool {
        match self {
            Self::Usb {
                vendor,
                product,
                serial,
            } => port.usb.as_ref().is_some_and(|usb| {
                usb.vendor == *vendor
                    && usb.product == *product
                    && serial
                        .as_ref()
                        .is_none_or(|wanted| usb.serial.as_ref() == Some(wanted))
            }),
            Self::Port(name) => port.name == *name,
            Self::Udp { .. } | Self::Tcp(_) => false,
        }
    }

    /// Returns whether this match names a serial number, which makes it more
    /// specific than one that does not.
    #[must_use]
    pub fn names_a_serial_number(&self) -> bool {
        matches!(
            self,
            Self::Usb {
                serial: Some(_),
                ..
            }
        )
    }
}

/// A serial port's settings without its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SerialSettings {
    /// The baud rate, 1 to 4 000 000.
    pub baud: u32,
    /// Data bits in a byte, 5 to 8.
    pub data_bits: u8,
    /// The parity.
    pub parity: Parity,
    /// The stop bits.
    pub stop_bits: StopBits,
}

impl Default for SerialSettings {
    /// 115200 baud, 8 data bits, no parity, one stop bit.
    fn default() -> Self {
        Self {
            baud: DEFAULT_BAUD,
            data_bits: 8,
            parity: Parity::None,
            stop_bits: StopBits::One,
        }
    }
}

impl SerialSettings {
    /// Returns the settings of the port `port`.
    #[must_use]
    pub fn config(&self, port: impl Into<String>) -> SerialConfig {
        SerialConfig {
            port: port.into(),
            baud: self.baud,
            data_bits: self.data_bits,
            parity: self.parity,
            stop_bits: self.stop_bits,
        }
    }
}

/// How a device's frames are read.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DecoderSpec {
    /// Lines of delimited numbers.
    Lines(LinesSpec),
    /// Fixed-length binary frames.
    Binary(BinarySpec),
}

/// A text device: lines of delimited numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinesSpec {
    /// The byte between fields.
    pub delimiter: u8,
    /// Where time comes from; a column is the first field of a line.
    pub time: TimeSource,
    /// The channels, in order, not counting a time column; empty when they
    /// are to be learned from the stream (a header, or `ch1`, `ch2`, ...).
    pub channels: Vec<ChannelSpec>,
}

impl Default for LinesSpec {
    /// Comma-separated, host time, no channels given.
    fn default() -> Self {
        Self {
            delimiter: b',',
            time: TimeSource::Host,
            channels: Vec::new(),
        }
    }
}

/// Whether host-time samples are smoothed by a
/// [`HostTimeline`](super::clock::HostTimeline) to the lower envelope of their
/// arrivals. Device time is never smoothed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HostTime {
    /// Each line's time is smoothed over the jitter of the link.
    #[default]
    Smoothed,
    /// Each line's time is its arrival.
    Arrival,
}
