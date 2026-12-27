//! # Tests of the Recorder's Side
//!
//! What a recorder gets from a reader: every sample, or a note of how many it
//! lacks.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/tests/recording.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | a recording holds what the reader decoded, whatever the queue to the interface dropped; a slow writer; a reader that holds until a recorder comes or none will; a stop request |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::super::tap`]; [`crate::ingest::recorder`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::ingest::decoder::FrameDecoder;
use crate::ingest::line_decoder::Decoded;
use crate::ingest::recorder::testing::{run, source, Memory};
use crate::ingest::recorder::{wall_now, RecordTap, Recorder, RECORD_QUEUE};
use crate::ingest::recording::{read_recording, Recording};
use crate::ingest::simulator::{binary_device, channel_name, Profile, Simulator};
use crate::ingest::source::READ_TIMEOUT;
use crate::waiting::wait_until;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A recorder into memory.
struct Tape {
    recorder: Recorder,
    bytes: Arc<Mutex<Vec<u8>>>,
}

impl Tape {
    fn start() -> (Self, RecordTap) {
        Self::start_sized(Memory::default(), RECORD_QUEUE)
    }

    /// A recorder into `sink` through a tap of `capacity` messages.
    fn start_sized(sink: Memory, capacity: usize) -> (Self, RecordTap) {
        let bytes = Arc::clone(&sink.bytes);
        let (recorder, tap) = Recorder::start_sized(move || Ok(sink), source(), run(), capacity);
        (Self { recorder, bytes }, tap)
    }

    /// Ends the recording, which must go well, and reads it back.
    fn stop(self) -> Recording {
        assert_eq!(self.recorder.stop().result, Ok(()));
        read_recording(self.bytes.lock().unwrap().as_slice()).unwrap()
    }
}

/// How many samples `recording` says it lacks.
fn noted_lost(recording: &Recording) -> u64 {
    recording.losses.iter().map(|loss| loss.samples).sum()
}

/// What a recording of a scripted reader gave.
struct Recorded {
    /// The recording, read back.
    recording: Recording,
    /// The reader's final counters.
    stats: LiveStats,
    /// The longest time between two reads, which is a round.
    longest_round: Duration,
}

/// A source that gives scripted reads and measures the time between them.
struct Timed {
    reads: IntoIter<Vec<u8>>,
    last: Option<Instant>,
    longest: Arc<Mutex<Duration>>,
}

impl ByteSource for Timed {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<Read> {
        let now = Instant::now();
        if let Some(last) = self.last {
            let mut longest = self.longest.lock().unwrap();
            *longest = (*longest).max(now - last);
        }
        let read = next_read(&mut self.reads, buffer);
        self.last = Some(Instant::now());
        Ok(read)
    }
}

/// Runs a reader with the settings `config` over `reads`, with a queue to the
/// interface of one message that nobody reads and a pending cap of `cap`,
/// recording to `sink` through a tap of `tap_capacity` messages.
fn record_script(
    config: &LiveConfig,
    reads: Vec<Vec<u8>>,
    cap: usize,
    sink: Memory,
    tap_capacity: usize,
) -> Recorded {
    let (tape, tap) = Tape::start_sized(sink, tap_capacity);
    let longest = Arc::new(Mutex::new(Duration::ZERO));
    let source = Timed {
        reads: reads.into_iter(),
        last: None,
        longest: Arc::clone(&longest),
    };
    let mut rig = Rig::new(source, config, 1);
    rig.reader.outbox.cap = cap;
    rig.ask(Control::Record(tap));
    let (_, report) = rig.run();
    let longest_round = *longest.lock().unwrap();
    Recorded {
        recording: tape.stop(),
        stats: report.stats.unwrap(),
        longest_round,
    }
}

