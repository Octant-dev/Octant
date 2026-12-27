//! # Binary Decoder: Tests
//!
//! A frame encoded from a spec decodes to the values it was made of, a damaged
//! one gives nothing, and every rule of a message has its error.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/binary_decoder/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | values of every type and byte order; checksums; layout; refusals; times out of range |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::BinaryDecoder`], [`super::BinaryPlan`]; `proptest` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "test values are cut to the width of their type"
)]

use super::*;
use crate::ingest::device::{
    BitSpec, ChannelDetail, ChecksumKind, ChecksumRange, ChecksumSpec, DeviceError, FieldSpec,
    MessageRule, MessageSpec, MessageTime,
};
use crate::ingest::line_decoder::TimeUnit;
use proptest::prelude::*;

/// Lays out one message.
fn plan_of(message: &MessageSpec) -> Result<BinaryPlan, DeviceError> {
    BinaryPlan::new(std::slice::from_ref(message), None)
}

/// A field of the type `ty` after the one before, read as it is.
fn value(name: &str, ty: FieldType) -> FieldSpec {
    scaled(name, ty, 1.0, 0.0)
}

/// The same with a scale and an added value.
fn scaled(name: &str, ty: FieldType, scale: f64, add: f64) -> FieldSpec {
    FieldSpec::Value {
        name: name.to_owned(),
        ty,
        offset: None,
        scale,
        add,
        label: None,
        unit: None,
        detail: ChannelDetail::default(),
    }
}

/// The value field `field` at `offset`.
fn placed(mut field: FieldSpec, at: usize) -> FieldSpec {
    if let FieldSpec::Value { offset, .. } = &mut field {
        *offset = Some(at);
    }
    field
}

/// The time read from the field `name`.
fn time(name: &str, unit: TimeUnit) -> MessageTime {
    MessageTime::Field {
        name: name.to_owned(),
        unit,
    }
}

#[test]
fn the_checksums_give_their_standard_check_values_of_123456789() {
    let data = b"123456789";
    assert_eq!(checksum(ChecksumKind::Sum8, data), 0xDD);
    assert_eq!(checksum(ChecksumKind::Xor8, data), 0x31);
    assert_eq!(checksum(ChecksumKind::Crc16Ccitt, data), 0x29B1);
    assert_eq!(checksum(ChecksumKind::Crc16Modbus, data), 0x4B37);
    assert_eq!(checksum(ChecksumKind::Crc32, data), 0xCBF4_3926);
    for kind in [
        ChecksumKind::Sum8,
        ChecksumKind::Xor8,
        ChecksumKind::Crc16Ccitt,
        ChecksumKind::Crc16Modbus,
        ChecksumKind::Crc32,
    ] {
        let expected = match kind {
            ChecksumKind::Crc16Ccitt | ChecksumKind::Crc16Modbus => 0xFFFF,
            _ => 0,
        };
        assert_eq!(checksum(kind, b""), expected, "{kind:?} of nothing");
    }
}

const TYPES: [FieldType; 10] = [
    FieldType::U8,
    FieldType::I8,
    FieldType::U16,
    FieldType::I16,
    FieldType::U32,
    FieldType::I32,
    FieldType::U64,
    FieldType::I64,
    FieldType::F32,
    FieldType::F64,
];

/// A value a field of type `ty` can hold, as its bytes in `endian` order
/// and as the number it decodes to with `scale` and `add`.
fn encode(ty: FieldType, endian: Endian, seed: u64, scale: f64, add: f64) -> (Vec<u8>, f64) {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "test values are cut to the width of the type"
    )]
    let (bits, number): (u64, f64) = match ty {
        FieldType::U8 => (seed & 0xFF, (seed & 0xFF) as f64),
        FieldType::I8 => (seed & 0xFF, f64::from(seed as u8 as i8)),
        FieldType::U16 => (seed & 0xFFFF, (seed & 0xFFFF) as f64),
        FieldType::I16 => (seed & 0xFFFF, f64::from(seed as u16 as i16)),
        FieldType::U32 => (seed & 0xFFFF_FFFF, (seed & 0xFFFF_FFFF) as f64),
        FieldType::I32 => (seed & 0xFFFF_FFFF, f64::from(seed as u32 as i32)),
        // Beyond 2^53 an integer is not exact in an f64: stay below.
        FieldType::U64 => (seed >> 11, (seed >> 11) as f64),
        FieldType::I64 => {
            let value = (seed as i64) >> 11;
            (value as u64, value as f64)
        }
        FieldType::F32 => {
            let value = f32::from_bits((seed as u32) & 0x7F7F_FFFF | ((seed as u32) & 0x8000_0000));
            (u64::from(value.to_bits()), f64::from(value))
        }
        FieldType::F64 => {
            let value =
                f64::from_bits(seed & 0x7FEF_FFFF_FFFF_FFFF | (seed & 0x8000_0000_0000_0000));
            (value.to_bits(), value)
        }
    };
    let width = ty.width();
    let mut bytes: Vec<u8> = (0..width)
        .map(|index| (bits >> (8 * index)) as u8)
        .collect();
    if endian == Endian::Big {
        bytes.reverse();
    }
    (bytes, number * scale + add)
}

