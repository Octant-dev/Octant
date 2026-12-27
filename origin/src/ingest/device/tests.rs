//! # Device Model: Tests
//!
//! Every rule a device spec can break has its error and its sentence, and a
//! device that keeps them resolves its channels.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/device/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | descriptions, states, limits and ranges; ids, labels and units; the table of every rule; how a port is recognised |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::DeviceSpec`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::channel_meta::{ChannelKind, Limits};
use crate::ingest::framer::{FrameMode, FramerError};
use crate::ingest::line_decoder::{TimeUnit, MAX_FIELDS, MAX_NAME_LEN};
use crate::ingest::serial::UsbIdentity;

/// A valid spec of a time-column device with three channels.
fn board() -> DeviceSpec {
    let mut spec = DeviceSpec::lines("Board");
    spec.decoder = DecoderSpec::Lines(LinesSpec {
        delimiter: b',',
        time: TimeSource::Column(TimeUnit::Milliseconds),
        channels: vec![
            ChannelSpec::named("seq"),
            ChannelSpec {
                name: "irq lat".to_owned(),
                label: Some("IRQ latency".to_owned()),
                unit: Some("ns".to_owned()),
                detail: ChannelDetail::default(),
            },
        ],
    });
    spec
}

/// `board()` with its lines spec changed by `change`.
fn with_lines(change: impl FnOnce(&mut LinesSpec)) -> DeviceSpec {
    let mut spec = board();
    let DecoderSpec::Lines(lines) = &mut spec.decoder else {
        panic!("a lines device");
    };
    change(lines);
    spec
}

/// `board()` with the detail of its second channel changed by `change`.
fn with_detail(change: impl FnOnce(&mut ChannelDetail)) -> DeviceSpec {
    with_lines(|lines| change(&mut lines.channels[1].detail))
}

fn states(labels: &[&str]) -> Vec<String> {
    labels.iter().map(|label| (*label).to_owned()).collect()
}

fn state_detail(labels: &[&str]) -> ChannelDetail {
    ChannelDetail {
        kind: KindSpec::State,
        states: states(labels),
        ..ChannelDetail::default()
    }
}

fn limits(low: Option<f64>, high: Option<f64>) -> Limits {
    Limits::new(low, high).unwrap()
}

#[test]
fn a_device_gives_one_description_per_channel_in_layout_order() {
    let valid = with_lines(|lines| {
        lines.channels[0].detail = ChannelDetail::boolean();
        lines.channels[1].detail = ChannelDetail {
            warning: Some(limits(None, Some(5_000.0))),
            alarm: Some(limits(None, Some(20_000.0))),
            range: Some(Limits::range(0.0, 30_000.0).unwrap()),
            ..ChannelDetail::default()
        };
    })
    .validate()
    .unwrap();
    let described = valid.descriptions().unwrap();
    assert_eq!(described.len(), 2);
    assert_eq!(described[0].kind, ChannelKind::Boolean);
    assert_eq!(described[1].kind, ChannelKind::Number);
    assert_eq!(described[1].warning, Some(limits(None, Some(5_000.0))));
    assert_eq!(described[1].alarm, Some(limits(None, Some(20_000.0))));
    assert_eq!(
        described[1].range,
        Some(Limits::range(0.0, 30_000.0).unwrap())
    );
    assert_eq!(described.len(), valid.layout().unwrap().names.len());
}

#[test]
fn a_state_channel_keeps_its_labels_in_order() {
    let valid = with_detail(|detail| *detail = state_detail(&["IDLE", "MASKED", "BUSY"]))
        .validate()
        .unwrap();
    let ChannelKind::State(labels) = &valid.descriptions().unwrap()[1].kind else {
        panic!("a state");
    };
    assert_eq!(&labels[..], ["IDLE", "MASKED", "BUSY"]);
}

#[test]
fn a_device_that_names_no_channels_gives_no_descriptions() {
    let valid = with_lines(|lines| lines.channels.clear())
        .validate()
        .unwrap();
    assert!(valid.descriptions().is_none());
}

#[test]
fn states_on_a_channel_that_is_not_a_state_are_refused() {
    let error = with_detail(|detail| detail.states = states(&["A"]))
        .validate()
        .unwrap_err();
    assert_eq!(
        error,
        DeviceError::Channel {
            index: 1,
            rule: ChannelRule::StatesOnNonState
        }
    );
    assert!(error.to_string().contains("not a state"), "{error}");
}

