//! # Reader Thread
//!
//! Reads a source round by round: bytes into frames, frames into samples,
//! samples to the consumer and to a recorder.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/reader.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `read_source` | fn | what a reader thread runs: opens the source, reads until stopped, ended or failed, and reports |
//! | `Reader` | struct | the state between two rounds; each of its jobs has a type of its own beside it |
//!
//! ## Design
//!
//! A round takes the requests, reads once (for a limited time), decodes what the
//! read completed and ends with a flush: the layout if it is new, the samples
//! that are in order, a silence if there is one, first to the recorder and then
//! to the consumer.
//!
//! A sample whose time is before the channel's previous one (possible only with a
//! device time column) is dropped and counted in [`LiveStats::out_of_order`], so
//! every channel's times in the messages ascend.
//!
//! A UDP source locks to the IP address of the first datagram that is valid text
//! and decodes a line (not the port, so a device that restarts its socket keeps
//! its place); later datagrams from another IP address are counted in
//! [`LiveStats::foreign_datagrams`] and dropped before the framer. Each
//! connection starts unlocked.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Framer`], [`FrameDecoder`], [`HostClock`], [`ByteSource`]; `frames.rs`, `quiet.rs`, `outbox.rs`, `tap.rs`, `sends.rs` |
//! | Used by | [`super::LiveSource::spawn`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::frames::Frames;
use super::outbox::Outbox;
use super::quiet::QuietWatch;
use super::sends::Sends;
use super::tap::TapFeed;
use super::{
    Control, Layout, LiveConfig, LiveEnd, LiveMessage, LiveReport, LiveStats, RawFeed, RawLine,
    Transport,
};
use crate::ingest::clock::HostClock;
use crate::ingest::decoded::{Decoded, LineStats};
use crate::ingest::decoder::FrameDecoder;
use crate::ingest::device::ValidDevice;
use crate::ingest::framer::{FrameMode, Framer};
use crate::ingest::recorder::RecordMessage;
use crate::ingest::serial::SerialSource;
use crate::ingest::simulator::Simulator;
use crate::ingest::source::{ByteSource, Read};
use crate::ingest::tcp::TcpSource;
use crate::ingest::udp::{UdpSource, DATAGRAM_BUFFER};
use crate::{ChannelDescription, Timestamp};
use std::io;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender};
use std::time::Instant;

/// Runs on the reader thread: opens the source, reads until stopped, ended or
/// failed, and reports.
pub(super) fn read_source(
    config: &LiveConfig,
    sender: SyncSender<LiveMessage>,
    controls: Receiver<Control>,
    stop: &AtomicBool,
) -> LiveReport {
    let framer = Framer::new(&config.framer).map_err(|error| format!("framing: {error}"));
    let opened = framer.and_then(|framer| Ok((framer, open(&config.transport, stop)?)));
    match opened {
        Ok((framer, Some((source, local_addr)))) => {
            let _ = sender.try_send(LiveMessage::Opened { local_addr });
            Reader::new(source, framer, config, sender, controls).read_to_end(stop)
        }
        Ok((_, None)) => LiveReport {
            end: LiveEnd::Stopped,
            stats: Some(LiveStats::default()),
        },
        Err(message) => LiveReport {
            end: LiveEnd::Failed(message),
            stats: Some(LiveStats::default()),
        },
    }
}

/// An open source, and the address it listens on if it does.
type Opened = (Box<dyn ByteSource>, Option<SocketAddr>);

/// Opens `transport`, or says why it cannot be opened. Returns `None` when
/// `stop` was set while a device was asked to answer.
fn open(transport: &Transport, stop: &AtomicBool) -> Result<Option<Opened>, String> {
    Ok(Some(match transport {
        Transport::Simulator(simulator) => (Box::new(Simulator::new(*simulator)?), None),
        Transport::Udp(udp) => {
            let source = UdpSource::bind(udp)
                .map_err(|error| format!("cannot listen on {}: {error}", udp.bind))?;
            let local_addr = source.local_addr().ok();
            (Box::new(source), local_addr)
        }
        Transport::Tcp(tcp) => match TcpSource::connect(tcp, stop) {
            Ok(Some(source)) => (Box::new(source), None),
            Ok(None) => return Ok(None),
            Err(error) => return Err(error.to_string()),
        },
        Transport::Serial(serial) => {
            let source = SerialSource::open(serial).map_err(|error| error.to_string())?;
            (Box::new(source), None)
        }
    }))
}

