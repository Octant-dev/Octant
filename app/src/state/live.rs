//! # Live events
//!
//! The third door into the state: a live source's data as plain values.
//! [`LiveEvent`]s are built by [`crate::live`] from the core's messages (the
//! state knows nothing of threads or sockets) and handed to
//! [`AppState::receive_live`](super::AppState::receive_live). Live data does
//! not travel as an intent: a batch of samples is not something a region asks
//! for.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/live.rs` | State | Arturo de los Rios | 2026-11-21 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`LiveEvent`] | enum | a connection starting, its layout (names and units), a late header that names channels learned from data, its samples, its health, its end, or a refusal to start |
//! | `LiveEvent::Run` | variant | a recording began: its `RunInfo`, boxed (sent apart so the device text is not sent again with each recording update) |
//! | `LiveEvent::EventMarked` | variant | the recorder took a mark: the event is added to the source's run as recorded |
//! | [`LiveId`] | struct | names one connection |
//! | [`LiveKind`] | enum | the kind of transport, for the words of a failure |
//! | [`Pending`] | struct | a connection that has started and has no source yet: its id, reserved name, description and whether its layout is known |
//! | [`LiveInfo`] | struct | what a live [`Source`](super::Source) knows of its connection: whether it is connected, the latest counters, the link's health |
//! | [`LinkState`], [`LinkHealth`] | enum, struct | how the link is doing (connecting, receiving, stale, ended, failed) and its estimated rate; the app measures them and hands them over as [`LiveEvent::Link`] |
//! | [`Follow`], [`FOLLOW_LENGTHS`], [`MIN_FOLLOW_LENGTH`] | enum, const | whether the shared window follows the newest data (off, the newest length, or all of it), the lengths offered (10 s, 1 min, 10 min) and the shortest a zoom keeps (100 ms) |
//! | [`LiveReply`] | enum | what the reducer asks of the runtime: carry on, or stop this connection |
//! | [`LIVE_MEMORY_BUDGET`], [`DEFAULT_LIVE_MIB`], [`MIN_LIVE_MIB`], [`FIXED_CEILING_MIB`], [`MIN_LIVE_WINDOW`] | const | the default budget shared by every live channel (1 GiB, in bytes and in MiB), the least and the most it may be chosen where the machine's memory is not known, and the floor of 4 096 samples a channel |
//! | [`BYTES_PER_LIVE_SAMPLE`], [`BYTES_PER_LIVE_BOOLEAN`], [`BYTES_PER_LIVE_STATE`], [`bytes_per_live_sample`] | const, fn | what a sample costs at most: 21 bytes for a number, 38 for an on/off value, 41 for a state |
//! | [`live_window_of_cost`], [`live_window`] | fn | the samples each channel keeps under a given budget: the budget over what one sample of every channel costs, less two chunks; the second for a count of number channels |
//!
//! ## Design
//!
//! A connection's life: `Started` reserves its name; `Layout` says its
//! channels; the first `Samples` creates the source (it needs a time), through
//! the same path as a file; later `Samples` are appended in place, with no
//! channel, source or numeric view cloned; `Health` keeps the counters;
//! `Ended` ends it. The source and its data stay after the end.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`octant_origin::ingest`] data types ([`ChannelSamples`], [`LiveStats`], [`LiveEnd`]) |
//! | Used by | [`AppState`](super::AppState) (`receive_live`), [`crate::live`] (builds the events), [`Source`](super::Source) (holds [`LiveInfo`]) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use octant_origin::column::CHUNK;
use octant_origin::ingest::{ChannelNames, ChannelSamples, Layout, LiveEnd, LiveStats};
use octant_origin::ChannelKind;
use std::time::Duration;

/// The memory all live sources share, connected or not, when the user has
/// chosen none: 1 GiB of samples. The samples each channel keeps are what the
/// budget leaves for it, so a few channels keep a long history and many
/// channels a short one, and the memory the channels have allocated (a
/// window, and two chunks each) stays within the budget wherever the floor
/// does not apply. The user's own is `live_window`'s argument.
pub(crate) const LIVE_MEMORY_BUDGET: usize = 1 << 30;

/// [`LIVE_MEMORY_BUDGET`] in MiB.
pub(crate) const DEFAULT_LIVE_MIB: u64 = (LIVE_MEMORY_BUDGET >> 20) as u64;
/// The least the live budget may be, in MiB.
pub(crate) const MIN_LIVE_MIB: u64 = 256;
/// The most the live budget may be, in MiB, where the machine's memory is not
/// known: 4 GiB.
pub(crate) const FIXED_CEILING_MIB: u64 = 4096;