#[test]
fn a_state_with_no_states_or_too_many_is_refused() {
    let none = with_detail(|detail| *detail = state_detail(&[])).validate();
    assert_eq!(
        none.unwrap_err(),
        DeviceError::Channel {
            index: 1,
            rule: ChannelRule::StateWithoutLabels
        }
    );
    let many: Vec<String> = (0..=MAX_STATES).map(|n| format!("S{n}")).collect();
    let too_many = with_detail(|detail| {
        detail.kind = KindSpec::State;
        detail.states = many;
    })
    .validate();
    assert_eq!(
        too_many.unwrap_err(),
        DeviceError::Channel {
            index: 1,
            rule: ChannelRule::TooManyStates {
                count: MAX_STATES + 1
            }
        }
    );
    let most: Vec<String> = (0..MAX_STATES).map(|n| format!("S{n}")).collect();
    assert!(with_detail(|detail| {
        detail.kind = KindSpec::State;
        detail.states = most;
    })
    .validate()
    .is_ok());
}

#[test]
fn an_empty_long_or_repeated_state_label_is_refused() {
    let empty = with_detail(|detail| *detail = state_detail(&["IDLE", "  "])).validate();
    assert_eq!(
        empty.unwrap_err(),
        DeviceError::Channel {
            index: 1,
            rule: ChannelRule::EmptyStateLabel
        }
    );
    let long = "x".repeat(MAX_STATE_LABEL + 1);
    let too_long = with_detail(|detail| *detail = state_detail(&[long.as_str()])).validate();
    assert_eq!(
        too_long.unwrap_err(),
        DeviceError::Channel {
            index: 1,
            rule: ChannelRule::StateLabelTooLong {
                length: MAX_STATE_LABEL + 1
            }
        }
    );
    let exact = "x".repeat(MAX_STATE_LABEL);
    assert!(
        with_detail(|detail| *detail = state_detail(&[exact.as_str()]))
            .validate()
            .is_ok()
    );
    let twice = with_detail(|detail| *detail = state_detail(&["A", "B", "A"])).validate();
    assert_eq!(
        twice.unwrap_err(),
        DeviceError::Channel {
            index: 1,
            rule: ChannelRule::DuplicateStateLabel {
                label: "A".to_owned()
            }
        }
    );
}

#[test]
fn a_state_label_of_the_form_hash_and_digits_is_refused() {
    let generated = with_detail(|detail| *detail = state_detail(&["A", "#5"])).validate();
    assert_eq!(
        generated.unwrap_err(),
        DeviceError::Channel {
            index: 1,
            rule: ChannelRule::GeneratedStateLabel {
                label: "#5".to_owned()
            }
        }
    );
    for fine in ["#", "#x", "5#", "# 5", "#5a"] {
        assert!(
            with_detail(|detail| *detail = state_detail(&["A", fine]))
                .validate()
                .is_ok(),
            "{fine}"
        );
    }
}

#[test]
fn limits_or_a_range_on_a_boolean_or_a_state_are_refused() {
    for kind in [KindSpec::Boolean, KindSpec::State] {
        for set in [
            |detail: &mut ChannelDetail| detail.warning = Some(limits(None, Some(1.0))),
            |detail: &mut ChannelDetail| detail.alarm = Some(limits(Some(0.0), None)),
            |detail: &mut ChannelDetail| detail.range = Some(Limits::range(0.0, 1.0).unwrap()),
        ] {
            let spec = with_detail(|detail| {
                *detail = if kind == KindSpec::State {
                    state_detail(&["A", "B"])
                } else {
                    ChannelDetail::boolean()
                };
                set(detail);
            });
            assert_eq!(
                spec.validate().unwrap_err(),
                DeviceError::Channel {
                    index: 1,
                    rule: ChannelRule::LimitsOnNonNumber
                },
                "{kind:?}"
            );
        }
    }
}

