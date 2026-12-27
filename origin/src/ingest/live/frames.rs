//! # Frames of a Read
//!
//! The lines or binary frames that one read completed, each with its time.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/frames.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `Frames` | struct | collects the frames of a read, stamps them and gives them in order |
//! | `Smoothing` | struct | the smoothed times of a host-timed source, and how much its arrivals jitter against them |
//!
//! ## Design
//!
//! With host time the frames of one read are given times by an [`ArrivalSpread`]
//! ending at that read's arrival, and a [`HostTimeline`] smooths them unless the
//! settings say otherwise. With device time they carry their own: the arrival is
//! only what the decoder may need beside it.
//!
//! The buffers are kept from one read to the next, so a read allocates nothing.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Framer`], [`ArrivalSpread`], [`HostTimeline`], [`ClockDiagnostics`] |
//! | Used by | `reader.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::LiveConfig;
use crate::ingest::clock::{ArrivalSpread, ClockDiagnostics, HostTimeline};
use crate::ingest::device::HostTime;
use crate::ingest::framer::Framer;
use crate::ingest::line_decoder::TimeSource;
use crate::Timestamp;

/// The frames of one read, and what gives them their times.
pub(super) struct Frames {
    /// The frames, end to end.
    bytes: Vec<u8>,
    /// Where each of them ends in `bytes`.
    ends: Vec<usize>,
    /// The time of each of them.
    times: Vec<Timestamp>,
    /// Spreads the frames of one read over the interval learned from the
    /// reads: set for host time only.
    pub(super) spread: Option<ArrivalSpread>,
    /// Smooths the spread times to the lower envelope of the arrivals: set for
    /// host time that is smoothed.
    pub(super) smoothing: Option<Smoothing>,
}

/// The smoothed times of a host-timed source.
#[derive(Default)]
pub(super) struct Smoothing {
    /// Gives the times.
    pub(super) timeline: HostTimeline,
    /// Measures how much the arrivals jitter against them.
    pub(super) jitter: ClockDiagnostics,
}

impl Frames {
    /// Returns the frames of a source with the settings `config`, none yet.
    pub(super) fn new(config: &LiveConfig) -> Self {
        let host = config.decoder.time == TimeSource::Host;
        let smoothed = host && config.host_time == HostTime::Smoothed;
        Self {
            bytes: Vec::new(),
            ends: Vec::new(),
            times: Vec::new(),
            spread: host.then(ArrivalSpread::default),
            smoothing: smoothed.then(|| Smoothing {
                timeline: HostTimeline::default(),
                jitter: ClockDiagnostics::jitter_only(),
            }),
        }
    }

    /// Pushes `bytes` through `framer` and keeps the frames it completes.
    pub(super) fn collect(&mut self, framer: &mut Framer, bytes: &[u8]) {
        framer.push(bytes, |frame| {
            self.bytes.extend_from_slice(frame);
            self.ends.push(self.bytes.len());
        });
    }

    /// Gives the frames of a read that arrived at `arrival` their times: each
    /// its own from the spread (host time), or all the arrival (device time,
    /// which the decoder takes from the frame).
    pub(super) fn stamp(&mut self, arrival: Timestamp) {
        self.times.clear();
        let Some(spread) = &mut self.spread else {
            self.times.resize(self.ends.len(), arrival);
            return;
        };
        spread.times(arrival, self.ends.len(), &mut self.times);
        if let Some(Smoothing { timeline, jitter }) = &mut self.smoothing {
            for time in &mut self.times {
                let arrival = *time;
                *time = timeline.smooth(arrival, spread);
                jitter.note(arrival.as_nanos(), time.as_nanos());
            }
        }
    }

    /// Returns the stamped frames with their times, in order.
    pub(super) fn iter(&self) -> impl Iterator<Item = (&[u8], Timestamp)> {
        let mut start = 0;
        self.ends.iter().zip(&self.times).map(move |(&end, &time)| {
            let frame = &self.bytes[start..end];
            start = end;
            (frame, time)
        })
    }

    /// Forgets the frames, before the next read.
    pub(super) fn clear(&mut self) {
        self.bytes.clear();
        self.ends.clear();
    }
}
