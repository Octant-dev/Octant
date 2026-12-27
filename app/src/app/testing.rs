//! # Application: Doors for Tests
//!
//! What the tests in `app/src/tests/` reach of the app beside its state:
//! commands run as a frame runs them, folders of their own, and what the
//! runners did.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/app/testing.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`OctantApp`] | methods | run a file or a live command, set the folders of recordings and device files, read what was opened, asked and timed |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`OctantApp`] |
//! | Used by | the GUI tests |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::OctantApp;
use crate::differences::Differences;
use crate::live::Kept;
use crate::requests::{FileCommand, LiveCommand};
use crate::settings::FolderKind;
use eframe::egui;
use std::path::{Path, PathBuf};
use std::time::Duration;

impl OctantApp {
    /// Returns where the dialogs were asked to start.
    pub(crate) fn files_dialog_starts(&self) -> &[(FolderKind, Option<PathBuf>)] {
        self.files.dialog_starts()
    }

    /// Returns the settings file this app reads and writes, if any.
    pub(crate) fn settings_path(&self) -> Option<&Path> {
        self.store.path()
    }

    /// Runs a live command, as the frame does.
    pub(crate) fn run_live(&mut self, command: LiveCommand, context: &egui::Context) {
        self.live.run(command, &mut self.state, context);
    }

    /// Makes recordings go in `folder`, so a test never writes in the user's
    /// own.
    pub(crate) fn set_recordings_folder(&mut self, folder: PathBuf) {
        self.live.keep_in(Kept::Recordings, folder);
    }

    /// Makes device files go in `folder`, so a test never touches the user's.
    pub(crate) fn set_devices_folder(&mut self, folder: PathBuf) {
        self.live.keep_in(Kept::Devices, folder);
    }

    /// Replaces how a difference is computed, for a test that holds it.
    pub(crate) fn differences(&mut self) -> &mut Differences {
        &mut self.differences
    }

    /// Runs a file command, as the frame does.
    pub(crate) fn run_files(&mut self, command: FileCommand, context: &egui::Context) {
        self.files.run(command, &mut self.state, context, None);
    }

    /// Returns how many workspace files are being written.
    pub(crate) fn saving_workspaces(&self) -> usize {
        self.files.saving_workspaces()
    }

    /// Returns how long applying the last workspace took.
    pub(crate) fn workspace_apply_time(&self) -> Option<Duration> {
        self.files.last_apply_time()
    }

    /// Returns how many live connections are open.
    pub(crate) fn live_open(&self) -> usize {
        self.live.open()
    }
}