/// A message of the fields `types` with the byte order `endian`, scale
/// and add, each named `f<n>`, and time from the arrival.
fn message(types: &[FieldType], endian: Endian, scale: f64, add: f64) -> MessageSpec {
    MessageSpec {
        id: None,
        length: None,
        endian,
        time: MessageTime::Host,
        checksum: None,
        fields: types
            .iter()
            .enumerate()
            .map(|(index, ty)| scaled(&format!("f{index}"), *ty, scale, add))
            .collect(),
    }
}

fn at(nanos: i64) -> Timestamp {
    Timestamp::from_nanos(nanos)
}

proptest! {
    /// Random values of every type and byte order, encoded from the spec,
    /// decode to the values after scale and add: integers exactly, floats
    /// by their bits.
    #[test]
    fn encoded_values_decode_to_themselves(
        picks in proptest::collection::vec((0_usize..10, any::<u64>()), 1..8),
        big in any::<bool>(),
        scaled in any::<bool>(),
    ) {
        let endian = if big { Endian::Big } else { Endian::Little };
        let (scale, add) = if scaled { (0.25, -3.5) } else { (1.0, 0.0) };
        let types: Vec<FieldType> = picks.iter().map(|(ty, _)| TYPES[*ty]).collect();
        let spec = message(&types, endian, scale, add);
        let plan = plan_of(&spec).unwrap();
        let mut frame = Vec::new();
        let mut expected = Vec::new();
        for ((_, seed), ty) in picks.iter().zip(&types) {
            let (bytes, value) = encode(*ty, endian, *seed, scale, add);
            frame.extend_from_slice(&bytes);
            expected.push(value);
        }
        prop_assert_eq!(frame.len(), plan.frame_lengths()[0].1);
        let mut decoder = BinaryDecoder::new(plan);
        let mut out = Vec::new();
        decoder.decode_frame(&frame, at(7), &mut out);
        prop_assert_eq!(out.len(), expected.len());
        for (sample, value) in out.iter().zip(&expected) {
            prop_assert_eq!(sample.value.to_bits(), value.to_bits(), "{:?}", sample);
            prop_assert_eq!(sample.time, at(7));
        }
    }
}

/// A message of a `u16`, an `i32` and a `u8`, with `kind` appended in
/// byte order `endian`.
fn checksummed(kind: ChecksumKind, endian: Endian) -> (MessageSpec, BinaryPlan) {
    let mut spec = message(
        &[FieldType::U16, FieldType::I32, FieldType::U8],
        endian,
        1.0,
        0.0,
    );
    spec.checksum = Some(ChecksumSpec {
        kind,
        over: ChecksumRange::BeforeChecksum,
        at: None,
    });
    let plan = plan_of(&spec).unwrap();
    (spec, plan)
}

/// A frame of `checksummed` with the values of `seed` and its checksum.
fn checksummed_frame(kind: ChecksumKind, endian: Endian, seed: u64) -> Vec<u8> {
    let mut frame = Vec::new();
    for (ty, part) in
        [FieldType::U16, FieldType::I32, FieldType::U8]
            .iter()
            .zip([seed, seed >> 16, seed >> 48])
    {
        frame.extend(encode(*ty, endian, part, 1.0, 0.0).0);
    }
    let sum = checksum(kind, &frame);
    let width = kind.width();
    let mut stored: Vec<u8> = (0..width).map(|index| (sum >> (8 * index)) as u8).collect();
    if endian == Endian::Big {
        stored.reverse();
    }
    frame.extend(stored);
    frame
}