/// What one sample of a live number channel costs, in bytes: 8 for its time, 8 for
/// its value and its share of the min/max index, the sums index and the block
/// start times (about 4.25), measured from the lengths of a channel of a
/// million samples (`Channel::used_bytes`) and rounded up. There is no eighth
/// of slack on top any more: what a channel holds beyond its window is two
/// chunks, which [`live_window`] takes off.
pub(crate) const BYTES_PER_LIVE_SAMPLE: usize = 21;

/// The fewest samples a live channel keeps, whatever the number of channels.
pub(crate) const MIN_LIVE_WINDOW: usize = 4_096;

/// What one sample of a live on/off channel costs at most, in bytes: 8 for
/// its time, 1 for its value, 8 for the number the plots read, about 4.25 of
/// indexes, and, when it changes at every sample, 16 for the change and about
/// 1 for its mark in the index of the states.
pub(crate) const BYTES_PER_LIVE_BOOLEAN: usize = 38;

/// What one sample of a live state channel costs at most, in bytes: as an
/// on/off one ([`BYTES_PER_LIVE_BOOLEAN`]), with 4 for its value.
pub(crate) const BYTES_PER_LIVE_STATE: usize = 41;

/// Returns what one sample of a live channel of `kind` costs at most, in
/// bytes. The most is taken, not what the channel's data costs now, so the
/// budget holds however often a state changes, and no history is let go of
/// because a channel was drawn or began to change.
pub(crate) fn bytes_per_live_sample(kind: &ChannelKind) -> usize {
    match kind {
        ChannelKind::Number => BYTES_PER_LIVE_SAMPLE,
        ChannelKind::Boolean => BYTES_PER_LIVE_BOOLEAN,
        ChannelKind::State(_) => BYTES_PER_LIVE_STATE,
    }
}

/// Returns how many samples each channel keeps when `channels` live number
/// channels share `budget` bytes ([`live_window_of_cost`]).
pub(crate) fn live_window(channels: usize, budget: usize) -> usize {
    live_window_of_cost(channels * BYTES_PER_LIVE_SAMPLE, budget)
}

/// Returns how many samples each live channel keeps when one sample of every
/// one of them costs `cost` bytes in all ([`bytes_per_live_sample`]) and they
/// share `budget` bytes: the budget over that cost less two chunks, which the
/// open chunk and the first chunk's dropped part have allocated beyond the
/// window, but at least [`MIN_LIVE_WINDOW`].
pub(crate) fn live_window_of_cost(cost: usize, budget: usize) -> usize {
    (budget / cost.max(BYTES_PER_LIVE_SAMPLE))
        .saturating_sub(2 * CHUNK)
        .max(MIN_LIVE_WINDOW)
}

/// The most channels one live source holds; a layout with more is refused.
pub(crate) const MAX_LIVE_CHANNELS: usize = 256;

/// The shortest length following keeps after a zoom: 100 ms.
pub(crate) const MIN_FOLLOW_LENGTH: Duration = Duration::from_millis(100);

/// The window lengths the Live selector offers: 10 s, 1 min and 10 min.
pub(crate) const FOLLOW_LENGTHS: [Duration; 3] = [
    Duration::from_secs(10),
    Duration::from_secs(60),
    Duration::from_secs(600),
];

/// Whether the shared time window follows the newest live data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Follow {
    /// The window stays where the user left it.
    Off,
    /// While a live source is open and the user has not moved the window,
    /// it shows the newest data of this length.
    On(Duration),
    /// The window is the whole extent, and grows with it.
    All,
    /// A replay: the window ends at the playhead and is this long, as it ends
    /// at the newest sample live. Live follow is off while it is.
    Playhead(Duration),
}

impl Default for Follow {
    /// Following the newest 10 s: a live source shows its newest data without
    /// the user having to move the window. It needs a live source, so a
    /// session with files only is not touched by it.
    fn default() -> Self {
        Self::On(FOLLOW_LENGTHS[0])
    }
}

/// How a live link is doing, as the user is told.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum LinkState {
    /// Open, and no sample has arrived yet.
    #[default]
    Connecting,
    /// Samples are arriving.
    Receiving,
    /// Open, and the samples stopped arriving.
    Stale,
    /// Closed on purpose, or the source ended.
    Ended,
    /// Closed by a failure; says why.
    Failed(String),
}

