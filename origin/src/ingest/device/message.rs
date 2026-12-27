//! # Messages of a Binary Device
//!
//! What a device file says of a binary message, the rules it must keep, and the
//! check of a device's messages against its framing.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/device/message.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`BinarySpec`], [`MessageSpec`] | struct | a binary device's messages: id, length, byte order, time, checksum and typed fields |
//! | [`FieldSpec`], [`FieldType`], [`BitSpec`], [`Endian`] | enum, struct | a value, named bits or padding; the types; the byte order |
//! | [`MessageTime`] | enum | where a message's time comes from: the arrival, or an integer field |
//! | [`ChecksumSpec`], [`ChecksumKind`], [`ChecksumRange`] | struct, enum | a message's checksum: algorithm, bytes covered, place |
//! | [`MessageRule`] | enum | the rule a message broke, with a sentence |
//! | `check_binary` | fn | lays the messages out and checks that the framing cuts them |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`BinaryPlan`] (lays the messages out) |
//! | Used by | [`super::DeviceSpec::validate`]; [`crate::ingest::binary_decoder`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{ChannelDetail, DeviceError};
use crate::ingest::binary_decoder::BinaryPlan;
use crate::ingest::framer::{FrameMode, FramerConfig};
use crate::ingest::line_decoder::TimeUnit;
use std::fmt;

/// A binary device: the messages it sends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BinarySpec {
    /// The messages: one, or several told apart by an id.
    pub messages: Vec<MessageSpec>,
}

impl BinarySpec {
    /// Returns each message's id with its frame length, in order: the id
    /// table an id framing needs, which the messages already determine.
    ///
    /// # Errors
    ///
    /// Returns the rule a message breaks, or the missing id of one.
    pub fn id_table(&self) -> Result<Vec<(u8, usize)>, DeviceError> {
        let plan = BinaryPlan::new(&self.messages, None)?;
        plan.frame_lengths()
            .into_iter()
            .enumerate()
            .map(|(index, (id, length))| {
                id.map(|id| (id, length))
                    .ok_or(DeviceError::MessageNeedsId { index })
            })
            .collect()
    }
}

/// One kind of message a binary device sends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageSpec {
    /// The id that tells it from other kinds (used when a device sends
    /// several kinds).
    pub id: Option<u8>,
    /// The frame's length; computed from the fields when `None`.
    pub length: Option<usize>,
    /// The byte order.
    pub endian: Endian,
    /// Where time comes from.
    pub time: MessageTime,
    /// The checksum, if the message has one.
    pub checksum: Option<ChecksumSpec>,
    /// The fields, in order.
    pub fields: Vec<FieldSpec>,
}

/// A part of a binary message.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldSpec {
    /// A number: a channel of `raw * scale + add`.
    Value {
        /// The channel's name.
        name: String,
        /// The type.
        ty: FieldType,
        /// Where it starts in the frame; after the field before when `None`.
        offset: Option<usize>,
        /// Multiplies the raw value; 1 by default.
        scale: f64,
        /// Added after the scale; 0 by default.
        add: f64,
        /// What a person reads; the name when `None`.
        label: Option<String>,
        /// The unit.
        unit: Option<String>,
        /// The kind, states, limits and range.
        detail: ChannelDetail,
    },
    /// Named bits of an integer: a 0/1 channel for each; the field itself is
    /// not a channel.
    Bits {
        /// The field's name.
        name: String,
        /// The integer type.
        ty: FieldType,
        /// Where it starts in the frame; after the field before when `None`.
        offset: Option<usize>,
        /// The bits.
        bits: Vec<BitSpec>,
    },
    /// Padding of this many bytes.
    Skip(usize),
}

// A spec that has been validated holds only finite scales, so equality is
// reflexive for every spec the reader accepts.
impl Eq for FieldSpec {}

/// One named bit of an integer field, a 0/1 channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BitSpec {
    /// The channel's name.
    pub name: String,
    /// The bit, from 0 at the least significant.
    pub bit: u8,
}

