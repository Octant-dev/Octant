//! # The Recorder's Thread
//!
//! Writes what the reader hands over to the file, in order, until it is asked
//! to stop.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recorder/writing.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `record` | fn | the thread: opens the file, writes it, ends it and reports |
//! | `Session` | struct | the file being written, its layout, and the samples held for it |
//!
//! ## Design
//!
//! Samples are held for each channel until there are [`RECORD_BATCH`] of them, so
//! that a device that sends a line at a time does not cost a frame for each value.
//! Whatever else is written comes after the samples taken before it, so the file
//! keeps the order in which things happened.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`RecordingWriter`], [`RecordMessage`], [`Shared`] |
//! | Used by | [`super::Recorder`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::tap::RecordMessage;
use super::{
    wall_now, Durable, RecorderReport, Shared, FLUSH_INTERVAL, LAST_ROUND, RECORD_BATCH,
    RECORD_QUEUE,
};
use crate::ingest::decoded::ChannelNames;
use crate::ingest::live::{ChannelSamples, Layout, LiveStats};
use crate::ingest::recording::{ChannelInfo, RecordingWriter, SourceInfo};
use crate::run::RunInfo;
use crate::Timestamp;
use std::io;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// How long the recorder waits for a message before it looks at its stop flag
/// and the time again.
const IDLE: Duration = Duration::from_millis(100);

/// Runs on the recorder thread: opens the sink, writes until stopped or
/// failed, and reports.
pub(super) fn record<W: Durable>(
    open: impl FnOnce() -> io::Result<W>,
    source: &SourceInfo,
    run: &RunInfo,
    messages: &Receiver<RecordMessage>,
    shared: &Shared,
) -> RecorderReport {
    let written = open().and_then(RecordingWriter::new).and_then(|writer| {
        let mut file = Session {
            writer,
            shared,
            layout: None,
            held: Vec::new(),
        };
        file.begin(source, run)?;
        file.write(messages)?;
        file.end()
    });
    shared.report(written.map_err(|error| error.to_string()))
}

/// A recording being written.
struct Session<'a, W: Durable> {
    /// The file.
    writer: RecordingWriter<W>,
    /// The counters, and what the reader and the owner of the recorder ask.
    shared: &'a Shared,
    /// The channels of the recording's layout, once written.
    layout: Option<Vec<ChannelInfo>>,
    /// The samples taken and not yet written, by channel.
    held: Vec<(Vec<Timestamp>, Vec<f64>)>,
}

