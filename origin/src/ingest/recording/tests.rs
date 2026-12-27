//! # Tests of the Recording
//!
//! What the tests of the writer and the reader share: small recordings, and
//! files made frame by frame.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recording/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `with_source`, `writer_of`, `read_back`, `read` | fn | a writer past its source, and past its layout; what it wrote, read; a file read |
//! | `frame`, `file_of`, `frames_of` | fn | a frame by hand, with a good checksum; a file of frames; the frames of a file |
//! | `malformed` | fn | a file whose last frame makes no sense, read |
//! | `small`, `typed_session`, `run_session` | fn | a small recording with the end of each of its frames; one of typed channels; one of a run and its marks |
//! | `write_the_fuzz_seeds` | `#[test]`, ignored | writes the seeds of `fuzz/fuzz_targets/recording_read.rs` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`]; `ingest::crc32` |
//! | Used by | the test files beside this one |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod channels;
mod damage;
mod descriptions;
mod round_trip;
mod run;
mod samples;

use super::format::{
    FRAME_HEAD, FRAME_SUM, HEADER_LEN, KIND_CHANNELS, KIND_CONNECTION, KIND_EVENT, KIND_LAYOUT,
    KIND_QUIET, KIND_RELABEL, KIND_RUN, KIND_SAMPLES, KIND_SOURCE, MAGIC, MAX_FRAME_SAMPLES,
};
use super::*;
use crate::ingest::crc32::crc32;
use crate::ingest::line_decoder::MAX_FIELDS;
use crate::run::{Event, EventId, RunId, RunInfo, MAX_DEVICE_TEXT};
use crate::{ChannelDescription, ChannelKind, DataView, Limits, Timestamp};
use std::path::Path;

fn at(nanos: i64) -> Timestamp {
    Timestamp::from_nanos(nanos)
}

fn info(segment: &str, label: &str, unit: Option<&str>) -> ChannelInfo {
    ChannelInfo {
        segment: segment.to_owned(),
        label: label.to_owned(),
        unit: unit.map(str::to_owned),
    }
}

fn source() -> SourceInfo {
    SourceInfo {
        name: "board".to_owned(),
        description: "UDP port 5000".to_owned(),
        version: "0.2.0".to_owned(),
        started: at(1_700_000_000_000_000_000),
    }
}

/// A writer with the source written.
fn with_source() -> RecordingWriter<Vec<u8>> {
    let mut writer = RecordingWriter::new(Vec::new()).unwrap();
    writer.source(&source()).unwrap();
    writer
}

/// A writer with the source and a layout of `channels` written.
fn writer_of(channels: &[ChannelInfo]) -> RecordingWriter<Vec<u8>> {
    let mut writer = with_source();
    writer.layout(channels).unwrap();
    writer
}

/// Ends the recording and reads it.
fn read_back(writer: RecordingWriter<Vec<u8>>) -> Recording {
    read(&writer.finish().unwrap())
}

/// Reads a file, which must be a recording.
fn read(bytes: &[u8]) -> Recording {
    read_recording(bytes).unwrap()
}

/// A frame by hand, with a good checksum.
fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![kind];
    frame.extend((payload.len() as u32).to_le_bytes());
    frame.extend(payload);
    frame.extend(crc32(0, &frame).to_le_bytes());
    frame
}

/// A file of `frames`, each as [`frame`] gives it.
fn file_of(frames: &[Vec<u8>]) -> Vec<u8> {
    [&MAGIC[..], &[VERSION], &frames.concat()].concat()
}

/// The kind and the payload of every frame of a file.
fn frames_of(file: &[u8]) -> Vec<(u8, &[u8])> {
    let mut rest = &file[HEADER_LEN..];
    let mut frames = Vec::new();
    while let Some((head, after)) = rest.split_first_chunk::<FRAME_HEAD>() {
        let [kind, length @ ..] = *head;
        let (payload, after) = after.split_at(u32::from_le_bytes(length) as usize);
        frames.push((kind, payload));
        rest = &after[FRAME_SUM..];
    }
    frames
}

/// The file as a reader that does not know `kinds` sees it: their frames are
/// there, of a kind it does not know.
fn as_unknown(file: &[u8], kinds: &[u8]) -> Vec<u8> {
    let frames = frames_of(file).into_iter().map(|(kind, payload)| {
        let kind = if kinds.contains(&kind) { 200 } else { kind };
        frame(kind, payload)
    });
    file_of(&frames.collect::<Vec<_>>())
}

/// The `Source` frame of `source()`.
fn source_frame() -> Vec<u8> {
    with_source().into_inner().split_off(HEADER_LEN)
}

/// Reads a file of `frames`, which must stop as malformed at the last of them
/// and keep what came before it.
fn malformed(frames: &[Vec<u8>]) -> Recording {
    let recording = read(&file_of(frames));
    let problem = recording.problem.expect("a problem");
    assert_eq!(problem.kind, ProblemKind::Malformed, "{recording:?}");
    assert_eq!(recording.frames as usize, frames.len() - 1);
    recording
}

