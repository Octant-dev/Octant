//! # Devices: Tests of Reading
//!
//! What a device file reads into, and what a wrong one is told.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/devices/read/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | the board of the design, the documented examples and the demo mission's files read; each kind of mistake is refused at its line and column |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::devices::testing`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::devices::testing::BOARD;
use crate::devices::write::write_device;
use octant_origin::ingest::{DeviceMatch, TimeSource, TimeUnit};

/// Returns the error of `text`, with its line and column.
fn refused(text: &str) -> (usize, usize, String) {
    let error = read_device(text).unwrap_err();
    (
        error.line.expect("a line"),
        error.column.expect("a column"),
        error.message,
    )
}

#[test]
fn a_device_files_name_is_read_even_when_the_rest_is_of_a_newer_octant() {
    assert_eq!(
        device_name(BOARD).as_deref(),
        Some("Hercules RTI telemetry")
    );
    let newer = "octant-device = 9\nname = \"Board\"\n[radio]\npower = 3\n";
    assert_eq!(device_name(newer).as_deref(), Some("Board"));
    assert_eq!(device_name("octant-device = 1\n"), None);
    assert_eq!(device_name("not a table"), None);
}

#[test]
fn the_board_file_reads_into_its_spec() {
    let device = read_device(BOARD).unwrap();
    let spec = device.spec();
    assert_eq!(spec.name, "Hercules RTI telemetry");
    assert_eq!(
        spec.matcher,
        Some(DeviceMatch::Usb {
            vendor: 0x0451,
            product: 0xBEF3,
            serial: Some("L1100ABC".to_owned())
        })
    );
    let DecoderSpec::Lines(lines) = &spec.decoder else {
        panic!("a lines device");
    };
    assert_eq!(lines.time, TimeSource::Column(TimeUnit::Milliseconds));
    assert_eq!(lines.channels.len(), 2);
    assert_eq!(lines.channels[1].unit.as_deref(), Some("ns"));
    assert!(spec.framing.skip_first_partial, "the serial defaults");
}

#[test]
fn a_file_is_refused_with_its_line_and_column() {
    // An unknown key (a typo of `baud`).
    let text = "octant-device = 1\nname = \"x\"\n\n[serial]\nbaudrate = 9600\n";
    let (line, column, message) = refused(text);
    assert_eq!((line, column), (5, 1), "{message}");
    assert!(message.contains("baudrate"), "{message}");
    // A value of the wrong type.
    let text = "octant-device = 1\nname = \"x\"\n\n[serial]\nbaud = \"fast\"\n";
    let (line, column, message) = refused(text);
    assert_eq!((line, column), (5, 8), "{message}");
    // A format made by a newer Octant.
    let (line, column, message) = refused("octant-device = 2\nname = \"x\"\nfuture = 1\n");
    assert_eq!((line, column), (1, 17), "{message}");
    assert!(message.contains("newer Octant"), "{message}");
    // Two channels with one id: the second name is the one at fault.
    let text = "octant-device = 1\nname = \"x\"\n\n[lines]\nchannels = [\n  { name = \"a\" },\n  { name = \"A\" },\n]\n";
    let (line, column, message) = refused(text);
    assert_eq!((line, column), (7, 12), "{message}");
    assert!(message.contains("both be `a`"), "{message}");
    // A value out of range.
    let text = "octant-device = 1\nname = \"x\"\n\n[serial]\ndata_bits = 9\n";
    let (line, column, message) = refused(text);
    assert_eq!((line, column), (5, 13), "{message}");
    // Not a device file.
    assert!(read_device("name = \"x\"\n").unwrap_err().line.is_none());
}

#[test]
fn the_match_needs_exactly_one_way() {
    let text = "octant-device = 1\nname = \"x\"\n[match]\nport = \"COM5\"\nudp = 5000\n";
    assert!(read_device(text)
        .unwrap_err()
        .message
        .contains("exactly one"));
    let text =
        "octant-device = 1\nname = \"x\"\n[match]\nudp = { port = 5000, sender = \"10.0.0.2\" }\n";
    assert_eq!(
        read_device(text).unwrap().spec().matcher,
        Some(DeviceMatch::Udp {
            port: 5000,
            sender: Some("10.0.0.2".parse().unwrap())
        })
    );
}

