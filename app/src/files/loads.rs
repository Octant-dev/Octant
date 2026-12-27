//! # Loads
//!
//! Opening files: each is given a name no other source has, and is looked for,
//! checked and loaded on a worker of its own, so several open at once and the
//! window stays responsive, even when a file is on a drive that does not answer.
//! A file is checked against its canonical path, so the same file is never open
//! twice, even through two different paths.
//!
//! The built-in sample (`app/assets/samples/hop_test.csv`, embedded in the
//! binary) loads the same way, from its bytes instead of a file, under the
//! reserved path [`SAMPLE_PATH`]; opening it twice says it is already open.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/files/loads.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Files::open_all`] | fn | opens what a dialog, a drop or the command line named: workspaces, scenes, recordings |
//! | [`Files::start_file`], [`Files::start_sample`] | fn | a load under a name already chosen: a workspace's recordings |
//! | [`Files::poll_loads`] | fn | hands the finished loads to the state |
//! | [`OPEN_EXTENSIONS`] | const | the file types Octant opens |
//! | [`is_scene`], [`SCENE_ENDING`] | fn, const | whether a path names a scene file, `.scene.toml`, which opens as a 3D view |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `import` (what the worker does); [`Worker`]; [`AppState`] |
//! | Used by | [`Files::run`]; `workspaces` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{import, workspaces, Files};
use crate::paths::file_name;
use crate::state::source::SAMPLE_PATH;
use crate::state::views::SceneView;
use crate::state::{
    AppState, Intent, LoadError, LoadEvent, LoadId, Place, Source, SplitAxis, ViewKind,
};
use crate::worker::Worker;
use eframe::egui;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The file types Octant opens, by extension, compared without case.
pub(super) const OPEN_EXTENSIONS: [&str; 4] = ["csv", "tsv", "txt", "octrec"];

/// How the name of a scene file ends.
pub(crate) const SCENE_ENDING: &str = ".scene.toml";

/// The built-in sample recording, embedded in the binary.
pub(super) const SAMPLE: &[u8] = include_bytes!("../../assets/samples/hop_test.csv");

/// The sample's file name, as the user sees it.
pub(super) const SAMPLE_FILE: &str = "hop_test.csv";

/// The base of the sample's source name.
const SAMPLE_NAME: &str = "hop_test";

/// One load running on a worker.
pub(super) struct Load {
    /// The load.
    id: LoadId,
    /// Answers with the source, or why there is none.
    worker: Worker<Result<Source, LoadError>>,
}

/// Work that makes a source, given its name and its file name.
type Work = Box<dyn FnOnce(String, String) -> Result<Source, LoadError> + Send>;

impl Files {
    /// Opens each of `paths`: a workspace file as a workspace, anything else
    /// with [`open`](Self::open).
    pub(super) fn open_all(
        &mut self,
        paths: Vec<PathBuf>,
        state: &mut AppState,
        context: &egui::Context,
    ) {
        for path in paths {
            if workspaces::is_workspace(&path) {
                self.open_workspace(&path, state, context);
            } else {
                self.open(&path, state, context);
            }
        }
    }

    /// Opens the file at `path`: a scene file as a 3D view beside the active
    /// one; a recording starts loading. While a workspace is being read the
    /// file waits behind it instead, and is named when it starts.
    pub(super) fn open(&mut self, path: &Path, state: &mut AppState, context: &egui::Context) {
        if self.wait_behind_workspace(workspaces::Waiting::File(path.to_path_buf()), state) {
            return;
        }
        if is_scene(path) {
            let beside = Place::Split(state.views().active().id, SplitAxis::Row);
            open_scene(path, beside, state);
            return;
        }
        let path = whole(path);
        let name = state.unique_name(&import::base_name(&path));
        let given = path.clone();
        self.start_file((path, name), move || import::check(&given), state, context);
    }

