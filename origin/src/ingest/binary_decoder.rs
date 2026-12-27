//! # Binary decoder
//!
//! Turns one fixed-length binary frame, as small firmware sends a packed
//! struct, into timestamped samples with the same output as the
//! [`LineDecoder`](super::line_decoder::LineDecoder): [`Decoded`] values whose
//! names, labels and units are fixed by the device before any frame. A
//! [`BinarySpec`](super::device::BinarySpec) describes the message; the
//! [`BinaryPlan`] is the spec checked and laid out (offsets, length, checksum range,
//! channels), made by [`DeviceSpec::validate`](super::device::DeviceSpec::validate)
//! and read by the decoder.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/binary_decoder.rs` | Core | Arturo de los Rios | 2026-11-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`BinaryDecoder`] | struct | [`BinaryDecoder::decode_frame`] a frame into [`Decoded`] samples; [`BinaryDecoder::channels`], [`BinaryDecoder::stats`] |
//! | [`BinaryPlan`] | struct | the messages checked and laid out; made by validation (`binary_decoder/plan.rs`, `binary_decoder/place.rs`) |
//! | [`checksum()`] | fn | a [`ChecksumKind`](super::device::ChecksumKind) of some bytes |
//!
//! ## Design
//!
//! - **Values.** An integer field is read in the message's byte order and
//!   becomes `raw * scale + add` as an `f64` (an integer beyond 2^53 loses
//!   its low bits, as every `f64` does); a float field is read as `f32` or
//!   `f64`. A value that is not finite (a NaN or infinite float, or an
//!   overflowing scale) is a bad cell, left out and counted. A `bits` field
//!   gives one 0/1 channel for each named bit, and is not a channel itself.
//! - **Time.** From an integer field in a unit through the device-time rules
//!   of the line decoder (restarts, forward jumps, reversals, and a time
//!   outside the range of a timestamp refused as a bad line), or from the
//!   arrival. The time field is not a channel.
//! - **Checksums.** Computed over a byte range (by default the frame up to
//!   the checksum) and compared with the value stored at `at`, in the
//!   message's byte order. A frame that fails is counted and not decoded; a
//!   frame of another length than the message is counted as short and not
//!   decoded.
//! - **Counters** are [`LineStats`]: `lines` counts frames here,
//!   `bad_checksums` and `short_frames` are new, `bad_cells` and the time
//!   counters are as for lines.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::device`] (the spec), [`super::decoded`] ([`Decoded`], [`LineStats`]), [`super::clock`] (the device-time rules), [`crate::naming`] |
//! | Used by | [`super::device`] (validation makes the [`BinaryPlan`]), [`super::decoder`] (the reader's decoder), the fuzz target `binary_decoder` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod checksum;
mod place;
mod plan;
#[cfg(test)]
mod tests;

pub use checksum::checksum;
pub use plan::BinaryPlan;

use super::clock::{ClockReport, DeviceTime};
use super::decoded::{ChannelNames, Decoded, LineStats};
use super::device::{Endian, FieldType};
use crate::Timestamp;
use plan::{Item, PlanTime};

/// Decodes binary frames; see the [module documentation](self).
#[derive(Clone, Debug)]
pub struct BinaryDecoder {
    /// The messages.
    plan: BinaryPlan,
    /// Maps device time onto the host clock, for each message: a message's
    /// clock is its own, so a slow message never moves a fast one's times.
    clocks: Vec<DeviceTime>,
    /// The counters.
    stats: LineStats,
}

impl BinaryDecoder {
    /// Creates a decoder of the messages `plan`.
    #[must_use]
    pub fn new(plan: BinaryPlan) -> Self {
        Self {
            clocks: vec![DeviceTime::default(); plan.messages.len()],
            plan,
            stats: LineStats::default(),
        }
    }

    /// Returns the channels, known from the start.
    #[must_use]
    pub fn channels(&self) -> &ChannelNames {
        &self.plan.layout
    }

    /// Returns what the decoder has seen so far.
    #[must_use]
    pub fn stats(&self) -> LineStats {
        self.stats
    }

    /// Returns what the clock diagnostics found of the message whose clock has
    /// been watched the longest.
    #[must_use]
    pub fn clock_report(&self) -> ClockReport {
        let reports: Vec<ClockReport> = self.clocks.iter().map(DeviceTime::clock_report).collect();
        let forward = reports.iter().map(|report| report.forward_restarts).max();
        reports
            .into_iter()
            .max_by_key(|report| report.windows)
            .map(|report| ClockReport {
                forward_restarts: forward.unwrap_or(0),
                ..report
            })
            .unwrap_or_default()
    }