/// Returns how many frames the decoder refused: bad lines, and the binary
/// frames of the wrong length or with a wrong checksum.
fn refusals(stats: LineStats) -> u64 {
    stats.bad_lines + stats.bad_checksums + stats.short_frames
}

/// The reader thread's state.
pub(super) struct Reader {
    /// Where the bytes come from.
    source: Box<dyn ByteSource>,
    /// Requests from the handle.
    controls: Receiver<Control>,
    /// Stamps each read.
    clock: HostClock,
    /// Cuts the bytes into frames.
    pub(super) framer: Framer,
    /// The framer's delimiter, added to a datagram that lacks it; `None` for
    /// another framing mode.
    delimiter: Option<Vec<u8>>,
    /// The frames the current read completed, with their times.
    pub(super) frames: Frames,
    /// Reads the frames.
    decoder: FrameDecoder,
    /// What the device file says each channel is, when it names them.
    descriptions: Option<Vec<ChannelDescription>>,
    /// Samples decoded by the current read, not yet checked or handed on.
    pub(super) decoded: Vec<Decoded>,
    /// Whether the decoder has learned the channels, and the layout went out.
    layout_sent: bool,
    /// The time of the last sample of each channel, for the order check.
    pub(super) last_times: Vec<Option<Timestamp>>,
    /// Samples left out for being out of order.
    out_of_order: u64,
    /// The address of the first sender whose datagram decoded a sample; later
    /// datagrams from another IP address are left out.
    pub(super) locked: Option<SocketAddr>,
    /// Datagrams left out for coming from another IP address.
    foreign_datagrams: u64,
    /// Notices when no sample comes.
    pub(super) quiet: QuietWatch,
    /// What goes to the consumer.
    pub(super) outbox: Outbox,
    /// What goes to a recorder.
    pub(super) tap: TapFeed,
    /// The terminal's feed, while it is open.
    pub(super) raw: Option<RawFeed>,
    /// What is still to be written to the source.
    sends: Sends,
}

impl Reader {
    /// Returns a reader of the open `source` that sends to `sender` and takes
    /// requests from `controls`.
    pub(super) fn new(
        source: Box<dyn ByteSource>,
        framer: Framer,
        config: &LiveConfig,
        sender: SyncSender<LiveMessage>,
        controls: Receiver<Control>,
    ) -> Self {
        let device = config.device.as_ref();
        let descriptions = device.and_then(ValidDevice::descriptions);
        let delimiter = match &config.framer.mode {
            FrameMode::Delimiter(delimiter) => Some(delimiter.clone()),
            FrameMode::FixedLength(_)
            | FrameMode::StartMarker { .. }
            | FrameMode::MarkerById { .. } => None,
        };
        Self {
            source,
            controls,
            clock: HostClock::new(),
            framer,
            delimiter,
            frames: Frames::new(config),
            decoder: FrameDecoder::new(config.decoder, device),
            descriptions: descriptions.map(<[_]>::to_vec),
            decoded: Vec::new(),
            layout_sent: false,
            last_times: Vec::new(),
            out_of_order: 0,
            locked: None,
            foreign_datagrams: 0,
            quiet: QuietWatch::new(),
            outbox: Outbox::new(sender),
            tap: TapFeed::new(config.hold_for_tap),
            raw: None,
            sends: Sends::default(),
        }
    }

    /// Returns the counters.
    pub(super) fn stats(&self) -> LiveStats {
        let smoothing = self.frames.smoothing.as_ref();
        LiveStats {
            framer: self.framer.stats(),
            decoder: self.decoder.stats(),
            dropped_messages: self.outbox.dropped_messages,
            dropped_samples: self.outbox.dropped_samples,
            out_of_order: self.out_of_order,
            foreign_datagrams: self.foreign_datagrams,
            sender: self.locked,
            record_lost: self.tap.lost(),
            smoothing_clamps: smoothing.map_or(0, |smoothing| smoothing.timeline.clamps()),
            clock: smoothing.map_or_else(
                || self.decoder.clock_report(),
                |smoothing| smoothing.jitter.report(),
            ),
        }
    }