#[test]
fn the_reference_board_example_reads_and_gives_its_kinds() {
    use octant_origin::{ChannelKind, Limits};

    let text = documented_example("## Example: the reference board");
    let device = read_device(&text).unwrap();
    let layout = device.layout().unwrap();
    assert_eq!(
        layout.names,
        [
            "seq",
            "led_a",
            "led_b",
            "btn_a",
            "btn_b",
            "irq_lat_min_ns",
            "irq_lat_max_ns",
            "isr_cycles_max",
            "cpu_load_pct",
            "test_sine",
            "lines_dropped",
            "samples_missed",
            "mode"
        ]
    );
    let described = device.descriptions().unwrap();
    let kinds: Vec<&str> = described
        .iter()
        .map(|channel| match &channel.kind {
            ChannelKind::Number => "number",
            ChannelKind::Boolean => "boolean",
            ChannelKind::State(_) => "state",
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "number", "boolean", "boolean", "boolean", "boolean", "number", "number", "number",
            "number", "number", "number", "number", "state"
        ]
    );
    let ChannelKind::State(labels) = &described[12].kind else {
        panic!("mode is a state");
    };
    assert_eq!(&labels[..], ["IDLE", "MASKED", "BUSY"]);
    let limits = |low: Option<f64>, high: Option<f64>| Some(Limits::new(low, high).unwrap());
    assert_eq!(described[6].warning, limits(None, Some(5000.0)));
    assert_eq!(described[6].alarm, limits(None, Some(50000.0)));
    assert_eq!(described[8].warning, limits(None, Some(80.0)));
    assert_eq!(described[8].alarm, limits(None, Some(95.0)));
    assert_eq!(described[8].range, Some(Limits::range(0.0, 100.0).unwrap()));
}

