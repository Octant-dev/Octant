//! # Recording Reader
//!
//! Reads a recording as far as it goes: every good frame, then where and why it
//! stopped.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recording/reader.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`read_recording`] | fn | a whole recording from a reader |
//! | [`RecordingError`] | enum | a file that is not a recording, or of a newer version, or a read that failed |
//!
//! ## Design
//!
//! The bytes of a frame are read first, then checked (whole, its checksum), then
//! taken in by its kind. A frame that is refused at any of these changes nothing
//! of what was read before it.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `frames.rs`, `format.rs`; `ingest::crc32` |
//! | Used by | the app's recording opener; `fuzz/fuzz_targets/recording_read.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::format::{
    FRAME_HEAD, FRAME_SUM, HEADER_LEN, KIND_CHANNELS, KIND_CONNECTION, KIND_COUNTERS, KIND_END,
    KIND_EVENT, KIND_LAYOUT, KIND_LOSS, KIND_QUIET, KIND_RELABEL, KIND_RUN, KIND_SAMPLES,
    KIND_SOURCE, MAGIC, MAX_PAYLOAD, VERSION,
};
use super::frames::{
    take_counters, take_descriptions, take_event, take_layout, take_loss, take_relabel, take_run,
    take_samples, take_source,
};
use super::payload::{whole, Payload, Taken};
use super::{Problem, ProblemKind, RecordedChannel, Recording};
use crate::ingest::crc32::crc32;
use crate::run::EventId;
use std::collections::HashSet;
use std::fmt;
use std::io::{self, Read};

/// A file that cannot be read as a recording at all.
#[derive(Debug)]
pub enum RecordingError {
    /// The first bytes are not the recording magic (or there are fewer than a
    /// header's worth).
    NotARecording,
    /// The file's major version is newer than this reader's [`VERSION`].
    UnsupportedVersion(u8),
    /// Reading the input failed.
    Io(io::Error),
}

impl fmt::Display for RecordingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotARecording => write!(formatter, "this is not an Octant recording"),
            Self::UnsupportedVersion(version) => write!(
                formatter,
                "this recording is of version {version}; this Octant reads up to {VERSION}"
            ),
            Self::Io(error) => write!(formatter, "reading the recording failed: {error}"),
        }
    }
}

impl std::error::Error for RecordingError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::NotARecording | Self::UnsupportedVersion(_) => None,
        }
    }
}

impl From<io::Error> for RecordingError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Reads a recording: every good frame, in order, then where and why it
/// stopped; see the [module documentation](super).
///
/// # Errors
///
/// [`RecordingError::NotARecording`] for a wrong magic, a short file
/// included; [`RecordingError::UnsupportedVersion`] for a newer major
/// version; [`RecordingError::Io`] when the reader fails. A recording that is
/// cut, damaged or odd after its header is not an error: it reads as far as it
/// goes.
pub fn read_recording<R: Read>(mut reader: R) -> Result<Recording, RecordingError> {
    read_header(&mut reader)?;
    let mut reading = Reading::default();
    let mut offset = HEADER_LEN as u64;
    let mut frame = Vec::new();
    while !reading.recording.ended_cleanly {
        read_frame(&mut reader, &mut frame)?;
        if frame.is_empty() {
            break;
        }
        let used = frame.len() as u64;
        if let Err(kind) = reading.frame(&frame) {
            reading.recording.problem = Some(Problem { offset, kind });
            reading.recording.tail = used;
            break;
        }
        offset += used;
    }
    reading.recording.tail += io::copy(&mut reader, &mut io::sink())?;
    Ok(reading.recording)
}

/// Reads the magic and the version, which must be ones this reader knows.
fn read_header(reader: &mut impl Read) -> Result<(), RecordingError> {
    let mut header = Vec::with_capacity(HEADER_LEN);
    let mut start = reader.by_ref().take(HEADER_LEN as u64);
    start.read_to_end(&mut header)?;
    match header.strip_prefix(&MAGIC) {
        None | Some([] | [0]) => Err(RecordingError::NotARecording),
        Some([1..=VERSION, ..]) => Ok(()),
        Some([version, ..]) => Err(RecordingError::UnsupportedVersion(*version)),
    }
}

/// Reads the bytes of the next frame into `frame`, as many of them as the
/// input has: none at its end.
///
/// A length that promises more than there is costs only what is there, and one
/// that no frame has is not read past.
fn read_frame(reader: &mut impl Read, frame: &mut Vec<u8>) -> io::Result<()> {
    frame.clear();
    let mut head = reader.by_ref().take(FRAME_HEAD as u64);
    head.read_to_end(frame)?;
    if let Ok(length) = payload_length(frame) {
        let mut rest = reader.by_ref().take((length + FRAME_SUM) as u64);
        rest.read_to_end(frame)?;
    }
    Ok(())
}

/// Returns the length of the payload that the head of `frame` gives.
fn payload_length(frame: &[u8]) -> Taken<usize> {
    let Some([_, length @ ..]) = frame.first_chunk::<FRAME_HEAD>() else {
        return Err(ProblemKind::Truncated);
    };
    match usize::try_from(u32::from_le_bytes(*length)) {
        Ok(length) if length <= MAX_PAYLOAD => Ok(length),
        _ => Err(ProblemKind::Malformed),
    }
}

