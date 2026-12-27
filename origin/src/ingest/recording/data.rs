//! # What a Recording Holds
//!
//! The facts, the channels and the marks of a recording as it is read, and
//! where and why the reading stopped.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recording/data.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Recording`] | struct | everything a reading gives |
//! | [`SourceInfo`], [`ChannelInfo`], [`RecordedChannel`], [`Loss`] | struct | the source; a channel as a layout lists it; one with its samples; samples the recorder could not take |
//! | [`Problem`], [`ProblemKind`] | struct, enum | the frame a reading stopped at, and why |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::run`], [`crate::silence::Listened`], [`ChannelDescription`] |
//! | Used by | every part of [`super`]; the app |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::run::{Event, RunInfo};
use crate::silence::Listened;
use crate::{ChannelDescription, Timestamp};

/// What a recording says of its source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceInfo {
    /// The source's name as the app showed it.
    pub name: String,
    /// The transport in words, such as `UDP port 5000`.
    pub description: String,
    /// The Octant version that wrote the file.
    pub version: String,
    /// The wall time recording started.
    pub started: Timestamp,
}

/// One channel as a layout lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelInfo {
    /// The channel-id segment (see [`crate::naming`]).
    pub segment: String,
    /// The label a person reads.
    pub label: String,
    /// The unit, if the channel has one.
    pub unit: Option<String>,
}

/// One channel of a recording: its description and every sample it holds.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordedChannel {
    /// The channel's description, with the label and unit of the last
    /// `Relabel` frame if there was one.
    pub info: ChannelInfo,
    /// The sample times, in the order written.
    pub times: Vec<Timestamp>,
    /// The values, one for each time.
    pub values: Vec<f64>,
}

/// Samples the recorder could not take, noted in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loss {
    /// The wall time the loss was noted.
    pub at: Timestamp,
    /// The samples lost since the previous note.
    pub samples: u64,
}

/// Why a reading stopped before the end of its input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProblemKind {
    /// The input ended inside a frame.
    Truncated,
    /// The checksum of a whole frame did not match its bytes.
    BadChecksum,
    /// A frame that passed its checksum but does not make sense: a payload
    /// too long, a field that runs past it, a channel that does not exist,
    /// a first frame that is not the source, and the like.
    Malformed,
}

/// The frame a reading stopped at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Problem {
    /// The offset of the frame's first byte in the file.
    pub offset: u64,
    /// What was wrong with it.
    pub kind: ProblemKind,
}

/// A recording as read; see [`read_recording`](super::read_recording).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recording {
    /// The source facts, from the first frame; `None` when the file holds no
    /// whole first frame.
    pub source: Option<SourceInfo>,
    /// The wall time of each connect and reconnect, in the order written.
    pub connections: Vec<Timestamp>,
    /// The channels, in layout order; empty until a layout is read.
    pub channels: Vec<RecordedChannel>,
    /// What each channel is, in layout order, when the file has a `Channels`
    /// frame; `None` for a file without one, whose channels are numbers.
    pub descriptions: Option<Vec<ChannelDescription>>,
    /// The last counters written: name and value.
    pub counters: Vec<(String, u64)>,
    /// The losses noted, in the order written.
    pub losses: Vec<Loss>,
    /// How long the source was listened to beyond what its samples say, and
    /// where its connections ended.
    pub listened: Listened,
    /// What the `Run` frame says; `None` for a file without one.
    pub run: Option<RunInfo>,
    /// The events marked while recording, in file order.
    pub events: Vec<Event>,
    /// `Event` frames left out because an earlier event has the same id.
    pub events_left_out: u64,
    /// How many whole good frames were read.
    pub frames: u64,
    /// How many of them were of a kind this reader does not know.
    pub unknown_frames: u64,
    /// Whether the `End` frame was read: the recording was stopped, not cut.
    pub ended_cleanly: bool,
    /// The bytes after the last good frame (or after `End`) that were not
    /// used.
    pub tail: u64,
    /// What stopped the reading, if something did before the input ended.
    pub problem: Option<Problem>,
}
