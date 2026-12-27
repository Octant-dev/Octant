//! # Plan of a Binary Device
//!
//! The messages of a binary device checked and laid out: what to read where in
//! each frame, and the channels it gives.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/binary_decoder/plan.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`BinaryPlan`] | struct | the messages of a device laid out together; made by [`DeviceSpec::validate`](crate::ingest::DeviceSpec::validate), and what [`super::BinaryDecoder`] reads frames by |
//! | [`BinaryPlan::layout`], [`BinaryPlan::channel_specs`] | fn | every message's channels: ids, labels and units; as specs |
//! | [`BinaryPlan::frame_lengths`], [`BinaryPlan::time_is_host`] | fn | each message's id and length; whether time is always the arrival |
//! | `MessagePlan`, `PlanTime`, `Item` | struct, enum | one message; where its time comes from; where one channel does |
//!
//! ## Design
//!
//! - **Channels** are the value fields, but for the time field, and one for each
//!   named bit of a `bits` field, in the order of the bits.
//! - **Time** comes from an integer field that is read as it is (no scale, no added
//!   value), or from the arrival.
//! - **Several messages** need an id each, all different; their channels are every
//!   message's, in order, with ids that differ.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `place.rs` (where the fields lie); [`crate::ingest::device`] (the specs) |
//! | Used by | [`super::BinaryDecoder`]; [`crate::ingest::device`] (validation) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::place::{place_checksum, PlacedChecksum, PlacedMessage};
use crate::ingest::device::{
    resolve_names, BitSpec, ChannelDetail, ChannelSpec, DeviceError, Endian, FieldSpec, FieldType,
    MessageRule, MessageSpec, MessageTime,
};
use crate::ingest::line_decoder::{ChannelNames, TimeUnit};

/// The messages of a binary device, checked and laid out together: their
/// channels are every message's, in order, with ids that differ.
#[derive(Clone, Debug, PartialEq)]
pub struct BinaryPlan {
    /// The messages, in file order.
    pub(super) messages: Vec<MessagePlan>,
    /// Where the id byte is, from the start of the frame (several messages).
    pub(super) id_offset: usize,
    /// Every message's channels.
    pub(super) layout: ChannelNames,
    /// The index of the first channel of each message.
    pub(super) first_channel: Vec<usize>,
}

// The scales of a plan are finite (validation refuses the others), so equality
// is reflexive for every plan the reader sees.
impl Eq for BinaryPlan {}

impl BinaryPlan {
    /// Checks `messages` and lays them out; `id_offset` is where the id byte
    /// is when the framing has one.
    ///
    /// # Errors
    ///
    /// Returns the first rule of a binary device they break.
    pub(crate) fn new(
        messages: &[MessageSpec],
        id_offset: Option<usize>,
    ) -> Result<Self, DeviceError> {
        if messages.is_empty() {
            return Err(DeviceError::NoMessages);
        }
        if messages.len() > 1 {
            for (index, message) in messages.iter().enumerate() {
                let Some(id) = message.id else {
                    return Err(DeviceError::MessageNeedsId { index });
                };
                if messages[..index].iter().any(|other| other.id == Some(id)) {
                    return Err(DeviceError::DuplicateMessageId { id });
                }
            }
        }
        let plans = messages
            .iter()
            .map(MessagePlan::new)
            .collect::<Result<Vec<MessagePlan>, MessageRule>>()?;
        let mut first_channel = Vec::with_capacity(plans.len());
        let mut specs: Vec<ChannelSpec> = Vec::new();
        for plan in &plans {
            first_channel.push(specs.len());
            specs.extend(plan.specs.iter().cloned());
        }
        let layout = resolve_names(&specs, 0)?;
        Ok(Self {
            messages: plans,
            id_offset: id_offset.unwrap_or(0),
            layout,
            first_channel,
        })
    }

    /// Returns every message's channels' ids, labels and units, in order.
    #[must_use]
    pub fn layout(&self) -> &ChannelNames {
        &self.layout
    }

    /// Returns every message's channels as specs, in layout order.
    #[must_use]
    pub fn channel_specs(&self) -> Vec<ChannelSpec> {
        self.messages
            .iter()
            .flat_map(|plan| plan.specs.iter().cloned())
            .collect()
    }

    /// Returns each message's id (when it has one) and frame length.
    #[must_use]
    pub fn frame_lengths(&self) -> Vec<(Option<u8>, usize)> {
        self.messages
            .iter()
            .map(|plan| (plan.id, plan.length))
            .collect()
    }

    /// Returns whether every message takes its time from the arrival.
    #[must_use]
    pub fn time_is_host(&self) -> bool {
        self.messages.iter().all(|plan| plan.time == PlanTime::Host)
    }
}