#[test]
fn an_alarm_inside_its_warning_on_the_same_side_is_refused() {
    // Low side: the alarm low is above the warning low.
    let low = with_detail(|detail| {
        detail.warning = Some(limits(Some(10.0), None));
        detail.alarm = Some(limits(Some(20.0), None));
    });
    assert_eq!(
        low.validate().unwrap_err(),
        DeviceError::Channel {
            index: 1,
            rule: ChannelRule::AlarmInsideWarning
        }
    );
    // High side: the alarm high is below the warning high.
    let high = with_detail(|detail| {
        detail.warning = Some(limits(None, Some(5_000.0)));
        detail.alarm = Some(limits(None, Some(4_000.0)));
    });
    assert_eq!(
        high.validate().unwrap_err(),
        DeviceError::Channel {
            index: 1,
            rule: ChannelRule::AlarmInsideWarning
        }
    );
    // Beyond, equal, or on one side only: all fine.
    for (warning, alarm) in [
        (limits(None, Some(5.0)), limits(None, Some(9.0))),
        (limits(None, Some(5.0)), limits(None, Some(5.0))),
        (limits(Some(1.0), None), limits(None, Some(2.0))),
        (limits(Some(1.0), Some(5.0)), limits(Some(0.0), Some(9.0))),
    ] {
        let spec = with_detail(|detail| {
            detail.warning = Some(warning);
            detail.alarm = Some(alarm);
        });
        assert!(spec.validate().is_ok(), "{warning:?} {alarm:?}");
    }
}

#[test]
fn a_range_needs_both_bounds_with_min_below_max() {
    for range in [
        limits(Some(1.0), Some(1.0)),
        limits(Some(0.0), None),
        limits(None, Some(5.0)),
        limits(None, None),
    ] {
        let spec = with_detail(|detail| detail.range = Some(range));
        assert_eq!(
            spec.validate().unwrap_err(),
            DeviceError::Channel {
                index: 1,
                rule: ChannelRule::RangeNotAscending
            },
            "{range:?}"
        );
    }
    assert!(
        with_detail(|detail| detail.range = Some(limits(Some(0.0), Some(1.0))))
            .validate()
            .is_ok()
    );
}

#[test]
fn an_infinite_bound_is_refused() {
    let cases = [
        limits(None, Some(f64::INFINITY)),
        limits(Some(f64::NEG_INFINITY), None),
    ];
    for bound in cases {
        for put in [
            |detail: &mut ChannelDetail, bound: Limits| detail.warning = Some(bound),
            |detail: &mut ChannelDetail, bound: Limits| detail.alarm = Some(bound),
        ] {
            let spec = with_detail(|detail| put(detail, bound));
            assert_eq!(
                spec.validate().unwrap_err(),
                DeviceError::Channel {
                    index: 1,
                    rule: ChannelRule::LimitNotFinite
                },
                "{bound:?}"
            );
        }
    }
    let range = with_detail(|detail| {
        detail.range = Some(limits(Some(0.0), Some(f64::INFINITY)));
    });
    assert_eq!(
        range.validate().unwrap_err(),
        DeviceError::Channel {
            index: 1,
            rule: ChannelRule::LimitNotFinite
        }
    );
}

#[test]
fn a_valid_device_resolves_ids_labels_and_units() {
    let valid = board().validate().unwrap();
    let layout = valid.layout().unwrap();
    assert_eq!(layout.names, ["seq", "irq_lat"]);
    assert_eq!(layout.labels, ["seq", "IRQ latency"]);
    assert_eq!(layout.units, [None, Some("ns".to_owned())]);
    assert!(DeviceSpec::lines("x")
        .validate()
        .unwrap()
        .layout()
        .is_none());
}

