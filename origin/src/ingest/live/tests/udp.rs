//! # Tests of a UDP Source
//!
//! What a datagram carries, whose datagrams are read, and what a hostile one
//! can do.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/tests/udp.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | datagrams become the values sent, a burst is spread in time, hostile ones are survived; whole binary frames; the sender the source locks to; an address in use |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`LiveSource`], `std::net::UdpSocket` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::ingest::line_decoder::{TimeSource, TimeUnit};
use crate::ingest::simulator::{Profile, Simulator};
use crate::waiting::wait_until;
use std::net::UdpSocket;
use std::time::Duration;

#[test]
fn udp_datagrams_become_the_values_sent() {
    let handle = LiveSource::spawn(loopback());
    let address = opened(&handle);
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    sender.send_to(b"a,b\n", address).unwrap();
    let mut expected: Vec<(f64, f64)> = Vec::new();
    let mut got: Vec<Vec<f64>> = vec![Vec::new(), Vec::new()];
    for n in 0..1_000_u32 {
        let (x, y) = (f64::from(n), f64::from(n) * 0.5 + 0.25);
        let text = match n % 4 {
            0 => format!("{x},{y}\n"),
            1 => format!("{x},{y}"),
            2 => format!("{x},{y}\r\n"),
            _ => format!("{x},{y}\n{},{}", x + 0.5, y + 0.5),
        };
        expected.push((x, y));
        if n % 4 == 3 {
            expected.push((x + 0.5, y + 0.5));
        }
        sender.send_to(text.as_bytes(), address).unwrap();
        if n == 500 {
            sender.send_to(b"", address).unwrap();
        }
        // Loopback drops datagrams when the receiver's buffer fills, so
        // send a few and wait for them to arrive.
        if n % 10 == 9 {
            catch_up(&handle, &mut got, expected.len());
        }
    }
    catch_up(&handle, &mut got, expected.len());
    let mut handle = handle;
    handle.stop();
    let want_a: Vec<f64> = expected.iter().map(|pair| pair.0).collect();
    let want_b: Vec<f64> = expected.iter().map(|pair| pair.1).collect();
    assert_eq!(got[0], want_a);
    assert_eq!(got[1], want_b);
    assert_eq!(handle.join().end, LiveEnd::Stopped);
}

/// Sends 20 datagrams of five lines each, 50 ms apart, to a loopback UDP
/// source with `decoder`, and returns the times of channel 0 as they
/// arrive, or `None` when a datagram was lost (loopback does drop them
/// when the machine is busy). `line` makes the text of line `n`, whose
/// channel 0 is `n`.
fn bursts_over_udp(
    decoder: LineDecoderConfig,
    line: impl Fn(usize) -> String,
) -> Option<Vec<Timestamp>> {
    let mut config = loopback();
    config.decoder = decoder;
    let mut handle = LiveSource::spawn(config);
    let address = opened(&handle);
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let count = 100;
    let mut times = Vec::new();
    // Takes what has arrived; whether the line after the last is there.
    let mut take = |handle: &LiveHandle| -> bool {
        let mut ended = false;
        while let Ok(message) = handle.receiver().recv_timeout(Duration::from_millis(50)) {
            if let LiveMessage::Samples { channels, .. } = message {
                for group in channels.into_iter().filter(|group| group.channel == 0) {
                    for (time, value) in group.times.into_iter().zip(group.values) {
                        if value < count as f64 {
                            times.push(time);
                        } else {
                            ended = true;
                        }
                    }
                }
            }
        }
        ended
    };
    for first in (0..count).step_by(5) {
        let text: String = (first..first + 5).map(&line).collect();
        sender.send_to(text.as_bytes(), address).unwrap();
        let _ = take(&handle);
    }
    // Datagrams are read in order: when the line after the last has
    // arrived, a line that has not was lost, however busy the machine.
    wait_until("the line after the last", || {
        sender.send_to(line(count).as_bytes(), address).unwrap();
        if take(&handle) {
            Ok(())
        } else {
            Err("it has not arrived".to_owned())
        }
    });
    handle.stop();
    let _ = handle.join();
    (times.len() == count).then_some(times)
}

