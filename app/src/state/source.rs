//! # Source
//!
//! Defines [`Source`], one opened recording: where it came from, its
//! channels, and what the import found. Sources are data, not a widget's
//! business, so they live in application state.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/source.rs` | State | Arturo de los Rios | 2026-11-14 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Source`] | struct | an opened recording or a live connection: name, label, origin, channels, rows and problems |
//! | [`Origin`] | enum | where it came from: a file (its path and size), a live connection ([`LiveInfo`]) or other sources' channels (derived) |
//! | [`Source::from_import`], [`Source::live`], [`Source::from_recording`], [`Source::derived`] | fn | builds one from a finished [`CsvImport`], an empty one for a live connection, one from a read Octant recording, or the derived source with its channels |
//! | `Source::recorded` | field | the facts of an Octant recording (its source, connections, whether it ended cleanly), when it came from one |
//! | `Source::offset_ns`, `Source::aligned_span` | field, fn | how far the views show the source from its own times, and its span moved by it |
//! | `Source::run`, `Source::run_problem` | field | the source as a [`Run`], and why its run file was not used whole |
//! | [`Source::path`], [`Source::bytes`], [`Source::live_info`], [`Source::is_live`], [`Source::is_derived`] | fn | what the origin says; a live or derived source has no file, so no path and no size |
//! | [`Source::problems`] | fn | rows skipped plus cells unreadable |
//! | [`Source::span`], [`Source::duration`] | fn | the time the recording covers |
//! | [`Source::time_description`] | fn | how the time column was read, in words |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`], [`CsvImport`], [`TimeFormat`], [`TimeUnit`] from `octant_origin` |
//! | Used by | [`AppState`](super::AppState) (holds them); [`crate::files`] (builds them); the Sources panel and top bar (show them) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::live::LiveInfo;
use super::run::Run;
use octant_origin::csv::{CsvImport, TimeFormat, TimeUnit};
use octant_origin::silence::Listened;
use octant_origin::{Channel, TimeRange};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The path the built-in sample is known by. It is not a file: no path the
/// system gives starts so, and `canonicalize` returns an absolute one, so it
/// never clashes with a real file.
pub(crate) const SAMPLE_PATH: &str = "octant:sample/hop_test.csv";

/// What an Octant recording says of itself, shown in its source's hover.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RecordingFacts {
    /// The name of the live source it was recorded from.
    pub(crate) source: String,
    /// The transport, in words.
    pub(crate) description: String,
    /// The name of the device it was read with, from the device file it holds.
    pub(crate) device: Option<String>,
    /// The Octant version that wrote it.
    pub(crate) version: String,
    /// The wall time recording began, in nanoseconds since 1970.
    pub(crate) started: i64,
    /// How many times the source connected.
    pub(crate) connections: usize,
    /// Whether the recording ended with its end mark.
    pub(crate) ended_cleanly: bool,
    /// The bytes after the last good frame that were not read.
    pub(crate) tail: u64,
    /// Samples the recorder noted it could not take.
    pub(crate) lost: u64,
    /// Samples left out for being earlier than the one before them.
    pub(crate) out_of_order: u64,
    /// Values left out because the kind the recording gives a channel does
    /// not allow them.
    pub(crate) rejected: u64,
    /// Recorded channels left out: an invalid or repeated name.
    pub(crate) left_out_channels: usize,
}

/// Whether the run file beside a source may be written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum RunFile {
    /// There is none, or it was used whole: an edit may save it.
    #[default]
    Writable,
    /// It was refused or used only in part: it is never written, renamed or
    /// replaced, and edits to the run stay in the session.
    ReadOnly,
}

/// Where a source came from.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Origin {
    /// A file: its canonical path (two sources never share one) and size.
    File {
        /// The file's canonical path.
        path: PathBuf,
        /// Size of the file.
        bytes: u64,
    },
    /// A live connection: it has no file.
    Live(Box<LiveInfo>),
    /// Computed from channels of other sources, such as a difference: it has
    /// no file, no run, no offset and no connection.
    Derived,
}

