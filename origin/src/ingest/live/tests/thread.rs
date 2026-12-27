//! # Tests of the Reader Thread
//!
//! Starting, stopping and joining a reader thread, and how each way it can end
//! is reported.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/tests/thread.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | every sample of a simulator arrives; a consumer that reads nothing never blocks it; stop, drop and join; settings, ports and sources that fail; a panic |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`LiveSource`], [`LiveHandle`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::ingest::serial::SerialConfig;
use crate::ingest::simulator::{channel_name, simulated_value};
use crate::waiting::wait_until;
use std::time::{Duration, Instant};

/// Receives until the reader shows it is up: it has opened, or the first
/// samples have come.
fn first_sign(handle: &LiveHandle) {
    loop {
        match handle.receiver().recv_timeout(WATCHDOG) {
            Ok(LiveMessage::Opened { .. } | LiveMessage::Samples { .. }) => return,
            Ok(_) => {}
            Err(error) => panic!("the reader showed no sign of life: {error}"),
        }
    }
}

#[test]
fn a_simulator_reaches_the_consumer_exactly() {
    let handle = LiveSource::spawn(simulator(20_000, 8, Some(5_000)));
    let messages = drain(&handle);
    let report = handle.join();
    assert_eq!(report.end, LiveEnd::Finished);
    assert_eq!(messages[0], LiveMessage::Opened { local_addr: None });
    let names: Vec<String> = (0..8).map(channel_name).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    assert_eq!(messages[1], LiveMessage::Layout(plain_layout(&names)));
    let per_channel = values(&messages, 8);
    let total: usize = per_channel.iter().map(Vec::len).sum();
    assert_eq!(total, 40_000);
    for (channel, got) in per_channel.iter().enumerate() {
        assert_eq!(got.len(), 5_000);
        for (line, value) in got.iter().enumerate() {
            assert_eq!(
                value.to_bits(),
                simulated_value(42, channel, line as u64).to_bits()
            );
        }
    }
    for message in &messages {
        if let LiveMessage::Samples { channels, .. } = message {
            for group in channels {
                assert!(!group.values.is_empty());
                assert_eq!(group.times.len(), group.values.len());
                assert!(group.times.windows(2).all(|pair| pair[0] <= pair[1]));
            }
        }
    }
    let stats = report.stats.unwrap();
    assert_eq!(stats.decoder.samples, 40_000);
    assert_eq!(stats.dropped_samples, 0);
    assert_eq!(stats.out_of_order, 0);
}

#[test]
fn a_stalled_consumer_never_blocks_the_reader() {
    let (report, queued, delivered) = with_watchdog(|| {
        // The consumer reads nothing: the reader decodes its 30 000 lines
        // into a queue that fills, and ends by itself, never blocked.
        let mut handle = LiveSource::spawn(simulator(20_000, 64, Some(30_000)));
        wait_until("the reader to end", || {
            if handle.is_finished() {
                Ok(())
            } else {
                Err("still running".to_owned())
            }
        });
        let held: Vec<LiveMessage> = handle.receiver().try_iter().collect();
        let delivered: u64 = held
            .iter()
            .map(|message| match message {
                LiveMessage::Samples { channels, .. } => {
                    channels.iter().map(|group| group.values.len() as u64).sum()
                }
                _ => 0,
            })
            .sum();
        handle.stop();
        (handle.join(), held.len(), delivered)
    });
    assert_eq!(report.end, LiveEnd::Finished);
    assert!(queued <= QUEUE_CAPACITY, "{queued} messages queued");
    let stats = report.stats.unwrap();
    assert!(stats.dropped_samples > 0, "{stats:?}");
    assert!(stats.dropped_messages > 0);
    assert_eq!(
        delivered + stats.dropped_samples,
        stats.decoder.samples,
        "delivered plus dropped is everything decoded"
    );
}

#[test]
fn stop_returns_at_once_and_the_thread_ends_for_every_transport() {
    for config in [simulator(100, 4, None), loopback()] {
        let mut handle = LiveSource::spawn(config);
        // With traffic, then without: the simulator sends, the loopback
        // listener is silent. The stop ends the thread with `Stopped`.
        first_sign(&handle);
        handle.stop();
        wait_until("the thread to end after the stop", || {
            if handle.is_finished() {
                Ok(())
            } else {
                Err("the thread is still running".to_owned())
            }
        });
        assert_eq!(handle.join().end, LiveEnd::Stopped);
    }
}