/// Runs `bursts_over_udp` until a run kept every datagram and `holds`
/// accepts its times; a run that lost one, or was stalled by a busy
/// machine into a real pause, is not a run of the property. Fails with
/// the last times when no run in five does.
fn a_burst_run_that_holds(
    decoder: LineDecoderConfig,
    line: impl Fn(usize) -> String + Copy,
    holds: impl Fn(&[Timestamp]) -> bool,
) {
    let mut last = Vec::new();
    for _ in 0..5 {
        if let Some(times) = bursts_over_udp(decoder, line) {
            if holds(&times) {
                return;
            }
            last = times;
        }
    }
    panic!("no run of five kept the property; the last run's times: {last:?}");
}

#[test]
fn host_time_lines_of_one_datagram_are_spread_and_leave_no_gaps() {
    a_burst_run_that_holds(
        LineDecoderConfig::default(),
        |n| format!("{n},{n}\n"),
        |times| {
            // The first read has no interval to go by: its lines share
            // the arrival, as before the spread. Every later line is its
            // own time, and a steady burst stream has no gaps.
            times[..5].iter().all(|time| *time == times[0])
                && times[4..].windows(2).all(|pair| pair[0] < pair[1])
                && crate::channel::find_gaps(times).is_empty()
        },
    );
}

#[test]
fn device_time_is_never_spread() {
    let decoder = LineDecoderConfig {
        time: TimeSource::Column(TimeUnit::Milliseconds),
        ..LineDecoderConfig::default()
    };
    a_burst_run_that_holds(
        decoder,
        |n| format!("{},{n}\n", n * 10),
        |times| {
            times
                .windows(2)
                .all(|pair| pair[1].as_nanos() - pair[0].as_nanos() == 10_000_000)
        },
    );
}

/// Receives messages into `got` until channel 0 has `count` samples.
fn catch_up(handle: &LiveHandle, got: &mut [Vec<f64>], count: usize) {
    while got[0].len() < count {
        match handle.receiver().recv_timeout(WATCHDOG) {
            Ok(LiveMessage::Samples { channels, .. }) => {
                for group in channels {
                    got[group.channel].extend_from_slice(&group.values);
                }
            }
            Ok(_) => {}
            Err(error) => panic!("only {} of {count} lines arrived: {error}", got[0].len()),
        }
    }
}

/// Sends the line `marker` until it decodes, collecting the other samples
/// of channel 0 into `got`. Datagrams are read in order, so when the
/// marker has arrived everything sent before it has been read. Markers
/// are 100 or more, and are not collected.
fn barrier(
    handle: &LiveHandle,
    sender: &UdpSocket,
    address: SocketAddr,
    marker: f64,
    got: &mut Vec<f64>,
) {
    let mut arrived = false;
    wait_until("the marker to arrive", || {
        sender
            .send_to(format!("{marker}\n").as_bytes(), address)
            .unwrap();
        while let Ok(message) = handle.receiver().recv_timeout(Duration::from_millis(20)) {
            let LiveMessage::Samples { channels, .. } = message else {
                continue;
            };
            for group in channels.iter().filter(|group| group.channel == 0) {
                for &value in &group.values {
                    if value >= 100.0 {
                        arrived |= (value - marker).abs() < 0.5;
                    } else {
                        got.push(value);
                    }
                }
            }
            if arrived {
                return Ok(());
            }
        }
        Err(format!("the marker {marker} not yet seen, after {got:?}"))
    });
}

