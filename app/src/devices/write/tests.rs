//! # Devices: Tests of Writing
//!
//! A device written to a file reads back as itself.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/devices/write/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | the board of the design, a bare device, every valid one a property draws, and the example file in the documentation |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::devices::testing`]; `proptest` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::devices::read::read_device;
use crate::devices::testing::BOARD;
use octant_origin::ingest::{
    ChannelSpec, DeviceMatch, DeviceSpec, HostTime, Parity, StopBits, TimeSource, TimeUnit,
};
use std::net::IpAddr;

#[test]
fn a_file_with_no_new_keys_is_written_without_them() {
    for text in [BOARD, "octant-device = 1\nname = \"bare\"\n"] {
        let written = write_device(&read_device(text).unwrap());
        for key in ["kind", "states", "limits", "range"] {
            assert!(!written.contains(key), "{key} in {written}");
        }
    }
}

#[test]
fn a_channel_that_says_what_it_is_reads_and_writes_back() {
    let text = r#"
octant-device = 1
name = "Bench"
[lines]
channels = [
  { name = "mode", kind = "state", states = ["IDLE", "MASKED", "BUSY"] },
  { name = "btn", kind = "boolean" },
  { name = "lat", limits = { warning = { high = 5000 }, alarm = { low = -1, high = 20000 } }, range = [0, 30000] },
]
"#;
    let device = read_device(text).unwrap();
    let written = write_device(&device);
    assert_eq!(read_device(&written).unwrap(), device, "{written}");
    assert!(written.contains("kind = \"state\""), "{written}");
    assert!(written.contains("states = [\"IDLE\", \"MASKED\", \"BUSY\"]"));
    assert!(written.contains("range = [0.0, 30000.0]"), "{written}");
}

#[test]
fn a_written_file_reads_back_as_the_same_spec() {
    for text in [BOARD, "octant-device = 1\nname = \"bare\"\n"] {
        let device = read_device(text).unwrap();
        let written = write_device(&device);
        assert_eq!(read_device(&written), Ok(device), "{written}");
    }
}

/// Returns the specs the round-trip property draws.
mod strategies {
    use super::*;
    use octant_origin::ingest::{ChannelDetail, KindSpec};
    use octant_origin::Limits;
    use proptest::prelude::*;

    /// A valid detail: a number with limits and a range, an on/off
    /// channel, a state with labels, or a plain number.
    pub(super) fn detail() -> impl Strategy<Value = ChannelDetail> {
        let number = (
            (-500_i32..500, 0_i32..500, 0_i32..100, 0_i32..100),
            (any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>()),
            proptest::option::of((-1000_i32..0, 1_i32..1000)),
        )
            .prop_map(|((base, span, below, above), flags, range)| {
                let (warn_low, warn_high, alarm_low, alarm_high) = flags;
                let (base, top) = (f64::from(base), f64::from(base + span));
                let level = |low: bool, high: bool, low_value: f64, high_value: f64| {
                    (low || high).then(|| {
                        Limits::new(low.then_some(low_value), high.then_some(high_value)).unwrap()
                    })
                };
                ChannelDetail {
                    kind: KindSpec::Number,
                    states: Vec::new(),
                    warning: level(warn_low, warn_high, base, top),
                    alarm: level(
                        alarm_low,
                        alarm_high,
                        base - f64::from(below),
                        top + f64::from(above),
                    ),
                    range: range.map(|(min, span)| {
                        Limits::range(f64::from(min), f64::from(min + span)).unwrap()
                    }),
                }
            });
        let state = proptest::collection::vec(text(), 1..6).prop_map(|labels| ChannelDetail {
            kind: KindSpec::State,
            states: labels
                .iter()
                .enumerate()
                .map(|(index, label)| format!("{label}{index}"))
                .collect(),
            ..ChannelDetail::default()
        });
        prop_oneof![
            3 => Just(ChannelDetail::default()),
            1 => Just(ChannelDetail::boolean()),
            2 => state,
            3 => number,
        ]
    }

    /// A text that is awkward for TOML: quotes, backslashes, controls,
    /// non-ASCII.
    fn text() -> impl Strategy<Value = String> {
        proptest::collection::vec(
            prop_oneof![
                4 => proptest::char::range('a', 'z'),
                1 => Just('"'),
                1 => Just('\\'),
                1 => Just('\n'),
                1 => Just('\t'),
                1 => Just('é'),
                1 => Just('µ'),
                1 => Just(' '),
                1 => Just('\u{7}'),
            ],
            1..12,
        )
        .prop_map(|characters| characters.into_iter().collect())
    }

