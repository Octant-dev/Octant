//! # Workspaces
//!
//! Opening and saving the workspace file, `.octant`.
//!
//! A workspace is read, bounded and parsed on a worker, as a recording is; the
//! result comes back through [`Files::poll`] and is applied in one step:
//! [`LoadEvent::WorkspaceOpened`] and a load for each of its recordings, under
//! their saved names, by relative path first and then path; or a refusal. Until
//! then the state is as it was, live and usable, and the Sources panel and the
//! top bar say a workspace is opening.
//!
//! - A second workspace cancels the first: only the worker of the last one
//!   asked for is listened to, and the files that waited behind the first go
//!   with it.
//! - A file asked for while a workspace is being read (the Open dialog, a drop,
//!   the sample, the command line) waits behind it, since started at once it
//!   would be lost when the workspace replaces the state. Applied: the files
//!   start in the order asked, after the workspace's own recordings, into the
//!   new state. Refused: they start into the state as it is. A file's source
//!   name is chosen when it starts, not when it was asked for. The panel shows
//!   each waiting file as it shows a loading one.
//! - Loads already running keep running; they are given up only when the
//!   workspace is applied, so a refused workspace costs them nothing.
//!
//! Saving writes the file whole or not at all ([`crate::disk`]).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/files/workspaces.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Files::open_workspace`] | fn | starts reading a workspace file |
//! | [`Files::read_workspace_for`], [`Purpose`] | fn, enum | the same, to open it or for its layout alone |
//! | [`Files::poll_workspace`] | fn | applies it, or says why not, and starts what waited behind it |
//! | [`Files::wait_behind_workspace`] | fn | makes a file wait for the workspace being read |
//! | [`Files::save`], [`Files::save_as`] | fn | starts saving the workspace: to its file, or to one asked for |
//! | [`Files::poll_saves`] | fn | tells the state that it is saved, or why not |
//! | [`Files::save_template`], [`Files::poll_templates`] | fn | starts writing one view as a template, a workspace of that view alone; says how it went |
//! | [`is_workspace`], [`WORKSPACE_EXTENSION`] | fn, const | whether a path names a workspace, `.octant` |
//! | [`read_workspace`], [`MAX_WORKSPACE_BYTES`] | fn, const | what the worker that opens one does, and the largest file it reads |
//! | [`write_workspace`] | fn | what the worker that saves one does |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`WorkspaceDocument`]; `loads`; [`crate::disk::replace`]; [`Worker`]; [`AppState`] |
//! | Used by | [`Files::run`]; [`crate::app::OctantApp`] (which dropped files are workspaces) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::dialogs::Saved;
use super::{import, loads, Files};
use crate::paths::file_name;
use crate::state::source::SAMPLE_PATH;
use crate::state::{AppState, LoadError, LoadEvent, PendingWorkspace, ViewId};
use crate::worker::Worker;
use crate::workspace_file::{SavedSource, WorkspaceDocument};
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

/// The extension of a workspace file.
pub(super) const WORKSPACE_EXTENSION: &str = "octant";

/// The file name the Save dialog suggests before a workspace has one.
const DEFAULT_WORKSPACE_FILE: &str = "workspace.octant";

/// The largest workspace file Octant reads, in bytes (64 MiB); a larger file
/// is refused unread.
pub(crate) const MAX_WORKSPACE_BYTES: u64 = 64 * 1024 * 1024;

/// What a worker read of a workspace file: its canonical path and the parsed
/// document.
pub(crate) struct ReadWorkspace {
    /// The workspace file's canonical path.
    pub(crate) canonical: PathBuf,
    /// What it holds.
    pub(crate) document: WorkspaceDocument,
}

/// How a workspace file is read and parsed: what a worker thread calls.
pub(super) type WorkspaceReader =
    Arc<dyn Fn(&Path) -> Result<ReadWorkspace, LoadError> + Send + Sync>;

/// How a workspace is written, and where it then is: what a worker thread calls.
pub(super) type WorkspaceWriter =
    Arc<dyn Fn(&Path, WorkspaceDocument) -> Result<PathBuf, String> + Send + Sync>;

/// The file the workspace is being saved to: it becomes the workspace's once it
/// is written.
pub(super) struct Saving {
    /// The file.
    path: PathBuf,
    /// To set the window's title then.
    context: egui::Context,
}

/// A file asked for while a workspace opens, kept until that is settled.
pub(super) enum Waiting {
    /// A file at this path, checked when it starts.
    File(PathBuf),
    /// The built-in sample.
    Sample,
}