impl<W: Durable> Session<'_, W> {
    /// Writes what every recording begins with.
    fn begin(&mut self, source: &SourceInfo, run: &RunInfo) -> io::Result<()> {
        self.writer.source(source)?;
        self.writer.run(run)?;
        self.publish();
        Ok(())
    }

    /// Writes the messages as they come, until no one can send another: the
    /// recorder was asked to stop and the reader has let go of its tap. From a
    /// reader that has not after [`LAST_ROUND`] it takes what the queue holds.
    fn write(&mut self, messages: &Receiver<RecordMessage>) -> io::Result<()> {
        let mut last_flush = Instant::now();
        let mut asked_at = None;
        loop {
            match messages.recv_timeout(IDLE) {
                Ok(message) => self.take(message)?,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return self.note_loss(),
            }
            self.note_loss()?;
            if self.shared.stop.load(Ordering::Relaxed) {
                let asked_at = *asked_at.get_or_insert_with(Instant::now);
                if asked_at.elapsed() >= LAST_ROUND {
                    for message in messages.try_iter().take(RECORD_QUEUE) {
                        self.take(message)?;
                    }
                    return self.note_loss();
                }
            }
            if last_flush.elapsed() >= FLUSH_INTERVAL {
                self.write_held()?;
                self.writer.flush()?;
                self.publish();
                last_flush = Instant::now();
            }
        }
    }

    /// Ends the file and makes it durable.
    fn end(mut self) -> io::Result<()> {
        self.write_held()?;
        self.writer.end()?;
        self.publish();
        self.writer.into_inner().make_durable()
    }

    /// Tells the owner of the recorder how long the file is.
    fn publish(&self) {
        let bytes = self.writer.bytes_written();
        self.shared.bytes.store(bytes, Ordering::Relaxed);
    }

    /// Writes a `Loss` frame for the samples the reader noted lost since the
    /// last look, if any.
    fn note_loss(&mut self) -> io::Result<()> {
        let samples = self.shared.unnoted.swap(0, Ordering::Relaxed);
        if samples > 0 {
            // What was taken before the loss goes before it.
            self.write_held()?;
            self.writer.loss(wall_now(), samples)?;
            self.shared.lost.fetch_add(samples, Ordering::Relaxed);
            self.publish();
        }
        Ok(())
    }

    /// Writes the samples held, each channel as one frame, and forgets them.
    fn write_held(&mut self) -> io::Result<()> {
        for (channel, (times, values)) in self.held.iter_mut().enumerate() {
            if !times.is_empty() {
                self.writer.samples(channel, times, values)?;
                times.clear();
                values.clear();
            }
        }
        Ok(())
    }

    /// Writes what `message` says.
    fn take(&mut self, message: RecordMessage) -> io::Result<()> {
        // Every frame but samples comes after the samples taken before it.
        if !matches!(message, RecordMessage::Samples(_)) {
            self.write_held()?;
        }
        match message {
            RecordMessage::Connection(at) => self.writer.connection(at)?,
            RecordMessage::Quiet(until) => self.writer.quiet(until)?,
            RecordMessage::Layout(layout) => self.layout(layout)?,
            RecordMessage::Relabel(channels) => self.relabel(channels)?,
            RecordMessage::Samples(channels) => {
                for group in channels {
                    self.hold(&group)?;
                }
            }
            RecordMessage::Counters(stats) => self.writer.counters(&counters_of(&stats))?,
            RecordMessage::Event(event) => self.writer.event(&event)?,
        }
        self.publish();
        Ok(())
    }

    /// Holds the samples of a channel, and writes them once there are
    /// [`RECORD_BATCH`].
    fn hold(&mut self, group: &ChannelSamples) -> io::Result<()> {
        let samples = group.values.len() as u64;
        self.shared.samples.fetch_add(samples, Ordering::Relaxed);
        let known = self.layout.as_ref().map_or(0, Vec::len);
        if group.channel >= known {
            // Not a channel of the layout: the writer says so.
            let (times, values) = (&group.times, &group.values);
            return self.writer.samples(group.channel, times, values);
        }
        if self.held.len() < known {
            self.held.resize_with(known, Default::default);
        }
        let (times, values) = &mut self.held[group.channel];
        times.extend_from_slice(&group.times);
        values.extend_from_slice(&group.values);
        if times.len() >= RECORD_BATCH {
            self.writer.samples(group.channel, times, values)?;
            times.clear();
            values.clear();
        }
        Ok(())
    }

    /// Writes the layout the first time, with the descriptions as a `Channels`
    /// frame if it has any; a later one must be the same channels, with their
    /// labels written as a relabel when they changed.
    fn layout(&mut self, layout: Layout) -> io::Result<()> {
        let infos = infos(layout.channels);
        let Some(held) = &mut self.layout else {
            self.writer.layout(&infos)?;
            if let Some(descriptions) = layout.descriptions {
                self.writer.descriptions(&descriptions)?;
            }
            self.layout = Some(infos);
            return Ok(());
        };
        let segments = |infos: &[ChannelInfo]| -> Vec<String> {
            infos.iter().map(|info| info.segment.clone()).collect()
        };
        if segments(held) != segments(&infos) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the source's channels changed: the recording stopped",
            ));
        }
        if *held != infos {
            self.writer.relabel(&infos)?;
            *held = infos;
        }
        Ok(())
    }

    /// Writes the labels and units a late header gave, unless they are for
    /// other channels or change nothing.
    fn relabel(&mut self, channels: ChannelNames) -> io::Result<()> {
        let mut infos = infos(channels);
        let Some(held) = &mut self.layout else {
            return Ok(());
        };
        if infos.len() != held.len() {
            return Ok(());
        }
        // A recording names its channels once: the segments stay.
        for (info, held) in infos.iter_mut().zip(held.iter()) {
            info.segment.clone_from(&held.segment);
        }
        if *held != infos {
            self.writer.relabel(&infos)?;
            *held = infos;
        }
        Ok(())
    }
}

/// Returns the counters of `stats` by name, as a `Counters` frame holds them.
fn counters_of(stats: &LiveStats) -> [(&'static str, u64); 23] {
    [
        ("bytes_in", stats.framer.bytes_in),
        ("frames_out", stats.framer.frames_out),
        ("oversize", stats.framer.oversize),
        ("unknown_ids", stats.framer.unknown_ids),
        ("skipped", stats.framer.skipped),
        ("lines", stats.decoder.lines),
        ("blank", stats.decoder.blank),
        ("bad_lines", stats.decoder.bad_lines),
        ("bad_cells", stats.decoder.bad_cells),
        ("samples", stats.decoder.samples),
        ("time_reversals", stats.decoder.time_reversals),
        ("restarts", stats.decoder.restarts),
        ("time_jumps", stats.decoder.time_jumps),
        ("headers", stats.decoder.headers),
        ("header_mismatches", stats.decoder.header_mismatches),
        ("bad_checksums", stats.decoder.bad_checksums),
        ("short_frames", stats.decoder.short_frames),
        ("dropped_messages", stats.dropped_messages),
        ("dropped_samples", stats.dropped_samples),
        ("out_of_order", stats.out_of_order),
        ("foreign_datagrams", stats.foreign_datagrams),
        ("record_lost", stats.record_lost),
        ("smoothing_clamps", stats.smoothing_clamps),
    ]
}

/// Returns the channels as the recording's layout has them.
fn infos(channels: ChannelNames) -> Vec<ChannelInfo> {
    let ChannelNames {
        names,
        labels,
        units,
    } = channels;
    let named = names.into_iter().zip(labels).zip(units);
    named
        .map(|((segment, label), unit)| ChannelInfo {
            segment,
            label,
            unit,
        })
        .collect()
}