    /// Reads until `stop` is set, the source ends or it fails, then sends or
    /// drops what is pending and reports.
    pub(super) fn read_to_end(mut self, stop: &AtomicBool) -> LiveReport {
        let end = self.run(stop);
        self.finish();
        LiveReport {
            end,
            stats: Some(self.stats()),
        }
    }

    /// Reads until `stop` is set, the source ends or it fails.
    pub(super) fn run(&mut self, stop: &AtomicBool) -> LiveEnd {
        let mut buffer = vec![0_u8; DATAGRAM_BUFFER];
        loop {
            self.take_controls();
            if stop.load(Ordering::Relaxed) {
                return LiveEnd::Stopped;
            }
            let read = match self.source.read(&mut buffer) {
                Ok(read) => read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return LiveEnd::Failed(format!("read failed: {error}")),
            };
            let arrival = self.clock.stamp(Instant::now());
            self.quiet.begin_round(arrival);
            match read {
                Read::Timeout => {}
                Read::End => return LiveEnd::Finished,
                Read::Bytes(count) => self.feed(&buffer[..count.min(buffer.len())], arrival),
                Read::Datagram { count, from } => {
                    let datagram = &buffer[..count.min(buffer.len())];
                    self.take_datagram(datagram, from, arrival);
                }
            }
            self.flush();
        }
    }

    /// Handles the requests the handle has sent, then goes on with the sends.
    pub(super) fn take_controls(&mut self) {
        while let Ok(control) = self.controls.try_recv() {
            match control {
                Control::Record(tap) => {
                    self.tap.attach(tap);
                    self.give_tap_the_layout();
                    self.feed_tap();
                }
                Control::Release => self.tap.release(),
                Control::StopRecording => {
                    self.quiet.say_again();
                    self.say_quiet();
                    self.tap.want_counters();
                    self.feed_tap();
                    self.tap.detach();
                }
                Control::Raw(feed) => self.raw = feed,
                Control::Send(bytes) => self.sends.push(bytes),
            }
        }
        for ended in self.sends.write(self.source.as_mut()) {
            self.outbox.push(ended);
        }
    }

    /// Reads `bytes` of a stream, which arrived at `arrival`.
    pub(super) fn feed(&mut self, bytes: &[u8], arrival: Timestamp) {
        self.frames.collect(&mut self.framer, bytes);
        self.decode_frames(arrival);
    }

    /// Reads a datagram from `from`. The source locks to the address of the
    /// first sender whose datagram gives a sample and, for lines, is valid
    /// text (a header, a held line or a refused one gives none); a datagram from
    /// another IP address after that is counted and dropped before the framer.
    pub(super) fn take_datagram(&mut self, datagram: &[u8], from: SocketAddr, arrival: Timestamp) {
        if self.locked.is_some_and(|locked| locked.ip() != from.ip()) {
            self.foreign_datagrams += 1;
            return;
        }
        let before = self.decoder.stats().samples;
        self.feed_datagram(datagram, arrival);
        if self.locked.is_none()
            && self.decoder.stats().samples > before
            && (self.delimiter.is_none() || std::str::from_utf8(datagram).is_ok())
        {
            self.locked = Some(from);
        }
    }

    /// Reads a datagram as a whole number of lines or binary frames: a line
    /// end is added when it lacks one, and a frame cut short is dropped, since
    /// its rest is not in the next datagram. An empty datagram carries nothing.
    fn feed_datagram(&mut self, datagram: &[u8], arrival: Timestamp) {
        if datagram.is_empty() {
            return;
        }
        self.frames.collect(&mut self.framer, datagram);
        match &self.delimiter {
            Some(delimiter) if !datagram.ends_with(delimiter) => {
                self.frames.collect(&mut self.framer, delimiter);
            }
            Some(_) => {}
            None => self.framer.drop_unfinished(),
        }
        self.decode_frames(arrival);
    }