    /// A name the naming rule keeps different from the others: a counter
    /// is added.
    fn channels() -> impl Strategy<Value = Vec<ChannelSpec>> {
        proptest::collection::vec(
            (
                (
                    proptest::option::of(text()),
                    proptest::option::of(text()),
                    text(),
                ),
                detail(),
            ),
            0..6,
        )
        .prop_map(|items| {
            items
                .into_iter()
                .enumerate()
                .map(|(index, ((label, unit, name), detail))| ChannelSpec {
                    name: format!("{index}{name}"),
                    label: label.filter(|label| !label.trim().is_empty()),
                    unit: unit.filter(|unit| !unit.trim().is_empty()),
                    detail,
                })
                .collect()
        })
    }

    fn matcher() -> impl Strategy<Value = Option<DeviceMatch>> {
        prop_oneof![
            Just(None),
            (any::<u16>(), any::<u16>(), proptest::option::of(text())).prop_map(
                |(vendor, product, serial)| Some(DeviceMatch::Usb {
                    vendor,
                    product,
                    serial: serial.filter(|serial| !serial.trim().is_empty())
                })
            ),
            text().prop_map(|port| Some(DeviceMatch::Port(format!("p{port}")))),
            (1_u16.., proptest::option::of(any::<[u8; 4]>())).prop_map(|(port, sender)| {
                Some(DeviceMatch::Udp {
                    port,
                    sender: sender.map(IpAddr::from),
                })
            }),
            (1_u16.., any::<[u8; 16]>()).prop_map(|(port, address)| {
                Some(DeviceMatch::Tcp(octant_origin::ingest::TcpConfig {
                    host: IpAddr::from(address).to_string(),
                    port,
                }))
            }),
        ]
    }

    fn serial() -> impl Strategy<Value = Option<SerialSettings>> {
        proptest::option::of(
            (1_u32..=4_000_000, 5_u8..=8, 0_u8..3, any::<bool>()).prop_map(
                |(baud, data_bits, parity, two)| SerialSettings {
                    baud,
                    data_bits,
                    parity: [Parity::None, Parity::Even, Parity::Odd][usize::from(parity)],
                    stop_bits: if two { StopBits::Two } else { StopBits::One },
                },
            ),
        )
    }

    /// A framing the core accepts, and the lines delimiter that goes
    /// with it.
    fn framing() -> impl Strategy<Value = octant_origin::ingest::FramerConfig> {
        (
            prop_oneof![
                proptest::collection::vec(any::<u8>(), 1..4).prop_map(FrameMode::Delimiter),
                (1_usize..64).prop_map(FrameMode::FixedLength),
                (proptest::collection::vec(any::<u8>(), 1..4), 0_usize..32).prop_map(
                    |(marker, extra)| FrameMode::StartMarker {
                        length: marker.len() + extra,
                        marker,
                    }
                ),
            ],
            64_usize..4096,
            any::<bool>(),
        )
            .prop_map(|(mode, max_frame, skip_first_partial)| {
                octant_origin::ingest::FramerConfig {
                    mode,
                    max_frame,
                    skip_first_partial,
                }
            })
    }

    /// A valid spec.
    pub(super) fn specs() -> impl Strategy<Value = DeviceSpec> {
        (
            text(),
            matcher(),
            serial(),
            framing(),
            (
                prop_oneof![
                    Just(TimeSource::Host),
                    Just(TimeSource::Column(TimeUnit::Seconds)),
                    Just(TimeSource::Column(TimeUnit::Milliseconds)),
                    Just(TimeSource::Column(TimeUnit::Microseconds)),
                    Just(TimeSource::Column(TimeUnit::Nanoseconds)),
                ],
                channels(),
                any::<bool>(),
            ),
        )
            .prop_map(
                |(name, matcher, serial, framing, (time, channels, smooth))| {
                    let mut spec = DeviceSpec::lines(format!("d{name}"));
                    spec.matcher = matcher;
                    spec.serial = serial;
                    spec.framing = framing;
                    spec.host_time = if smooth {
                        HostTime::Smoothed
                    } else {
                        HostTime::Arrival
                    };
                    spec.decoder = DecoderSpec::Lines(LinesSpec {
                        // Not a byte of the frame delimiter: a space is not
                        // text a frame delimiter of 1 to 3 random bytes is
                        // always without, so it is checked below.
                        delimiter: b';',
                        time,
                        channels,
                    });
                    spec
                },
            )
    }
}

#[test]
fn the_example_file_is_the_binary_simulators_device_and_reads_back_as_it() {
    // `UPDATE_DOC_EXAMPLES=true cargo test -p octant devices::` rewrites it.
    let device = octant_origin::ingest::binary_device();
    let expected = write_device(&device);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/examples/simulator-binary.toml");
    if std::env::var_os("UPDATE_DOC_EXAMPLES").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &expected).unwrap();
    }
    let text = std::fs::read_to_string(&path)
        .expect("docs/examples/simulator-binary.toml")
        .replace("\r\n", "\n");
    assert_eq!(text, expected, "the example is out of date");
    assert_eq!(read_device(&text), Ok(device));
}

