//! # Device Errors
//!
//! The rule a device spec broke, in a sentence a person can act on.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/device/error.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`DeviceError`] | enum | the rule a spec broke: of the device itself, of its channels ([`ChannelRule`]) or of its messages ([`MessageRule`]) |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`FramerError`]; the rules of channels and of messages |
//! | Used by | [`super::DeviceSpec::validate`]; the reader of device files, which finds the line a rule came from |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{ChannelRule, MessageRule, MAX_BAUD, MAX_DEVICE_NAME};
use crate::ingest::framer::FramerError;
use std::fmt;

/// The rule a [`DeviceSpec`](super::DeviceSpec) broke.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceError {
    /// The device has no name.
    EmptyName,
    /// The device's name is too long.
    NameTooLong {
        /// Its length in characters.
        length: usize,
    },
    /// A USB match names an empty serial number.
    EmptyUsbSerial,
    /// A port match names an empty port.
    EmptyPortName,
    /// A UDP match names port 0.
    ZeroUdpPort,
    /// A TCP match names no host that can be one, or port 0.
    BadTcpAddress,
    /// The baud rate is not from 1 to 4 000 000.
    BaudOutOfRange {
        /// The baud rate.
        baud: u32,
    },
    /// The data bits are not from 5 to 8.
    DataBitsOutOfRange {
        /// The data bits.
        bits: u8,
    },
    /// The framer settings are refused.
    Framing(FramerError),
    /// The byte between fields is part of the frame delimiter.
    DelimiterInFraming {
        /// The byte.
        byte: u8,
    },
    /// A channel broke a rule of its own.
    Channel {
        /// The channel's place in the list, from 0.
        index: usize,
        /// The rule.
        rule: ChannelRule,
    },
    /// Two channels have one id after the naming rule.
    DuplicateChannel {
        /// The place of the first.
        first: usize,
        /// The place of the second.
        second: usize,
        /// The id they share.
        id: String,
    },
    /// More channels than a line may have fields.
    TooManyChannels {
        /// How many were given.
        count: usize,
        /// The most there may be.
        most: usize,
    },
    /// A binary device has no message.
    NoMessages,
    /// A device with several messages is not cut by a start marker with an id.
    ManyMessagesNeedIdFraming,
    /// A message has no id, which several messages (or an id framing) need.
    MessageNeedsId {
        /// The message's place, from 0.
        index: usize,
    },
    /// Two messages have one id.
    DuplicateMessageId {
        /// The id.
        id: u8,
    },
    /// The id table of the framing is not the messages' ids with their
    /// frame lengths.
    IdTableMismatch,
    /// A binary device is cut by a delimiter.
    BinaryNeedsLengthFraming,
    /// The frame length of the framing is not the message's.
    FrameLengthMismatch {
        /// The framing's.
        frame: usize,
        /// The message's.
        message: usize,
    },
    /// A message broke a rule of its own.
    Message(MessageRule),
}

impl From<MessageRule> for DeviceError {
    fn from(rule: MessageRule) -> Self {
        Self::Message(rule)
    }
}

impl fmt::Display for DeviceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyName => formatter.write_str("the device has no name"),
            Self::NameTooLong { length } => write!(
                formatter,
                "the device's name is {length} characters, more than the {MAX_DEVICE_NAME} allowed"
            ),
            Self::Channel { index, rule } => write!(formatter, "channel {} {rule}", index + 1),
            Self::DuplicateChannel { first, second, id } => write!(
                formatter,
                "channels {} and {} would both be `{id}`",
                first + 1,
                second + 1
            ),
            Self::TooManyChannels { count, most } => write!(
                formatter,
                "{count} channels, but a line may have at most {most}"
            ),
            Self::DelimiterInFraming { byte } => write!(
                formatter,
                "the field delimiter {} is part of the frame delimiter, so a line would end inside its own fields",
                byte.escape_ascii()
            ),
            Self::Framing(error) => write!(formatter, "the framing is refused: {error}"),
            Self::BaudOutOfRange { baud } => {
                write!(formatter, "the baud rate {baud} is not from 1 to {MAX_BAUD}")
            }
            Self::DataBitsOutOfRange { bits } => {
                write!(formatter, "{bits} data bits is not from 5 to 8")
            }
            Self::EmptyUsbSerial => formatter.write_str("the USB match has an empty serial number"),
            Self::EmptyPortName => formatter.write_str("the port match has an empty port name"),
            Self::ZeroUdpPort => formatter.write_str("the UDP match names port 0"),
            Self::BadTcpAddress => formatter.write_str(
                "the TCP match needs a host, such as 192.168.1.40, and a port that is not 0",
            ),
            Self::NoMessages => formatter.write_str("a binary device has no message"),
            Self::ManyMessagesNeedIdFraming => formatter.write_str(
                "a device with several messages is cut by a start marker with an id (`marker-by-id`)",
            ),
            Self::MessageNeedsId { index } => {
                write!(formatter, "message {} has no id", index + 1)
            }
            Self::DuplicateMessageId { id } => {
                write!(formatter, "two messages have the id {id}")
            }
            Self::IdTableMismatch => formatter.write_str(
                "the framing's id table must list each message's id with the message's frame length, and no other",
            ),
            Self::BinaryNeedsLengthFraming => formatter.write_str(
                "a binary device is cut by a fixed length or a start marker with a length, not by a delimiter",
            ),
            Self::FrameLengthMismatch { frame, message } => write!(
                formatter,
                "the framing cuts frames of {frame} bytes but the message is {message} bytes"
            ),
            Self::Message(rule) => rule.fmt(formatter),
        }
    }
}

impl std::error::Error for DeviceError {}
