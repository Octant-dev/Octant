//! # Tests of the Live Reader
//!
//! What the tests of the reader share: settings, scripted sources, and a reader
//! run on the test's own thread.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `Rig` | struct | a reader over a scripted source with the ends a handle would hold |
//! | `Script`, `next_read` | struct, fn | a source that gives scripted reads, then ends |
//! | `simulator`, `loopback` | fn | the settings of a simulated and of a loopback UDP source |
//! | `drain`, `values`, `plain_layout` | fn | what a queue gives until it ends; the values per channel; the layout of channels with names only |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::reader::Reader`]; [`crate::waiting`] |
//! | Used by | the test files beside this one |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod channels;
mod queue;
mod recording;
mod tcp;
mod terminal;
mod thread;
mod udp;

use super::reader::Reader;
use super::*;
use crate::ingest::framer::Framer;
use crate::ingest::line_decoder::{ChannelNames, LineDecoderConfig};
use crate::ingest::simulator::SimulatorConfig;
use crate::ingest::source::{ByteSource, Read};
use crate::ingest::udp::UdpConfig;
use crate::waiting::{within_watchdog, WATCHDOG};
use crate::Timestamp;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::vec::IntoIter;

/// Runs `body` on a thread and fails the test if it blocks past the
/// watchdog.
fn with_watchdog<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    within_watchdog("the reader not to block", body)
}

/// A simulated source of numbers.
fn simulator(rate_hz: u32, channels: usize, limit: Option<u64>) -> LiveConfig {
    LiveConfig::new(Transport::Simulator(SimulatorConfig {
        rate_hz,
        channels,
        seed: 42,
        line_limit: limit,
        ..SimulatorConfig::default()
    }))
}

/// A UDP source on a loopback port the system picks.
fn loopback() -> LiveConfig {
    LiveConfig::new(Transport::Udp(UdpConfig {
        bind: SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
    }))
}

/// A source that gives scripted reads, then ends.
struct Script {
    reads: IntoIter<Vec<u8>>,
}

impl Script {
    fn new(reads: Vec<Vec<u8>>) -> Self {
        Self {
            reads: reads.into_iter(),
        }
    }
}

impl ByteSource for Script {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<Read> {
        Ok(next_read(&mut self.reads, buffer))
    }
}

/// Puts the next of the scripted `reads` into `buffer`, or ends.
fn next_read(reads: &mut IntoIter<Vec<u8>>, buffer: &mut [u8]) -> Read {
    reads.next().map_or(Read::End, |bytes| {
        buffer[..bytes.len()].copy_from_slice(&bytes);
        Read::Bytes(bytes.len())
    })
}

/// A reader on the test's own thread, with the ends a handle would hold.
struct Rig {
    reader: Reader,
    receiver: Receiver<LiveMessage>,
    control: SyncSender<Control>,
}

impl Rig {
    /// A reader of `source` with the settings `config` and a queue of
    /// `capacity` messages.
    fn new(source: impl ByteSource + 'static, config: &LiveConfig, capacity: usize) -> Self {
        let (sender, receiver) = sync_channel(capacity);
        let (control, controls) = sync_channel(CONTROL_QUEUE);
        let framer = Framer::new(&config.framer).unwrap();
        Self {
            reader: Reader::new(Box::new(source), framer, config, sender, controls),
            receiver,
            control,
        }
    }

    /// A reader the test feeds by hand: its source has nothing to read.
    fn idle(config: &LiveConfig, capacity: usize) -> Self {
        Self::new(Script::new(Vec::new()), config, capacity)
    }

    /// Asks the reader for `control`, for its next round.
    fn ask(&self, control: Control) {
        self.control.try_send(control).unwrap();
    }

    /// Feeds `text`, which arrives at `nanos`, as a round of its own.
    fn feed(&mut self, text: &str, nanos: i64) {
        self.reader
            .feed(text.as_bytes(), Timestamp::from_nanos(nanos));
        self.reader.flush();
    }

    /// Runs the reader to its end; returns the messages in the queue and the
    /// report.
    fn run(self) -> (Vec<LiveMessage>, LiveReport) {
        let report = self.reader.read_to_end(&AtomicBool::new(false));
        (self.receiver.try_iter().collect(), report)
    }
}

/// Starts a reader thread over the source `make` builds on it, with a queue of
/// `capacity` messages.
fn spawn_over<S: ByteSource + 'static>(
    capacity: usize,
    make: impl FnOnce() -> S + Send + 'static,
) -> LiveHandle {
    LiveHandle::start(capacity, move |sender, controls, stop| {
        let config = loopback();
        let framer = Framer::new(&config.framer).unwrap();
        Reader::new(Box::new(make()), framer, &config, sender, controls).read_to_end(stop)
    })
}

/// Runs a reader over scripted reads with a queue of `capacity`; returns the
/// messages in the queue and the report.
fn run_script(
    reads: Vec<Vec<u8>>,
    decoder: LineDecoderConfig,
    capacity: usize,
) -> (Vec<LiveMessage>, LiveReport) {
    let config = LiveConfig {
        decoder,
        ..loopback()
    };
    Rig::new(Script::new(reads), &config, capacity).run()
}

/// The layout of channels that have `names` and nothing else.
fn plain_layout(names: &[&str]) -> Layout {
    let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
    Layout {
        channels: ChannelNames {
            labels: names.clone(),
            units: vec![None; names.len()],
            names,
        },
        descriptions: None,
    }
}

/// Everything a handle's queue gives until it disconnects.
fn drain(handle: &LiveHandle) -> Vec<LiveMessage> {
    let mut messages = Vec::new();
    loop {
        match handle.receiver().recv_timeout(WATCHDOG) {
            Ok(message) => messages.push(message),
            Err(RecvTimeoutError::Disconnected) => return messages,
            Err(RecvTimeoutError::Timeout) => {
                panic!(
                    "the reader neither sent nor ended; {} messages so far",
                    messages.len()
                )
            }
        }
    }
}

/// Receives the first message, which must be `Opened`, and returns its
/// address.
fn opened(handle: &LiveHandle) -> SocketAddr {
    match handle.receiver().recv_timeout(WATCHDOG) {
        Ok(LiveMessage::Opened {
            local_addr: Some(address),
        }) => address,
        other => panic!("expected Opened with an address, got {other:?}"),
    }
}

/// Collects per-channel values from messages, in arrival order.
fn values(messages: &[LiveMessage], channels: usize) -> Vec<Vec<f64>> {
    let mut out = vec![Vec::new(); channels];
    for message in messages {
        if let LiveMessage::Samples { channels, .. } = message {
            for group in channels {
                out[group.channel].extend_from_slice(&group.values);
            }
        }
    }
    out
}
