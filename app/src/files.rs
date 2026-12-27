//! # Files
//!
//! Carries out what the user asks to be done with files ([`FileCommand`]):
//! shows the dialogs, opens recordings, workspaces and scenes, and writes what
//! is saved or exported. Everything that may take time runs on a worker
//! ([`crate::worker`]), and [`Files::poll`] hands what the workers answered to
//! the state, as [`LoadEvent`](crate::state::LoadEvent)s and notices.
//!
//! This file holds the runner; each kind of work is a file of its own under
//! `files/`.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/files.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Files`] | struct | runs commands and the work they start |
//! | [`Files::new`] | fn | with the system's dialogs |
//! | [`Files::run`] | fn | carries out one command |
//! | [`Files::poll`] | fn | applies the workspace a worker has read, hands the finished loads to the state, and says how saves and exports ended |
//! | [`Files::save_run_files`] | fn | writes the run files the state has queued |
//! | [`Files::folders`], [`Files::set_folders`] | fn | the folder each dialog starts in: that of the last path it returned, set from the settings at start and read back by the app to remember it |
//! | `Drop for Files` | impl | waits at exit for what is still being written, for at most 2 s in all (LLR-853, LLR-1031) |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | the parts below; [`AppState`] |
//! | Used by | [`crate::app::OctantApp`] (owns one, runs the commands the regions push, polls every frame) |
//!
//! ## The parts
//!
//! | File | What it does |
//! |---|---|
//! | `dialogs` | the system's dialogs, and the folder each starts in |
//! | `loads` | opens files: named, then checked and loaded on workers |
//! | `import` | what a worker does to open one |
//! | `workspaces` | opens and saves the workspace |
//! | `exports` | writes sources, plots and the terminal's lines out |
//! | `run_files` | writes the run files |
//! | `writes` | one write of a file at a time, the latest last |
//!
//! ## Opening a file
//!
//! ```mermaid
//! sequenceDiagram
//!     autonumber
//!     participant UI as a region
//!     participant App as OctantApp
//!     participant Files
//!     participant Worker
//!     participant State as AppState
//!     UI->>App: Open(paths), ChooseFiles → the Open dialog, or OpenSample
//!     App->>Files: run(command)
//!     Files->>State: receive(Started), name made unique
//!     Files->>Worker: find, check, read and parse
//!     Note over Worker: refused: a folder, another type, a file already open
//!     Worker-->>Files: the source, or why not; asks for a frame
//!     App->>Files: poll(), next frame
//!     Files->>State: receive(Finished)
//! ```
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod dialogs;
mod exports;
pub(crate) mod import;
mod loads;
mod run_files;
pub(crate) mod workspaces;
mod writes;

use crate::requests::FileCommand;
use crate::settings::Folders;
use crate::state::{AppState, Place};
use crate::worker::EXIT_WAIT;
use dialogs::Dialogs;
use eframe::egui;
use exports::Exports;
use loads::Load;
use run_files::RunFiles;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use workspaces::{Opening, Purpose, Saving, WorkspaceReader, WorkspaceWriter};
use writes::Writes;

/// Runs file commands and the work they start.
pub(crate) struct Files {
    /// How paths are chosen.
    dialogs: Dialogs,
    /// Loads still running.
    loads: Vec<Load>,
    /// The id the next load gets.
    next_load: u64,
    /// The workspace being read, if one is.
    workspace: Option<Opening>,
    /// How a workspace file is read on a worker.
    workspace_reader: WorkspaceReader,
    /// Workspace files being written: answers where each then is.
    saves: Writes<PathBuf>,
    /// The file the workspace is being saved to, if it is.
    saving: Option<Saving>,
    /// Templates being written.
    templates: Writes<PathBuf>,
    /// How a workspace file is written on a worker.
    workspace_writer: WorkspaceWriter,
    /// How long applying the last workspace took, for the timing test.
    #[cfg(test)]
    last_apply: Option<std::time::Duration>,
    /// Sources, plots and terminal lines being written out.
    exports: Exports,
    /// Run files being written.
    runs: RunFiles,
}

