//! # Tests of the Channels of a Source
//!
//! How a source's channels are named and described, and which time and order
//! their samples have.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/tests/channels.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | the names from a header, a device file or a late header; a binary device; a stream that starts mid-line; smoothed and device time; samples out of order; a wrong time unit |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Layout`]; [`crate::ingest::device`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::ingest::device::{
    ChannelSpec, DecoderSpec, DeviceSpec, HostTime, LinesSpec, ValidDevice,
};
use crate::ingest::line_decoder::{TimeSource, TimeUnit};
use crate::ingest::serial::SerialConfig;
use crate::ingest::FORWARD_RESTARTS_WARNING;
use crate::ChannelDescription;

/// The names of a board's twelve channels.
const BOARD: [&str; 12] = [
    "seq",
    "irq_lat_max",
    "irq_lat_min",
    "jitter",
    "load",
    "temp",
    "vbat",
    "cycles",
    "queue",
    "errors",
    "flags",
    "tick",
];

/// A lines device of `time` with the twelve channels of [`BOARD`].
fn board_device(time: TimeSource) -> ValidDevice {
    let mut spec = DeviceSpec::lines("board");
    spec.decoder = DecoderSpec::Lines(LinesSpec {
        delimiter: b',',
        time,
        channels: BOARD.iter().map(|name| ChannelSpec::named(*name)).collect(),
    });
    spec.validate().unwrap()
}

/// A stream cut in the middle of a line, then `header` lines if any, then
/// `count` lines of twelve values (each channel `10 * line + channel`), in
/// reads of 150 bytes.
fn board_reads(header: &[&str], count: usize) -> Vec<Vec<u8>> {
    let mut text = String::from("7,8,9\n");
    for line in header {
        text.push_str(line);
        text.push('\n');
    }
    for line in 0..count {
        let fields: Vec<String> = (0..12).map(|n| (10 * line + n).to_string()).collect();
        text.push_str(&fields.join(","));
        text.push('\n');
    }
    text.as_bytes().chunks(150).map(<[u8]>::to_vec).collect()
}

/// The first layout among `messages`.
fn layout_of(messages: &[LiveMessage]) -> Option<&Layout> {
    messages.iter().find_map(|message| match message {
        LiveMessage::Layout(layout) => Some(layout),
        _ => None,
    })
}

#[test]
fn a_device_with_channels_names_them_before_any_line_and_compares_a_header() {
    let device = board_device(TimeSource::Host);
    let config = LiveConfig::from_device(Transport::Simulator(SimulatorConfig::default()), &device);
    let mut layout = plain_layout(&BOARD);
    layout.descriptions = Some(vec![ChannelDescription::default(); 12]);
    let run = |reads| Rig::new(Script::new(reads), &config, 256).run();
    let expected: Vec<f64> = (0..100).map(|line| f64::from(10 * line)).collect();

    // No header in the stream: the file's ids from the first sample.
    let (messages, report) = run(board_reads(&[], 100));
    let layouts = messages
        .iter()
        .filter(|message| matches!(message, LiveMessage::Layout(_)))
        .count();
    assert_eq!(layouts, 1);
    let first_samples = messages
        .iter()
        .position(|message| matches!(message, LiveMessage::Samples { .. }))
        .unwrap();
    let layout_at = messages
        .iter()
        .position(|message| matches!(message, LiveMessage::Layout(_)))
        .unwrap();
    assert!(layout_at < first_samples);
    assert_eq!(layout_of(&messages), Some(&layout));
    assert_eq!(values(&messages, 12)[0], expected);
    let stats = report.stats.unwrap().decoder;
    assert_eq!((stats.headers, stats.header_mismatches), (0, 0));

    // An agreeing header (a units suffix, another case) changes nothing.
    let agreeing =
        "SEQ [n],irq_lat_max,irq_lat_min,jitter,load,temp [C],vbat,cycles,queue,errors,flags,tick";
    let (messages, report) = run(board_reads(&[agreeing], 100));
    let stats = report.stats.unwrap().decoder;
    assert_eq!(
        (stats.headers, stats.header_mismatches),
        (1, 0),
        "{stats:?}"
    );
    assert!(!messages.iter().any(|message| matches!(
        message,
        LiveMessage::Relabel(_) | LiveMessage::HeaderMismatch { .. }
    )));
    assert_eq!(layout_of(&messages), Some(&layout));
    assert_eq!(values(&messages, 12)[0], expected);

    // A differing header, twice: the ids stay, both are counted, one
    // message says so.
    let differing = "a,b,c,d,e,f,g,h,i,j,k,l";
    let (messages, report) = run(board_reads(&[differing, differing], 100));
    let stats = report.stats.unwrap().decoder;
    assert_eq!(
        (stats.headers, stats.header_mismatches),
        (0, 2),
        "{stats:?}"
    );
    let mismatches: Vec<&LiveMessage> = messages
        .iter()
        .filter(|message| matches!(message, LiveMessage::HeaderMismatch { .. }))
        .collect();
    assert_eq!(
        mismatches,
        [&LiveMessage::HeaderMismatch {
            header: differing.to_owned()
        }]
    );
    assert_eq!(layout_of(&messages), Some(&layout));
    assert!(!messages
        .iter()
        .any(|message| matches!(message, LiveMessage::Relabel(_))));
    assert_eq!(
        values(&messages, 12)[0],
        expected,
        "no line lost to the header"
    );
}

