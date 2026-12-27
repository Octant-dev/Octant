//! # Recordings for the Tests
//!
//! The recordings the tests open, each written with the writer of the core:
//! what sent it, its run, its channels with their samples and what a device
//! file said of them, and the events marked on it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/recorded.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Recorded`], [`recorded`] | struct, fn | a recording, put together and written |
//! | [`Column`] | struct | a channel of it |
//! | [`write_recording`] | fn | a recording of one channel that counts its lines |
//! | [`START`], [`line_at`] | const, fn | when the recorded sessions begin, and the time of a line at 100 Hz |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`RecordingWriter`] |
//! | Used by | the tests beside this one |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::tests::Folder;
use octant_origin::ingest::recording::{ChannelInfo, RecordingWriter, SourceInfo};
use octant_origin::run::{Event, RunId, RunInfo};
use octant_origin::{ChannelDescription, ChannelKind, Timestamp};
use std::path::PathBuf;
use std::sync::Arc;

/// The wall time the recorded sessions start at.
pub(crate) const START: i64 = 1_780_000_000_000_000_000;

/// The time of line `line` of a session of 100 lines a second from [`START`].
pub(crate) fn line_at(line: i64) -> Timestamp {
    Timestamp::from_nanos(START + line * 10_000_000)
}

/// A recording to be written.
pub(crate) struct Recorded {
    /// What sent it, and when the recording began.
    source: SourceInfo,
    /// When the connection was made.
    connected: Timestamp,
    /// The run it is of.
    run: Option<RunInfo>,
    /// Its channels.
    columns: Vec<Column>,
    /// The events marked on it.
    events: Vec<Event>,
    /// Until when the device was listened to, if longer than it sent.
    listened: Option<Timestamp>,
}

impl Recorded {
    /// A recording of the source `name` that began at `started`.
    pub(crate) fn of(name: &str, started: Timestamp) -> Self {
        Self {
            source: SourceInfo {
                name: name.to_owned(),
                description: "test".to_owned(),
                version: "0".to_owned(),
                started,
            },
            connected: started,
            run: None,
            columns: Vec::new(),
            events: Vec::new(),
            listened: None,
        }
    }

    /// Says the source's transport in the words of `description`.
    pub(crate) fn over(mut self, description: &str) -> Self {
        description.clone_into(&mut self.source.description);
        self
    }

    /// Its clock was at `at` when the connection was made.
    pub(crate) fn connected(mut self, at: Timestamp) -> Self {
        self.connected = at;
        self
    }

    /// It is a run by `operator`, with no device file.
    pub(crate) fn run_by(self, operator: &str) -> Self {
        self.run(RunInfo {
            run_id: RunId::new(),
            operator: operator.to_owned(),
            device: None,
            before_record: 0,
        })
    }

    /// It is the run `run`.
    pub(crate) fn run(mut self, run: RunInfo) -> Self {
        self.run = Some(run);
        self
    }

    /// Adds a channel.
    pub(crate) fn column(self, column: Column) -> Self {
        self.columns([column])
    }

    /// Adds channels.
    pub(crate) fn columns(mut self, columns: impl IntoIterator<Item = Column>) -> Self {
        self.columns.extend(columns);
        self
    }

    /// Marks `events` on it.
    pub(crate) fn events(mut self, events: &[Event]) -> Self {
        self.events.extend_from_slice(events);
        self
    }

    /// The device was listened to until `at`.
    pub(crate) fn listened_until(mut self, at: Timestamp) -> Self {
        self.listened = Some(at);
        self
    }

    /// The bytes of the file.
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut writer = RecordingWriter::new(Vec::new()).unwrap();
        writer.source(&self.source).unwrap();
        if let Some(run) = &self.run {
            writer.run(run).unwrap();
        }
        writer.connection(self.connected).unwrap();
        let layout: Vec<ChannelInfo> = self.columns.iter().map(|c| c.info.clone()).collect();
        writer.layout(&layout).unwrap();
        let said: Vec<ChannelDescription> = self.columns.iter().map(|c| c.said.clone()).collect();
        if said
            .iter()
            .any(|said| *said != ChannelDescription::default())
        {
            writer.descriptions(&said).unwrap();
        }
        for (index, column) in self.columns.iter().enumerate() {
            writer
                .samples(index, &column.times, &column.values)
                .unwrap();
        }
        for event in &self.events {
            writer.event(event).unwrap();
        }
        if let Some(at) = self.listened {
            writer.quiet(at).unwrap();
        }
        writer.finish().unwrap()
    }

    /// Writes it as `file`.octrec into `folder` and returns its path.
    pub(crate) fn write(&self, folder: &Folder, file: &str) -> PathBuf {
        let path = folder.0.join(format!("{file}.octrec"));
        std::fs::write(&path, self.bytes()).unwrap();
        path
    }
}

/// A channel of a [`Recorded`]: a plain number without a unit, until told
/// otherwise.
pub(crate) struct Column {
    /// Its name and unit.
    info: ChannelInfo,
    /// What a device file said of it.
    said: ChannelDescription,
    /// When its samples were taken.
    times: Vec<Timestamp>,
    /// Its samples, one for each of `times`.
    values: Vec<f64>,
}

impl Column {
    /// The channel `name` that was `value(item)` at `time(item)` for each of
    /// `items`.
    pub(crate) fn new<I: Copy>(
        name: &str,
        items: impl IntoIterator<Item = I>,
        time: impl Fn(I) -> Timestamp,
        value: impl Fn(I) -> f64,
    ) -> Self {
        let samples = items.into_iter().map(|item| (time(item), value(item)));
        let (times, values) = samples.unzip();
        Self {
            info: ChannelInfo {
                segment: name.to_owned(),
                label: name.to_owned(),
                unit: None,
            },
            said: ChannelDescription::default(),
            times,
            values,
        }
    }

    /// It is shown as `label`.
    pub(crate) fn labelled(mut self, label: &str) -> Self {
        label.clone_into(&mut self.info.label);
        self
    }

    /// It is measured in `unit`.
    pub(crate) fn unit(mut self, unit: &str) -> Self {
        self.info.unit = Some(unit.to_owned());
        self
    }

    /// It is on or off.
    pub(crate) fn on_off(mut self) -> Self {
        self.said.kind = ChannelKind::Boolean;
        self
    }

    /// It is one of `states`.
    pub(crate) fn states(mut self, states: &[&str]) -> Self {
        let states: Vec<String> = states.iter().map(|state| (*state).to_owned()).collect();
        self.said.kind = ChannelKind::State(Arc::from(states));
        self
    }

    /// Its device file says `said` of it.
    pub(crate) fn said(mut self, said: ChannelDescription) -> Self {
        self.said = said;
        self
    }
}

/// Writes the recording `name`.octrec of one channel, `lines` lines at 100 Hz
/// from [`START`], valued by their number, and returns its path.
pub(crate) fn write_recording(folder: &Folder, name: &str, lines: i64) -> PathBuf {
    let level = Column::new("level", 0..lines, line_at, |line| line as f64);
    recorded(name).column(level).write(folder, name)
}

/// A recording of the source `name` that began at [`START`].
pub(crate) fn recorded(name: &str) -> Recorded {
    Recorded::of(name, Timestamp::from_nanos(START))
}