    /// Decodes one `frame` that arrived at `arrival`, appending its samples to
    /// `out`. A frame of the wrong length, or one that fails its checksum, is
    /// counted and gives none; with several messages the id byte says which
    /// one the frame is, and a frame of an id that is none of them is a bad
    /// line.
    pub fn decode_frame(&mut self, frame: &[u8], arrival: Timestamp, out: &mut Vec<Decoded>) {
        self.stats.lines += 1;
        let index = if self.plan.messages.len() == 1 {
            0
        } else {
            let found = frame.get(self.plan.id_offset).and_then(|id| {
                self.plan
                    .messages
                    .iter()
                    .position(|plan| plan.id == Some(*id))
            });
            let Some(found) = found else {
                self.stats.bad_lines += 1;
                return;
            };
            found
        };
        self.decode_message(index, frame, arrival, out);
    }

    /// Decodes `frame` as the message at `index`.
    fn decode_message(
        &mut self,
        index: usize,
        frame: &[u8],
        arrival: Timestamp,
        out: &mut Vec<Decoded>,
    ) {
        let plan = &self.plan.messages[index];
        if frame.len() != plan.length {
            self.stats.short_frames += 1;
            return;
        }
        if let Some(sum) = plan.checksum {
            let width = sum.kind.width();
            let stored = read_unsigned(frame, sum.at, width, plan.endian);
            let computed = checksum(sum.kind, &frame[sum.covers.0..sum.covers.1]);
            if stored != u64::from(computed) {
                self.stats.bad_checksums += 1;
                return;
            }
        }
        let clock = &mut self.clocks[index];
        let time = match plan.time {
            PlanTime::Host => arrival,
            PlanTime::Field { offset, ty, unit } => {
                let Raw::Int(raw) = read_field(frame, offset, ty, plan.endian) else {
                    self.stats.bad_lines += 1;
                    return;
                };
                // As in a line: a device time outside the range of a
                // timestamp is not a time, and the frame is refused.
                let device = raw.saturating_mul(i128::from(unit.nanos()));
                if i64::try_from(device).is_err() {
                    self.stats.bad_lines += 1;
                    return;
                }
                let Some(time) = clock.map(device, arrival, &mut self.stats) else {
                    return;
                };
                time
            }
        };
        clock.note(time, &mut self.stats);
        let base = self.plan.first_channel[index];
        for (local, item) in plan.items.iter().enumerate() {
            let value = match *item {
                Item::Value {
                    offset,
                    ty,
                    scale,
                    add,
                } => match read_field(frame, offset, ty, plan.endian) {
                    Raw::Int(raw) => raw as f64 * scale + add,
                    Raw::Float(raw) => raw * scale + add,
                },
                Item::Bit { offset, ty, bit } => {
                    let bits = read_unsigned(frame, offset, ty.width(), plan.endian);
                    f64::from(u8::from((bits >> bit) & 1 == 1))
                }
            };
            if value.is_finite() {
                out.push(Decoded {
                    channel: base + local,
                    time,
                    value,
                });
                self.stats.samples += 1;
            } else {
                self.stats.bad_cells += 1;
            }
        }
    }
}

/// What a field holds, read.
enum Raw {
    /// An integer.
    Int(i128),
    /// A float.
    Float(f64),
}

/// Reads the field of type `ty` at `offset`.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "the bits of a field are reinterpreted at its own width"
)]
fn read_field(frame: &[u8], offset: usize, ty: FieldType, endian: Endian) -> Raw {
    let bits = read_unsigned(frame, offset, ty.width(), endian);
    match ty {
        FieldType::U8 | FieldType::U16 | FieldType::U32 | FieldType::U64 => {
            Raw::Int(i128::from(bits))
        }
        FieldType::I8 => Raw::Int(i128::from(bits as u8 as i8)),
        FieldType::I16 => Raw::Int(i128::from(bits as u16 as i16)),
        FieldType::I32 => Raw::Int(i128::from(bits as u32 as i32)),
        FieldType::I64 => Raw::Int(i128::from(bits as i64)),
        FieldType::F32 => Raw::Float(f64::from(f32::from_bits(bits as u32))),
        FieldType::F64 => Raw::Float(f64::from_bits(bits)),
    }
}

/// Reads `width` bytes at `offset` as an unsigned integer in `endian` order.
fn read_unsigned(frame: &[u8], offset: usize, width: usize, endian: Endian) -> u64 {
    let bytes = &frame[offset..offset + width];
    let fold = |value: u64, byte: &u8| (value << 8) | u64::from(*byte);
    match endian {
        Endian::Big => bytes.iter().fold(0, fold),
        Endian::Little => bytes.iter().rev().fold(0, fold),
    }
}