/// What a workspace file is read for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Purpose {
    /// To open it.
    Open,
    /// To arrange the open data as its own is.
    Layout,
    /// To show the open data in views like its own, beside this one.
    Template(ViewId),
}

/// The workspace being read, and what waits behind it.
pub(super) struct Opening {
    /// What it is read for.
    purpose: Purpose,
    /// The workspace file's name, for messages.
    file: String,
    /// Answers with what the file holds. The worker of a workspace that
    /// another one replaced goes with it, unheard.
    worker: Worker<Result<ReadWorkspace, LoadError>>,
    /// The files asked for meanwhile, in the order asked.
    waiting: Vec<Waiting>,
    /// To open the recordings and set the title when the result is applied.
    context: egui::Context,
    /// When it was asked for, for the time it logs.
    asked: Instant,
}

impl Files {
    /// Starts reading the workspace file at `path`. The state stays as it is,
    /// live and usable, until the result is applied by
    /// [`poll_workspace`](Self::poll_workspace). A workspace still being read
    /// is cancelled, and the files that waited behind it.
    pub(super) fn open_workspace(
        &mut self,
        path: &Path,
        state: &mut AppState,
        context: &egui::Context,
    ) {
        self.read_workspace_for(Purpose::Open, path, state, context);
    }

    /// Starts reading the workspace file at `path` for `purpose`, the same way.
    pub(super) fn read_workspace_for(
        &mut self,
        purpose: Purpose,
        path: &Path,
        state: &mut AppState,
        context: &egui::Context,
    ) {
        if let Some(cancelled) = self.workspace.take() {
            tracing::info!(
                file = %cancelled.file,
                waiting = cancelled.waiting.len(),
                "a workspace was cancelled by a newer one"
            );
        }
        let file = file_name(path);
        let (target, reader) = (path.to_path_buf(), Arc::clone(&self.workspace_reader));
        self.workspace = Some(Opening {
            purpose,
            worker: Worker::start(&format!("open {file}"), context, move || reader(&target)),
            file,
            waiting: Vec::new(),
            context: context.clone(),
            asked: Instant::now(),
        });
        self.report_workspace(state);
    }

    /// Tells the state which workspace is being read and which files wait.
    fn report_workspace(&self, state: &mut AppState) {
        let pending = self.workspace.as_ref().map(|opening| PendingWorkspace {
            file: opening.file.clone(),
            waiting: opening
                .waiting
                .iter()
                .map(|waiting| match waiting {
                    Waiting::File(path) => file_name(path),
                    Waiting::Sample => loads::SAMPLE_FILE.to_owned(),
                })
                .collect(),
        });
        state.receive(LoadEvent::WorkspacePending(pending));
    }

    /// Makes `waiting` wait behind the workspace being read and returns
    /// `true`; returns `false`, and does nothing, when none is being read.
    pub(super) fn wait_behind_workspace(&mut self, waiting: Waiting, state: &mut AppState) -> bool {
        let Some(opening) = &mut self.workspace else {
            return false;
        };
        opening.waiting.push(waiting);
        self.report_workspace(state);
        true
    }

    /// Applies the workspace being read, once it is, in one step: the state
    /// resets to the document and its recordings start loading, or the refusal
    /// is said and the state stays. Either way the files that waited behind it
    /// start next, in the order asked, so that they land in the state the
    /// workspace left.
    pub(super) fn poll_workspace(&mut self, state: &mut AppState) {
        let Some(opening) = self.workspace.take() else {
            return;
        };
        let Some(answer) = opening.worker.answer() else {
            self.workspace = Some(opening);
            return;
        };
        match answer.unwrap_or_else(|reason| Err(LoadError::Unreadable(reason))) {
            Ok(read) if opening.purpose == Purpose::Layout => {
                state.receive(LoadEvent::LayoutRead {
                    file: opening.file,
                    document: Box::new(read.document),
                });
            }
            Ok(read) if let Purpose::Template(beside) = opening.purpose => {
                state.receive(LoadEvent::TemplateRead {
                    file: opening.file,
                    document: Box::new(read.document),
                    beside,
                });
            }
            Ok(read) => {
                let begun = Instant::now();
                let path = read.canonical.clone();
                self.apply_workspace(read, state, &opening.context);
                #[cfg(test)]
                {
                    self.last_apply = Some(begun.elapsed());
                }
                tracing::info!(
                    path = %path.display(),
                    ms = opening.asked.elapsed().as_millis(),
                    apply_ms = begun.elapsed().as_millis(),
                    "workspace opened"
                );
            }
            Err(reason) => {
                state.receive(LoadEvent::WorkspacePending(None));
                tracing::warn!(file = %opening.file, reason = %reason, "workspace not opened");
                state.receive(LoadEvent::Refused {
                    file: opening.file,
                    reason,
                });
            }
        }
        for waiting in opening.waiting {
            match waiting {
                Waiting::File(path) => self.open(&path, state, &opening.context),
                Waiting::Sample => self.open_sample(state, &opening.context),
            }
        }
    }