/// One opened recording, or one live connection.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Source {
    /// The first id segment of its channels, unique among open sources,
    /// such as `hop_test` or `hop_test_2`.
    pub(crate) name: String,
    /// The label the user knows it by: the file name, such as
    /// `hop_test.csv`, or a live source's name.
    pub(crate) file: String,
    /// Where it came from.
    pub(crate) origin: Origin,
    /// One channel per value column, in column order.
    pub(crate) channels: Vec<Channel>,
    /// Data rows with a readable time.
    pub(crate) rows: usize,
    /// Data rows skipped because their time did not parse.
    pub(crate) skipped_rows: usize,
    /// Cells that did not parse as their column's type.
    pub(crate) bad_cells: usize,
    /// Header of the time column.
    pub(crate) time_column: String,
    /// How the time column was read.
    pub(crate) time_format: TimeFormat,
    /// How long it was listened to beyond what its samples say, for a source
    /// that is or was live. `None` for a CSV and for what is computed: nothing
    /// says that either should have gone on.
    pub(crate) listened: Option<Listened>,
    /// What the file says of itself, for an Octant recording.
    pub(crate) recorded: Option<RecordingFacts>,
    /// The source as a run: what its recording holds and what its run file
    /// changes. `None` for a CSV, or an older recording, until it has a run
    /// file or is first given details.
    pub(crate) run: Option<Run>,
    /// Why the run file beside the data was not used, or not used whole, for
    /// the warning the state gives when it takes the source in.
    pub(crate) run_problem: Option<String>,
    /// Whether Octant may write this source's run file: not when it refused
    /// the file or used it only in part, since a save would write away what
    /// it did not use.
    pub(crate) run_file: RunFile,
    /// How far the views show this source from its own times, in
    /// nanoseconds (0 is none, and a live source's always).
    pub(crate) offset_ns: i64,
    /// The names a late header gave the channels of a live source that was
    /// named from data, one for each channel in order, as ids under this
    /// source's name; empty when no late header came. The channel index
    /// finds a channel by them as well as by its own id.
    pub(crate) aliases: Vec<octant_origin::ChannelId>,
}

impl Source {
    /// Builds the source `name`, known to the user as `file`, whose times are
    /// nanoseconds that `time_column` says the origin of. It has no run, no
    /// offset, and nothing that did not parse: what is otherwise is said by each
    /// of the ways to make one.
    fn new(
        (name, file): (String, String),
        origin: Origin,
        channels: Vec<Channel>,
        time_column: &str,
    ) -> Self {
        Self {
            name,
            file,
            origin,
            rows: channels.iter().map(Channel::len).max().unwrap_or(0),
            channels,
            skipped_rows: 0,
            bad_cells: 0,
            time_column: time_column.to_owned(),
            time_format: TimeFormat::Number(TimeUnit::Nanoseconds),
            listened: None,
            recorded: None,
            run: None,
            run_problem: None,
            run_file: RunFile::default(),
            offset_ns: 0,
            aliases: Vec::new(),
        }
    }

    /// Builds a source named `name` from the channels of the Octant
    /// recording `file` at `path` (`bytes` long).
    pub(crate) fn from_recording(
        name: String,
        file: String,
        path: PathBuf,
        bytes: u64,
        channels: Vec<Channel>,
        facts: RecordingFacts,
    ) -> Self {
        let origin = Origin::File { path, bytes };
        Self {
            listened: Some(Listened::default()),
            recorded: Some(facts),
            ..Self::new((name, file), origin, channels, "recorded time")
        }
    }

    /// Builds a source named `name` from the import of `file` at `path`
    /// (`bytes` long).
    pub(crate) fn from_import(
        name: String,
        file: String,
        path: PathBuf,
        bytes: u64,
        import: CsvImport,
    ) -> Self {
        let origin = Origin::File { path, bytes };
        Self {
            rows: import.rows,
            skipped_rows: import.skipped_rows,
            bad_cells: import.bad_cells,
            time_format: import.time_format,
            ..Self::new((name, file), origin, import.channels, &import.time_column)
        }
    }