    /// Decodes the frames collected, which arrived at `arrival`, and gives
    /// them to the terminal if it is open.
    fn decode_frames(&mut self, arrival: Timestamp) {
        self.frames.stamp(arrival);
        for (frame, time) in self.frames.iter() {
            let before = self.raw.is_some().then(|| refusals(self.decoder.stats()));
            self.decoder.decode(frame, time, &mut self.decoded);
            if let Some(before) = before {
                let line = RawLine {
                    time,
                    bytes: frame.to_vec(),
                    refused: refusals(self.decoder.stats()) > before,
                };
                if self.raw.as_ref().is_some_and(|raw| !raw.offer(line)) {
                    // The terminal is gone.
                    self.raw = None;
                }
            }
        }
        self.frames.clear();
    }

    /// Ends a round: hands what was decoded, and what came before it, to the
    /// recorder and to the consumer.
    pub(super) fn flush(&mut self) {
        self.tell_layout();
        self.check_order();
        self.say_quiet();
        self.feed_tap();
        self.outbox.send(&self.stats());
    }

    /// The last round, when the thread ends: whatever the queue still has no
    /// room for is dropped and counted.
    fn finish(&mut self) {
        for ended in self.sends.give_up() {
            self.outbox.push(ended);
        }
        // How long nothing came is said to the end.
        self.quiet.begin_round(self.clock.stamp(Instant::now()));
        self.quiet.say_again();
        self.flush();
        self.tap.want_counters();
        self.feed_tap();
        self.outbox.close();
    }

    /// Tells the channels when the decoder has learned them, and what it found
    /// out about them since: their names from a late header, or a header that
    /// is not the device's.
    fn tell_layout(&mut self) {
        if !self.layout_sent {
            if let Some(layout) = self.layout() {
                self.last_times = vec![None; layout.channels.names.len()];
                self.layout_sent = true;
                self.outbox.push(LiveMessage::Layout(layout));
            }
        }
        self.give_tap_the_layout();
        if let Some(channels) = self.decoder.take_relabel() {
            self.tap.push(|| RecordMessage::Relabel(channels.clone()));
            self.outbox.push(LiveMessage::Relabel(channels));
        }
        if let Some(header) = self.decoder.take_mismatch() {
            self.outbox.push(LiveMessage::HeaderMismatch { header });
        }
    }

    /// Returns the channels as the decoder knows them now, once it does.
    fn layout(&self) -> Option<Layout> {
        let channels = self.decoder.channels()?.clone();
        let descriptions = self.descriptions.clone();
        Some(Layout {
            descriptions: descriptions.filter(|described| described.len() == channels.names.len()),
            channels,
        })
    }

    /// Gives a recorder that has none the layout, once there is one.
    fn give_tap_the_layout(&mut self) {
        if self.tap.wants_layout() {
            if let Some(layout) = self.layout() {
                self.tap.push_layout(layout);
            }
        }
    }

    /// Hands on the samples decoded, but those with a time before their
    /// channel's previous one, which are left out and counted.
    fn check_order(&mut self) {
        for sample in self.decoded.drain(..) {
            let Some(last) = self.last_times.get_mut(sample.channel) else {
                continue;
            };
            if last.is_some_and(|previous| sample.time < previous) {
                self.out_of_order += 1;
                continue;
            }
            *last = Some(sample.time);
            self.quiet.heard(sample.time);
            self.tap.push_sample(&sample);
            self.outbox.push_sample(&sample);
        }
    }

    /// Says to the recorder and to the consumer that no sample comes, when it
    /// is time to.
    fn say_quiet(&mut self) {
        if let Some(until) = self.quiet.due() {
            self.tap.push_quiet(until);
            self.outbox.push_quiet(until);
        }
    }

    /// Hands the recorder what it is owed, and the counters when it is time to.
    fn feed_tap(&mut self) {
        self.tap.send();
        if self.tap.counters_due() {
            self.tap.send_counters(&self.stats());
        }
    }
}
