//! # Run Files
//!
//! Writes the run files the state asks for (a source's operator, notes and
//! events), each on a worker: one write of a file at a time, the latest
//! last ([`Writes`]).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/files/run_files.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`RunFiles::start`] | fn | writes what the state has queued (`AppState::take_run_saves`) |
//! | [`RunFiles::poll`] | fn | tells the state what could not be written |
//! | [`RunFiles::finish`] | fn | at exit: waits for the writes, and writes what waited, until a deadline |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::run_file::write`]; [`Writes`]; [`AppState`] |
//! | Used by | [`super::Files`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::writes::Writes;
use crate::paths::file_name;
use crate::state::{AppState, RunSave};
use eframe::egui;
use std::sync::Arc;
use std::time::Instant;

/// How a run file is written: what a worker calls.
type Writer = Arc<dyn Fn(&RunSave) -> Result<(), String> + Send + Sync>;

/// The run files being written.
pub(super) struct RunFiles {
    /// The writes that run and wait.
    writes: Writes<()>,
    /// How one is written.
    writer: Writer,
}

impl Default for RunFiles {
    fn default() -> Self {
        Self {
            writes: Writes::default(),
            writer: Arc::new(crate::run_file::write),
        }
    }
}

impl RunFiles {
    /// Replaces how a run file is written, such as by a test's slow disk.
    #[cfg(test)]
    pub(super) fn set_writer(&mut self, writer: Writer) {
        self.writer = writer;
    }

    /// Writes the run files the state has queued.
    pub(super) fn start(&mut self, state: &mut AppState, context: &egui::Context) {
        for save in state.take_run_saves() {
            self.save(save, context);
        }
    }

    /// Writes `save`, now or after the write of the same file that is running.
    fn save(&mut self, save: RunSave, context: &egui::Context) {
        let writer = Arc::clone(&self.writer);
        self.writes
            .start(save.path.clone(), move || writer(&save), context);
    }

    /// Tells the state which run files could not be written.
    pub(super) fn poll(&mut self, state: &mut AppState) {
        for (path, written) in self.writes.ended() {
            if let Err(reason) = written {
                state.run_save_failed(&format!(
                    "{} could not be written ({reason}).",
                    file_name(&path)
                ));
            }
        }
    }

    /// Waits for the files still being written, until `deadline`.
    pub(super) fn finish(&mut self, deadline: Instant) {
        self.writes.finish(deadline);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::run::RunChanges;
    use crate::tests::Folder;
    use octant_origin::run::RunId;
    use std::time::Duration;

    #[test]
    fn dropping_the_runner_writes_the_save_that_waited_behind_a_running_one() {
        let folder = Folder::new("run-write-at-exit");
        let path = folder.0.join("data.octrec.octrun");
        let context = egui::Context::default();
        let save = |text: &str| RunSave {
            source: "data".to_owned(),
            path: path.clone(),
            id: RunId::new(),
            changes: RunChanges {
                operator: Some(text.to_owned()),
                ..Default::default()
            },
        };
        let mut files = crate::files::testing::files();
        files.runs.set_writer(Arc::new(|save: &RunSave| {
            // A slow disk: the first write is still running at the exit.
            std::thread::sleep(Duration::from_millis(300));
            std::fs::write(&save.path, format!("{:?}", save.changes))
                .map_err(|error| error.to_string())
        }));
        for text in ["first", "second", "third"] {
            files.runs.save(save(text), &context);
        }
        assert_eq!(files.runs.writes.len(), 1, "one write for a file at a time");
        drop(files);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("third"), "only the latest: {text}");
    }
}