#[test]
fn a_wrong_kind_limits_or_range_is_refused_at_its_key() {
    let file = |channel: &str| {
        format!("octant-device = 1\nname = \"Bench\"\n[lines]\nchannels = [\n  {channel},\n]\n")
    };
    for (channel, wanted) in [
        (r#"{ name = "a", kind = "enum" }"#, "`kind` is"),
        (
            r#"{ name = "a", limits = { info = { high = 1 } } }"#,
            "unknown key `info`",
        ),
        (
            r#"{ name = "a", limits = { warning = { hi = 1 } } }"#,
            "unknown key `hi`",
        ),
        (
            r#"{ name = "a", limits = { warning = { high = "x" } } }"#,
            "is a number",
        ),
        (
            r#"{ name = "a", limits = { warning = { low = 5, high = 1 } } }"#,
            "low not above high",
        ),
        (r#"{ name = "a", range = [1] }"#, "two numbers"),
        (r#"{ name = "a", range = [3, 3] }"#, "min below its max"),
        (r#"{ name = "a", kind = "state" }"#, "gives no states"),
        (r#"{ name = "a", states = ["A"] }"#, "not a state"),
        (
            r#"{ name = "a", kind = "boolean", range = [0, 1] }"#,
            "cannot have limits",
        ),
    ] {
        let text = file(channel);
        let error = read_device(&text).unwrap_err();
        assert!(error.to_string().contains(wanted), "{channel}: {error}");
    }
}

/// The text of the first TOML block after `heading` in the format document.
fn documented_example(heading: &str) -> String {
    let document = include_str!("../../../../docs/DEVICE-FORMAT.md").replace("\r\n", "\n");
    let after = &document[document.find(heading).expect("the heading is documented")..];
    let start = after.find("```toml\n").expect("a toml block") + "```toml\n".len();
    let block = &after[start..];
    block[..block.find("```").expect("the block ends")].to_owned()
}

#[test]
fn the_documented_binary_example_reads_and_decodes_its_frame() {
    use octant_origin::ingest::{checksum, ChecksumKind, FrameDecoder, LineDecoderConfig};
    use octant_origin::Timestamp;

    let text = documented_example("## Example: a binary device");
    let device = read_device(&text).unwrap();
    let layout = device.layout().unwrap();
    assert_eq!(layout.names, ["accel_x", "armed", "fault"]);
    assert_eq!(layout.units, [Some("g".to_owned()), None, None]);
    // The named bits are on/off channels, always.
    let kinds: Vec<_> = device
        .descriptions()
        .unwrap()
        .iter()
        .map(|channel| channel.kind.clone())
        .collect();
    assert_eq!(
        kinds,
        [
            octant_origin::ChannelKind::Number,
            octant_origin::ChannelKind::Boolean,
            octant_origin::ChannelKind::Boolean
        ]
    );
    // A frame of the example: the marker, 1 000 us, -1 500 (-1.5 g), the
    // armed bit, and the CRC-16 of all before it.
    let mut frame = vec![0xAA, 0x55];
    frame.extend(1_000_u32.to_le_bytes());
    frame.extend((-1_500_i16).to_le_bytes());
    frame.push(0b01);
    let crc = u16::try_from(checksum(ChecksumKind::Crc16Ccitt, &frame)).unwrap();
    frame.extend(crc.to_le_bytes());
    let mut decoder = FrameDecoder::new(LineDecoderConfig::default(), Some(&device));
    let mut out = Vec::new();
    decoder.decode(&frame, Timestamp::from_nanos(0), &mut out);
    let values: Vec<f64> = out.iter().map(|sample| sample.value).collect();
    assert_eq!(values, [-1.5, 1.0, 0.0]);
    // The same file written and read again is the same device.
    let written = write_device(&device);
    assert_eq!(read_device(&written).unwrap(), device, "{written}");
    // And its frames are the framing's: a marker and the length.
    assert_eq!(
        device.spec().framing.mode,
        FrameMode::StartMarker {
            marker: vec![0xAA, 0x55],
            length: 11
        }
    );
}

#[test]
fn a_binary_file_is_refused_with_the_place_of_the_key_at_fault() {
    let head = "octant-device = 1\nname = \"x\"\n[framing]\nmode = \"fixed\"\nlength = 4\n";
    // An unknown key in a message.
    let text = format!(
        "{head}[[message]]\nendianness = \"big\"\nfields = [{{ name = \"a\", type = \"u32\" }}]\n"
    );
    let (line, column, message) = refused(&text);
    assert_eq!((line, column), (7, 1), "{message}");
    // A type that does not exist.
    let text = format!("{head}[[message]]\nfields = [{{ name = \"a\", type = \"u24\" }}]\n");
    let (line, _, message) = refused(&text);
    assert_eq!(line, 7, "{message}");
    assert!(message.contains("u24"), "{message}");
    // A rule of the core: a field past the frame (the second name).
    let text = format!(
        "{head}[[message]]\nlength = 4\nfields = [\n  {{ name = \"a\", type = \"u32\" }},\n  {{ name = \"b\", type = \"u8\" }},\n]\n"
    );
    let (line, column, message) = refused(&text);
    assert_eq!((line, column), (10, 12), "{message}");
    assert!(message.contains("`b` ends at byte 5"), "{message}");
    // Two fields of one name: the second one.
    let text = format!(
        "{head}[[message]]\nfields = [\n  {{ name = \"a\", type = \"u16\" }},\n  {{ name = \"a\", type = \"u16\" }},\n]\n"
    );
    let (line, column, message) = refused(&text);
    assert_eq!((line, column), (9, 12), "{message}");
    assert!(message.contains("are named `a`"), "{message}");
    // A time that is scaled: where the message says what its time is.
    let text = format!(
        "{head}[[message]]\ntime = {{ field = \"a\", unit = \"ms\" }}\nfields = [\n  {{ name = \"a\", type = \"u16\", scale = 2.0 }},\n  {{ name = \"b\", type = \"u16\" }},\n]\n"
    );
    let (line, _, message) = refused(&text);
    assert_eq!(line, 7, "{message}");
    assert!(message.contains("read as it is"), "{message}");
    // Both decoders in one file.
    let text =
        format!("{head}[lines]\n[[message]]\nfields = [{{ name = \"a\", type = \"u32\" }}]\n");
    assert!(read_device(&text).unwrap_err().message.contains("not both"));
}

#[test]
fn the_demo_missions_device_files_are_valid() {
    /// Each message's id and length.
    type Lengths = &'static [(u8, usize)];
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../flight/octant");
    // The file, its UDP port and the length of each of its messages, which
    // flight/computer/common/protocol.c and the simulator agree on.
    let expected: [(&str, u16, Lengths); 5] = [
        (
            "rocket.toml",
            9001,
            &[(0x20, 45), (0x21, 69), (0x22, 77), (0x23, 21)],
        ),
        (
            "craft.toml",
            9002,
            &[(0x30, 43), (0x32, 45), (0x31, 33), (0x21, 69), (0x23, 21)],
        ),
        ("truth.toml", 9003, &[(0x40, 39), (0x42, 13), (0x41, 213)]),
        ("petrel.toml", 9004, &[(0x50, 35), (0x51, 71)]),
        ("kestrel.toml", 9005, &[(0x60, 35), (0x61, 61)]),
    ];
    for (name, port, lengths) in expected {
        let text = std::fs::read_to_string(folder.join(name)).unwrap();
        let device = read_device(&text).unwrap_or_else(|error| panic!("{name}: {error}"));
        let spec = device.spec();
        assert!(
            matches!(spec.matcher, Some(DeviceMatch::Udp { port: p, .. }) if p == port),
            "{name}"
        );
        let FrameMode::MarkerById { lengths: table, .. } = &spec.framing.mode else {
            panic!("{name} is cut by its ids");
        };
        assert_eq!(table.as_slice(), lengths, "{name}");
    }
}

#[test]
fn the_documented_two_message_example_is_the_example_file() {
    let documented = documented_example("## Example: two messages by id");
    let file = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/examples/simulator-binary.toml"),
    )
    .unwrap()
    .replace("\r\n", "\n");
    assert_eq!(documented, file);
}