#[test]
fn hostile_datagrams_are_survived_and_the_next_good_line_still_decodes() {
    let mut config = loopback();
    config.framer.max_frame = 4_096;
    let mut handle = LiveSource::spawn(config);
    let address = opened(&handle);
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut got = Vec::new();
    let mut state = 12_345_u64;
    let binary: Vec<u8> = (0..2_000)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            state.to_be_bytes()[0]
        })
        .collect();
    // Loopback drops a datagram that arrives while the receive buffer
    // (about 64 KiB) is full, and a 65 507-byte datagram fills it. So
    // each hostile datagram is sent only once the reader has read the
    // one before it: a marker line is sent until it decodes, and
    // datagrams are read in order.
    sender.send_to(b"x\n1\n", address).unwrap();
    barrier(&handle, &sender, address, 100.0, &mut got);
    sender.send_to(&vec![b'z'; 65_507], address).unwrap();
    barrier(&handle, &sender, address, 101.0, &mut got);
    sender.send_to(&binary, address).unwrap();
    barrier(&handle, &sender, address, 102.0, &mut got);
    sender.send_to(b"\n\n\n", address).unwrap();
    barrier(&handle, &sender, address, 103.0, &mut got);
    sender.send_to(b"2\n", address).unwrap();
    barrier(&handle, &sender, address, 104.0, &mut got);
    assert_eq!(got, [1.0, 2.0]);
    handle.stop();
    let report = handle.join();
    assert_eq!(
        report.end,
        LiveEnd::Stopped,
        "the thread was alive to the end"
    );
    let counters = report.stats.unwrap();
    assert!(counters.framer.oversize >= 1, "{counters:?}");
    assert!(counters.decoder.blank >= 3, "{counters:?}");
}

#[test]
fn binding_an_address_in_use_fails_with_a_message_and_spares_the_first() {
    let first = LiveSource::spawn(loopback());
    let address = opened(&first);
    let second = LiveSource::spawn(LiveConfig {
        transport: Transport::Udp(UdpConfig { bind: address }),
        ..loopback()
    });
    let report = second.join();
    match &report.end {
        LiveEnd::Failed(message) => {
            assert!(message.contains(&address.to_string()), "{message}");
        }
        other => panic!("expected Failed, got {other:?}"),
    }
    // Loopback can lose a datagram, so the line is sent until it decodes;
    // what is asserted is the value, not how many sends it took.
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut got = Vec::new();
    wait_until("the line to arrive", || {
        sender.send_to(b"7\n", address).unwrap();
        if let Ok(LiveMessage::Samples { channels, .. }) =
            first.receiver().recv_timeout(Duration::from_millis(20))
        {
            for group in channels.iter().filter(|group| group.channel == 0) {
                got.extend_from_slice(&group.values);
            }
        }
        if got.is_empty() {
            Err("no value yet".to_owned())
        } else {
            Ok(())
        }
    });
    assert_eq!(got[0].to_bits(), 7.0_f64.to_bits(), "{got:?}");
    let mut first = first;
    first.stop();
    assert_eq!(first.join().end, LiveEnd::Stopped);
}

#[test]
fn a_udp_datagram_carries_whole_binary_frames_and_a_cut_one_is_dropped() {
    // The binary simulator's own frames, sent as datagrams from a script.
    let mut simulator = Simulator::new(SimulatorConfig {
        rate_hz: 1_000,
        line_limit: Some(40),
        profile: Profile::Binary,
        ..SimulatorConfig::default()
    })
    .unwrap();
    let mut stream = Vec::new();
    let mut buffer = [0_u8; 4_096];
    loop {
        match simulator.read(&mut buffer).unwrap() {
            Read::Bytes(count) => stream.extend_from_slice(&buffer[..count]),
            Read::End => break,
            _ => {}
        }
    }
    let device = crate::ingest::binary_device();
    let mut frames: Vec<Vec<u8>> = Vec::new();
    Framer::new(&device.spec().framing)
        .unwrap()
        .push(&stream, |frame| frames.push(frame.to_vec()));
    assert!(frames.len() >= 40, "{}", frames.len());
    // Two frames in a datagram, then one with the second cut short, then
    // the rest one by one: only the cut frame is lost.
    let cut = [&frames[2][..], &frames[3][..7]].concat();
    let mut datagrams = vec![frames[..2].concat(), cut];
    datagrams.extend(frames[4..].iter().cloned());
    let config = LiveConfig::from_device(Transport::Udp(UdpConfig::default()), &device);
    let mut udp = Rig::idle(&config, QUEUE_CAPACITY).reader;
    let from = SocketAddr::from(([127, 0, 0, 1], 4_000));
    for datagram in &datagrams {
        udp.take_datagram(datagram, from, Timestamp::from_nanos(1));
    }
    assert_eq!(udp.framer.stats().frames_out, frames.len() as u64 - 1);
    assert_eq!(udp.framer.stats().skipped, 7);
    assert_eq!(udp.locked, Some(from), "binary data locks the sender");
}