proptest! {
    /// A single flipped byte is refused and counted by every checksum
    /// that guarantees it (the CRCs and the byte sum, which a changed
    /// byte always changes); `xor8` too, since one byte changing changes
    /// the exclusive or. What none can promise is two changes: not
    /// asserted.
    #[test]
    fn a_flipped_byte_fails_its_checksum_and_is_counted(
        seed in any::<u64>(),
        position in any::<usize>(),
        flip in 1_u8..=255,
        kind in 0_usize..5,
        big in any::<bool>(),
    ) {
        let kind = [
            ChecksumKind::Sum8,
            ChecksumKind::Xor8,
            ChecksumKind::Crc16Ccitt,
            ChecksumKind::Crc16Modbus,
            ChecksumKind::Crc32,
        ][kind];
        let endian = if big { Endian::Big } else { Endian::Little };
        let (_, plan) = checksummed(kind, endian);
        let frame = checksummed_frame(kind, endian, seed);
        let mut decoder = BinaryDecoder::new(plan);
        let mut out = Vec::new();
        decoder.decode_frame(&frame, at(1), &mut out);
        prop_assert_eq!(out.len(), 3, "a good frame decodes");
        let mut bad = frame.clone();
        bad[position % frame.len()] ^= flip;
        let before = out.len();
        decoder.decode_frame(&bad, at(2), &mut out);
        prop_assert_eq!(out.len(), before, "a flipped byte gives no samples");
        prop_assert_eq!(decoder.stats().bad_checksums, 1);
        prop_assert_eq!(decoder.stats().short_frames, 0);
    }
}

#[test]
fn a_frame_of_the_wrong_length_is_short_and_not_decoded() {
    let spec = message(&[FieldType::U8, FieldType::U16], Endian::Little, 1.0, 0.0);
    let mut decoder = BinaryDecoder::new(plan_of(&spec).unwrap());
    let mut out = Vec::new();
    decoder.decode_frame(&[1, 2], at(0), &mut out);
    decoder.decode_frame(&[1, 2, 3, 4], at(0), &mut out);
    decoder.decode_frame(&[1, 2, 3], at(0), &mut out);
    assert_eq!(out.len(), 2);
    let stats = decoder.stats();
    assert_eq!((stats.lines, stats.short_frames, stats.samples), (3, 2, 2));
}

#[test]
fn bits_scale_padding_offsets_and_time_are_read_as_laid_out() {
    let spec = MessageSpec {
        id: None,
        length: Some(12),
        endian: Endian::Little,
        time: time("t_us", TimeUnit::Microseconds),
        checksum: None,
        fields: vec![
            value("t_us", FieldType::U32),
            FieldSpec::Value {
                name: "accel_x".to_owned(),
                ty: FieldType::I16,
                offset: None,
                scale: 0.001,
                add: 0.0,
                label: Some("Accel X".to_owned()),
                unit: Some("g".to_owned()),
                detail: ChannelDetail::default(),
            },
            FieldSpec::Skip(1),
            FieldSpec::Bits {
                name: "flags".to_owned(),
                ty: FieldType::U8,
                offset: None,
                bits: vec![
                    BitSpec {
                        name: "fault".to_owned(),
                        bit: 1,
                    },
                    BitSpec {
                        name: "armed".to_owned(),
                        bit: 0,
                    },
                ],
            },
            FieldSpec::Value {
                name: "temp".to_owned(),
                ty: FieldType::U8,
                offset: Some(10),
                scale: 0.5,
                add: -20.0,
                label: None,
                unit: Some("C".to_owned()),
                detail: ChannelDetail::default(),
            },
        ],
    };
    let plan = plan_of(&spec).unwrap();
    assert_eq!(plan.frame_lengths()[0].1, 12);
    let layout = plan.layout();
    assert_eq!(layout.names, ["accel_x", "armed", "fault", "temp"]);
    assert_eq!(layout.labels, ["Accel X", "armed", "fault", "temp"]);
    assert_eq!(
        layout.units,
        [Some("g".to_owned()), None, None, Some("C".to_owned())]
    );
    let mut decoder = BinaryDecoder::new(plan);
    let mut out = Vec::new();
    // t = 5000 us, accel = -1500 (-1.5 g), padding, flags 0b10, two padding
    // bytes, temp 100 at byte 10.
    let mut frame = 5_000_u32.to_le_bytes().to_vec();
    frame.extend((-1_500_i16).to_le_bytes());
    frame.push(0xAA);
    frame.push(0b10);
    frame.extend([0, 0]);
    frame.push(100);
    frame.push(0);
    assert_eq!(frame.len(), 12);
    decoder.decode_frame(&frame, at(9_000_000_000), &mut out);
    let values: Vec<f64> = out.iter().map(|sample| sample.value).collect();
    assert_eq!(values, [-1.5, 0.0, 1.0, 30.0]);
    // The first frame's time is its arrival, the device clock after it.
    assert!(out.iter().all(|sample| sample.time == at(9_000_000_000)));
    let mut next = frame.clone();
    next[..4].copy_from_slice(&7_000_u32.to_le_bytes());
    out.clear();
    decoder.decode_frame(&next, at(9_000_500_000), &mut out);
    assert_eq!(out[0].time, at(9_002_000_000), "2 ms of device time later");
}