    /// Builds a live source named `name` with `channels` (empty at first).
    /// Its time is the arrival time on this computer's clock.
    pub(crate) fn live(name: String, info: LiveInfo, channels: Vec<Channel>) -> Self {
        let origin = Origin::Live(Box::new(info));
        Self {
            rows: 0,
            listened: Some(Listened::default()),
            ..Self::new((name.clone(), name), origin, channels, "arrival time")
        }
    }

    /// Builds the derived source named `name`, shown as `label`, with
    /// `channels`.
    pub(crate) fn derived(name: String, label: String, channels: Vec<Channel>) -> Self {
        Self::new((name, label), Origin::Derived, channels, "the times of A")
    }

    /// Returns the line that says the run file is kept as it is, while it is
    /// read-only: `Not saved: one.csv.octrun is kept as it is.`
    pub(crate) fn run_file_kept(&self) -> Option<String> {
        if self.run_file != RunFile::ReadOnly {
            return None;
        }
        let path = self.run_file_path()?;
        let name = path.file_name()?.to_string_lossy().into_owned();
        Some(format!("Not saved: {name} is kept as it is."))
    }

    /// Returns the file's canonical path, or `None` for a live source.
    pub(crate) fn path(&self) -> Option<&Path> {
        match &self.origin {
            Origin::File { path, .. } => Some(path),
            Origin::Live(_) | Origin::Derived => None,
        }
    }

    /// Returns where this source's run file is: beside its file, or beside the
    /// recording a live source is making; `None` for the built-in sample and
    /// for a live source that is not recording.
    pub(crate) fn run_file_path(&self) -> Option<PathBuf> {
        let data = match &self.origin {
            Origin::File { path, .. } => Some(path.as_path()),
            Origin::Live(info) => info
                .recording
                .as_ref()
                .map(|recording| recording.path.as_path()),
            Origin::Derived => None,
        };
        data.filter(|path| *path != Path::new(SAMPLE_PATH))
            .map(super::run::run_file_path)
    }

    /// Returns the file's size, or `None` for a live source.
    pub(crate) fn bytes(&self) -> Option<u64> {
        match &self.origin {
            Origin::File { bytes, .. } => Some(*bytes),
            Origin::Live(_) | Origin::Derived => None,
        }
    }

    /// Returns the connection's state, or `None` for a file.
    pub(crate) fn live_info(&self) -> Option<&LiveInfo> {
        match &self.origin {
            Origin::Live(info) => Some(info),
            Origin::File { .. } | Origin::Derived => None,
        }
    }

    /// Returns the connection's state for change, or `None` for a file.
    pub(crate) fn live_info_mut(&mut self) -> Option<&mut LiveInfo> {
        match &mut self.origin {
            Origin::Live(info) => Some(info),
            Origin::File { .. } | Origin::Derived => None,
        }
    }

    /// Returns whether this is a live connection.
    pub(crate) fn is_live(&self) -> bool {
        matches!(self.origin, Origin::Live(_))
    }

    /// Returns whether this is computed from other sources' channels.
    pub(crate) fn is_derived(&self) -> bool {
        matches!(self.origin, Origin::Derived)
    }

    /// Returns rows skipped plus cells unreadable: zero for a clean file.
    pub(crate) fn problems(&self) -> usize {
        self.skipped_rows + self.bad_cells
    }

    /// Returns the earliest to the latest sample in any channel, or `None`
    /// when no channel has a sample.
    pub(crate) fn span(&self) -> Option<TimeRange> {
        let spans = self.channels.iter().filter_map(Channel::time_span);
        let start = spans.clone().map(|span| *span.start()).min()?;
        let end = spans.map(|span| *span.end()).max()?;
        Some(start..=end)
    }

