//! # Files Testing
//!
//! How a test runs file commands: with paths it chooses, no dialog of the
//! system's, and workers it can hold.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/files/testing.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Files::with_picker`] | fn | a runner whose files to open are chosen by a function; every other dialog is cancelled |
//! | [`Files::with_save_picker`], [`Files::with_export_picker`], [`Files::with_terminal_picker`], [`Files::with_picture_picker`] | fn | how a path to save to is chosen |
//! | [`Files::with_workspace_reader`] | fn | how a workspace is read, such as by one that waits |
//! | [`Files::dialog_starts`], [`Files::last_apply_time`] | fn | what a test looks at |
//! | [`files`], [`run`] | fn | a runner that chooses nothing; a command run until every load has finished |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Files`]; [`super::dialogs`] |
//! | Used by | the tests of the files, and the GUI tests |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::dialogs::{Dialogs, Saved};
use super::workspaces::{WorkspaceReader, WorkspaceWriter};
use super::Files;
use crate::requests::FileCommand;
use crate::settings::FolderKind;
use crate::state::AppState;
use eframe::egui;
use std::path::PathBuf;
use std::time::Duration;

/// Chooses files to open.
type Picker = Box<dyn FnMut(Option<&eframe::Frame>) -> Option<Vec<PathBuf>>>;

/// Chooses where to save, given a suggested name.
type SavePicker = Box<dyn FnMut(Option<&eframe::Frame>, &str) -> Option<PathBuf>>;

impl Files {
    /// Creates the runner with `picker` choosing the files to open.
    pub(crate) fn with_picker(picker: Picker) -> Self {
        Self::with_dialogs(Dialogs::choosing(picker))
    }

    /// Lets `picker` choose where the workspace is saved.
    #[must_use]
    pub(crate) fn with_save_picker(self, picker: SavePicker) -> Self {
        self.with_saved(Saved::Workspace, picker)
    }

    /// Lets `picker` choose where a CSV export goes.
    #[must_use]
    pub(crate) fn with_export_picker(self, picker: SavePicker) -> Self {
        self.with_saved(Saved::Export, picker)
    }

    /// Lets `picker` choose where the terminal's lines go.
    #[must_use]
    pub(crate) fn with_terminal_picker(self, picker: SavePicker) -> Self {
        self.with_saved(Saved::Terminal, picker)
    }

    /// Lets `picker` choose where a plot's picture goes.
    #[must_use]
    pub(crate) fn with_picture_picker(self, picker: SavePicker) -> Self {
        self.with_saved(Saved::Picture, picker)
    }

    /// Lets `picker` choose where `what` is saved.
    fn with_saved(mut self, what: Saved, picker: SavePicker) -> Self {
        self.dialogs.choose_save(what, picker);
        self
    }

    /// Replaces how a workspace file is read, such as by a reader that waits.
    #[must_use]
    pub(crate) fn with_workspace_reader(mut self, reader: WorkspaceReader) -> Self {
        self.workspace_reader = reader;
        self
    }

    /// Replaces how a workspace file is written, such as by a slow disk.
    #[must_use]
    pub(crate) fn with_workspace_writer(mut self, writer: WorkspaceWriter) -> Self {
        self.workspace_writer = writer;
        self
    }

    /// Returns where each dialog was asked to start, oldest first.
    pub(crate) fn dialog_starts(&self) -> &[(FolderKind, Option<PathBuf>)] {
        self.dialogs.starts()
    }

    /// Returns how many workspace files are being written.
    pub(crate) fn saving_workspaces(&self) -> usize {
        self.saves.len()
    }

    /// Returns how long applying the last workspace took.
    pub(crate) fn last_apply_time(&self) -> Option<Duration> {
        self.last_apply
    }
}

/// Returns a runner whose dialogs are all cancelled.
pub(super) fn files() -> Files {
    Files::with_picker(Box::new(|_| None))
}

/// Runs `command` and waits until every load and save has finished.
pub(super) fn run(files: &mut Files, state: &mut AppState, command: FileCommand) {
    let context = egui::Context::default();
    files.run(command, state, &context, None);
    crate::tests::wait_until("the loads to finish", || {
        files.poll(state);
        let open = state.opening().len() + files.saves.len() + files.templates.len();
        if open == 0 && state.pending_workspace().is_none() {
            Ok(())
        } else {
            Err(format!("{open} loads and saves still run"))
        }
    });
}