impl Drop for Files {
    fn drop(&mut self) {
        let deadline = Instant::now() + EXIT_WAIT;
        self.saves.finish(deadline);
        self.templates.finish(deadline);
        self.runs.finish(deadline);
        self.exports.finish(deadline);
    }
}

impl Files {
    /// Creates the runner with the system's dialogs.
    pub(crate) fn new() -> Self {
        Self::with_dialogs(Dialogs::system())
    }

    /// Creates the runner with `dialogs` choosing the paths.
    fn with_dialogs(dialogs: Dialogs) -> Self {
        Self {
            dialogs,
            loads: Vec::new(),
            next_load: 0,
            workspace: None,
            workspace_reader: Arc::new(workspaces::read_workspace),
            saves: Writes::default(),
            saving: None,
            templates: Writes::default(),
            workspace_writer: Arc::new(workspaces::write_workspace),
            #[cfg(test)]
            last_apply: None,
            exports: Exports::default(),
            runs: RunFiles::default(),
        }
    }

    /// Returns the folder each kind of dialog starts in.
    pub(crate) fn folders(&self) -> Folders {
        self.dialogs.folders().clone()
    }

    /// Makes each kind of dialog start in the folder of `folders`, such as
    /// the ones the settings file remembered.
    pub(crate) fn set_folders(&mut self, folders: Folders) {
        self.dialogs.set_folders(folders);
    }

    /// Carries out `command`, reporting each file's start or refusal to
    /// `state`. The dialogs belong to `window` when given; `context` is
    /// asked for a frame when a worker answers. The dialogs are shown here, the
    /// documented exception to the UI thread never blocking
    /// (`docs/ARCHITECTURE.md`, D16); every file is read and written on a
    /// worker.
    pub(crate) fn run(
        &mut self,
        command: FileCommand,
        state: &mut AppState,
        context: &egui::Context,
        window: Option<&eframe::Frame>,
    ) {
        match command {
            FileCommand::ChooseFiles => {
                let paths = self.dialogs.files(window);
                self.open_all(paths, state, context);
            }
            FileCommand::ChooseScene(view) => {
                for path in self.dialogs.scene(window) {
                    loads::open_scene(&path, Place::Tab(view), state);
                }
            }
            FileCommand::Open(paths) => self.open_all(paths, state, context),
            FileCommand::OpenSample => self.open_sample(state, context),
            FileCommand::OpenWorkspace(path) => self.open_workspace(&path, state, context),
            FileCommand::ChooseLayout => {
                for path in self.dialogs.layout(window) {
                    self.read_workspace_for(Purpose::Layout, &path, state, context);
                }
            }
            FileCommand::ChooseTemplate(view) => {
                for path in self.dialogs.template(window) {
                    self.read_workspace_for(Purpose::Template(view), &path, state, context);
                }
            }
            FileCommand::SaveTemplate(view) => self.save_template(view, window, state, context),
            FileCommand::SaveWorkspace => self.save(window, state, context),
            FileCommand::SaveWorkspaceAs => self.save_as(window, state, context),
            FileCommand::ExportCsv { source, visible } => {
                let dialogs = &mut self.dialogs;
                self.exports
                    .csv((&source, visible), dialogs, window, state, context);
            }
            FileCommand::CancelExport(source) => self.exports.cancel_csv(&source),
            FileCommand::ExportPicture(view) => {
                self.exports
                    .picture(view, &mut self.dialogs, window, state, context);
            }
            FileCommand::SaveTerminal => {
                self.exports
                    .terminal(&mut self.dialogs, window, state, context);
            }
        }
    }

    /// Writes the run files the state has queued, each on a worker.
    pub(crate) fn save_run_files(&mut self, state: &mut AppState, context: &egui::Context) {
        self.runs.start(state, context);
    }

    /// Hands what the workers answered to `state`.
    pub(crate) fn poll(&mut self, state: &mut AppState) {
        self.poll_saves(state);
        self.poll_templates(state);
        self.poll_workspace(state);
        self.exports.poll(state);
        self.runs.poll(state);
        self.poll_loads(state);
    }
}

#[cfg(test)]
mod testing;