impl LinkState {
    /// Returns the word that names the state.
    pub(crate) fn word(&self) -> &'static str {
        match self {
            Self::Connecting => "Connecting",
            Self::Receiving => "Receiving",
            Self::Stale => "Stale",
            Self::Ended => "Ended",
            Self::Failed(_) => "Failed",
        }
    }

    /// Returns how bad the state is, for picking the worst of several: a
    /// failure above a stale link above a connecting one above an ended one
    /// above one that is receiving.
    pub(crate) fn severity(&self) -> u8 {
        match self {
            Self::Receiving => 0,
            Self::Ended => 1,
            Self::Connecting => 2,
            Self::Stale => 3,
            Self::Failed(_) => 4,
        }
    }
}

/// A link's state and its estimated rate.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LinkHealth {
    /// How the link is doing.
    pub(crate) state: LinkState,
    /// The estimated samples a second in each channel, averaged over the last
    /// second; never negative, and zero when nothing arrived.
    pub(crate) rate: f64,
}

/// Names one live connection. Its own type, so it is never taken for a load.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct LiveId(pub(crate) u64);

/// The kind of transport, for the words a failure is told in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LiveKind {
    /// The built-in simulated device.
    Simulator,
    /// A UDP port.
    Udp,
    /// A connection to a device's TCP port.
    Tcp,
    /// A serial port.
    Serial,
}

impl LiveKind {
    /// Returns whether bytes can be sent to the device.
    pub(crate) fn takes_bytes(self) -> bool {
        matches!(self, Self::Tcp | Self::Serial)
    }

    /// Returns the sentence that says `description` could not start, for
    /// the reason `reason`.
    pub(crate) fn could_not_start(self, description: &str, reason: &str) -> String {
        let verb = match self {
            Self::Simulator => "start",
            Self::Udp => "listen on",
            Self::Tcp => "connect to",
            Self::Serial => "open",
        };
        format!(
            "Could not {verb} {description}: {}.",
            reason.trim_end_matches('.')
        )
    }
}

/// One thing that happens on a live connection.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum LiveEvent {
    /// A connection was started; the name is reserved from now on.
    Started {
        /// The connection.
        id: LiveId,
        /// The name asked for, such as `sim` or `udp_5000`; the source gets
        /// the first free name starting with it.
        name: String,
        /// The kind of transport.
        kind: LiveKind,
        /// The transport in words, such as `UDP port 5000`.
        description: String,
    },
    /// The connection reads a device file: sent right after `Started`.
    Device {
        /// The connection.
        id: LiveId,
        /// The device's name.
        name: String,
        /// The device file's name.
        file: String,
    },
    /// A header line differed from the channels the device file fixed; sent
    /// at most once for a connection.
    HeaderMismatch {
        /// The connection.
        id: LiveId,
        /// The device's name.
        device: String,
    },
    /// The decoder learned the channels.
    Layout {
        /// The connection.
        id: LiveId,
        /// The channels: their names, labels and units, and what each is when
        /// a device file said.
        layout: Layout,
    },
    /// A header named channels that were first named from data: new names
    /// and units for the same channels.
    Relabel {
        /// The connection.
        id: LiveId,
        /// What the header calls the channels, in the same order.
        channels: ChannelNames,
    },
    /// The result of a send to the transport.
    Sent {
        /// The connection.
        id: LiveId,
        /// The bytes written.
        bytes: usize,
        /// What went wrong, if something did.
        error: Option<String>,
    },
    /// Samples arrived, per channel.
    Samples {
        /// The connection.
        id: LiveId,
        /// The samples of each channel, ascending in time.
        batches: Vec<ChannelSamples>,
    },
    /// No sample had come by a time since the last one.
    Quiet {
        /// The connection.
        id: LiveId,
        /// That time, in the time of the samples.
        until: octant_origin::Timestamp,
    },
    /// The app measured the link: its state and its rate.
    Link {
        /// The connection.
        id: LiveId,
        /// What it measured.
        health: LinkHealth,
    },
    /// The counters changed.
    Health {
        /// The connection.
        id: LiveId,
        /// The counters, cumulative.
        stats: LiveStats,
    },
    /// The connection ended; its data stays.
    Ended {
        /// The connection.
        id: LiveId,
        /// How it ended.
        end: LiveEnd,
    },
    /// The recorder took a mark on the source whose latest connection is
    /// `id`: an event of its run, now recorded.
    EventMarked {
        /// The connection.
        id: LiveId,
        /// The event.
        event: octant_origin::run::Event,
    },
    /// A recording began on the source whose latest connection is `id`: the
    /// source is the run `info` describes.
    Run {
        /// The source's latest connection.
        id: LiveId,
        /// What the recording's `Run` frame holds.
        info: Box<octant_origin::run::RunInfo>,
    },
    /// What the app knows of the recording of the source whose latest
    /// connection is `id`; `None` once it has ended.
    Recording {
        /// The source's latest connection.
        id: LiveId,
        /// The recording now, if there is one.
        info: Option<RecordingInfo>,
    },
    /// A connection could not be started at all, so nothing was reserved.
    Refused {
        /// The kind of transport.
        kind: LiveKind,
        /// The transport in words.
        description: String,
        /// Why not.
        reason: String,
    },
}

