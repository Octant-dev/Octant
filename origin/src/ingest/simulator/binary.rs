//! # A Simulated Binary Device
//!
//! The frames a simulator makes up, and the device that reads them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/simulator/binary.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`binary_device`] | fn | the device: two messages by id, with a time field and a CRC-16 each |
//! | `push_frames` | fn | the frames due at a line |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`mod@crate::ingest::device`], [`checksum`] |
//! | Used by | [`super::Simulator`]; the app's binary simulator |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::seconds_at;
use crate::ingest::binary_decoder::checksum;
use crate::ingest::device::{
    BinarySpec, BitSpec, ChannelDetail, ChecksumKind, ChecksumRange, ChecksumSpec, DecoderSpec,
    DeviceSpec, Endian, FieldSpec, FieldType, MessageSpec, MessageTime, ValidDevice,
};
use crate::ingest::framer::FrameMode;
use crate::time::TimeUnit;

/// The slow message is made once for this many fast ones.
const SLOW_EVERY: u64 = 10;

/// The id of the fast message of [`binary_device`].
const FAST_ID: u8 = 1;
/// The id of the slow message of [`binary_device`].
const SLOW_ID: u8 = 2;
/// The length of the fast message's frame.
const FAST_LENGTH: usize = 19;
/// The length of the slow message's frame.
const SLOW_LENGTH: usize = 12;

/// Returns the device the binary simulator is: frames that start `AA 55`
/// and an id byte, two messages (a fast one of two sines and a counter, a slow
/// one of a status byte of three flags and a temperature) each with a time
/// field in milliseconds and a CRC-16/CCITT-FALSE, little-endian. The same
/// device is written in `docs/examples/simulator-binary.toml`.
///
/// # Panics
///
/// Never: the spec is checked by a test.
#[must_use]
pub fn binary_device() -> ValidDevice {
    let value = |name: &str, ty: FieldType, scale: f64, unit: Option<&str>| FieldSpec::Value {
        name: name.to_owned(),
        ty,
        offset: None,
        scale,
        add: 0.0,
        label: None,
        unit: unit.map(str::to_owned),
        detail: ChannelDetail::default(),
    };
    let message = |id: u8, fields: Vec<FieldSpec>| MessageSpec {
        id: Some(id),
        length: None,
        endian: Endian::Little,
        time: MessageTime::Field {
            name: "t_ms".to_owned(),
            unit: TimeUnit::Milliseconds,
        },
        checksum: Some(ChecksumSpec {
            kind: ChecksumKind::Crc16Ccitt,
            over: ChecksumRange::BeforeChecksum,
            at: None,
        }),
        fields,
    };
    let mut spec = DeviceSpec::lines("Binary simulator");
    spec.framing.mode = FrameMode::MarkerById {
        marker: vec![0xAA, 0x55],
        id_offset: 2,
        lengths: vec![(FAST_ID, FAST_LENGTH), (SLOW_ID, SLOW_LENGTH)],
    };
    spec.decoder = DecoderSpec::Binary(BinarySpec {
        messages: vec![
            message(
                FAST_ID,
                vec![
                    FieldSpec::Skip(3),
                    value("t_ms", FieldType::U32, 1.0, None),
                    value("sine_a", FieldType::F32, 1.0, Some("V")),
                    value("sine_b", FieldType::F32, 1.0, Some("V")),
                    value("counter", FieldType::U16, 1.0, None),
                ],
            ),
            message(
                SLOW_ID,
                vec![
                    FieldSpec::Skip(3),
                    value("t_ms", FieldType::U32, 1.0, None),
                    FieldSpec::Bits {
                        name: "status".to_owned(),
                        ty: FieldType::U8,
                        offset: None,
                        bits: ["ready", "fault", "charging"]
                            .iter()
                            .zip(0_u8..)
                            .map(|(name, bit)| BitSpec {
                                name: (*name).to_owned(),
                                bit,
                            })
                            .collect(),
                    },
                    value("temperature", FieldType::I16, 0.01, Some("C")),
                ],
            ),
        ],
    });
    #[allow(clippy::expect_used, reason = "a test checks that the spec is valid")]
    spec.validate()
        .expect("the binary simulator's device is valid")
}

/// Returns the device milliseconds of fast frame `line` at `rate_hz`.
fn device_ms(line: u64, rate_hz: u32) -> u32 {
    u32::try_from(line.saturating_mul(1_000) / u64::from(rate_hz)).unwrap_or(u32::MAX)
}

/// Adds what is made at fast frame `line` to `bytes`: that frame and, every
/// [`SLOW_EVERY`], a slow one.
pub(super) fn push_frames(bytes: &mut Vec<u8>, line: u64, rate_hz: u32) {
    bytes.extend(fast_frame(line, rate_hz));
    if line.is_multiple_of(SLOW_EVERY) {
        bytes.extend(slow_frame(line / SLOW_EVERY, line, rate_hz));
    }
}

/// Finishes `frame` with its CRC-16/CCITT-FALSE, little-endian.
fn sealed(mut frame: Vec<u8>) -> Vec<u8> {
    let crc = checksum(ChecksumKind::Crc16Ccitt, &frame);
    frame.extend(u16::try_from(crc).unwrap_or(0).to_le_bytes());
    frame
}

/// Returns fast frame `line`: two sines of the device time and a counter.
#[allow(
    clippy::cast_possible_truncation,
    reason = "the values are single-precision on the wire, and the counter wraps"
)]
fn fast_frame(line: u64, rate_hz: u32) -> Vec<u8> {
    let seconds = seconds_at(line, rate_hz);
    let mut frame = vec![0xAA, 0x55, FAST_ID];
    frame.extend(device_ms(line, rate_hz).to_le_bytes());
    frame.extend(((std::f64::consts::TAU * seconds).sin() as f32).to_le_bytes());
    frame.extend((2.0 * (std::f64::consts::TAU * 0.25 * seconds + 1.0).sin() as f32).to_le_bytes());
    frame.extend((line as u16).to_le_bytes());
    sealed(frame)
}

/// Returns slow frame `count` (made with fast frame `line`): a status byte
/// whose flags come and go, and a temperature in hundredths of a degree.
#[allow(
    clippy::cast_possible_truncation,
    reason = "the temperature is a 16-bit count of hundredths"
)]
fn slow_frame(count: u64, line: u64, rate_hz: u32) -> Vec<u8> {
    let seconds = seconds_at(line, rate_hz);
    let status = 0b001 | (u8::from(count % 20 == 19) << 1) | (u8::from(count % 7 < 3) << 2);
    let temperature = (2_000.0 + 500.0 * (0.2 * seconds).sin()) as i16;
    let mut frame = vec![0xAA, 0x55, SLOW_ID];
    frame.extend(device_ms(line, rate_hz).to_le_bytes());
    frame.push(status);
    frame.extend(temperature.to_le_bytes());
    sealed(frame)
}
