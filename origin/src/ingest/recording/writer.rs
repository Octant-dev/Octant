//! # Recording Writer
//!
//! Writes a recording frame by frame, and refuses a call that would make the
//! file unreadable.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recording/writer.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`RecordingWriter`] | struct | one method a frame kind, and `flush`, `end`, `finish`, `into_inner`, `bytes_written` |
//!
//! ## Design
//!
//! A frame is built in one buffer that is used again for the next, its payload
//! written in place, and goes to the sink in one write: a sink sees whole frames.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `frames.rs`, `format.rs`; `ingest::crc32` |
//! | Used by | [`crate::ingest::recorder`]; tests |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::format::{
    FRAME_HEAD, FRAME_SUM, HEADER_LEN, KIND_CHANNELS, KIND_CONNECTION, KIND_COUNTERS, KIND_END,
    KIND_EVENT, KIND_LAYOUT, KIND_LOSS, KIND_QUIET, KIND_RELABEL, KIND_RUN, KIND_SAMPLES,
    KIND_SOURCE, MAGIC, MAX_FRAME_SAMPLES, MAX_PAYLOAD, VERSION,
};
use super::frames::{
    put_counters, put_descriptions, put_event, put_layout, put_loss, put_relabel, put_run,
    put_samples, put_source,
};
use super::payload::put_time;
use super::{ChannelInfo, Loss, SourceInfo};
use crate::ingest::crc32::crc32;
use crate::ingest::device::is_valid_description;
use crate::ingest::line_decoder::MAX_FIELDS;
use crate::run::{Event, RunInfo, MAX_DEVICE_TEXT};
use crate::{ChannelDescription, Timestamp};
use std::io::{self, Write};

/// Writes a recording, one method a frame kind; see the
/// [module documentation](super).
///
/// The writer keeps the file readable: the source comes first and once, the
/// layout once and before samples, and a sample's channel exists. A call that
/// would break one of these returns an `InvalidInput` error and writes
/// nothing.
///
/// # Examples
///
/// ```
/// use octant_origin::ingest::recording::{
///     read_recording, ChannelInfo, RecordingWriter, SourceInfo,
/// };
/// use octant_origin::Timestamp;
///
/// let mut writer = RecordingWriter::new(Vec::new())?;
/// writer.source(&SourceInfo {
///     name: "board".into(),
///     description: "UDP port 5000".into(),
///     version: "0.2.0".into(),
///     started: Timestamp::from_nanos(1),
/// })?;
/// writer.layout(&[ChannelInfo { segment: "temp".into(), label: "Temp".into(), unit: Some("C".into()) }])?;
/// writer.samples(0, &[Timestamp::from_nanos(10)], &[21.5])?;
/// let bytes = writer.finish()?;
///
/// let recording = read_recording(bytes.as_slice())?;
/// assert!(recording.ended_cleanly);
/// assert_eq!(recording.channels[0].values, [21.5]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug)]
pub struct RecordingWriter<W: Write> {
    /// Where the frames go.
    sink: W,
    /// One frame's bytes, reused.
    frame: Vec<u8>,
    /// The bytes written so far.
    written: u64,
    /// The frames written so far; the first is the `Source` frame.
    frames: u64,
    /// Whether the `Run` frame is written.
    run_written: bool,
    /// The number of channels of the layout, once it is written.
    channels: Option<usize>,
    /// Whether the `Channels` frame is written.
    descriptions_written: bool,
}

impl<W: Write> RecordingWriter<W> {
    /// Starts a recording on `sink`: writes the magic and the version.
    ///
    /// # Errors
    ///
    /// Returns the sink's error.
    pub fn new(mut sink: W) -> io::Result<Self> {
        sink.write_all(&MAGIC)?;
        sink.write_all(&[VERSION])?;
        Ok(Self {
            sink,
            frame: Vec::new(),
            written: HEADER_LEN as u64,
            frames: 0,
            run_written: false,
            channels: None,
            descriptions_written: false,
        })
    }

    /// Returns the bytes written so far, header included.
    #[must_use]
    pub fn bytes_written(&self) -> u64 {
        self.written
    }

    /// Writes the `Source` frame: the first, and the only one.
    ///
    /// # Errors
    ///
    /// `InvalidInput` when a source was written already; else the sink's.
    pub fn source(&mut self, source: &SourceInfo) -> io::Result<()> {
        if self.frames > 0 {
            return Err(invalid("the source frame is written once"));
        }
        self.frame(KIND_SOURCE, |payload| put_source(payload, source))
    }