/// What the reducer asks of the runtime after an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LiveReply {
    /// Nothing: carry on.
    Continue,
    /// Stop this connection: the state refused it (too many channels).
    Stop,
}

/// A connection that has started and has no source yet: nothing has arrived
/// on it. Read-only; the data is the state's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Pending<'a> {
    /// The connection.
    pub(crate) id: LiveId,
    /// The name reserved for its source, such as `udp_5000`.
    pub(crate) name: &'a str,
    /// The transport in words, such as `UDP port 5000`.
    pub(crate) description: &'a str,
    /// Whether the decoder has learned the channel names.
    pub(crate) layout_known: bool,
}

/// What a live source knows of its recording while it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RecordingInfo {
    /// The file.
    pub(crate) path: std::path::PathBuf,
    /// Bytes written so far.
    pub(crate) bytes: u64,
    /// How long it has run.
    pub(crate) elapsed: std::time::Duration,
    /// Samples noted lost (the disk was slower than the device).
    pub(crate) lost: u64,
    /// Why it failed, once it has: the file stays readable as far as it goes.
    pub(crate) error: Option<String>,
}

/// What "Remember this device" needs of a live source: its channels now and
/// the sender a UDP source accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LiveFacts {
    /// The channels: the id's segment, the label and the unit of each.
    pub(crate) channels: Vec<(String, String, Option<String>)>,
    /// The IP address of the first sender a UDP source accepted.
    pub(crate) sender: Option<std::net::IpAddr>,
    /// The device file the source is read as: the device's name and the
    /// file's.
    pub(crate) device: Option<(String, String)>,
}

/// What a live source knows of its connection.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LiveInfo {
    /// The connection.
    pub(crate) id: LiveId,
    /// The kind of transport.
    pub(crate) kind: LiveKind,
    /// The transport in words, such as `UDP port 5000`.
    pub(crate) description: String,
    /// Whether the connection is still open.
    pub(crate) connected: bool,
    /// The counters shown: those of earlier connections of this source plus
    /// the latest from the reader of the current one.
    pub(crate) stats: LiveStats,
    /// How many connections this source has had: 1, and one more for each
    /// reconnect of the same transport.
    pub(crate) connections: u32,
    /// How the link is doing, as the app last measured it.
    pub(crate) link: LinkHealth,
    /// Samples a channel refused for being earlier than its last one, beyond
    /// those the reader already left out.
    pub(crate) refused: u64,
    /// Values a channel left out because the device file's kind for it does
    /// not allow them: not 0 or 1 for an on/off channel, not a whole number
    /// from 0 to 255 for a state.
    pub(crate) rejected: u64,
    /// What each channel is, as the connection that made the source said;
    /// empty when no device file said, which is all numbers.
    pub(crate) described: Vec<octant_origin::ChannelDescription>,
    /// Whether the oldest samples have begun to be dropped.
    pub(crate) trimmed: bool,
    /// The recording of this source, while there is one.
    pub(crate) recording: Option<RecordingInfo>,
    /// The device file this source is read as: the device's name and the
    /// file's, if it is read as one.
    pub(crate) device: Option<(String, String)>,
}

impl LiveInfo {
    /// Returns whether the device time keeps running far ahead of the arrivals
    /// (restarts by a forward jump, again and again): a time unit that is
    /// wrong.
    pub(crate) fn time_runs_ahead(&self) -> bool {
        self.stats.clock.forward_restarts >= octant_origin::ingest::FORWARD_RESTARTS_WARNING
    }