/// Datagrams from given addresses, then the end.
struct From {
    reads: IntoIter<(Vec<u8>, SocketAddr)>,
}

impl ByteSource for From {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<Read> {
        Ok(self.reads.next().map_or(Read::End, |(bytes, from)| {
            buffer[..bytes.len()].copy_from_slice(&bytes);
            Read::Datagram {
                count: bytes.len(),
                from,
            }
        }))
    }
}

/// Runs a reader over `reads` and returns the values of channel 0 and
/// the report.
fn run_datagrams(reads: Vec<(&[u8], SocketAddr)>) -> (Vec<f64>, LiveReport) {
    let reads: Vec<_> = reads
        .into_iter()
        .map(|(bytes, from)| (bytes.to_vec(), from))
        .collect();
    let source = From {
        reads: reads.into_iter(),
    };
    let (messages, report) = Rig::new(source, &loopback(), 64).run();
    (values(&messages, 1).remove(0), report)
}

fn from(ip: [u8; 4], port: u16) -> SocketAddr {
    SocketAddr::from((ip, port))
}

#[test]
fn only_the_first_sender_is_accepted_and_the_others_are_counted() {
    let (a, b) = (from([10, 0, 0, 1], 4000), from([10, 0, 0, 2], 4000));
    let (got, report) = run_datagrams(vec![(b"x\n1\n", a), (b"2\n", b), (b"3\n", a), (b"4\n", b)]);
    let stats = report.stats.unwrap();
    assert_eq!(got, [1.0, 3.0], "only A's lines decoded");
    assert_eq!(stats.foreign_datagrams, 2);
    assert_eq!(stats.sender, Some(a));
    assert_eq!(stats.decoder.samples, 2);
}

#[test]
fn the_lock_is_the_ip_address_not_the_port() {
    let (first, again) = (from([10, 0, 0, 1], 4000), from([10, 0, 0, 1], 5555));
    let (got, report) = run_datagrams(vec![(b"x\n1\n", first), (b"2\n", again)]);
    let stats = report.stats.unwrap();
    assert_eq!(
        got,
        [1.0, 2.0],
        "a device that restarts its socket keeps its IP"
    );
    assert_eq!(stats.foreign_datagrams, 0);
    assert_eq!(
        stats.sender,
        Some(first),
        "the first datagram's address is kept"
    );
}

#[test]
fn a_header_and_a_refused_line_do_not_lock() {
    let (stranger, device) = (from([10, 0, 0, 9], 1), from([10, 0, 0, 1], 4000));
    let (got, report) = run_datagrams(vec![
        (b"x\n", stranger),
        (b"not a number\n", stranger),
        (b"1\n", device),
        (b"2\n", stranger),
    ]);
    let stats = report.stats.unwrap();
    assert_eq!(stats.sender, Some(device), "{stats:?}");
    assert_eq!(got, [1.0]);
    assert_eq!(stats.foreign_datagrams, 1);
}

#[test]
fn a_datagram_that_decodes_nothing_does_not_lock() {
    let (stranger, device) = (from([10, 0, 0, 9], 1), from([10, 0, 0, 1], 4000));
    let (got, report) = run_datagrams(vec![
        (b"", stranger),
        (b"\n\n", stranger),
        (b"\xff\xfe\x00\x80\n", stranger),
        (b"x\n1\n", device),
        (b"2\n", stranger),
    ]);
    let stats = report.stats.unwrap();
    assert_eq!(stats.sender, Some(device), "{stats:?}");
    assert_eq!(got, [1.0]);
    assert_eq!(stats.foreign_datagrams, 1, "only the one after the lock");
}
