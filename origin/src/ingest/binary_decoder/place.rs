//! # Placing the Fields of a Message
//!
//! Where each field of a binary message lies in its frame, how long the frame
//! is and what its checksum covers, with every rule the fields must keep.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/binary_decoder/place.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `PlacedMessage`, `Placed` | struct | the fields of a message with their offsets, borrowed from its spec |
//! | `PlacedMessage::of` | fn | places the fields; refuses names, scales and bits that cannot be, and fields that overlap |
//! | `PlacedMessage::length` | fn | the length of the frame |
//! | `PlacedChecksum`, `place_checksum` | struct, fn | where the checksum is stored and the bytes it covers |
//!
//! ## Design
//!
//! Offsets count from the first byte of the frame. A field with no offset follows
//! the one before it; `skip` is padding; the length is the message's `length`, or
//! the end of the last field (and of the checksum, when it is appended). Sums
//! saturate, so an offset near the end of the address space is refused by the rules
//! and never wraps into a small frame.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::ingest::device`] (the spec and its errors) |
//! | Used by | `plan.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::ingest::device::{
    BitSpec, ChecksumKind, ChecksumRange, ChecksumSpec, FieldSpec, FieldType, MessageRule,
    MessageSpec,
};

/// A field with its place in the frame.
pub(super) struct Placed<'a> {
    /// The field's name.
    pub(super) name: &'a str,
    /// Its type.
    pub(super) ty: FieldType,
    /// Where it starts.
    pub(super) offset: usize,
    /// All the spec says of it.
    pub(super) field: &'a FieldSpec,
}

impl Placed<'_> {
    /// Returns where the field ends: one past its last byte.
    fn end(&self) -> usize {
        self.offset.saturating_add(self.ty.width())
    }
}

/// The fields of a message with their places, and where they end.
pub(super) struct PlacedMessage<'a> {
    /// The fields, in the order of the spec, without the padding.
    pub(super) fields: Vec<Placed<'a>>,
    /// Where the walk through the fields ended: after the last field or
    /// padding.
    end: usize,
}

impl<'a> PlacedMessage<'a> {
    /// Places the fields of `message` and checks them.
    ///
    /// # Errors
    ///
    /// Returns the first rule a field breaks.
    pub(super) fn of(message: &'a MessageSpec) -> Result<Self, MessageRule> {
        refuse_duplicate_names(message)?;
        let mut fields = Vec::new();
        let mut position = 0_usize;
        for field in &message.fields {
            let (name, ty, offset) = match field {
                FieldSpec::Skip(count) => {
                    position = position.saturating_add(*count);
                    continue;
                }
                FieldSpec::Value {
                    name, ty, offset, ..
                }
                | FieldSpec::Bits {
                    name, ty, offset, ..
                } => (name, *ty, *offset),
            };
            check(field)?;
            let placed = Placed {
                name,
                ty,
                offset: offset.unwrap_or(position),
                field,
            };
            position = placed.end();
            fields.push(placed);
        }
        refuse_overlaps(&fields)?;
        Ok(Self {
            fields,
            end: position,
        })
    }

    /// Returns the frame's length: the message's, or where the fields end,
    /// with a checksum appended after them when there is one; or an error
    /// when a field does not fit the length given.
    pub(super) fn length(&self, message: &MessageSpec) -> Result<usize, MessageRule> {
        let fields_end = self.fields.iter().map(Placed::end).max().unwrap_or(0);
        let content = self.end.max(fields_end);
        let length = if let Some(length) = message.length {
            if length == 0 {
                return Err(MessageRule::LengthZero);
            }
            length
        } else {
            // A checksum's end past what a frame can be is refused, never
            // wrapped into a small length.
            let past = |end: Option<usize>| {
                end.ok_or(MessageRule::ChecksumOutsideFrame {
                    end: usize::MAX,
                    length: content,
                })
            };
            let appended = match &message.checksum {
                None => 0,
                Some(spec) => match spec.at {
                    None => spec.kind.width(),
                    Some(at) => past(at.checked_add(spec.kind.width()))?.saturating_sub(content),
                },
            };
            past(content.checked_add(appended))?
        };
        if let Some(field) = self.fields.iter().find(|field| field.end() > length) {
            return Err(MessageRule::FieldPastLength {
                field: field.name.to_owned(),
                end: field.end(),
                length,
            });
        }
        Ok(length)
    }
}

