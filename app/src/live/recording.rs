//! # Recording
//!
//! The recordings of live sources. A recording belongs to a source, not to a
//! connection: it follows the source across a reconnect into the same file.
//! Each has a writer thread ([`Recorder`]) and a tap that the source's reader
//! is given, so no sample passes through the interface on its way to the file.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/live/recording.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Recordings::start`] | fn | records a source: gives the file its [`RunInfo`] (a new run id, the operator's name from the environment, the device file as it was read at connection, the samples decoded before) and the reader its tap |
//! | [`Recordings::ask`], [`Recordings::start_asked`], [`Recordings::is_asked`] | fn | the recordings asked for before their source was known, each started once it is; for one asked for with its connection, the reader holds what came before |
//! | [`Recordings::follow`] | fn | hands a recording to the connection that continues its source |
//! | [`Recordings::mark`] | fn | puts an event in the file; it never waits, and one the recorder cannot take is a Warning |
//! | [`Recordings::stop`] | fn | ends one, without waiting: the file gets its end and is made durable by its thread, and a later poll says so |
//! | [`Recordings::poll`] | fn | tells the state how each is doing and how those that ended did; ends those whose source is gone, reports those that failed |
//! | [`End`] | enum | why a recording ends |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Recorder`]; [`Connection`]; [`Folders`]; [`crate::recordings::create_recording_file`]; [`LiveEvent`] |
//! | Used by | [`super::Live`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::folders::{Folders, Kept};
use super::link::{find, Connection};
use crate::numbers::{bytes, count, counted};
use crate::state::{AppState, LiveEvent, LiveId, NoticeLevel, RecordingInfo};
use octant_origin::ingest::recorder::{wall_now, RecorderProgress};
use octant_origin::ingest::recording::SourceInfo;
use octant_origin::ingest::{Control, Recorder};
use octant_origin::run::{Event, RunId, RunInfo};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Why a recording ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    /// The user stopped it.
    Asked,
    /// Its source was removed.
    SourceRemoved,
}

/// A recording that runs: it belongs to a source and follows it across its
/// connections.
struct Active {
    /// The source's name.
    source: String,
    /// The source's latest connection: what the state keys its info by.
    id: LiveId,
    /// The writer thread.
    recorder: Recorder,
    /// The file.
    path: PathBuf,
    /// When it began.
    started: Instant,
    /// What the state was last told, to say only what changed.
    shown: Option<RecordingInfo>,
}

/// The recordings.
#[derive(Default)]
pub(super) struct Recordings {
    /// Those that run, one for each source at most.
    running: Vec<Active>,
    /// Those told to end, while their threads finish the files.
    ending: Vec<(Active, End)>,
    /// The connections to record once the state knows their source, each with
    /// whether from its first sample.
    asked: Vec<(LiveId, bool)>,
}

impl Recordings {
    /// Returns `true` when none runs and none is ending.
    pub(super) fn is_empty(&self) -> bool {
        self.running.is_empty() && self.ending.is_empty()
    }

    /// Returns `true` while the file of one is being finished.
    pub(super) fn is_ending(&self) -> bool {
        !self.ending.is_empty()
    }

    /// Returns `true` when the source called `name` is being recorded.
    pub(super) fn records(&self, name: &str) -> bool {
        self.running.iter().any(|item| item.source == name)
    }

    /// Asks for the source of the connection `id` to be recorded once the state
    /// knows it. `from_first`: its reader holds its samples until then.
    pub(super) fn ask(&mut self, id: LiveId, from_first: bool) {
        if !self.is_asked(id) {
            self.asked.push((id, from_first));
        }
    }

    /// Returns `true` when what the reader of the connection `id` holds is for
    /// a recording of its own that is still to start.
    pub(super) fn is_asked(&self, id: LiveId) -> bool {
        self.asked.iter().any(|(asked, _)| *asked == id)
    }

    /// Starts the recordings asked for before their source was known, each once the
    /// state knows its source. A recording that does not start lets the reader
    /// drop what it held.
    pub(super) fn start_asked(
        &mut self,
        connections: &[Connection],
        folders: &Folders,
        state: &mut AppState,
    ) {
        for (id, from_first) in std::mem::take(&mut self.asked) {
            let Some(connection) = find(connections, id) else {
                // It ended, or the state forgot it, before it had a source.
                continue;
            };
            // The layout may come before the first sample, which makes the source.
            if !state.live_layout_known(id) || state.live_source_name(id).is_none() {
                self.asked.push((id, from_first));
                continue;
            }
            self.start(id, from_first, connections, folders, state);
            if !self.running.iter().any(|item| item.id == id) {
                let _ = connection.link.control(Control::Release);
            }
        }
    }