    /// Writes the `Run` frame: what is known of the run, once, right after
    /// the `Source` frame.
    ///
    /// # Errors
    ///
    /// `InvalidInput` unless the `Source` frame is the only frame written, or
    /// for a device text over [`MAX_DEVICE_TEXT`]; else the sink's.
    pub fn run(&mut self, run: &RunInfo) -> io::Result<()> {
        if self.frames != 1 {
            return Err(invalid("the run frame comes right after the source frame"));
        }
        let device = run.device.as_ref();
        if device.is_some_and(|(_, text)| text.len() > MAX_DEVICE_TEXT) {
            return Err(invalid("a device file's text is at most 1 MiB"));
        }
        self.frame(KIND_RUN, |payload| put_run(payload, run))?;
        self.run_written = true;
        Ok(())
    }

    /// Writes an `Event` frame: a mark on the run's timeline.
    ///
    /// # Errors
    ///
    /// `InvalidInput` before the `Run` frame or for an event that
    /// [`Event::validate`] refuses; else the sink's.
    pub fn event(&mut self, event: &Event) -> io::Result<()> {
        if !self.run_written {
            return Err(invalid("an event comes after the run frame"));
        }
        if event.validate().is_err() {
            return Err(invalid("an event's fields break the rules of an event"));
        }
        self.frame(KIND_EVENT, |payload| put_event(payload, event))
    }

    /// Writes a `Connection` frame: the source connected (or reconnected) at
    /// the wall time `at`.
    ///
    /// # Errors
    ///
    /// `InvalidInput` before the source; else the sink's.
    pub fn connection(&mut self, at: Timestamp) -> io::Result<()> {
        self.need_source()?;
        self.frame(KIND_CONNECTION, |payload| put_time(payload, at))
    }

    /// Writes the `Layout` frame: the channels, once.
    ///
    /// # Errors
    ///
    /// `InvalidInput` before the source, when a layout was written, or for
    /// more channels than a source may have; else the sink's.
    pub fn layout(&mut self, channels: &[ChannelInfo]) -> io::Result<()> {
        self.need_source()?;
        if self.channels.is_some() {
            return Err(invalid("the layout frame is written once"));
        }
        if channels.len() > MAX_FIELDS {
            return Err(invalid("a layout has more channels than a source may have"));
        }
        self.frame(KIND_LAYOUT, |payload| put_layout(payload, channels))?;
        self.channels = Some(channels.len());
        Ok(())
    }

    /// Writes the `Channels` frame: what each channel of the layout is, once,
    /// after the layout. A file without it is a file of numbers.
    ///
    /// # Errors
    ///
    /// `InvalidInput` before the layout, when it was written already, for
    /// another number of channels than the layout's, or for a description a
    /// device file would refuse; else the sink's.
    pub fn descriptions(&mut self, descriptions: &[ChannelDescription]) -> io::Result<()> {
        if self.descriptions_written {
            return Err(invalid("the channels frame is written once"));
        }
        if self.channels != Some(descriptions.len()) {
            return Err(invalid(
                "the channels frame is for the channels of the layout",
            ));
        }
        if !descriptions.iter().all(is_valid_description) {
            return Err(invalid(
                "a channel's description is not one a device file gives",
            ));
        }
        self.frame(KIND_CHANNELS, |payload| {
            put_descriptions(payload, descriptions);
        })?;
        self.descriptions_written = true;
        Ok(())
    }

    /// Writes a `Relabel` frame: the labels and units of every channel, as a
    /// header that came late gave them. The segments in `channels` are not
    /// written.
    ///
    /// # Errors
    ///
    /// `InvalidInput` before the layout or for another number of channels;
    /// else the sink's.
    pub fn relabel(&mut self, channels: &[ChannelInfo]) -> io::Result<()> {
        if self.channels != Some(channels.len()) {
            return Err(invalid("a relabel is for the channels of the layout"));
        }
        self.frame(KIND_RELABEL, |payload| put_relabel(payload, channels))
    }