    /// Starts loading a recording under the source name `name`. The load looks
    /// for it with `find`, which answers with its canonical path; until then it
    /// is the file at `path`.
    pub(super) fn start_file(
        &mut self,
        (path, name): (PathBuf, String),
        find: impl FnOnce() -> Result<PathBuf, LoadError> + Send + 'static,
        state: &mut AppState,
        context: &egui::Context,
    ) {
        let recorded = state.files_being_recorded().map(Path::to_path_buf);
        let recorded: Vec<PathBuf> = recorded.collect();
        let open = state.sources().iter().filter_map(Source::path);
        let open: Vec<PathBuf> = open.map(Path::to_path_buf).collect();
        let work: Work = Box::new(move |name, file| {
            let path = find()?;
            // Said before the file is read; the state looks again at the end,
            // for a file that opened meanwhile.
            if open.contains(&path) {
                return Err(LoadError::AlreadyOpen);
            }
            let mut recorded = recorded.iter();
            if recorded.any(|file| file.canonicalize().is_ok_and(|file| file == path)) {
                return Err(LoadError::StillRecording);
            }
            import::open(path, name, file)
        });
        self.start((file_name(&path), path, name), work, state, context);
    }

    /// Starts loading the built-in sample recording, which goes through the
    /// same import as a file's bytes.
    pub(super) fn open_sample(&mut self, state: &mut AppState, context: &egui::Context) {
        if self.wait_behind_workspace(workspaces::Waiting::Sample, state) {
            return;
        }
        let name = state.unique_name(SAMPLE_NAME);
        self.start_sample(name, state, context);
    }

    /// Starts loading the built-in sample under the source name `name`.
    pub(super) fn start_sample(
        &mut self,
        name: String,
        state: &mut AppState,
        context: &egui::Context,
    ) {
        let path = PathBuf::from(SAMPLE_PATH);
        let location = path.clone();
        let work: Work = Box::new(move |name, file| {
            import::import_bytes(SAMPLE.to_vec(), name, file, location, Instant::now())
        });
        self.start((SAMPLE_FILE.to_owned(), path, name), work, state, context);
    }

    /// Starts a load of the recording called `file` at `path` under the
    /// source name `name`, unless that path is already open. `work` runs on a
    /// worker.
    fn start(
        &mut self,
        (file, path, name): (String, PathBuf, String),
        work: Work,
        state: &mut AppState,
        context: &egui::Context,
    ) {
        let refused = if state.holds(&path) {
            Some(LoadError::AlreadyOpen)
        } else if state.recordings_held() >= crate::workspace_file::MAX_SOURCES {
            Some(LoadError::TooManyRecordings)
        } else {
            None
        };
        if let Some(reason) = refused {
            state.receive(LoadEvent::Refused { file, reason });
            return;
        }
        let id = LoadId(self.next_load);
        self.next_load += 1;
        state.receive(LoadEvent::Started {
            id,
            name: name.clone(),
            file: file.clone(),
            path,
        });
        let worker = Worker::start(&format!("open {file}"), context, move || {
            let label = file.clone();
            let result = work(name, file);
            if let Err(error) = &result {
                tracing::warn!(file = %label, reason = %error, "not opened");
            }
            result
        });
        self.loads.push(Load { id, worker });
    }

    /// Hands every finished load to the state.
    pub(super) fn poll_loads(&mut self, state: &mut AppState) {
        self.loads.retain(|load| {
            let Some(answer) = load.worker.answer() else {
                return true;
            };
            let result = answer.unwrap_or_else(|reason| Err(LoadError::Unreadable(reason)));
            state.receive(LoadEvent::Finished {
                id: load.id,
                result: result.map(Box::new),
            });
            false
        });
    }
}

/// Returns `true` when `path` names a scene file: `….scene.toml`,
/// compared without case.
fn is_scene(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.to_ascii_lowercase().ends_with(SCENE_ENDING))
}

/// Returns `path` from the root of its drive on, without asking the drive.
fn whole(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Shows the scene file `path` in a 3D view at `place`.
pub(super) fn open_scene(path: &Path, place: Place, state: &mut AppState) {
    state.apply(Intent::AddView {
        // The whole path, so that a workspace finds the file again.
        kind: ViewKind::Scene(SceneView::new(whole(path))),
        place,
    });
}

#[cfg(test)]
mod tests;
