//! # Messages of a Live Source
//!
//! What a reader thread says: to the consumer while it runs, and once when it
//! ends.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/message.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`LiveMessage`] | enum | what crosses the queue: the source is open, its [`Layout`], a relabel, samples with the counters, silence, the result of a send |
//! | [`Layout`], [`ChannelSamples`], [`LiveStats`] | struct | the channels; the samples of one; the counters, cumulative |
//! | [`LiveReport`], [`LiveEnd`] | struct, enum | how the thread ended, with the final counters |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ChannelNames`], [`ChannelDescription`]; the counters of the framer, the decoder and the clock |
//! | Used by | [`super`]; [`crate::ingest::recorder`]; the app |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::ingest::clock::ClockReport;
use crate::ingest::framer::FramerStats;
use crate::ingest::line_decoder::{ChannelNames, LineStats};
use crate::{ChannelDescription, Timestamp};
use std::net::SocketAddr;

/// Samples of one channel, in ascending time.
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelSamples {
    /// The channel's index among the names of [`LiveMessage::Layout`].
    pub channel: usize,
    /// The times, ascending.
    pub times: Vec<Timestamp>,
    /// The values, one for each time.
    pub values: Vec<f64>,
}

/// The channels of a source, as its decoder learned them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    /// The names, labels and units, in the order of the channels.
    pub channels: ChannelNames,
    /// What each channel is (number, on/off or state, with limits), in the
    /// same order, when a device file said; `None` for channels with no
    /// description, which are numbers.
    pub descriptions: Option<Vec<ChannelDescription>>,
}

/// The counters of a live source, cumulative since it started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LiveStats {
    /// What the framer has done.
    pub framer: FramerStats,
    /// What the decoder has seen; `decoder.samples` counts every sample
    /// decoded, delivered or not.
    pub decoder: LineStats,
    /// Batches dropped: the oldest pending batch when more than
    /// [`MAX_PENDING_SAMPLES`](super::MAX_PENDING_SAMPLES) were held, a batch
    /// the consumer was gone for, and what was still pending at the end.
    pub dropped_messages: u64,
    /// Samples in those batches.
    pub dropped_samples: u64,
    /// Samples left out because their time was before the channel's previous
    /// one.
    pub out_of_order: u64,
    /// Datagrams left out for coming from another IP address than the first
    /// sender's.
    pub foreign_datagrams: u64,
    /// The address of the first sender whose datagram decoded a line, once
    /// there is one; a UDP source accepts that IP address only.
    pub sender: Option<SocketAddr>,
    /// Samples the recording could not take for want of room in its tap
    /// (the disk is slower than the device); each was decoded, and was
    /// delivered or dropped on the way to the interface as usual.
    pub record_lost: u64,
    /// Lines of a smoothed host-time source whose time was raised by the
    /// [`MAX_LAG`](crate::ingest::MAX_LAG) clamp: a time that trailed its
    /// arrival by the most it may, which says the interval was wrong.
    pub smoothing_clamps: u64,
    /// How far the device clock drifts from the arrivals, and how much the
    /// arrivals jitter (see [`ClockDiagnostics`](crate::ingest::ClockDiagnostics)).
    pub clock: ClockReport,
}

/// What crosses the queue to the consumer.
#[derive(Clone, Debug, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "Samples carries the counters by value: it is most of the messages, and a box would allocate for each"
)]
pub enum LiveMessage {
    /// The source is open; always the first message.
    Opened {
        /// The address a socket is bound to (the port the system picked when
        /// `0` was asked for); `None` for the simulator.
        local_addr: Option<SocketAddr>,
    },
    /// The decoder learned the channel names; sent once, before any samples.
    Layout(Layout),
    /// A header line named channels that were first named from data
    /// (`ch1`, ...). Sent at most once, after the layout; the channels keep
    /// their places, only their labels and units change.
    Relabel(ChannelNames),
    /// A header line differed from the channels the device fixed: sent at most
    /// once per connection. The channels keep the device's names.
    HeaderMismatch {
        /// The first such header, as text.
        header: String,
    },
    /// No sample had come by this time, in the time of the samples, since the
    /// last one.
    Quiet(Timestamp),
    /// A [`Control::Send`](super::Control::Send) has ended.
    Sent {
        /// The bytes it was to write.
        bytes: usize,
        /// Why not all of them went out, and how many did, if so.
        error: Option<String>,
    },
    /// Samples read, with the counters so far.
    Samples {
        /// The samples, per channel, none empty.
        channels: Vec<ChannelSamples>,
        /// The counters, including any drops before this message.
        stats: LiveStats,
    },
}

/// How a reader thread ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveEnd {
    /// [`LiveHandle::stop`](super::LiveHandle::stop) was called.
    Stopped,
    /// The source could not be opened or failed while reading; the message
    /// says why.
    Failed(String),
    /// The source reported its end.
    Finished,
}

/// What a reader thread returns: how it ended and the final counters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveReport {
    /// How the thread ended.
    pub end: LiveEnd,
    /// The final counters, which a full queue cannot lose; `None` when the
    /// thread panicked or could not be started, so no counters exist.
    pub stats: Option<LiveStats>,
}