    /// Resets the state to the workspace `read` and starts loading its
    /// recordings.
    fn apply_workspace(
        &mut self,
        read: ReadWorkspace,
        state: &mut AppState,
        context: &egui::Context,
    ) {
        // Loads still running belong to the state being replaced, and so does
        // a save: its file is written, but is not this workspace's.
        self.loads.clear();
        self.saving = None;
        let folder = read.canonical.parent().map(Path::to_path_buf);
        let sources = read.document.sources.clone();
        set_title(context, &read.canonical);
        state.receive(LoadEvent::WorkspaceOpened {
            path: read.canonical,
            document: Box::new(read.document),
        });
        for saved in &sources {
            self.reopen(saved, folder.as_deref(), state, context);
        }
    }

    /// Starts loading the recording `saved` describes, under its saved name:
    /// the built-in sample, or the file found by its relative path (from
    /// `folder`, the workspace file's folder) or else its path.
    fn reopen(
        &mut self,
        saved: &SavedSource,
        folder: Option<&Path>,
        state: &mut AppState,
        context: &egui::Context,
    ) {
        if saved.path == SAMPLE_PATH {
            self.start_sample(saved.name.clone(), state, context);
            return;
        }
        let relative = folder
            .zip(saved.relative_path.as_deref())
            .map(|(folder, relative)| folder.join(relative));
        let path = PathBuf::from(&saved.path);
        let given = path.clone();
        let find = move || {
            let mut candidates = relative.iter().chain(std::iter::once(&given));
            let found = candidates.find_map(|candidate| import::check(candidate).ok());
            found.ok_or_else(|| LoadError::Unreadable(format!("not found at {}", given.display())))
        };
        self.start_file((path, saved.name.clone()), find, state, context);
    }

    /// Saves the workspace to its file, or asks for one when it has none.
    pub(super) fn save(
        &mut self,
        window: Option<&eframe::Frame>,
        state: &AppState,
        context: &egui::Context,
    ) {
        let saving = self.saving.as_ref().map(|saving| saving.path.as_path());
        match saving.or(state.workspace()).map(Path::to_path_buf) {
            Some(path) => self.save_to(path, state, context),
            None => self.save_as(window, state, context),
        }
    }

    /// Asks where to save the workspace, then saves it there. Cancelling
    /// changes nothing.
    pub(super) fn save_as(
        &mut self,
        window: Option<&eframe::Frame>,
        state: &AppState,
        context: &egui::Context,
    ) {
        let suggestion = state
            .workspace()
            .map_or_else(|| DEFAULT_WORKSPACE_FILE.to_owned(), file_name);
        let Some(mut path) = self.dialogs.save(Saved::Workspace, &suggestion, window) else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension(WORKSPACE_EXTENSION);
        }
        self.save_to(path, state, context);
    }

    /// Starts writing the workspace as it is now to `path`.
    fn save_to(&mut self, path: PathBuf, state: &AppState, context: &egui::Context) {
        let document = WorkspaceDocument::capture(state);
        let (target, writer) = (path.clone(), Arc::clone(&self.workspace_writer));
        let work = move || writer(&target, document);
        self.saves.start(path.clone(), work, context);
        self.saving = Some(Saving {
            path,
            context: context.clone(),
        });
    }

    /// Asks where to save the view `view` as a template, then starts writing it
    /// there. Cancelling, or a view that shows no channel, changes nothing.
    pub(super) fn save_template(
        &mut self,
        view: ViewId,
        window: Option<&eframe::Frame>,
        state: &AppState,
        context: &egui::Context,
    ) {
        let Some(document) = WorkspaceDocument::template_of(state, view) else {
            return;
        };
        let title = document.views.first().map_or("", |view| &view.title);
        let suggestion = format!("{title}.{WORKSPACE_EXTENSION}");
        let Some(mut path) = self.dialogs.save(Saved::Template, &suggestion, window) else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension(WORKSPACE_EXTENSION);
        }
        let (target, writer) = (path.clone(), Arc::clone(&self.workspace_writer));
        self.templates
            .start(path, move || writer(&target, document), context);
    }

    /// Tells the state which templates were written, or why not.
    pub(super) fn poll_templates(&mut self, state: &mut AppState) {
        for (path, written) in self.templates.ended() {
            let (file, refused) = (file_name(&path), written.err());
            if let Some(reason) = &refused {
                tracing::warn!(%file, %reason, "template not saved");
            }
            state.receive(LoadEvent::TemplateSaved { file, refused });
        }
    }

    /// Tells the state which file the workspace was saved to, or why it was
    /// not.
    pub(super) fn poll_saves(&mut self, state: &mut AppState) {
        for (path, written) in self.saves.ended() {
            // The file asked for last is the workspace's, unless another
            // workspace was opened meanwhile.
            let saving = self.saving.take_if(|saving| saving.path == path);
            match (written, saving) {
                (Ok(saved), Some(saving)) => {
                    set_title(&saving.context, &saved);
                    state.receive(LoadEvent::WorkspaceSaved { path: saved });
                }
                (Ok(_), None) => {}
                (Err(reason), _) => {
                    let file = file_name(&path);
                    tracing::warn!(%file, %reason, "workspace not saved");
                    state.receive(LoadEvent::WorkspaceNotSaved { file, reason });
                }
            }
        }
    }
}