#[test]
#[allow(clippy::too_many_lines, reason = "one table of every rule")]
fn every_rule_a_spec_can_break_has_its_variant_and_sentence() {
    let long = "x".repeat(MAX_NAME_LEN + 1);
    let mut cases: Vec<(DeviceSpec, DeviceError, &str)> = Vec::new();
    let mut spec = board();
    spec.name = "  ".to_owned();
    cases.push((spec, DeviceError::EmptyName, "the device has no name"));
    let mut spec = board();
    spec.name = "n".repeat(MAX_DEVICE_NAME + 1);
    cases.push((
        spec,
        DeviceError::NameTooLong { length: 129 },
        "the device's name is 129 characters, more than the 128 allowed",
    ));
    cases.push((
        with_lines(|lines| lines.channels[1].name = " ".to_owned()),
        DeviceError::Channel {
            index: 1,
            rule: ChannelRule::EmptyName,
        },
        "channel 2 has no name",
    ));
    cases.push((
        with_lines(|lines| lines.channels[0].name.clone_from(&long)),
        DeviceError::Channel {
            index: 0,
            rule: ChannelRule::NameTooLong { length: 65 },
        },
        "channel 1 has a name of 65 characters, more than the 64 allowed",
    ));
    cases.push((
        with_lines(|lines| lines.channels[1].name = "SEQ".to_owned()),
        DeviceError::DuplicateChannel {
            first: 0,
            second: 1,
            id: "seq".to_owned(),
        },
        "channels 1 and 2 would both be `seq`",
    ));
    cases.push((
        with_lines(|lines| lines.channels[1].label = Some(String::new())),
        DeviceError::Channel {
            index: 1,
            rule: ChannelRule::EmptyLabel,
        },
        "channel 2 has an empty label",
    ));
    cases.push((
        with_lines(|lines| lines.channels[1].label = Some(long.clone())),
        DeviceError::Channel {
            index: 1,
            rule: ChannelRule::LabelTooLong { length: 65 },
        },
        "channel 2 has a label of 65 characters, more than the 64 allowed",
    ));
    cases.push((
        with_lines(|lines| lines.channels[1].unit = Some(" ".to_owned())),
        DeviceError::Channel {
            index: 1,
            rule: ChannelRule::EmptyUnit,
        },
        "channel 2 has an empty unit",
    ));
    cases.push((
        with_lines(|lines| lines.channels[1].unit = Some(long.clone())),
        DeviceError::Channel {
            index: 1,
            rule: ChannelRule::UnitTooLong { length: 65 },
        },
        "channel 2 has a unit of 65 characters, more than the 64 allowed",
    ));
    cases.push((
        with_lines(|lines| {
            lines.channels = (0..MAX_FIELDS)
                .map(|n| ChannelSpec::named(format!("c{n}")))
                .collect();
        }),
        DeviceError::TooManyChannels {
            count: MAX_FIELDS,
            most: MAX_FIELDS - 1,
        },
        "4096 channels, but a line may have at most 4095",
    ));
    cases.push((
        with_lines(|lines| lines.delimiter = b'\n'),
        DeviceError::DelimiterInFraming { byte: b'\n' },
        "the field delimiter \\n is part of the frame delimiter, so a line would end inside its own fields",
    ));
    let mut spec = board();
    spec.framing.mode = FrameMode::FixedLength(0);
    cases.push((
        spec,
        DeviceError::Framing(FramerError::LengthTooShort),
        "the framing is refused: the frame length is zero or shorter than its marker",
    ));
    let mut spec = board();
    spec.framing.mode = FrameMode::FixedLength(70_000);
    let refused = DeviceError::Framing(FramerError::LengthAboveMax {
        length: 70_000,
        max_frame: 64 * 1024,
    });
    cases.push((
        spec,
        refused,
        "the framing is refused: the frame length 70000 is above the longest frame 65536",
    ));
    let mut spec = board();
    spec.framing.mode = FrameMode::StartMarker {
        marker: Vec::new(),
        length: 4,
    };
    cases.push((
        spec,
        DeviceError::Framing(FramerError::EmptyMarker),
        "the framing is refused: the start marker has no bytes",
    ));
    let mut spec = board();
    spec.serial = Some(SerialSettings {
        baud: 0,
        ..SerialSettings::default()
    });
    cases.push((
        spec,
        DeviceError::BaudOutOfRange { baud: 0 },
        "the baud rate 0 is not from 1 to 4000000",
    ));
    let mut spec = board();
    spec.serial = Some(SerialSettings {
        data_bits: 9,
        ..SerialSettings::default()
    });
    cases.push((
        spec,
        DeviceError::DataBitsOutOfRange { bits: 9 },
        "9 data bits is not from 5 to 8",
    ));
    let mut spec = board();
    spec.matcher = Some(DeviceMatch::Usb {
        vendor: 1,
        product: 2,
        serial: Some(String::new()),
    });
    cases.push((
        spec,
        DeviceError::EmptyUsbSerial,
        "the USB match has an empty serial number",
    ));
    let mut spec = board();
    spec.matcher = Some(DeviceMatch::Port(" ".to_owned()));
    cases.push((
        spec,
        DeviceError::EmptyPortName,
        "the port match has an empty port name",
    ));
    let mut spec = board();
    spec.matcher = Some(DeviceMatch::Udp {
        port: 0,
        sender: None,
    });
    cases.push((spec, DeviceError::ZeroUdpPort, "the UDP match names port 0"));
    let mut spec = board();
    spec.matcher = Some(DeviceMatch::Tcp(crate::ingest::TcpConfig {
        host: "bench:5000".to_owned(),
        port: 5000,
    }));
    cases.push((
        spec,
        DeviceError::BadTcpAddress,
        "the TCP match needs a host, such as 192.168.1.40, and a port that is not 0",
    ));
    // A binary device: more than one message, a delimiter, a length that
    // is not the message's.
    let binary = |framing: FrameMode, messages: usize| {
        let message = MessageSpec {
            id: None,
            length: None,
            endian: Endian::Little,
            time: MessageTime::Host,
            checksum: None,
            fields: vec![FieldSpec::Value {
                name: "a".to_owned(),
                ty: FieldType::U16,
                offset: None,
                scale: 1.0,
                add: 0.0,
                label: None,
                unit: None,
                detail: ChannelDetail::default(),
            }],
        };
        let mut spec = DeviceSpec::lines("bin");
        spec.framing.mode = framing;
        spec.decoder = DecoderSpec::Binary(BinarySpec {
            messages: vec![message; messages],
        });
        spec
    };
    cases.push((
        binary(FrameMode::FixedLength(2), 0),
        DeviceError::NoMessages,
        "a binary device has no message",
    ));
    cases.push((
        binary(FrameMode::FixedLength(2), 2),
        DeviceError::ManyMessagesNeedIdFraming,
        "a device with several messages is cut by a start marker with an id (`marker-by-id`)",
    ));
    let by_id = |lengths: Vec<(u8, usize)>| FrameMode::MarkerById {
        marker: vec![0xAA],
        id_offset: 1,
        lengths,
    };
    // Two messages of one id, or without ids.
    let with_ids = |ids: [Option<u8>; 2]| {
        let mut spec = binary(by_id(vec![(1, 2), (2, 2)]), 2);
        let DecoderSpec::Binary(binary) = &mut spec.decoder else {
            panic!("a binary device");
        };
        for (message, id) in binary.messages.iter_mut().zip(ids) {
            message.id = id;
        }
        binary.messages[1].fields[0] = FieldSpec::Value {
            name: "b".to_owned(),
            ty: FieldType::U16,
            offset: None,
            scale: 1.0,
            add: 0.0,
            label: None,
            unit: None,
            detail: ChannelDetail::default(),
        };
        spec
    };
    cases.push((
        with_ids([Some(1), None]),
        DeviceError::MessageNeedsId { index: 1 },
        "message 2 has no id",
    ));
    cases.push((
        with_ids([Some(1), Some(1)]),
        DeviceError::DuplicateMessageId { id: 1 },
        "two messages have the id 1",
    ));
    let mut table = with_ids([Some(1), Some(2)]);
    table.framing.mode = by_id(vec![(1, 2), (2, 3)]);
    cases.push((
        table,
        DeviceError::IdTableMismatch,
        "the framing's id table must list each message's id with the message's frame length, and no other",
    ));
    assert!(with_ids([Some(1), Some(2)]).validate().is_ok());
    cases.push((
        binary(FrameMode::Delimiter(vec![b'\n']), 1),
        DeviceError::BinaryNeedsLengthFraming,
        "a binary device is cut by a fixed length or a start marker with a length, not by a delimiter",
    ));
    cases.push((
        binary(FrameMode::FixedLength(3), 1),
        DeviceError::FrameLengthMismatch {
            frame: 3,
            message: 2,
        },
        "the framing cuts frames of 3 bytes but the message is 2 bytes",
    ));
    assert!(binary(FrameMode::FixedLength(2), 1).validate().is_ok());
    // A message changed by `change`, cut at four bytes.
    let changed = |change: &dyn Fn(&mut MessageSpec)| {
        let mut spec = binary(FrameMode::FixedLength(4), 1);
        let DecoderSpec::Binary(binary) = &mut spec.decoder else {
            panic!("a binary device");
        };
        let second = binary.messages[0].fields[0].clone();
        binary.messages[0].fields.push(second);
        change(&mut binary.messages[0]);
        spec
    };
    cases.push((
        changed(&|_| {}),
        DeviceError::Message(MessageRule::DuplicateFieldName {
            name: "a".to_owned(),
        }),
        "two fields of the message are named `a`",
    ));
    cases.push((
        changed(&|message| {
            message.time = MessageTime::Field {
                name: "a".to_owned(),
                unit: TimeUnit::Milliseconds,
            };
            message.fields[1] = FieldSpec::Value {
                name: "b".to_owned(),
                ty: FieldType::U16,
                offset: None,
                scale: 1.0,
                add: 0.0,
                label: None,
                unit: None,
                detail: ChannelDetail::default(),
            };
            if let FieldSpec::Value { scale, .. } = &mut message.fields[0] {
                *scale = 0.001;
            }
        }),
        DeviceError::Message(MessageRule::TimeFieldScaled {
            name: "a".to_owned(),
        }),
        "the time field `a` has a scale or an added value; device time is read as it is",
    ));
    for (spec, error, sentence) in cases {
        assert_eq!(spec.validate().unwrap_err(), error);
        assert_eq!(error.to_string(), sentence);
    }
}