    /// Starts recording the source the connection `id` feeds, to a file in the
    /// recordings folder, or says in a notice why not. `from_first`: its reader
    /// held everything since the connection began, so nothing came before.
    pub(super) fn start(
        &mut self,
        id: LiveId,
        from_first: bool,
        connections: &[Connection],
        folders: &Folders,
        state: &mut AppState,
    ) {
        let Some(name) = state.live_source_name(id) else {
            let text = "There is nothing to record yet.".to_owned();
            return state.notify_about_connection(NoticeLevel::Error, text, id);
        };
        if self.records(&name) {
            return;
        }
        let Some(connection) = find(connections, id) else {
            let text = format!("{name} is not connected, so it cannot be recorded.");
            return state.notify_about_connection(NoticeLevel::Error, text, id);
        };
        let run = RunInfo {
            run_id: RunId::new(),
            operator: operator_name(),
            device: connection.device_file.clone(),
            before_record: if from_first {
                0
            } else {
                state.live_decoded_samples(id)
            },
        };
        match begin(&name, connection, run.clone(), folders) {
            Ok((recording, warning)) => {
                if let Some(warning) = warning {
                    state.notify_about_connection(NoticeLevel::Warning, warning, id);
                }
                let _ = state.receive_live(LiveEvent::Run {
                    id,
                    info: Box::new(run),
                });
                self.running.push(recording);
            }
            Err(reason) => state.notify_about_connection(
                NoticeLevel::Error,
                format!("The recording of {name} did not start: {reason}."),
                id,
            ),
        }
    }

    /// Hands the recording of the source called `name` to `connection`, which
    /// continues the source; returns `false` when the source is not recorded.
    pub(super) fn follow(&mut self, name: &str, connection: &Connection) -> bool {
        let Some(recording) = self.running.iter_mut().find(|item| item.source == name) else {
            return false;
        };
        let Some(tap) = recording.recorder.tap() else {
            return false;
        };
        let _ = connection.link.control(Control::Record(tap));
        recording.id = connection.id;
        recording.shown = None;
        true
    }

    /// Hands a mark to the recording of the source whose latest connection
    /// is `id`. The recorder never waits: a mark it cannot take is lost, and
    /// a Warning says so. A mark it took is an event of the run.
    pub(super) fn mark(&self, id: LiveId, event: Event, state: &mut AppState) {
        let Some(recording) = self.running.iter().find(|item| item.id == id) else {
            return;
        };
        if recording.recorder.mark(event.clone()) {
            let _ = state.receive_live(LiveEvent::EventMarked { id, event });
        } else {
            state.notify(
                NoticeLevel::Warning,
                "A mark was not recorded: the recorder is busy.".to_owned(),
            );
        }
    }

    /// Ends the recording of the source whose latest connection is `id`: the
    /// reader stops sending, and the recorder's thread gives the file its end
    /// and makes it durable. Nothing waits for that: [`poll`](Self::poll) says
    /// where the file is once it is whole, and until then it counts as being
    /// recorded.
    pub(super) fn stop(
        &mut self,
        id: LiveId,
        end: End,
        connections: &[Connection],
        state: &mut AppState,
    ) {
        let Some(position) = self.running.iter().position(|item| item.id == id) else {
            // A recording that failed is not running; the id still clears it.
            // One that is ending clears itself.
            if !self.ending.iter().any(|(item, _)| item.id == id) {
                let _ = state.receive_live(LiveEvent::Recording { id, info: None });
            }
            return;
        };
        let mut recording = self.running.remove(position);
        if let Some(connection) = find(connections, id) {
            let _ = connection.link.control(Control::StopRecording);
        }
        recording.recorder.ask_to_stop();
        self.ending.push((recording, end));
    }

    /// Says of each recording whose file is finished where it is and what it
    /// holds.
    fn report_ended(&mut self, state: &mut AppState) {
        for (recording, end) in std::mem::take(&mut self.ending) {
            if !recording.recorder.is_finished() {
                self.ending.push((recording, end));
                continue;
            }
            // The source may be recorded again already, into another file.
            let id = recording.id;
            if !self.running.iter().any(|item| item.id == id) {
                let _ = state.receive_live(LiveEvent::Recording { id, info: None });
            }
            let (level, text) = ended_words(recording, end);
            state.notify_about_connection(level, text, id);
        }
    }

