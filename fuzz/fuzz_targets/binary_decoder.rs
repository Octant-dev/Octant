//! # Fuzz target: `binary_decoder`
//!
//! Arbitrary frames through a binary decoder built from a fuzz-chosen valid
//! device spec (fields of every type, bits, scale, a time field, a checksum
//! of any kind). It must not panic, every sample must be finite and name a
//! channel of the layout, the samples must add up to the counters, and the
//! frames the decoder sees must be the framer's.
//!
//! The input is read as: one byte for the byte order, one for the checksum
//! (none or a kind), one for whether time comes from a field (and if so, one
//! byte for its type, `u32`, `u64`, `i64` or `i32`, and one for its unit, so
//! that a time past the range of a timestamp is tried), up to 6 fields
//! (a kind, a type, a scale and an add each), and the rest is the stream.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `fuzz/fuzz_targets/binary_decoder.rs` | Fuzz | Arturo de los Rios | 2026-11-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `fuzz_target!` | fuzz target | the check above, run by `cargo fuzz run binary_decoder` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::ingest::{DeviceSpec, FrameDecoder, Framer, ...}`; `libfuzzer-sys` |
//! | Used by | `.github/workflows/fuzz.yml` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

#![no_main]

use libfuzzer_sys::arbitrary::Unstructured;
use libfuzzer_sys::fuzz_target;
use octant_origin::ingest::{
    BinarySpec, BitSpec, ChecksumKind, ChecksumRange, ChecksumSpec, DecoderSpec, DeviceError,
    DeviceSpec, Endian, FieldSpec, FieldType, FrameDecoder, FrameMode, Framer, LineDecoderConfig,
    MessageSpec, MessageTime, TimeUnit,
};
use octant_origin::Timestamp;

/// The types a field may have.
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

/// The checksum kinds.
const KINDS: [ChecksumKind; 5] = [
    ChecksumKind::Sum8,
    ChecksumKind::Xor8,
    ChecksumKind::Crc16Ccitt,
    ChecksumKind::Crc16Modbus,
    ChecksumKind::Crc32,
];

/// Reads a spec from `input`, or `None` when it is too short.
fn spec(input: &mut Unstructured<'_>) -> Option<DeviceSpec> {
    let big: bool = input.arbitrary().ok()?;
    let check: u8 = input.arbitrary().ok()?;
    let with_time: bool = input.arbitrary().ok()?;
    let (time_type, time_unit) = if with_time {
        let ty = [
            FieldType::U32,
            FieldType::U64,
            FieldType::I64,
            FieldType::I32,
        ][usize::from(input.arbitrary::<u8>().ok()?) % 4];
        let unit = [
            TimeUnit::Seconds,
            TimeUnit::Milliseconds,
            TimeUnit::Microseconds,
            TimeUnit::Nanoseconds,
        ][usize::from(input.arbitrary::<u8>().ok()?) % 4];
        (ty, unit)
    } else {
        (FieldType::U32, TimeUnit::Milliseconds)
    };
    let count = input.int_in_range(1..=6_usize).ok()?;
    let mut fields = Vec::new();
    if with_time {
        fields.push(FieldSpec::Value {
            name: "time".to_owned(),
            ty: time_type,
            offset: None,
            scale: 1.0,
            add: 0.0,
            label: None,
            unit: None,
            detail: octant_origin::ingest::ChannelDetail::default(),
        });
    }
    for index in 0..count {
        let kind: u8 = input.arbitrary().ok()?;
        let ty = TYPES[usize::from(input.arbitrary::<u8>().ok()?) % TYPES.len()];
        let scale = [1.0, 0.5, 1e-3, -2.0, 1e30][usize::from(input.arbitrary::<u8>().ok()?) % 5];
        let add = [0.0, -3.5, 1e3][usize::from(input.arbitrary::<u8>().ok()?) % 3];
        let name = format!("f{index}");
        match kind % 3 {
            0 => fields.push(FieldSpec::Skip(usize::from(kind >> 4) % 3)),
            1 if ty != FieldType::F32 && ty != FieldType::F64 => fields.push(FieldSpec::Bits {
                name,
                ty,
                offset: None,
                bits: (0..=(kind >> 6))
                    .map(|bit| BitSpec {
                        name: format!("b{index}{bit}"),
                        bit,
                    })
                    .collect(),
            }),
            _ => fields.push(FieldSpec::Value {
                name,
                ty,
                offset: None,
                scale,
                add,
                label: None,
                unit: None,
                detail: octant_origin::ingest::ChannelDetail::default(),
            }),
        }
    }
    let mut spec = DeviceSpec::lines("fuzz");
    spec.decoder = DecoderSpec::Binary(BinarySpec {
        messages: vec![MessageSpec {
            id: None,
            length: None,
            endian: if big { Endian::Big } else { Endian::Little },
            time: if with_time {
                MessageTime::Field {
                    name: "time".to_owned(),
                    unit: time_unit,
                }
            } else {
                MessageTime::Host
            },
            checksum: KINDS
                .get(usize::from(check % 6).wrapping_sub(1))
                .map(|kind| ChecksumSpec {
                    kind: *kind,
                    over: ChecksumRange::BeforeChecksum,
                    at: None,
                }),
            fields,
        }],
    });
    // The framing that cuts the message: ask the core its length.
    spec.framing.mode = FrameMode::FixedLength(1);
    if let Err(DeviceError::FrameLengthMismatch { message, .. }) = spec.clone().validate() {
        spec.framing.mode = FrameMode::FixedLength(message);
    }
    Some(spec)
}

fuzz_target!(|bytes: &[u8]| {
    let mut input = Unstructured::new(bytes);
    let Some(spec) = spec(&mut input) else {
        return;
    };
    let Ok(device) = spec.validate() else {
        return;
    };
    let stream = input.take_rest();
    let mut framer = Framer::new(&device.spec().framing).expect("a valid framing");
    let mut decoder = FrameDecoder::new(LineDecoderConfig::default(), Some(&device));
    let channels = decoder.channels().map_or(0, |known| known.names.len());
    let mut out = Vec::new();
    let mut frames = 0_u64;
    for (index, chunk) in stream.chunks(7).enumerate() {
        framer.push(chunk, |frame| {
            frames += 1;
            let arrival = Timestamp::from_nanos(i64::try_from(index).unwrap_or(0) * 1_000_000);
            decoder.decode(frame, arrival, &mut out);
        });
    }
    let stats = decoder.stats();
    assert_eq!(stats.lines, frames, "every frame is counted");
    assert_eq!(
        stats.samples,
        out.len() as u64,
        "the samples are the counted ones"
    );
    for sample in &out {
        assert!(
            sample.channel < channels,
            "a sample of a channel not in the layout"
        );
        assert!(sample.value.is_finite(), "a sample that is not finite");
    }
});