#[test]
fn a_lines_device_without_channels_reads_as_the_serial_settings_do() {
    let time = TimeSource::Column(TimeUnit::Milliseconds);
    // The board's header (device time first), then 100 lines.
    let header = "t [ms],a [V],b,c,d,e,f,g,h,i,j,k,l";
    let mut text = String::from("5,5,5\n");
    text.push_str(header);
    text.push('\n');
    for line in 0..100 {
        let fields: Vec<String> = (0..13).map(|n| (10 * line + n).to_string()).collect();
        text.push_str(&fields.join(","));
        text.push('\n');
    }
    let reads: Vec<Vec<u8>> = text.as_bytes().chunks(97).map(<[u8]>::to_vec).collect();
    let mut serial = LiveConfig::new(Transport::Serial(SerialConfig::new("COM9")));
    serial.decoder.time = time;
    let mut spec = DeviceSpec::lines("board");
    spec.decoder = DecoderSpec::Lines(LinesSpec {
        time,
        ..LinesSpec::default()
    });
    let device = LiveConfig::from_device(
        Transport::Simulator(SimulatorConfig::default()),
        &spec.validate().unwrap(),
    );
    assert_eq!(device.framer, serial.framer);
    assert_eq!(device.decoder, serial.decoder);
    let (by_serial, report) = Rig::new(Script::new(reads.clone()), &serial, 256).run();
    let (by_device, device_report) = Rig::new(Script::new(reads), &device, 256).run();
    let (stats, device_stats) = (report.stats.unwrap(), device_report.stats.unwrap());
    assert_eq!(device_stats.decoder, stats.decoder);
    assert_eq!(device_stats.framer, stats.framer);
    assert_eq!(stats.decoder.headers, 1);
    assert_eq!(layout_of(&by_device), layout_of(&by_serial));
    assert_eq!(values(&by_device, 12), values(&by_serial, 12));
    assert_eq!(values(&by_serial, 12)[0].len(), 100);
}