    /// Writes the samples of `channel`, as several `Samples` frames when they
    /// are more than one may hold (1 048 576). An empty batch writes nothing.
    ///
    /// # Errors
    ///
    /// `InvalidInput` before the layout, for a channel the layout lacks, or
    /// when `times` and `values` differ in length; else the sink's.
    pub fn samples(
        &mut self,
        channel: usize,
        times: &[Timestamp],
        values: &[f64],
    ) -> io::Result<()> {
        let Some(channels) = self.channels else {
            return Err(invalid("samples need the layout first"));
        };
        if channel >= channels {
            return Err(invalid("the channel is not in the layout"));
        }
        if times.len() != values.len() {
            return Err(invalid("a time for each value"));
        }
        let values = values.chunks(MAX_FRAME_SAMPLES);
        for (times, values) in times.chunks(MAX_FRAME_SAMPLES).zip(values) {
            self.frame(KIND_SAMPLES, |payload| {
                put_samples(payload, channel, times, values);
            })?;
        }
        Ok(())
    }

    /// Writes a `Counters` frame: named counters, cumulative. A reader keeps
    /// the last one.
    ///
    /// # Errors
    ///
    /// `InvalidInput` before the source; else the sink's.
    pub fn counters(&mut self, counters: &[(&str, u64)]) -> io::Result<()> {
        self.need_source()?;
        self.frame(KIND_COUNTERS, |payload| put_counters(payload, counters))
    }

    /// Writes a `Quiet` frame: no sample had come by `until`, in the time of
    /// the samples, since the last one.
    ///
    /// # Errors
    ///
    /// `InvalidInput` before the source; else the sink's.
    pub fn quiet(&mut self, until: Timestamp) -> io::Result<()> {
        self.need_source()?;
        self.frame(KIND_QUIET, |payload| put_time(payload, until))
    }

    /// Writes a `Loss` frame: `samples` could not be taken since the previous
    /// note, noticed at the wall time `at`.
    ///
    /// # Errors
    ///
    /// `InvalidInput` before the source; else the sink's.
    pub fn loss(&mut self, at: Timestamp, samples: u64) -> io::Result<()> {
        self.need_source()?;
        self.frame(KIND_LOSS, |payload| put_loss(payload, Loss { at, samples }))
    }

    /// Flushes the sink.
    ///
    /// # Errors
    ///
    /// Returns the sink's error.
    pub fn flush(&mut self) -> io::Result<()> {
        self.sink.flush()
    }

    /// Writes the `End` frame.
    ///
    /// # Errors
    ///
    /// `InvalidInput` before the source; else the sink's.
    pub fn end(&mut self) -> io::Result<()> {
        self.need_source()?;
        self.frame(KIND_END, |_| ())
    }

    /// Returns the sink, without writing or flushing anything more.
    #[must_use]
    pub fn into_inner(self) -> W {
        self.sink
    }

    /// Writes the `End` frame, flushes, and returns the sink.
    ///
    /// # Errors
    ///
    /// `InvalidInput` before the source; else the sink's.
    pub fn finish(mut self) -> io::Result<W> {
        self.end()?;
        self.flush()?;
        Ok(self.into_inner())
    }

    /// Succeeds once the `Source` frame is written.
    fn need_source(&self) -> io::Result<()> {
        if self.frames > 0 {
            Ok(())
        } else {
            Err(invalid("the source frame comes first"))
        }
    }

    /// Writes one frame, whose payload `put` appends, in one `write_all`.
    fn frame(&mut self, kind: u8, put: impl FnOnce(&mut Vec<u8>)) -> io::Result<()> {
        let frame = &mut self.frame;
        frame.clear();
        // The length's place is kept until it is known.
        frame.extend_from_slice(&[kind, 0, 0, 0, 0]);
        put(frame);
        let length = frame.len() - FRAME_HEAD;
        let length = match u32::try_from(length) {
            Ok(fits) if length <= MAX_PAYLOAD => fits,
            _ => return Err(invalid("a frame's payload is at most 32 MiB")),
        };
        frame[1..FRAME_HEAD].copy_from_slice(&length.to_le_bytes());
        let sum: [u8; FRAME_SUM] = crc32(0, frame).to_le_bytes();
        frame.extend_from_slice(&sum);
        self.sink.write_all(frame)?;
        self.written += frame.len() as u64;
        self.frames += 1;
        Ok(())
    }
}

/// An `InvalidInput` error: a call that would make the file unreadable.
fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