    /// Returns whether the clock needs a word: far off, or far ahead.
    pub(crate) fn clock_suspect(&self) -> bool {
        self.clock_off_ppm().is_some() || self.time_runs_ahead()
    }

    /// Returns the drift of the device clock beyond which the link is flagged,
    /// in parts per million, when the clock is that far off.
    pub(crate) fn clock_off_ppm(&self) -> Option<i64> {
        self.stats
            .clock
            .drift_ppb
            .map(|drift| drift / 1_000)
            .filter(|ppm| ppm.abs() > octant_origin::ingest::DRIFT_WARNING_PPM)
    }

    /// Returns the samples left out for being out of order, by the reader and
    /// by the channels together.
    pub(crate) fn out_of_order(&self) -> u64 {
        self.stats.out_of_order + self.refused
    }
}

/// Adds the counters of two connections of one source.
#[allow(
    clippy::large_types_passed_by_value,
    reason = "the counters are Copy and read once; a reference would only add a copy at each call"
)]
pub(crate) fn sum_stats(a: LiveStats, b: LiveStats) -> LiveStats {
    let mut sum = LiveStats {
        record_lost: a.record_lost.saturating_add(b.record_lost),
        smoothing_clamps: a.smoothing_clamps.saturating_add(b.smoothing_clamps),
        // The clock is the current connection's: each connection measures
        // its own.
        clock: b.clock,
        ..LiveStats::default()
    };
    sum.framer.bytes_in = a.framer.bytes_in.saturating_add(b.framer.bytes_in);
    sum.framer.frames_out = a.framer.frames_out.saturating_add(b.framer.frames_out);
    sum.framer.oversize = a.framer.oversize.saturating_add(b.framer.oversize);
    sum.framer.skipped = a.framer.skipped.saturating_add(b.framer.skipped);
    sum.framer.unknown_ids = a.framer.unknown_ids.saturating_add(b.framer.unknown_ids);
    sum.decoder.bad_checksums = a
        .decoder
        .bad_checksums
        .saturating_add(b.decoder.bad_checksums);
    sum.decoder.short_frames = a
        .decoder
        .short_frames
        .saturating_add(b.decoder.short_frames);
    sum.decoder.lines = a.decoder.lines.saturating_add(b.decoder.lines);
    sum.decoder.blank = a.decoder.blank.saturating_add(b.decoder.blank);
    sum.decoder.bad_lines = a.decoder.bad_lines.saturating_add(b.decoder.bad_lines);
    sum.decoder.bad_cells = a.decoder.bad_cells.saturating_add(b.decoder.bad_cells);
    sum.decoder.samples = a.decoder.samples.saturating_add(b.decoder.samples);
    sum.decoder.time_reversals = a
        .decoder
        .time_reversals
        .saturating_add(b.decoder.time_reversals);
    sum.decoder.restarts = a.decoder.restarts.saturating_add(b.decoder.restarts);
    sum.decoder.time_jumps = a.decoder.time_jumps.saturating_add(b.decoder.time_jumps);
    sum.decoder.headers = a.decoder.headers.saturating_add(b.decoder.headers);
    sum.decoder.header_mismatches = a
        .decoder
        .header_mismatches
        .saturating_add(b.decoder.header_mismatches);
    sum.dropped_messages = a.dropped_messages.saturating_add(b.dropped_messages);
    sum.dropped_samples = a.dropped_samples.saturating_add(b.dropped_samples);
    sum.out_of_order = a.out_of_order.saturating_add(b.out_of_order);
    sum.foreign_datagrams = a.foreign_datagrams.saturating_add(b.foreign_datagrams);
    // The sender is the current connection's: each connection starts unlocked.
    sum.sender = b.sender;
    sum
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// What is known of a connection whose link is in `state` and brings `rate`
    /// values a second.
    pub(crate) fn info(state: LinkState, rate: f64) -> LiveInfo {
        LiveInfo {
            id: LiveId(0),
            kind: LiveKind::Simulator,
            description: String::new(),
            connected: true,
            stats: octant_origin::ingest::LiveStats::default(),
            connections: 1,
            link: LinkHealth { state, rate },
            refused: 0,
            rejected: 0,
            described: Vec::new(),
            trimmed: false,
            recording: None,
            device: None,
        }
    }
}