proptest::proptest! {
    /// Every valid spec writes to a file that reads back as itself.
    #[test]
    fn every_valid_spec_round_trips(spec in strategies::specs()) {
        // The generated delimiter may hold `;`: those are not valid specs.
        if let Ok(device) = spec.validate() {
            let written = write_device(&device);
            proptest::prop_assert_eq!(read_device(&written), Ok(device), "{}", written);
        }
    }
}

mod binary_strategies {
    use super::*;
    use octant_origin::ingest::{
        BinarySpec, BitSpec, ChecksumKind, ChecksumRange, ChecksumSpec, Endian, FieldSpec,
        FieldType, MessageSpec, MessageTime,
    };
    use proptest::prelude::*;

    /// A binary message, and the frame length that makes it valid.
    #[allow(
        clippy::too_many_lines,
        reason = "one strategy of fields, framing and checks"
    )]
    pub(super) fn specs() -> impl Strategy<Value = DeviceSpec> {
        let types = proptest::sample::select(vec![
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
        ]);
        let scales = proptest::sample::select(vec![1.0, 0.5, 0.001, -2.0, 1e-7, 123_456.789]);
        let adds = proptest::sample::select(vec![0.0, -3.5, 1e3]);
        let field = (
            0_u8..4,
            types,
            scales,
            adds,
            proptest::option::of(0_usize..3),
            proptest::option::of("[a-z]{1,4}"),
            proptest::option::of("[a-z]{1,3}"),
            super::strategies::detail(),
        );
        (
            proptest::collection::vec(field, 1..6),
            any::<bool>(),
            proptest::option::of(0_usize..5),
            any::<bool>(),
            0_u8..3,
        )
            .prop_map(|(fields, big, check, with_time, bit_count)| {
                let mut list: Vec<FieldSpec> = Vec::new();
                if with_time {
                    list.push(FieldSpec::Value {
                        name: "time".to_owned(),
                        ty: FieldType::U32,
                        offset: None,
                        scale: 1.0,
                        add: 0.0,
                        label: None,
                        unit: None,
                        detail: octant_origin::ingest::ChannelDetail::default(),
                    });
                }
                for (index, (kind, ty, scale, add, skip, label, unit, detail)) in
                    fields.into_iter().enumerate()
                {
                    if let Some(skip) = skip.filter(|_| kind == 0) {
                        list.push(FieldSpec::Skip(skip));
                    }
                    let name = format!("f{index}");
                    if kind == 1 && ty != FieldType::F32 && ty != FieldType::F64 {
                        list.push(FieldSpec::Bits {
                            name,
                            ty,
                            offset: None,
                            bits: (0..=bit_count)
                                .map(|bit| BitSpec {
                                    name: format!("b{index}{bit}"),
                                    bit,
                                })
                                .collect(),
                        });
                    } else {
                        list.push(FieldSpec::Value {
                            name,
                            ty,
                            offset: None,
                            scale,
                            add,
                            label,
                            unit,
                            detail,
                        });
                    }
                }
                let kinds = [
                    ChecksumKind::Sum8,
                    ChecksumKind::Xor8,
                    ChecksumKind::Crc16Ccitt,
                    ChecksumKind::Crc16Modbus,
                    ChecksumKind::Crc32,
                ];
                let mut spec = DeviceSpec::lines("bin");
                spec.decoder = DecoderSpec::Binary(BinarySpec {
                    messages: vec![MessageSpec {
                        id: None,
                        length: None,
                        endian: if big { Endian::Big } else { Endian::Little },
                        time: if with_time {
                            MessageTime::Field {
                                name: "time".to_owned(),
                                unit: TimeUnit::Milliseconds,
                            }
                        } else {
                            MessageTime::Host
                        },
                        checksum: check.map(|kind| ChecksumSpec {
                            kind: kinds[kind],
                            over: ChecksumRange::BeforeChecksum,
                            at: None,
                        }),
                        fields: list,
                    }],
                });
                // The framing that cuts the message: ask the core its length.
                spec.framing.mode = FrameMode::FixedLength(1);
                if let Err(octant_origin::ingest::DeviceError::FrameLengthMismatch {
                    message,
                    ..
                }) = spec.clone().validate()
                {
                    spec.framing.mode = FrameMode::FixedLength(message);
                }
                spec
            })
    }
}

proptest::proptest! {
    /// Every valid binary spec writes to a file that reads back as itself.
    #[test]
    fn every_valid_binary_spec_round_trips(spec in binary_strategies::specs()) {
        if let Ok(device) = spec.validate() {
            let written = write_device(&device);
            proptest::prop_assert_eq!(read_device(&written), Ok(device), "{}", written);
        }
    }
}