/// Refuses a message with two fields of one name.
fn refuse_duplicate_names(message: &MessageSpec) -> Result<(), MessageRule> {
    let mut seen: Vec<&str> = Vec::new();
    for field in &message.fields {
        if let FieldSpec::Value { name, .. } | FieldSpec::Bits { name, .. } = field {
            if seen.contains(&name.as_str()) {
                return Err(MessageRule::DuplicateFieldName { name: name.clone() });
            }
            seen.push(name);
        }
    }
    Ok(())
}

/// Checks what a field says of itself: its name, its scale, its bits.
fn check(field: &FieldSpec) -> Result<(), MessageRule> {
    match field {
        FieldSpec::Skip(_) => Ok(()),
        FieldSpec::Value { name, .. } | FieldSpec::Bits { name, .. } if name.trim().is_empty() => {
            Err(MessageRule::EmptyFieldName)
        }
        FieldSpec::Value {
            name, scale, add, ..
        } => {
            if scale.is_finite() && add.is_finite() {
                Ok(())
            } else {
                Err(MessageRule::ScaleNotFinite {
                    field: name.clone(),
                })
            }
        }
        FieldSpec::Bits { name, ty, bits, .. } => {
            let field = name.clone();
            let width = ty.width() * 8;
            if !ty.is_integer() {
                return Err(MessageRule::BitsOnFloat { field });
            }
            if bits.is_empty() {
                return Err(MessageRule::BitsEmpty { field });
            }
            match bits.iter().find(|bit| usize::from(bit.bit) >= width) {
                Some(&BitSpec { bit, .. }) => Err(MessageRule::BitPastWidth { field, bit, width }),
                None => Ok(()),
            }
        }
    }
}

/// Refuses fields of which two share a byte.
fn refuse_overlaps(fields: &[Placed<'_>]) -> Result<(), MessageRule> {
    let mut sorted: Vec<&Placed<'_>> = fields.iter().collect();
    sorted.sort_by_key(|field| field.offset);
    match sorted
        .windows(2)
        .find(|pair| pair[0].end() > pair[1].offset)
    {
        Some(pair) => Err(MessageRule::FieldsOverlap {
            first: pair[0].name.to_owned(),
            second: pair[1].name.to_owned(),
        }),
        None => Ok(()),
    }
}

/// Where a checksum is stored, and what it covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PlacedChecksum {
    /// The algorithm.
    pub(super) kind: ChecksumKind,
    /// The bytes it covers: from the first to one past the last.
    pub(super) covers: (usize, usize),
    /// Where its value is stored.
    pub(super) at: usize,
}

/// Lays out the checksum of a message of `length` bytes.
pub(super) fn place_checksum(
    spec: &ChecksumSpec,
    length: usize,
    placed: &PlacedMessage<'_>,
) -> Result<PlacedChecksum, MessageRule> {
    let width = spec.kind.width();
    let at = match spec.at {
        Some(at) => at,
        None => length
            .checked_sub(width)
            .ok_or(MessageRule::ChecksumOutsideFrame { end: width, length })?,
    };
    let end = at
        .checked_add(width)
        .ok_or(MessageRule::ChecksumOutsideFrame {
            end: usize::MAX,
            length,
        })?;
    if end > length {
        return Err(MessageRule::ChecksumOutsideFrame { end, length });
    }
    let under = |field: &&Placed<'_>| field.offset < end && at < field.end();
    if let Some(field) = placed.fields.iter().find(under) {
        return Err(MessageRule::ChecksumOverlapsField {
            field: field.name.to_owned(),
        });
    }
    let covers = match spec.over {
        ChecksumRange::BeforeChecksum => (0, at),
        ChecksumRange::Bytes { start, end: stop } => (start, stop),
    };
    let overlaps = covers.0 < end && at < covers.1;
    if covers.0 >= covers.1 || covers.1 > length || overlaps {
        return Err(MessageRule::ChecksumRangeInvalid {
            start: covers.0,
            end: covers.1,
            length,
        });
    }
    Ok(PlacedChecksum {
        kind: spec.kind,
        covers,
        at,
    })
}