/// Returns the kind and the payload of `frame`, which must be whole and have
/// the checksum of its bytes.
fn checked(frame: &[u8]) -> Taken<(u8, &[u8])> {
    let end = FRAME_HEAD + payload_length(frame)?;
    if frame.len() < end + FRAME_SUM {
        return Err(ProblemKind::Truncated);
    }
    let (covered, sum) = frame.split_at(end);
    if crc32(0, covered).to_le_bytes() != sum {
        return Err(ProblemKind::BadChecksum);
    }
    Ok((covered[0], &covered[FRAME_HEAD..]))
}

/// A reading in progress.
#[derive(Default)]
struct Reading {
    /// What has been read.
    recording: Recording,
    /// Whether the `Layout` frame was read.
    layout_known: bool,
    /// Whether the source was connected to again since the last sample.
    connected_again: bool,
    /// The ids of the events kept, to leave out a repeated one.
    event_ids: HashSet<EventId>,
}

impl Reading {
    /// Takes a frame in, or says what is wrong with it. A frame that is refused
    /// changes nothing.
    fn frame(&mut self, frame: &[u8]) -> Taken<()> {
        let (kind, payload) = checked(frame)?;
        // The source is the first frame, and no other.
        if (self.recording.frames == 0) != (kind == KIND_SOURCE) {
            return Err(ProblemKind::Malformed);
        }
        match kind {
            KIND_SOURCE => self.recording.source = Some(whole(payload, take_source)?),
            KIND_RUN => self.run(payload)?,
            KIND_CONNECTION => {
                let at = whole(payload, Payload::time)?;
                self.recording.connections.push(at);
                self.connected_again = true;
            }
            KIND_LAYOUT => self.layout(payload)?,
            KIND_CHANNELS => self.descriptions(payload)?,
            KIND_RELABEL => self.relabel(payload)?,
            KIND_SAMPLES => self.samples(payload)?,
            KIND_QUIET => {
                let until = whole(payload, Payload::time)?;
                self.recording.listened.note_quiet(until);
            }
            KIND_EVENT => self.event(payload)?,
            KIND_COUNTERS => self.recording.counters = whole(payload, take_counters)?,
            KIND_LOSS => self.recording.losses.push(whole(payload, take_loss)?),
            KIND_END => {
                whole(payload, |_| Ok(()))?;
                self.recording.ended_cleanly = true;
            }
            _ => self.recording.unknown_frames += 1,
        }
        self.recording.frames += 1;
        Ok(())
    }

    /// Takes the run: right after the source, so there is one at most.
    fn run(&mut self, payload: &[u8]) -> Taken<()> {
        if self.recording.frames != 1 {
            return Err(ProblemKind::Malformed);
        }
        self.recording.run = Some(whole(payload, take_run)?);
        Ok(())
    }

    /// Takes an event, which needs a run to be of. One with the id of an
    /// earlier one is left out and counted.
    fn event(&mut self, payload: &[u8]) -> Taken<()> {
        if self.recording.run.is_none() {
            return Err(ProblemKind::Malformed);
        }
        let event = whole(payload, take_event)?;
        if self.event_ids.insert(event.id) {
            self.recording.events.push(event);
        } else {
            self.recording.events_left_out += 1;
        }
        Ok(())
    }

    /// Takes the layout, once.
    fn layout(&mut self, payload: &[u8]) -> Taken<()> {
        if self.layout_known {
            return Err(ProblemKind::Malformed);
        }
        let channels = whole(payload, take_layout)?.into_iter();
        self.recording.channels = channels
            .map(|info| RecordedChannel {
                info,
                times: Vec::new(),
                values: Vec::new(),
            })
            .collect();
        self.layout_known = true;
        Ok(())
    }

    /// Returns the number of channels, for a frame that needs the layout.
    fn channel_count(&self) -> Taken<usize> {
        if self.layout_known {
            Ok(self.recording.channels.len())
        } else {
            Err(ProblemKind::Malformed)
        }
    }

    /// Takes what each channel is, once.
    fn descriptions(&mut self, payload: &[u8]) -> Taken<()> {
        let channels = self.channel_count()?;
        if self.recording.descriptions.is_some() {
            return Err(ProblemKind::Malformed);
        }
        let descriptions = whole(payload, |payload| take_descriptions(payload, channels))?;
        self.recording.descriptions = Some(descriptions);
        Ok(())
    }

    /// Takes new labels and units for every channel.
    fn relabel(&mut self, payload: &[u8]) -> Taken<()> {
        let channels = self.channel_count()?;
        let labels = whole(payload, |payload| take_relabel(payload, channels))?;
        for (channel, (label, unit)) in self.recording.channels.iter_mut().zip(labels) {
            (channel.info.label, channel.info.unit) = (label, unit);
        }
        Ok(())
    }

    /// Takes samples of a channel. The first after a connection end the one
    /// before it, at the newest sample there was.
    fn samples(&mut self, payload: &[u8]) -> Taken<()> {
        let channels = self.channel_count()?;
        let samples = whole(payload, |payload| take_samples(payload, channels))?;
        let channels = &mut self.recording.channels;
        if self.connected_again && !samples.is_empty() {
            self.connected_again = false;
            let lasts = channels.iter().filter_map(|channel| channel.times.last());
            if let Some(newest) = lasts.max() {
                self.recording.listened.begin_again(*newest);
            }
        }
        let channel = &mut channels[samples.channel];
        channel.times.extend(samples.times());
        channel.values.extend(samples.values());
        Ok(())
    }
}