    /// Returns the name of the device the source was read with, live or
    /// recorded.
    pub(crate) fn device_name(&self) -> Option<&str> {
        match self.live_info() {
            Some(info) => info.device.as_ref().map(|(name, _)| name.as_str()),
            None => self.recorded.as_ref()?.device.as_deref(),
        }
    }

    /// Returns [`Source::span`] as the views show it, moved by the offset.
    pub(crate) fn aligned_span(&self) -> Option<TimeRange> {
        self.span()
            .map(|span| crate::state::align::shifted_range(&span, self.offset_ns))
    }

    /// Returns how much time the recording covers, from its earliest to its
    /// latest sample in any channel.
    pub(crate) fn duration(&self) -> Duration {
        let spans = self.channels.iter().filter_map(Channel::time_span);
        let start = spans.clone().map(|span| *span.start()).min();
        let end = spans.map(|span| *span.end()).max();
        match (start, end) {
            (Some(start), Some(end)) => end.duration_since(start),
            _ => Duration::ZERO,
        }
    }

    /// Returns how the time column was read: `"time_ms, milliseconds"` or
    /// `"date, ISO 8601"`.
    pub(crate) fn time_description(&self) -> String {
        if self.is_live() {
            return String::from("arrival time, this computer's clock");
        }
        let format = match self.time_format {
            TimeFormat::Number(TimeUnit::Seconds) => "seconds",
            TimeFormat::Number(TimeUnit::Milliseconds) => "milliseconds",
            TimeFormat::Number(TimeUnit::Microseconds) => "microseconds",
            TimeFormat::Number(TimeUnit::Nanoseconds) => "nanoseconds",
            TimeFormat::Iso8601 => "ISO 8601",
            TimeFormat::TimeOfDay => "time of day",
        };
        format!("{}, {format}", self.time_column)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use octant_origin::csv::{import, CsvOptions};
    use std::fmt::Write;

    /// The Linux lint `large_enum_variant` limits `Origin` and sees it only
    /// there (its platform types are larger); this keeps a Windows gate from
    /// letting the live variant grow back.
    #[test]
    fn origin_stays_small_because_the_live_info_is_boxed() {
        assert!(
            std::mem::size_of::<Origin>() <= 64,
            "Origin is {} bytes",
            std::mem::size_of::<Origin>()
        );
    }

    /// Builds a source from CSV `text`, named `name`.
    pub(crate) fn source(name: &str, text: &str) -> Source {
        let import = import(text.as_bytes(), &CsvOptions::new(name)).unwrap();
        Source::from_import(
            name.to_owned(),
            format!("{name}.csv"),
            PathBuf::from(format!("/data/{name}.csv")),
            u64::try_from(text.len()).unwrap(),
            import,
        )
    }

    /// Returns CSV text: `time_ms,pressure [bar],valve`, `rows` clean rows,
    /// then one row with an unreadable time and one with an unreadable
    /// pressure (one bad cell among many keeps the column numeric).
    pub(crate) fn with_problems(rows: usize) -> String {
        let mut text = String::from("time_ms,pressure [bar],valve\n");
        for row in 0..rows {
            let _ = writeln!(text, "{},{row}.5,{}", row * 10, row % 2);
        }
        text.push_str("bad,2,1\n");
        let _ = writeln!(text, "{},x,0", rows * 10);
        text
    }

    #[test]
    fn a_source_keeps_what_the_import_found() {
        let source = source("run", &with_problems(40));
        assert_eq!(source.channels.len(), 2);
        assert_eq!(source.rows, 41);
        assert_eq!(source.skipped_rows, 1);
        assert_eq!(source.bad_cells, 1);
        assert_eq!(source.problems(), 2);
        assert_eq!(source.time_description(), "time_ms, milliseconds");
    }

    #[test]
    fn the_duration_spans_every_channel() {
        let source = source("run", "time_s,a,b\n0,1,\n2,,3\n5,4,\n");
        assert_eq!(source.duration(), Duration::from_secs(5));
    }
}