/// LLR-406: the thread ends within 150 ms of the stop. A wall-clock bound,
/// so it runs in release mode on a quiet machine, not in the gate.
#[test]
#[ignore = "timing: run in release mode"]
fn the_thread_ends_within_150_ms_of_the_stop_for_every_transport() {
    for config in [simulator(100, 4, None), loopback()] {
        let mut handle = LiveSource::spawn(config);
        first_sign(&handle);
        std::thread::sleep(Duration::from_millis(50));
        let before = Instant::now();
        handle.stop();
        while !handle.is_finished() {
            assert!(
                before.elapsed() < Duration::from_millis(150),
                "the thread did not end within 150 ms"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        let ended = before.elapsed();
        eprintln!("the thread ended {ended:?} after the stop (bound 150 ms)");
        assert!(ended < Duration::from_millis(150));
        assert_eq!(handle.join().end, LiveEnd::Stopped);
    }
}

#[test]
fn dropping_a_handle_stops_and_joins() {
    for config in [simulator(100, 4, None), loopback()] {
        let handle = LiveSource::spawn(config);
        // Dropping waits for the thread to end: the drop returning is the
        // thread joined; one that never returns is a hang.
        within_watchdog("the handle to stop and join", move || drop(handle));
    }
}

#[test]
fn spawn_returns_at_once() {
    // LLR-399 gives no time: spawn returns before the source is opened, so
    // the reader is still running when it does, and a spawn that waited
    // for it would block here.
    let handle = with_watchdog(|| LiveSource::spawn(loopback()));
    assert!(!handle.is_finished());
    drop(handle);
}

#[test]
fn settings_that_cannot_run_fail_on_the_thread_with_a_message() {
    let mut bad_framer = simulator(100, 2, Some(1));
    bad_framer.framer.max_frame = 0;
    let bad_rate = simulator(0, 2, Some(1));
    for config in [bad_framer, bad_rate] {
        let report = LiveSource::spawn(config).join();
        assert!(matches!(report.end, LiveEnd::Failed(ref message) if !message.is_empty()));
    }
}

#[test]
fn a_reader_that_panics_reports_no_counters() {
    struct Panics;
    impl ByteSource for Panics {
        fn read(&mut self, _: &mut [u8]) -> io::Result<Read> {
            panic!("a defect in a source");
        }
    }
    let report = spawn_over(4, || Panics).join();
    assert_eq!(report.stats, None);
    assert!(matches!(report.end, LiveEnd::Failed(message) if message.contains("panicked")));
}

#[test]
fn a_read_error_ends_the_thread_with_a_message() {
    struct Broken;
    impl ByteSource for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<Read> {
            Err(io::Error::other("the cable fell out"))
        }
    }
    let end = Rig::new(Broken, &loopback(), 1).run().1.end;
    assert!(matches!(end, LiveEnd::Failed(message) if message.contains("cable")));
}

#[test]
fn a_serial_port_that_cannot_be_opened_ends_the_thread_failed_and_spawn_returns_at_once() {
    let handle = with_watchdog(|| {
        let port = SerialConfig::new("OCTANT_NO_SUCH_PORT_7");
        LiveSource::spawn(LiveConfig::new(Transport::Serial(port)))
    });
    let report = handle.join();
    match report.end {
        LiveEnd::Failed(message) => {
            assert!(
                !message.is_empty() && !message.contains("cannot open"),
                "{message}"
            );
        }
        other => panic!("expected Failed, got {other:?}"),
    }
}

/// Reads from the serial port named by `OCTANT_SERIAL_PORT` (a
/// reference board): run it with the board connected, for example
/// `$env:OCTANT_SERIAL_PORT = "COM5"; cargo test -p octant-origin --lib
/// the_board_streams_lines -- --ignored --nocapture`. Optional:
/// `OCTANT_SERIAL_LINES` (default 200) and `OCTANT_SERIAL_BAUD` (default
/// 115200). It asserts that the layout is learned once and keeps its width,
/// and prints the first sample. No board was attached when it was written.
#[test]
#[ignore = "hardware: needs a board on the port named by OCTANT_SERIAL_PORT"]
fn the_board_streams_lines() {
    let Ok(port) = std::env::var("OCTANT_SERIAL_PORT") else {
        panic!("set OCTANT_SERIAL_PORT to the board's port, for example COM5");
    };
    let lines: usize = std::env::var("OCTANT_SERIAL_LINES")
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(200);
    let mut serial = SerialConfig::new(port);
    if let Some(baud) = std::env::var("OCTANT_SERIAL_BAUD")
        .ok()
        .and_then(|text| text.parse().ok())
    {
        serial.baud = baud;
    }
    let mut handle = LiveSource::spawn(LiveConfig::new(Transport::Serial(serial)));
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut names = Vec::new();
    let mut layouts = 0;
    let mut first: Option<(Timestamp, f64)> = None;
    let mut counts: Vec<usize> = Vec::new();
    while counts.iter().copied().max().unwrap_or(0) < lines {
        assert!(
            Instant::now() < deadline,
            "only {counts:?} of {lines} lines in 30 s"
        );
        match handle.receiver().recv_timeout(Duration::from_secs(5)) {
            Ok(LiveMessage::Layout(learned)) => {
                layouts += 1;
                assert_eq!(layouts, 1, "the layout must be learned once and stay");
                names = learned.channels.names;
                counts = vec![0; names.len()];
            }
            Ok(LiveMessage::Samples { channels, .. }) => {
                for group in channels {
                    counts[group.channel] += group.values.len();
                    if first.is_none() {
                        first = group
                            .times
                            .first()
                            .copied()
                            .zip(group.values.first().copied());
                    }
                }
            }
            Ok(
                LiveMessage::Opened { .. }
                | LiveMessage::Relabel(_)
                | LiveMessage::HeaderMismatch { .. }
                | LiveMessage::Quiet(_)
                | LiveMessage::Sent { .. },
            ) => {}
            Err(error) => panic!("nothing arrived: {error}"),
        }
    }
    handle.stop();
    let report = handle.join();
    println!("channels: {names:?} ({} wide, stable)", names.len());
    println!("first sample (host time, value; column 0 is the device time if the board sends it): {first:?}");
    println!("{:?}", report.stats);
    assert_eq!(report.stats.unwrap().decoder.bad_lines, 0);
}