/// The type of a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldType {
    /// Unsigned 8 bits.
    U8,
    /// Signed 8 bits.
    I8,
    /// Unsigned 16 bits.
    U16,
    /// Signed 16 bits.
    I16,
    /// Unsigned 32 bits.
    U32,
    /// Signed 32 bits.
    I32,
    /// Unsigned 64 bits.
    U64,
    /// Signed 64 bits.
    I64,
    /// IEEE 754 single.
    F32,
    /// IEEE 754 double.
    F64,
}

impl FieldType {
    /// Returns how many bytes the type takes.
    #[must_use]
    pub fn width(self) -> usize {
        match self {
            Self::U8 | Self::I8 => 1,
            Self::U16 | Self::I16 => 2,
            Self::U32 | Self::I32 | Self::F32 => 4,
            Self::U64 | Self::I64 | Self::F64 => 8,
        }
    }

    /// Returns whether the type is an integer.
    #[must_use]
    pub fn is_integer(self) -> bool {
        !matches!(self, Self::F32 | Self::F64)
    }
}

/// The byte order of a message's numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Endian {
    /// Least significant byte first.
    #[default]
    Little,
    /// Most significant byte first.
    Big,
}

/// Where a message's time comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MessageTime {
    /// The arrival.
    Host,
    /// An integer field of the message, which is not a channel.
    Field {
        /// The field's name.
        name: String,
        /// The unit of its value.
        unit: TimeUnit,
    },
}

/// A message's checksum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChecksumSpec {
    /// The algorithm.
    pub kind: ChecksumKind,
    /// The bytes it covers.
    pub over: ChecksumRange,
    /// Where its value is stored: the end of the frame when `None`.
    pub at: Option<usize>,
}

/// A checksum algorithm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChecksumKind {
    /// The sum of the bytes modulo 256.
    Sum8,
    /// The exclusive or of the bytes.
    Xor8,
    /// CRC-16/CCITT-FALSE.
    Crc16Ccitt,
    /// CRC-16/MODBUS.
    Crc16Modbus,
    /// CRC-32 (IEEE 802.3).
    Crc32,
}

impl ChecksumKind {
    /// Returns how many bytes the stored value takes.
    #[must_use]
    pub fn width(self) -> usize {
        match self {
            Self::Sum8 | Self::Xor8 => 1,
            Self::Crc16Ccitt | Self::Crc16Modbus => 2,
            Self::Crc32 => 4,
        }
    }
}

/// The bytes a checksum covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChecksumRange {
    /// The frame up to the checksum.
    BeforeChecksum,
    /// These bytes, from `start` up to but not including `end`.
    Bytes {
        /// The first byte.
        start: usize,
        /// One past the last.
        end: usize,
    },
}

/// The rule a message of a binary device broke.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MessageRule {
    /// A message has no fields that make a channel.
    NoChannels,
    /// A message's length is 0.
    LengthZero,
    /// A field has no name.
    EmptyFieldName,
    /// Two fields share bytes.
    FieldsOverlap {
        /// The earlier field.
        first: String,
        /// The one that starts inside it.
        second: String,
    },
    /// A field ends after the message does.
    FieldPastLength {
        /// The field.
        field: String,
        /// Where it ends.
        end: usize,
        /// The message's length.
        length: usize,
    },
    /// A bit is past the width of its integer.
    BitPastWidth {
        /// The field.
        field: String,
        /// The bit.
        bit: u8,
        /// The width in bits.
        width: usize,
    },
    /// A bits field is a float.
    BitsOnFloat {
        /// The field.
        field: String,
    },
    /// A bits field names no bit.
    BitsEmpty {
        /// The field.
        field: String,
    },
    /// The time field is not in the message.
    NoSuchTimeField {
        /// The name asked for.
        name: String,
    },
    /// The time field is a float.
    TimeFieldNotInteger {
        /// The name.
        name: String,
    },
    /// The time field has a scale other than 1 or an added value other than
    /// 0.
    TimeFieldScaled {
        /// The name.
        name: String,
    },
    /// Two fields of a message have one name.
    DuplicateFieldName {
        /// The name.
        name: String,
    },
    /// A scale or an added value is not finite.
    ScaleNotFinite {
        /// The field.
        field: String,
    },
    /// The checksum does not fit in the frame.
    ChecksumOutsideFrame {
        /// Where it ends.
        end: usize,
        /// The frame's length.
        length: usize,
    },
    /// The checksum shares bytes with a field.
    ChecksumOverlapsField {
        /// The field.
        field: String,
    },
    /// The bytes a checksum covers are empty, outside the frame or include
    /// the checksum.
    ChecksumRangeInvalid {
        /// The first byte.
        start: usize,
        /// One past the last.
        end: usize,
        /// The frame's length.
        length: usize,
    },
}