#[test]
fn a_float_that_is_not_finite_is_a_bad_cell_and_the_others_are_kept() {
    let spec = message(
        &[FieldType::F32, FieldType::F64, FieldType::U8],
        Endian::Little,
        1.0,
        0.0,
    );
    let mut decoder = BinaryDecoder::new(plan_of(&spec).unwrap());
    let mut frame = f32::NAN.to_le_bytes().to_vec();
    frame.extend(f64::INFINITY.to_le_bytes());
    frame.push(7);
    let mut out = Vec::new();
    decoder.decode_frame(&frame, at(0), &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!((out[0].channel, out[0].value), (2, 7.0));
    let stats = decoder.stats();
    assert_eq!((stats.bad_cells, stats.samples), (2, 1));
}

/// Every rule a binary message can break, with the error it gives.
#[test]
#[allow(clippy::too_many_lines, reason = "one table of every rule")]
fn every_binary_rule_has_its_error() {
    let base = || message(&[FieldType::U8, FieldType::U16], Endian::Little, 1.0, 0.0);
    let error = |spec: &MessageSpec| plan_of(spec).unwrap_err();
    // Overlap: the second field starts inside the first.
    let mut spec = base();
    spec.fields[1] = placed(value("f1", FieldType::U16), 0);
    assert!(matches!(
        error(&spec),
        DeviceError::Message(MessageRule::FieldsOverlap { .. })
    ));
    // Past the length given.
    let mut spec = base();
    spec.length = Some(2);
    assert!(matches!(
        error(&spec),
        DeviceError::Message(MessageRule::FieldPastLength {
            end: 3,
            length: 2,
            ..
        })
    ));
    let mut spec = base();
    spec.length = Some(0);
    assert_eq!(error(&spec), DeviceError::Message(MessageRule::LengthZero));
    // Bits.
    let bits = |ty: FieldType, bit: u8| FieldSpec::Bits {
        name: "flags".to_owned(),
        ty,
        offset: None,
        bits: vec![BitSpec {
            name: "a".to_owned(),
            bit,
        }],
    };
    let mut spec = base();
    spec.fields.push(bits(FieldType::U8, 8));
    assert!(matches!(
        error(&spec),
        DeviceError::Message(MessageRule::BitPastWidth {
            bit: 8,
            width: 8,
            ..
        })
    ));
    let mut spec = base();
    spec.fields.push(bits(FieldType::F32, 0));
    assert!(matches!(
        error(&spec),
        DeviceError::Message(MessageRule::BitsOnFloat { .. })
    ));
    // Time.
    let mut spec = base();
    spec.time = time("nope", TimeUnit::Seconds);
    assert!(matches!(
        error(&spec),
        DeviceError::Message(MessageRule::NoSuchTimeField { .. })
    ));
    let mut spec = message(&[FieldType::F32, FieldType::U8], Endian::Little, 1.0, 0.0);
    spec.time = time("f0", TimeUnit::Seconds);
    assert!(matches!(
        error(&spec),
        DeviceError::Message(MessageRule::TimeFieldNotInteger { .. })
    ));
    // A non-finite scale.
    let mut spec = base();
    spec.fields[0] = scaled("f0", FieldType::U8, f64::NAN, 0.0);
    assert!(matches!(
        error(&spec),
        DeviceError::Message(MessageRule::ScaleNotFinite { .. })
    ));
    // Two channels with one id.
    let mut spec = base();
    spec.fields[1] = value("F0", FieldType::U16);
    assert!(matches!(error(&spec), DeviceError::DuplicateChannel { .. }));
    // Checksums: outside the frame, over a field, a bad range.
    let checksum_at = |at: Option<usize>, over: ChecksumRange| ChecksumSpec {
        kind: ChecksumKind::Crc16Ccitt,
        over,
        at,
    };
    let mut spec = base();
    spec.length = Some(4);
    spec.checksum = Some(checksum_at(Some(3), ChecksumRange::BeforeChecksum));
    assert!(matches!(
        error(&spec),
        DeviceError::Message(MessageRule::ChecksumOutsideFrame { end: 5, length: 4 })
    ));
    let mut spec = base();
    spec.length = Some(5);
    spec.checksum = Some(checksum_at(
        Some(2),
        ChecksumRange::Bytes { start: 0, end: 2 },
    ));
    assert!(matches!(
        error(&spec),
        DeviceError::Message(MessageRule::ChecksumOverlapsField { .. })
    ));
    let mut spec = base();
    spec.checksum = Some(checksum_at(None, ChecksumRange::Bytes { start: 2, end: 2 }));
    assert!(matches!(
        error(&spec),
        DeviceError::Message(MessageRule::ChecksumRangeInvalid { .. })
    ));
    // No channel at all: the only field is the time.
    let mut spec = message(&[FieldType::U32], Endian::Little, 1.0, 0.0);
    spec.time = time("f0", TimeUnit::Seconds);
    assert_eq!(error(&spec), DeviceError::Message(MessageRule::NoChannels));
    // A field with no name.
    let mut spec = base();
    spec.fields[0] = value(" ", FieldType::U8);
    assert_eq!(
        error(&spec),
        DeviceError::Message(MessageRule::EmptyFieldName)
    );
    // Bits with no bit named.
    let mut spec = base();
    spec.fields.push(FieldSpec::Bits {
        name: "flags".to_owned(),
        ty: FieldType::U8,
        offset: None,
        bits: Vec::new(),
    });
    assert!(matches!(
        error(&spec),
        DeviceError::Message(MessageRule::BitsEmpty { .. })
    ));
    // Two fields of one name, one of them the time field's.
    let mut spec = base();
    spec.fields.push(value("f0", FieldType::U8));
    assert_eq!(
        error(&spec),
        DeviceError::Message(MessageRule::DuplicateFieldName {
            name: "f0".to_owned()
        })
    );
    spec.time = time("f0", TimeUnit::Seconds);
    assert!(matches!(
        error(&spec),
        DeviceError::Message(MessageRule::DuplicateFieldName { .. })
    ));
    // A time field with a scale or an added value.
    for (scale, add) in [(2.0, 0.0), (1.0, 5.0)] {
        let mut spec = base();
        spec.fields[0] = scaled("f0", FieldType::U8, scale, add);
        spec.time = time("f0", TimeUnit::Seconds);
        assert_eq!(
            error(&spec),
            DeviceError::Message(MessageRule::TimeFieldScaled {
                name: "f0".to_owned()
            })
        );
    }
}

/// A checksum stored near the end of the address space is refused, with
/// or without a length, and never wraps into a small frame.
#[test]
fn a_checksum_at_the_end_of_the_address_space_is_refused_and_never_wraps() {
    for length in [None, Some(4)] {
        let mut spec = message(&[FieldType::U8], Endian::Little, 1.0, 0.0);
        spec.length = length;
        spec.checksum = Some(ChecksumSpec {
            kind: ChecksumKind::Crc16Ccitt,
            over: ChecksumRange::BeforeChecksum,
            at: Some(usize::MAX - 1),
        });
        assert!(
            matches!(
                plan_of(&spec),
                Err(DeviceError::Message(MessageRule::ChecksumOutsideFrame {
                    end: usize::MAX,
                    ..
                }))
            ),
            "{length:?}: {:?}",
            plan_of(&spec)
        );
    }
    // A field that ends at the last address, then an appended checksum.
    let mut spec = message(&[], Endian::Little, 1.0, 0.0);
    spec.fields
        .push(placed(value("far", FieldType::U8), usize::MAX - 1));
    spec.checksum = Some(ChecksumSpec {
        kind: ChecksumKind::Crc32,
        over: ChecksumRange::BeforeChecksum,
        at: None,
    });
    assert!(matches!(
        plan_of(&spec),
        Err(DeviceError::Message(MessageRule::ChecksumOutsideFrame {
            end: usize::MAX,
            ..
        }))
    ));
}

/// A device time of 10 000 000 000 s is past the range of a timestamp:
/// the frame is a bad line and gives no samples, as a line would.
#[test]
fn a_device_time_beyond_the_range_of_a_timestamp_is_a_bad_line() {
    let mut spec = message(&[FieldType::U64, FieldType::U8], Endian::Little, 1.0, 0.0);
    spec.time = time("f0", TimeUnit::Seconds);
    let mut decoder = BinaryDecoder::new(plan_of(&spec).unwrap());
    let mut out = Vec::new();
    let mut frame = 10_000_000_000_u64.to_le_bytes().to_vec();
    frame.push(7);
    decoder.decode_frame(&frame, at(5), &mut out);
    assert!(out.is_empty(), "{out:?}");
    let stats = decoder.stats();
    assert_eq!((stats.lines, stats.bad_lines, stats.samples), (1, 1, 0));
    // Within the range, the next frame is taken.
    let mut frame = 9_000_000_000_u64.to_le_bytes().to_vec();
    frame.push(8);
    decoder.decode_frame(&frame, at(6), &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].time, at(6));
}