#[test]
fn a_binary_device_reaches_the_consumer_with_its_names_and_its_refusals_counted() {
    use crate::ingest::{
        BinarySpec, ChannelDetail, ChecksumKind, ChecksumRange, ChecksumSpec, Endian, FieldSpec,
        FieldType, FrameMode, MessageSpec, MessageTime,
    };
    let value = |name: &str, ty, unit: Option<&str>| FieldSpec::Value {
        name: name.to_owned(),
        ty,
        offset: None,
        scale: 1.0,
        add: 0.0,
        label: None,
        unit: unit.map(str::to_owned),
        detail: ChannelDetail::default(),
    };
    let mut spec = DeviceSpec::lines("bin");
    spec.framing.mode = FrameMode::StartMarker {
        marker: vec![0xAA, 0x55],
        length: 7,
    };
    spec.decoder = DecoderSpec::Binary(BinarySpec {
        messages: vec![MessageSpec {
            id: None,
            length: None,
            endian: Endian::Little,
            time: MessageTime::Host,
            checksum: Some(ChecksumSpec {
                kind: ChecksumKind::Xor8,
                over: ChecksumRange::BeforeChecksum,
                at: None,
            }),
            fields: vec![
                FieldSpec::Skip(2),
                value("count", FieldType::U16, None),
                value("temp", FieldType::I16, Some("C")),
            ],
        }],
    });
    let config = LiveConfig::from_device(
        Transport::Simulator(SimulatorConfig::default()),
        &spec.validate().unwrap(),
    );
    let frame = |count: u16, temp: i16| {
        let mut frame = vec![0xAA, 0x55];
        frame.extend(count.to_le_bytes());
        frame.extend(temp.to_le_bytes());
        let xor = frame.iter().fold(0_u8, |sum, byte| sum ^ byte);
        frame.push(xor);
        frame
    };
    let mut stream = vec![9, 9];
    for n in 0..20_u16 {
        let mut one = frame(n, -(i16::try_from(n).unwrap()));
        if n == 5 {
            one[3] ^= 0xFF;
        }
        stream.extend(one);
    }
    let reads: Vec<Vec<u8>> = stream.chunks(11).map(<[u8]>::to_vec).collect();
    let (messages, report) = Rig::new(Script::new(reads), &config, 256).run();
    assert_eq!(report.end, LiveEnd::Finished);
    let layout = messages
        .iter()
        .position(|message| matches!(message, LiveMessage::Layout(_)))
        .unwrap();
    let mut expected = plain_layout(&["count", "temp"]);
    expected.channels.units[1] = Some("C".to_owned());
    expected.descriptions = Some(vec![ChannelDescription::default(); 2]);
    assert_eq!(messages[layout], LiveMessage::Layout(expected));
    let first_samples = messages
        .iter()
        .position(|message| matches!(message, LiveMessage::Samples { .. }))
        .unwrap();
    assert!(layout < first_samples, "the names come before any sample");
    let got = values(&messages, 2);
    let counts: Vec<f64> = (0..20).filter(|n| *n != 5).map(f64::from).collect();
    assert_eq!(got[0], counts);
    let stats = report.stats.unwrap();
    assert_eq!(
        (
            stats.decoder.lines,
            stats.decoder.bad_checksums,
            stats.decoder.samples
        ),
        (20, 1, 38)
    );
    assert_eq!(stats.framer.frames_out, 20);
}

#[test]
fn a_late_header_reaches_the_consumer_as_one_relabel_after_the_layout() {
    let reads = vec![
        b"1,2\n".to_vec(),
        b"3,4\n".to_vec(),
        b"lat [ns],load [%]\n".to_vec(),
        b"5,6\n".to_vec(),
    ];
    let (messages, report) = run_script(reads, LineDecoderConfig::default(), 16);
    assert_eq!(report.stats.unwrap().decoder.bad_lines, 0);
    let layout = messages
        .iter()
        .position(|message| matches!(message, LiveMessage::Layout(_)))
        .unwrap();
    let relabels: Vec<usize> = messages
        .iter()
        .enumerate()
        .filter(|(_, message)| matches!(message, LiveMessage::Relabel(_)))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(relabels.len(), 1);
    assert!(relabels[0] > layout);
    let mut named = plain_layout(&["lat", "load"]).channels;
    named.units = vec![Some("ns".to_owned()), Some("%".to_owned())];
    assert_eq!(messages[relabels[0]], LiveMessage::Relabel(named));
    let generic = plain_layout(&["ch1", "ch2"]);
    assert_eq!(messages[layout], LiveMessage::Layout(generic));
    assert_eq!(values(&messages, 2)[0], [1.0, 3.0, 5.0], "no sample lost");
}

/// A byte stream cut into chunks of a pseudo-random size, as a serial
/// port delivers it.
struct Chunks {
    bytes: Vec<u8>,
    at: usize,
    state: u64,
}

impl ByteSource for Chunks {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<Read> {
        if self.at >= self.bytes.len() {
            return Ok(Read::End);
        }
        self.state = self
            .state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let size = 1 + usize::try_from(self.state >> 60).unwrap_or(0);
        let end = (self.at + size).min(self.bytes.len());
        let chunk = &self.bytes[self.at..end];
        buffer[..chunk.len()].copy_from_slice(chunk);
        self.at = end;
        Ok(Read::Bytes(chunk.len()))
    }
}

#[test]
fn a_serial_stream_that_starts_mid_line_names_its_channels_from_the_first_whole_line() {
    // The port was opened in the middle of a line: "12.5,9" lost its
    // first characters. Then a header and 300 lines, all ending CR LF.
    let mut text = String::from("5,9\r\nt,p\r\n");
    for n in 0..300 {
        std::fmt::Write::write_fmt(&mut text, format_args!("{n}.25,{}\r\n", n * 3)).unwrap();
    }
    let config = LiveConfig::new(Transport::Serial(SerialConfig::new("COM5")));
    for seed in 0..20 {
        let source = Chunks {
            bytes: text.clone().into_bytes(),
            at: 0,
            state: seed,
        };
        let (messages, report) = Rig::new(source, &config, 512).run();
        let stats = report.stats.unwrap();
        assert_eq!(
            layout_of(&messages),
            Some(&plain_layout(&["t", "p"])),
            "seed {seed}: the layout comes from the first whole line"
        );
        let got = values(&messages, 2);
        let first: Vec<f64> = (0..300).map(|n| f64::from(n) + 0.25).collect();
        let second: Vec<f64> = (0..300).map(|n| f64::from(n) * 3.0).collect();
        assert_eq!(got[0], first, "seed {seed}");
        assert_eq!(got[1], second, "seed {seed}");
        assert_eq!(stats.decoder.bad_lines, 0, "seed {seed}: {stats:?}");
        assert_eq!(
            stats.framer.skipped, 5,
            "seed {seed}: the partial line and its end"
        );
    }
}