/// A header and `lines` lines of four values, in reads of `per_read`
/// lines.
fn four_channel_reads(lines: usize, per_read: usize) -> Vec<Vec<u8>> {
    let mut reads = vec![b"a,b,c,d\n".to_vec()];
    let mut text = String::new();
    for line in 0..lines {
        let n = line as f64;
        let _ = writeln!(text, "{n},{},{},{}", n + 0.25, n + 0.5, n + 0.75);
        if (line + 1) % per_read == 0 {
            reads.push(std::mem::take(&mut text).into_bytes());
        }
    }
    if !text.is_empty() {
        reads.push(text.into_bytes());
    }
    reads
}

#[test]
fn a_recorded_binary_session_reads_back_as_the_samples_the_reader_decoded() {
    let device = binary_device();
    let config = LiveConfig::from_device(Transport::Simulator(SimulatorConfig::default()), &device);
    // 300 fast frames and 30 slow ones, as a simulated device made them.
    let mut simulator = Simulator::new(SimulatorConfig {
        rate_hz: 1_000,
        line_limit: Some(300),
        profile: Profile::Binary,
        ..SimulatorConfig::default()
    })
    .unwrap();
    let mut stream = Vec::new();
    let mut buffer = vec![0_u8; 1_024];
    while let Ok(read) = simulator.read(&mut buffer) {
        match read {
            Read::Bytes(count) => stream.extend_from_slice(&buffer[..count]),
            Read::End => break,
            Read::Timeout | Read::Datagram { .. } => {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }
    let reads: Vec<Vec<u8>> = stream.chunks(101).map(<[u8]>::to_vec).collect();
    let got = record_script(&config, reads, 1_000_000, Memory::default(), RECORD_QUEUE);
    assert!(got.recording.ended_cleanly, "{:?}", got.recording.problem);
    // What the decoder alone makes of the same bytes: values exactly,
    // times as distances from each channel's first.
    let mut framer = Framer::new(&config.framer).unwrap();
    let mut decoder = FrameDecoder::new(config.decoder, Some(&device));
    let mut expected: Vec<Decoded> = Vec::new();
    framer.push(&stream, |frame| {
        decoder.decode(frame, Timestamp::from_nanos(1), &mut expected);
    });
    assert_eq!(got.recording.channels.len(), 7);
    for (channel, recorded) in got.recording.channels.iter().enumerate() {
        let own: Vec<&Decoded> = expected
            .iter()
            .filter(|sample| sample.channel == channel)
            .collect();
        assert_eq!(recorded.values.len(), own.len(), "channel {channel}");
        for (value, sample) in recorded.values.iter().zip(&own) {
            assert_eq!(value.to_bits(), sample.value.to_bits(), "channel {channel}");
        }
        let spacing = |times: Vec<i64>| -> Vec<i64> {
            times.windows(2).map(|pair| pair[1] - pair[0]).collect()
        };
        assert_eq!(
            spacing(recorded.times.iter().map(|time| time.as_nanos()).collect()),
            spacing(own.iter().map(|sample| sample.time.as_nanos()).collect()),
            "channel {channel}"
        );
    }
    assert_eq!(
        got.recording
            .channels
            .iter()
            .map(|channel| channel.info.unit.clone())
            .collect::<Vec<_>>()[..2],
        [Some("V".to_owned()), Some("V".to_owned())]
    );
}

#[test]
fn a_recording_holds_every_decoded_sample_while_the_interface_counted_drops() {
    let reads = four_channel_reads(2_000, 10);
    let got = record_script(&loopback(), reads, 8, Memory::default(), RECORD_QUEUE);
    assert!(
        got.stats.dropped_samples > 0,
        "the interface dropped: {:?}",
        got.stats
    );
    assert_eq!(got.stats.record_lost, 0);
    let channels = &got.recording.channels;
    assert_eq!(channels.len(), 4);
    for (channel, recorded) in channels.iter().enumerate() {
        assert_eq!(recorded.values.len(), 2_000, "channel {channel}");
        for (line, value) in recorded.values.iter().enumerate() {
            assert_eq!(
                value.to_bits(),
                (line as f64 + channel as f64 * 0.25).to_bits()
            );
        }
    }
    let recorded: usize = channels.iter().map(|channel| channel.values.len()).sum();
    assert_eq!(recorded as u64, got.stats.decoder.samples, "all of them");
    assert_eq!(channels[0].info.segment, "a");
    assert!(got.recording.ended_cleanly);
    assert_eq!(got.recording.connections.len(), 1);
    assert!(!got.recording.counters.is_empty(), "the final counters");
}

#[test]
fn a_writer_that_sleeps_gives_loss_frames_and_never_holds_up_a_read() {
    let sink = Memory {
        pause: Duration::from_millis(50),
        ..Default::default()
    };
    let got = record_script(
        &loopback(),
        four_channel_reads(1_000, 5),
        MAX_PENDING_SAMPLES,
        sink,
        4,
    );
    assert!(got.stats.record_lost > 0, "{:?}", got.stats);
    assert!(
        !got.recording.losses.is_empty(),
        "the recording says what it lacks"
    );
    assert_eq!(
        noted_lost(&got.recording),
        got.stats.record_lost,
        "every loss is noted in the file"
    );
    let recorded: u64 = got
        .recording
        .channels
        .iter()
        .map(|channel| channel.values.len() as u64)
        .sum();
    assert_eq!(
        recorded + got.stats.record_lost,
        got.stats.decoder.samples,
        "every sample is in the file or counted lost"
    );
    assert!(
        got.longest_round < READ_TIMEOUT + Duration::from_millis(20),
        "a round took {:?}: the reader waited on the tap",
        got.longest_round
    );
}

#[test]
fn a_spawned_reader_records_what_the_interface_receives_when_nothing_is_dropped() {
    let (tape, tap) = Tape::start();
    let handle = LiveSource::spawn(simulator(20_000, 3, Some(1_500)));
    handle.control(Control::Record(tap)).unwrap();
    let messages = drain(&handle);
    let report = handle.join();
    assert_eq!(report.end, LiveEnd::Finished);
    let recording = tape.stop();
    let received = values(&messages, 3);
    let stats = report.stats.unwrap();
    // A tap attached while the reader runs gets what is decoded after it:
    // a suffix of what the interface got, each channel in order.
    for (channel, got) in received.iter().enumerate() {
        let kept = &recording.channels[channel].values;
        assert!(kept.len() <= got.len());
        assert_eq!(kept[..], got[got.len() - kept.len()..], "channel {channel}");
    }
    assert_eq!(stats.record_lost, 0);
    assert!(recording.ended_cleanly);
    assert_eq!(recording.channels[0].info.segment, channel_name(0));
}

#[test]
fn a_reader_stopped_while_it_runs_records_every_sample_it_decoded() {
    let (tape, tap) = Tape::start();
    let mut handle = LiveSource::spawn(simulator(20_000, 3, None));
    handle.control(Control::Record(tap)).unwrap();
    let mut messages = Vec::new();
    // Enough samples to have gone through the tap, then the stop.
    wait_until("5 000 samples to arrive", || {
        while let Ok(message) = handle.receiver().try_recv() {
            messages.push(message);
        }
        let received: usize = values(&messages, 3).iter().map(Vec::len).sum();
        if received >= 5_000 {
            Ok(())
        } else {
            Err(format!("{received} samples"))
        }
    });
    handle.stop();
    messages.extend(drain(&handle));
    let report = handle.join();
    let stats = report.stats.unwrap();
    let recording = tape.stop();
    let lost = noted_lost(&recording);
    let kept: usize = recording
        .channels
        .iter()
        .map(|channel| channel.values.len())
        .sum();
    let received: usize = values(&messages, 3).iter().map(Vec::len).sum();
    assert!(
        kept <= received && received - kept < 300,
        "the file has what the interface took in, but a round or so before the tap: {kept} of {received}"
    );
    // The file has every sample the reader decoded after the tap was
    // attached (a round or so decoded before it are not in it), or its
    // losses say how many it lacks.
    assert!(recording.ended_cleanly);
    assert!(
        kept as u64 + lost >= stats.decoder.samples.saturating_sub(300),
        "decoded {} but kept {kept} and noted {lost} lost",
        stats.decoder.samples
    );
}

/// A reader that holds what a recorder would get.
fn holding() -> Rig {
    let config = LiveConfig {
        hold_for_tap: true,
        ..loopback()
    };
    Rig::idle(&config, QUEUE_CAPACITY)
}

impl Rig {
    /// Asks for `control` and has the reader take it.
    fn take(&mut self, control: Control) {
        self.ask(control);
        self.reader.take_controls();
    }
}

/// Feeds one line of one value to the reader, as a round of its own.
fn round(rig: &mut Rig, value: u32) {
    rig.feed(&format!("{value}\n"), i64::from(value) + 1);
}

#[test]
fn a_holding_reader_gives_the_tap_every_sample_from_its_start() {
    let before = wall_now();
    let mut rig = holding();
    let (tape, tap) = Tape::start();
    let started = wall_now();
    std::thread::sleep(Duration::from_millis(5));
    rig.feed("p\n", 0);
    for value in 1..=5 {
        round(&mut rig, value);
    }
    rig.take(Control::Record(tap));
    for value in 6..=8 {
        round(&mut rig, value);
    }
    let recording = tape.stop();
    assert_eq!(recording.connections.len(), 1);
    assert!(
        recording.connections[0] <= started && recording.connections[0] >= before,
        "the connection is stamped when the reader started"
    );
    assert_eq!(
        recording.channels[0].values,
        [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]
    );
    assert!(recording.losses.is_empty());
}

#[test]
fn a_released_reader_drops_what_it_held_and_a_later_record_starts_fresh() {
    let mut rig = holding();
    rig.feed("p\n", 0);
    for value in 1..=3 {
        round(&mut rig, value);
    }
    rig.take(Control::Release);
    assert!(rig.reader.tap.waiting.is_empty() && !rig.reader.tap.is_on());
    round(&mut rig, 4);
    assert!(
        rig.reader.tap.waiting.is_empty(),
        "nothing is held any more"
    );
    let (tape, tap) = Tape::start();
    rig.take(Control::Record(tap));
    round(&mut rig, 5);
    assert_eq!(tape.stop().channels[0].values, [5.0]);
}

#[test]
fn what_a_reader_holds_is_bounded_and_the_oldest_are_counted_lost() {
    let mut rig = holding();
    let (tape, tap) = Tape::start();
    rig.reader.tap.cap = 4;
    rig.feed("p\n", 0);
    for value in 1..=10 {
        round(&mut rig, value);
    }
    rig.take(Control::Record(tap));
    round(&mut rig, 11);
    assert_eq!(rig.reader.stats().record_lost, 6);
    let recording = tape.stop();
    assert_eq!(
        recording.channels[0].values,
        [7.0, 8.0, 9.0, 10.0, 11.0],
        "the newest four held, then the later one"
    );
    assert_eq!(noted_lost(&recording), 6);
}

#[test]
fn a_stop_request_sends_the_last_counters_and_detaches() {
    let (tape, tap) = Tape::start();
    let mut rig = Rig::idle(&loopback(), QUEUE_CAPACITY);
    rig.take(Control::Record(tap));
    rig.feed("p\n1\n2\n", 1);
    rig.take(Control::StopRecording);
    assert!(!rig.reader.tap.is_on());
    rig.feed("3\n", 2);
    let recording = tape.stop();
    assert_eq!(
        recording.channels[0].values,
        [1.0, 2.0],
        "nothing after the stop"
    );
    assert_eq!(
        recording
            .counters
            .iter()
            .find(|(name, _)| name == "samples")
            .map(|(_, value)| *value),
        Some(2)
    );
}