#[test]
fn a_default_spec_with_each_match_is_valid() {
    for matcher in [
        DeviceMatch::Usb {
            vendor: 0x0451,
            product: 0xBEF3,
            serial: Some("L1100ABC".to_owned()),
        },
        DeviceMatch::Port("COM5".to_owned()),
        DeviceMatch::Udp {
            port: 5000,
            sender: Some("10.0.0.2".parse().unwrap()),
        },
    ] {
        let mut spec = board();
        spec.matcher = Some(matcher);
        assert!(spec.validate().is_ok());
    }
}

/// A port of USB device 0451:BEF3 with the serial number `serial`.
fn usb_port(name: &str, serial: Option<&str>) -> PortInfo {
    PortInfo {
        name: name.to_owned(),
        product: None,
        usb: Some(UsbIdentity {
            vendor: 0x0451,
            product: 0xBEF3,
            serial: serial.map(str::to_owned),
            manufacturer: None,
        }),
    }
}

#[test]
fn a_match_needs_the_ids_and_the_serial_number_when_it_names_one() {
    let usb = |vendor, product, serial: Option<&str>| DeviceMatch::Usb {
        vendor,
        product,
        serial: serial.map(str::to_owned),
    };
    let board = usb_port("COM5", Some("L1100ABC"));
    let bare = usb_port("COM6", None);
    // The ids alone: any serial number, or none.
    assert!(usb(0x0451, 0xBEF3, None).matches(&board));
    assert!(usb(0x0451, 0xBEF3, None).matches(&bare));
    // The ids of another device.
    assert!(!usb(0x0451, 0xBEF4, None).matches(&board));
    assert!(!usb(0x0452, 0xBEF3, None).matches(&board));
    // The serial number: the same, another, or a port that has none.
    assert!(usb(0x0451, 0xBEF3, Some("L1100ABC")).matches(&board));
    assert!(!usb(0x0451, 0xBEF3, Some("L1100XYZ")).matches(&board));
    assert!(!usb(0x0451, 0xBEF3, Some("L1100ABC")).matches(&bare));
    // A port name, and a port that is not USB.
    let plain = PortInfo {
        name: "COM9".to_owned(),
        product: None,
        usb: None,
    };
    assert!(DeviceMatch::Port("COM5".to_owned()).matches(&board));
    assert!(!DeviceMatch::Port("COM7".to_owned()).matches(&board));
    assert!(DeviceMatch::Port("COM9".to_owned()).matches(&plain));
    assert!(!usb(0x0451, 0xBEF3, None).matches(&plain));
    // UDP is never a serial port.
    let udp = DeviceMatch::Udp {
        port: 5000,
        sender: None,
    };
    assert!(!udp.matches(&board));
    assert!(usb(1, 2, Some("x")).names_a_serial_number() && !udp.names_a_serial_number());
}