    /// Tells the state how each recording is doing, only when it changed, and
    /// how those that ended did; ends those whose source was removed, and
    /// reports those that failed.
    pub(super) fn poll(&mut self, connections: &[Connection], state: &mut AppState, now: Instant) {
        let removed: Vec<LiveId> = self
            .running
            .iter()
            .filter(|item| !state.has_source_named(&item.source))
            .map(|item| item.id)
            .collect();
        for id in removed {
            self.stop(id, End::SourceRemoved, connections, state);
        }
        for mut recording in std::mem::take(&mut self.running) {
            if recording.recorder.is_finished() {
                report_failure(recording, state, now);
                continue;
            }
            let progress = recording.recorder.progress();
            let info = info(
                &recording.path,
                &progress,
                now.saturating_duration_since(recording.started),
                None,
            );
            if recording.shown.as_ref() != Some(&info) {
                recording.shown = Some(info.clone());
                let _ = state.receive_live(LiveEvent::Recording {
                    id: recording.id,
                    info: Some(info),
                });
            }
            self.running.push(recording);
        }
        self.report_ended(state);
    }
}

impl Drop for Recordings {
    /// Asks every recorder to finish its file; each, dropped, then waits until
    /// it has, so they end together.
    fn drop(&mut self) {
        for recording in &mut self.running {
            recording.recorder.ask_to_stop();
        }
    }
}

/// Makes the file of a recording of the source `name`, with `run` in it, and
/// gives the reader of `connection` its tap. Returns the recording, with a
/// warning when the folder is not where it was expected; or why it did not
/// start.
fn begin(
    name: &str,
    connection: &Connection,
    run: RunInfo,
    folders: &Folders,
) -> Result<(Active, Option<String>), String> {
    let (folder, warning) = folders.get(Kept::Recordings)?;
    let wall = wall_now();
    let seconds = wall.as_nanos().div_euclid(1_000_000_000);
    let (path, file) = crate::recordings::create_recording_file(&folder, name, seconds)?;
    let facts = SourceInfo {
        name: name.to_owned(),
        description: connection.description.clone(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        started: wall,
    };
    let (recorder, tap) = Recorder::start_file(file, facts, run);
    if connection.link.control(Control::Record(tap)).is_err() {
        // Made a moment ago, for this recording alone: there is nothing in it.
        let _ = recorder.stop();
        let _ = std::fs::remove_file(&path);
        return Err("the connection is busy or ending".to_owned());
    }
    let recording = Active {
        source: name.to_owned(),
        id: connection.id,
        recorder,
        path,
        started: Instant::now(),
        shown: None,
    };
    Ok((recording, warning))
}

/// Returns what to say of `recording`, whose file is finished because of `end`.
fn ended_words(recording: Active, end: End) -> (NoticeLevel, String) {
    let report = recording.recorder.stop();
    let (source, file) = (recording.source, recording.path.display());
    let written = written(&report.progress);
    match (report.result, end) {
        (Ok(()), End::Asked) => (
            NoticeLevel::Info,
            format!("Recording of {source} stopped: {file} ({written})."),
        ),
        (Ok(()), End::SourceRemoved) => (
            NoticeLevel::Warning,
            format!("Recording of {source} ended, as its source was removed: {file} ({written})."),
        ),
        (Err(error), _) => (
            NoticeLevel::Error,
            format!(
                "Recording of {source} ended with an error ({error}): {file} holds what was \
                 written ({written})."
            ),
        ),
    }
}

/// Says that `recording`, whose recorder ended by itself, failed.
fn report_failure(recording: Active, state: &mut AppState, now: Instant) {
    let (source, path) = (recording.source, recording.path);
    let age = now.saturating_duration_since(recording.started);
    let report = recording.recorder.stop();
    let error = report
        .result
        .err()
        .unwrap_or_else(|| "the recorder ended".to_owned());
    let _ = state.receive_live(LiveEvent::Recording {
        id: recording.id,
        info: Some(info(&path, &report.progress, age, Some(error.clone()))),
    });
    state.notify(
        NoticeLevel::Error,
        format!(
            "Recording of {source} failed ({error}): {} holds what was written.",
            path.display()
        ),
    );
}

/// Returns what the state is told of the recording in `path` that has run for
/// `age`: in whole seconds, so that it is told only what changed.
fn info(
    path: &Path,
    progress: &RecorderProgress,
    age: Duration,
    error: Option<String>,
) -> RecordingInfo {
    RecordingInfo {
        path: path.to_path_buf(),
        bytes: progress.bytes,
        elapsed: Duration::from_secs(age.as_secs()),
        lost: progress.lost,
        error,
    }
}

/// Returns what a recording holds, in words.
fn written(progress: &RecorderProgress) -> String {
    let kept = format!(
        "{}, {}",
        bytes(progress.bytes),
        counted(progress.samples, "sample", "samples")
    );
    if progress.lost > 0 {
        format!("{kept}, {} lost", count(progress.lost))
    } else {
        kept
    }
}

/// Returns who is running Octant, as the system names them (`USERNAME` on
/// Windows, `USER` elsewhere), cut to what a run keeps; empty when it is not
/// known.
fn operator_name() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default()
        .chars()
        .take(crate::state::run::MAX_OPERATOR_CHARS)
        .collect()
}

#[cfg(test)]
mod tests;