/// A checked message: where each value is, how long the frame is, and the
/// channels.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct MessagePlan {
    /// The frame's length in bytes.
    pub(super) length: usize,
    /// The byte order.
    pub(super) endian: Endian,
    /// Where time comes from.
    pub(super) time: PlanTime,
    /// The checksum, if there is one.
    pub(super) checksum: Option<PlacedChecksum>,
    /// What to read, in channel order.
    pub(super) items: Vec<Item>,
    /// The channels as the spec gave them.
    specs: Vec<ChannelSpec>,
    /// The id that tells this message from the others.
    pub(super) id: Option<u8>,
}

/// Where a message's time comes from, laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PlanTime {
    /// The arrival.
    Host,
    /// An integer field.
    Field {
        /// Where it starts.
        offset: usize,
        /// Its type.
        ty: FieldType,
        /// The unit of its value.
        unit: TimeUnit,
    },
}

/// One channel's source in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Item {
    /// A value field.
    Value {
        /// Where it starts.
        offset: usize,
        /// Its type.
        ty: FieldType,
        /// Multiplies the raw value.
        scale: f64,
        /// Added after the scale.
        add: f64,
    },
    /// One bit of an integer field.
    Bit {
        /// Where the integer starts.
        offset: usize,
        /// Its type.
        ty: FieldType,
        /// The bit, from 0 at the least significant.
        bit: u8,
    },
}

impl PlanTime {
    /// Returns where the time of `message` is read, given its fields placed.
    fn of(message: &MessageSpec, placed: &PlacedMessage<'_>) -> Result<Self, MessageRule> {
        let MessageTime::Field { name, unit } = &message.time else {
            return Ok(Self::Host);
        };
        let field = placed.fields.iter().find_map(|placed| match placed.field {
            FieldSpec::Value { scale, add, .. } if placed.name == name => {
                Some((placed, *scale, *add))
            }
            _ => None,
        });
        let name = name.clone();
        let Some((field, scale, add)) = field else {
            return Err(MessageRule::NoSuchTimeField { name });
        };
        if !field.ty.is_integer() {
            return Err(MessageRule::TimeFieldNotInteger { name });
        }
        #[allow(
            clippy::float_cmp,
            reason = "only the exact defaults leave a time as read"
        )]
        if scale != 1.0 || add != 0.0 {
            return Err(MessageRule::TimeFieldScaled { name });
        }
        Ok(Self::Field {
            offset: field.offset,
            ty: field.ty,
            unit: *unit,
        })
    }
}

impl MessagePlan {
    /// Checks `message` and lays it out.
    ///
    /// # Errors
    ///
    /// Returns the first rule of a binary message it breaks.
    fn new(message: &MessageSpec) -> Result<Self, MessageRule> {
        let placed = PlacedMessage::of(message)?;
        let length = placed.length(message)?;
        let checksum = match &message.checksum {
            Some(spec) => Some(place_checksum(spec, length, &placed)?),
            None => None,
        };
        let time = PlanTime::of(message, &placed)?;
        let (specs, items) = channels(message, &placed);
        if specs.is_empty() {
            return Err(MessageRule::NoChannels);
        }
        Ok(Self {
            length,
            endian: message.endian,
            time,
            checksum,
            items,
            specs,
            id: message.id,
        })
    }
}

/// Returns the channels that the fields of `message` give, each with where it
/// is read from.
fn channels(message: &MessageSpec, placed: &PlacedMessage<'_>) -> (Vec<ChannelSpec>, Vec<Item>) {
    let is_time =
        |name: &str| matches!(&message.time, MessageTime::Field { name: time, .. } if time == name);
    let mut specs = Vec::new();
    let mut items = Vec::new();
    for placed in &placed.fields {
        let (offset, ty) = (placed.offset, placed.ty);
        match placed.field {
            FieldSpec::Value {
                name,
                scale,
                add,
                label,
                unit,
                detail,
                ..
            } if !is_time(name) => {
                specs.push(ChannelSpec {
                    name: name.clone(),
                    label: label.clone(),
                    unit: unit.clone(),
                    detail: detail.clone(),
                });
                items.push(Item::Value {
                    offset,
                    ty,
                    scale: *scale,
                    add: *add,
                });
            }
            FieldSpec::Bits { bits, .. } => {
                let mut bits: Vec<&BitSpec> = bits.iter().collect();
                bits.sort_by_key(|bit| bit.bit);
                for BitSpec { name, bit } in bits {
                    specs.push(ChannelSpec {
                        detail: ChannelDetail::boolean(),
                        ..ChannelSpec::named(name.clone())
                    });
                    items.push(Item::Bit {
                        offset,
                        ty,
                        bit: *bit,
                    });
                }
            }
            FieldSpec::Value { .. } | FieldSpec::Skip(_) => {}
        }
    }
    (specs, items)
}