impl fmt::Display for MessageRule {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoChannels => formatter.write_str("the message has no field that makes a channel"),
            Self::LengthZero => formatter.write_str("the message's length is 0"),
            Self::EmptyFieldName => formatter.write_str("a field has no name"),
            Self::FieldsOverlap { first, second } => write!(formatter, "fields `{first}` and `{second}` share bytes"),
            Self::FieldPastLength { field, end, length } => write!(formatter, "field `{field}` ends at byte {end}, after the message's {length} bytes"),
            Self::BitPastWidth { bit, field, width } => write!(formatter, "bit {bit} of `{field}` is past its {width} bits"),
            Self::BitsOnFloat { field } => write!(formatter, "`{field}` has bits but is a float, not an integer"),
            Self::BitsEmpty { field } => write!(formatter, "`{field}` has bits but names none"),
            Self::NoSuchTimeField { name } => write!(formatter, "the time field `{name}` is not a field of the message"),
            Self::TimeFieldNotInteger { name } => write!(formatter, "the time field `{name}` is a float, not an integer"),
            Self::TimeFieldScaled { name } => write!(formatter, "the time field `{name}` has a scale or an added value; device time is read as it is"),
            Self::DuplicateFieldName { name } => write!(formatter, "two fields of the message are named `{name}`"),
            Self::ScaleNotFinite { field } => write!(formatter, "the scale or added value of `{field}` is not a finite number"),
            Self::ChecksumOutsideFrame { end, length } => write!(formatter, "the checksum ends at byte {end}, after the message's {length} bytes"),
            Self::ChecksumOverlapsField { field } => write!(formatter, "the checksum shares bytes with field `{field}`"),
            Self::ChecksumRangeInvalid { start, end, length } => write!(formatter, "the checksum covers bytes {start} to {end} of {length}, which is empty, outside the frame or includes the checksum"),
        }
    }
}

/// Checks a binary device: its messages (one, or several told apart by an
/// id byte that the framing reads), and a framing that cuts them by length.
pub(super) fn check_binary(
    binary: &BinarySpec,
    framing: &FramerConfig,
) -> Result<BinaryPlan, DeviceError> {
    let id_offset = match &framing.mode {
        FrameMode::MarkerById { id_offset, .. } => Some(*id_offset),
        _ => None,
    };
    if binary.messages.len() > 1 && id_offset.is_none() {
        return Err(DeviceError::ManyMessagesNeedIdFraming);
    }
    let plan = BinaryPlan::new(&binary.messages, id_offset)?;
    match &framing.mode {
        FrameMode::Delimiter(_) => Err(DeviceError::BinaryNeedsLengthFraming),
        FrameMode::FixedLength(frame) | FrameMode::StartMarker { length: frame, .. } => {
            let message = plan.frame_lengths()[0].1;
            if *frame == message {
                Ok(plan)
            } else {
                Err(DeviceError::FrameLengthMismatch {
                    frame: *frame,
                    message,
                })
            }
        }
        FrameMode::MarkerById { lengths, .. } => {
            let mut wanted: Vec<(u8, usize)> = Vec::new();
            for (index, (id, length)) in plan.frame_lengths().into_iter().enumerate() {
                let Some(id) = id else {
                    return Err(DeviceError::MessageNeedsId { index });
                };
                wanted.push((id, length));
            }
            let mut listed = lengths.clone();
            wanted.sort_unstable();
            listed.sort_unstable();
            if wanted == listed {
                Ok(plan)
            } else {
                Err(DeviceError::IdTableMismatch)
            }
        }
    }
}