/// Writes `document` to `path`, whole or not at all, and returns the path
/// resolved: what a worker does, because a slow or unreachable drive would stall
/// the interface.
pub(super) fn write_workspace(path: &Path, document: WorkspaceDocument) -> Result<PathBuf, String> {
    let begun = Instant::now();
    let folder = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let document = match folder.canonicalize() {
        Ok(folder) => document.beside(&folder),
        Err(_) => document,
    };
    crate::disk::replace(path, document.to_json().as_bytes())?;
    let saved = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    tracing::info!(
        path = %saved.display(),
        ms = begun.elapsed().as_millis(),
        "workspace saved"
    );
    Ok(saved)
}

/// Returns `true` when `path` names a workspace file, by its extension
/// (compared without case).
pub(crate) fn is_workspace(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(WORKSPACE_EXTENSION))
}

/// Reads and parses the workspace file at `path`: what a worker does. The
/// path is made canonical here, not on the interface thread, because a slow
/// or unreachable drive would stall it.
pub(crate) fn read_workspace(path: &Path) -> Result<ReadWorkspace, LoadError> {
    let canonical = path
        .canonicalize()
        .map_err(|error| LoadError::Unreadable(error.to_string()))?;
    let too_large = || LoadError::NotAWorkspace("it is too large to be a workspace".to_owned());
    // A workspace is a few kilobytes: refuse a huge file unread.
    let meta =
        std::fs::metadata(&canonical).map_err(|error| LoadError::Unreadable(error.to_string()))?;
    if meta.len() > MAX_WORKSPACE_BYTES {
        return Err(too_large());
    }
    // Read through a bound as well: the file may have grown since the
    // check, or be a pipe that never ends.
    let text = std::fs::File::open(&canonical)
        .and_then(|file| read_bounded(file, MAX_WORKSPACE_BYTES))
        .map_err(|error| LoadError::Unreadable(error.to_string()))?
        .ok_or_else(too_large)?;
    let document = WorkspaceDocument::from_json(&text)
        .map_err(|error| LoadError::NotAWorkspace(error.to_string()))?;
    let document = match canonical.parent() {
        Some(folder) => document.found_from(folder),
        None => document,
    };
    Ok(ReadWorkspace {
        canonical,
        document,
    })
}

/// Puts the workspace file's name in the window's title.
fn set_title(context: &egui::Context, workspace: &Path) {
    context.send_viewport_cmd(egui::ViewportCommand::Title(format!(
        "{} \u{2014} Octant",
        file_name(workspace)
    )));
}

/// Reads all of `reader` as text, or returns `None` when it holds more than
/// `cap` bytes: at most `cap + 1` are ever read, so no reader can be read
/// without a bound.
fn read_bounded(reader: impl std::io::Read, cap: u64) -> std::io::Result<Option<String>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    reader.take(cap + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > cap {
        return Ok(None);
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
}

#[cfg(test)]
mod tests;