/// A small recording, with the offset of the end of each of its frames (the
/// header's end first).
fn small() -> (Vec<u8>, Vec<usize>) {
    let mut writer = RecordingWriter::new(Vec::new()).unwrap();
    let mut ends = vec![writer.bytes_written() as usize];
    macro_rules! step {
        ($call:expr) => {{
            $call.unwrap();
            ends.push(writer.bytes_written() as usize);
        }};
    }
    step!(writer.source(&source()));
    step!(writer.connection(at(5)));
    step!(writer.layout(&[
        info("ch1", "ch1", None),
        info("temp", "Temp Sensor", Some("C")),
    ]));
    step!(writer.samples(0, &[at(1), at(2)], &[1.5, -2.5]));
    step!(writer.samples(1, &[at(2)], &[f64::INFINITY]));
    step!(writer.counters(&[("lines", 3), ("bad_lines", 0)]));
    step!(writer.relabel(&[info("ch1", "lat", Some("ns")), info("temp", "Temp", None)]));
    step!(writer.loss(at(9), 4));
    step!(writer.connection(at(20)));
    step!(writer.samples(0, &[at(30)], &[0.0]));
    step!(writer.counters(&[("lines", 5)]));
    step!(writer.end());
    let bytes = writer.into_inner();
    assert_eq!(bytes.len(), ends[ends.len() - 1]);
    (bytes, ends)
}

/// A state, an on/off, and a number with limits and a range.
fn kinds() -> Vec<ChannelDescription> {
    vec![
        ChannelDescription {
            kind: ChannelKind::State(["IDLE", "MASKED", "BUSY"].map(str::to_owned).into()),
            ..ChannelDescription::default()
        },
        ChannelDescription {
            kind: ChannelKind::Boolean,
            ..ChannelDescription::default()
        },
        ChannelDescription {
            kind: ChannelKind::Number,
            warning: Some(Limits::new(Some(10.0), Some(5_000.0)).unwrap()),
            alarm: Some(Limits::new(None, Some(9_000.0)).unwrap()),
            range: Some(Limits::range(0.0, 30_000.0).unwrap()),
        },
    ]
}

/// The channels of `kinds()`.
fn kind_layout() -> Vec<ChannelInfo> {
    vec![
        info("mode", "mode", None),
        info("btn", "btn", None),
        info("lat", "lat", Some("ns")),
    ]
}

/// A typed session: the mode walks 0, 1, 2, 0, 7 (past its labels), the
/// button 0, 1, 3 (a 3 is not on or off), the latency passes its warning.
fn typed_session(with_kinds: bool) -> Vec<u8> {
    let mut writer = writer_of(&kind_layout());
    if with_kinds {
        writer.descriptions(&kinds()).unwrap();
    }
    let times: Vec<Timestamp> = (0..5).map(at).collect();
    writer
        .samples(0, &times, &[0.0, 1.0, 2.0, 0.0, 7.0])
        .unwrap();
    writer.samples(1, &times[..3], &[0.0, 1.0, 3.0]).unwrap();
    writer
        .samples(2, &times, &[100.0, 200.0, 6_000.0, 300.0, 400.0])
        .unwrap();
    writer.finish().unwrap()
}

/// A run's facts for a test.
fn run_info() -> RunInfo {
    RunInfo {
        run_id: RunId::parse("123e4567-e89b-42d3-a456-426614174000").unwrap(),
        operator: "Ada".to_owned(),
        device: Some(("board.toml".to_owned(), "name = \"board\"\n".to_owned())),
        before_record: 12,
    }
}

/// An event for a test.
fn event(id: u64, label: &str) -> Event {
    Event {
        id: EventId::from_u64(id),
        at: at(100 + id as i64),
        end: None,
        label: label.to_owned(),
        note: None,
    }
}

/// An event that lasts, with a note.
fn span() -> Event {
    Event {
        end: Some(at(500)),
        note: Some("note".to_owned()),
        ..event(2, "span")
    }
}

/// A recording with a run and two marks of it, a moment and a span.
fn run_session() -> Vec<u8> {
    let mut writer = with_source();
    writer.run(&run_info()).unwrap();
    writer.layout(&[info("a", "a", None)]).unwrap();
    writer.event(&event(1, "mark")).unwrap();
    writer.samples(0, &[at(1)], &[1.0]).unwrap();
    writer.event(&span()).unwrap();
    writer.finish().unwrap()
}

/// Writes the seeds of the fuzz target: a whole small recording, two damaged
/// copies of it, a typed one, and one of a run. To run when the format changes:
/// `cargo test -p octant-origin --lib write_the_fuzz_seeds -- --ignored`.
#[test]
#[ignore = "writes files under fuzz/corpus"]
fn write_the_fuzz_seeds() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fuzz/corpus/recording_read");
    std::fs::create_dir_all(&folder).unwrap();
    let (whole, ends) = small();
    let cut = whole[..ends[4] + 7].to_vec();
    let mut damaged = whole.clone();
    damaged[ends[3] + 6] ^= 0x10;
    for (name, bytes) in [
        ("whole", whole),
        ("cut", cut),
        ("bad_checksum", damaged),
        ("typed", typed_session(true)),
        ("run_and_events", run_session()),
    ] {
        std::fs::write(folder.join(format!("{name}.octrec")), bytes).unwrap();
    }
}