#[test]
fn host_time_is_smoothed_by_default_and_not_when_it_arrives_or_is_device_time() {
    let frames = |time: TimeSource, host_time: HostTime| {
        let mut config = loopback();
        config.decoder.time = time;
        config.host_time = host_time;
        Rig::idle(&config, 1).reader.frames
    };
    let column = TimeSource::Column(TimeUnit::Milliseconds);
    assert!(frames(TimeSource::Host, HostTime::Smoothed)
        .smoothing
        .is_some());
    assert!(frames(TimeSource::Host, HostTime::Arrival)
        .smoothing
        .is_none());
    let device_time = frames(column, HostTime::Smoothed);
    assert!(device_time.smoothing.is_none(), "it is never smoothed");
    assert!(device_time.spread.is_none(), "nor spread");
    // The device file's setting is the source's.
    let mut spec = DeviceSpec::lines("d");
    spec.host_time = HostTime::Arrival;
    let config = LiveConfig::from_device(
        Transport::Simulator(SimulatorConfig::default()),
        &spec.validate().unwrap(),
    );
    assert_eq!(config.host_time, HostTime::Arrival);
    assert_eq!(loopback().host_time, HostTime::Smoothed);
    // A smoothed source counts no clamp on a steady stream.
    let (messages, report) = run_script(
        (1..=4).map(|n| format!("{n}\n").into_bytes()).collect(),
        LineDecoderConfig::default(),
        16,
    );
    assert_eq!(report.stats.unwrap().smoothing_clamps, 0);
    assert!(values(&messages, 1)[0].len() >= 2);
}

#[test]
fn a_time_unit_read_a_thousand_times_too_fast_counts_forward_restarts_and_a_board_restart_does_not()
{
    // Milliseconds read as seconds: every line is 10 s ahead of the one
    // before, as it arrived 10 ms after it.
    let mut reads = vec![b"t,a\n".to_vec()];
    for line in 0..40 {
        reads.push(format!("{},1\n", line * 10).into_bytes());
    }
    let wrong = LineDecoderConfig {
        time: TimeSource::Column(TimeUnit::Seconds),
        ..LineDecoderConfig::default()
    };
    let (_, report) = run_script(reads, wrong, 64);
    let clock = report.stats.unwrap().clock;
    assert!(
        clock.forward_restarts >= FORWARD_RESTARTS_WARNING,
        "{clock:?}"
    );
    // The same lines in the right unit, and a board that restarts once
    // backward in the middle: none.
    let mut reads = vec![b"t,a\n".to_vec()];
    for line in 0..40 {
        reads.push(format!("{},1\n", if line < 20 { 5_000 } else { 0 }).into_bytes());
    }
    let right = LineDecoderConfig {
        time: TimeSource::Column(TimeUnit::Milliseconds),
        ..LineDecoderConfig::default()
    };
    let (_, report) = run_script(reads, right, 64);
    let stats = report.stats.unwrap();
    assert_eq!(stats.decoder.restarts, 1, "{stats:?}");
    assert_eq!(stats.clock.forward_restarts, 0);
}

#[test]
fn samples_before_a_channels_previous_time_are_left_out_and_counted() {
    let decoder = LineDecoderConfig {
        delimiter: b',',
        time: TimeSource::Column(TimeUnit::Milliseconds),
    };
    let reads = vec![b"t,v\n".to_vec(), b"10,1\n20,2\n15,3\n30,4\n".to_vec()];
    let (messages, report) = run_script(reads, decoder, 16);
    let stats = report.stats.unwrap();
    assert_eq!(stats.out_of_order, 1);
    assert_eq!(stats.decoder.time_reversals, 1);
    let got = values(&messages, 1);
    assert_eq!(got[0], [1.0, 2.0, 4.0]);
}
