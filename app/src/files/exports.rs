//! # Exports
//!
//! What the user writes out of Octant: a source as CSV, a plot as a picture,
//! the terminal's lines. Each asks where to save, then writes on a worker; how
//! it ended is a notice. Cancelling a dialog changes nothing.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/files/exports.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Exports::csv`], [`Exports::cancel_csv`] | fn | a source, whole or its visible range ([`crate::export`]); its progress is in the status bar |
//! | [`Exports::picture`] | fn | a plot: asks the dock for what it paints, and writes that as PNG or SVG ([`crate::picture`]) |
//! | [`Exports::terminal`] | fn | the terminal's lines as text |
//! | [`Exports::poll`] | fn | tells the state how each is doing |
//! | [`Exports::finish`] | fn | at exit: waits for the pictures and the text still being written, until a deadline; a CSV export is cancelled and leaves no file |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Dialogs`]; [`Export`]; [`crate::picture`]; [`crate::disk::replace`]; [`Worker`]; [`AppState`] |
//! | Used by | [`super::Files`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::dialogs::{Dialogs, Saved};
use crate::export::{Export, Finished};
use crate::numbers::counted;
use crate::paths::file_name;
use crate::picture;
use crate::state::{AppState, ExportStatus, NoticeLevel, ViewId};
use crate::worker::Worker;
use eframe::egui;
use std::path::PathBuf;
use std::time::Instant;

/// What a worker writes in one go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Written {
    /// A plot as a picture.
    Picture,
    /// The terminal's lines.
    Terminal,
}

impl Written {
    /// Returns the words for a file that was written, and for one that was not.
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::Picture => ("Exported the plot", "The plot was not exported"),
            Self::Terminal => ("Saved the terminal", "The terminal was not saved"),
        }
    }
}

/// A file being written.
struct Writing {
    /// What it holds.
    what: Written,
    /// The file.
    path: PathBuf,
    /// Answers when it is written.
    worker: Worker<Result<(), String>>,
}

/// A picture whose plot is still to be painted.
struct AskedPicture {
    /// The plot.
    view: ViewId,
    /// The file to write.
    path: PathBuf,
    /// Its kind.
    format: picture::Format,
    /// Where the plot is painted.
    context: egui::Context,
}

/// The files being written out.
#[derive(Default)]
pub(super) struct Exports {
    /// Sources being written as CSV.
    csv: Vec<Export>,
    /// The picture waiting for its plot to be painted.
    asked: Option<AskedPicture>,
    /// Pictures and text being written.
    writing: Vec<Writing>,
}

impl Exports {
    /// Asks where to write the source `name` as CSV, whole or only the
    /// `visible` range, and starts writing it. The channels are cloned once
    /// the path is chosen, so a live source exports what it holds then, and a
    /// cancelled dialog copies nothing.
    pub(super) fn csv(
        &mut self,
        (name, visible): (&str, bool),
        dialogs: &mut Dialogs,
        window: Option<&eframe::Frame>,
        state: &mut AppState,
        context: &egui::Context,
    ) {
        let Some(at) = state
            .sources()
            .iter()
            .position(|source| source.name == name)
        else {
            return;
        };
        if self.csv.iter().any(|export| export.source == name) {
            state.notify(
                NoticeLevel::Error,
                format!("{name} is already being exported."),
            );
            return;
        }
        let Some(mut path) = dialogs.save(Saved::Export, &format!("{name}.csv"), window) else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("csv");
        }
        if self.csv.iter().any(|export| export.path == path) {
            state.notify(
                NoticeLevel::Error,
                format!(
                    "{} is already being written by another export.",
                    path.display()
                ),
            );
            return;
        }
        // The visible range is in the views' times; the file holds the
        // source's own.
        let range = state
            .time()
            .filter(|_| visible)
            .map(|time| crate::state::align::own_range(time.visible(), state.source_offset(name)))
            .map(|range| (*range.start(), *range.end()));
        // A snapshot: the channels share every chunk, so no sample is copied.
        let channels = state.sources()[at].channels.clone();
        self.csv.push(Export::start(
            name.to_owned(),
            channels,
            range,
            path,
            context,
        ));
        self.report_csv(state);
    }

    /// Stops the CSV export of the source `name`.
    pub(super) fn cancel_csv(&self, name: &str) {
        for export in self.csv.iter().filter(|export| export.source == name) {
            export.cancel();
        }
    }

    /// Asks where to write the picture of the plot `view`, and asks the dock
    /// for what it paints; [`poll`](Self::poll) writes it.
    pub(super) fn picture(
        &mut self,
        view: ViewId,
        dialogs: &mut Dialogs,
        window: Option<&eframe::Frame>,
        state: &AppState,
        context: &egui::Context,
    ) {
        let Some(plot) = state.views().get(view) else {
            return;
        };
        let suggestion = picture::file_name(&plot.title);
        let Some(mut path) = dialogs.save(Saved::Picture, &suggestion, window) else {
            return;
        };
        let format = picture::Format::of(&path).unwrap_or_else(|| {
            // A name such as `run.2` keeps its dot.
            path.as_mut_os_string().push(".png");
            picture::Format::Png
        });
        picture::request(context, view);
        self.asked = Some(AskedPicture {
            view,
            path,
            format,
            context: context.clone(),
        });
    }

    /// Starts writing the picture asked for, once its plot was painted.
    fn write_picture(&mut self, state: &mut AppState) {
        let Some(asked) = self.asked.take() else {
            return;
        };
        let Some(painted) = picture::take(&asked.context) else {
            if state.views().get(asked.view).is_some() {
                self.asked = Some(asked);
            } else {
                picture::forget(&asked.context);
                state.notify(
                    NoticeLevel::Error,
                    "The plot was not exported: it was removed first.".to_owned(),
                );
            }
            return;
        };
        let format = asked.format;
        self.write(
            Written::Picture,
            asked.path,
            &asked.context,
            move || match format {
                picture::Format::Svg => Ok(painted.svg().into_bytes()),
                picture::Format::Png => painted.png(),
            },
        );
    }

    /// Asks where to save the terminal's lines, and writes them.
    pub(super) fn terminal(
        &mut self,
        dialogs: &mut Dialogs,
        window: Option<&eframe::Frame>,
        state: &AppState,
        context: &egui::Context,
    ) {
        let Some((source, text)) = state.terminal_file_text() else {
            return;
        };
        let suggestion = format!("{source}_terminal.txt");
        if let Some(path) = dialogs.save(Saved::Terminal, &suggestion, window) {
            self.write(Written::Terminal, path, context, || Ok(text.into_bytes()));
        }
    }

    /// Writes `what`, which `bytes` makes, to `path` on a worker.
    fn write(
        &mut self,
        what: Written,
        path: PathBuf,
        context: &egui::Context,
        bytes: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
    ) {
        let target = path.clone();
        self.writing.push(Writing {
            what,
            path,
            worker: Worker::start("octant-write", context, move || {
                crate::disk::replace(&target, &bytes()?)
            }),
        });
    }

    /// Tells the state how each export is doing, and what became of those that
    /// ended.
    pub(super) fn poll(&mut self, state: &mut AppState) {
        self.csv.retain(|export| {
            let finished = export.finished();
            if let Some(finished) = &finished {
                let (level, text) = csv_words(export, finished);
                state.notify(level, text);
            }
            finished.is_none()
        });
        self.report_csv(state);
        self.write_picture(state);
        self.writing.retain(|writing| {
            let Some(answer) = writing.worker.answer() else {
                return true;
            };
            let (written, not_written) = writing.what.words();
            let shown = writing.path.display();
            match answer.and_then(|written| written) {
                Ok(()) => state.notify(NoticeLevel::Info, format!("{written} to {shown}.")),
                Err(reason) => state.notify(
                    NoticeLevel::Error,
                    format!("{not_written} to {shown}: {reason}."),
                ),
            }
            false
        });
    }

    /// Hands the state the running CSV exports and their progress.
    fn report_csv(&self, state: &mut AppState) {
        let status = self.csv.iter().map(|export| {
            let (done, total) = export.progress();
            ExportStatus {
                source: export.source.clone(),
                file: file_name(&export.path),
                done,
                total,
            }
        });
        state.set_exports(status.collect());
    }

    /// Waits, until `deadline`, for the files still being written.
    pub(super) fn finish(&mut self, deadline: Instant) {
        for writing in std::mem::take(&mut self.writing) {
            writing.worker.see_out(&file_name(&writing.path), deadline);
        }
    }
}

/// Returns what to say of `export`, which ended as `finished`.
fn csv_words(export: &Export, finished: &Finished) -> (NoticeLevel, String) {
    let (source, file) = (&export.source, file_name(&export.path));
    match finished {
        Finished::Written { rows, samples } => (
            NoticeLevel::Info,
            format!(
                "Exported {source} to {}: {}, {}.",
                export.path.display(),
                counted(*rows, "row", "rows"),
                counted(*samples, "sample", "samples"),
            ),
        ),
        Finished::Cancelled => (
            NoticeLevel::Info,
            format!("The export of {source} to {file} was cancelled; no file was left."),
        ),
        Finished::Failed(reason) => (
            NoticeLevel::Error,
            format!("The export of {source} to {file} failed: {reason}."),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;
    use std::time::Duration;

    #[test]
    fn dropping_the_runner_waits_for_the_files_still_being_written() {
        let folder = Folder::new("written-at-exit");
        let (text, picture) = (folder.0.join("sim.txt"), folder.0.join("plot.svg"));
        let context = egui::Context::default();
        let mut files = crate::files::testing::files();
        for (what, path) in [(Written::Terminal, &text), (Written::Picture, &picture)] {
            files.exports.write(what, path.clone(), &context, || {
                // Slow work: it is still running at the exit.
                std::thread::sleep(Duration::from_millis(300));
                Ok(b"a line".to_vec())
            });
        }
        drop(files);
        for path in [&text, &picture] {
            assert_eq!(std::fs::read_to_string(path).unwrap(), "a line");
        }
    }

    #[test]
    fn a_file_whose_writer_dies_is_said() {
        let folder = Folder::new("writer-dies");
        let context = egui::Context::default();
        let mut state = AppState::default();
        let mut exports = Exports::default();
        let path = folder.0.join("sim.txt");
        exports.write(Written::Terminal, path, &context, || {
            std::panic::resume_unwind(Box::new("said by the test"))
        });
        crate::tests::wait_until("the notice", || {
            exports.poll(&mut state);
            state
                .notices()
                .first()
                .map(|_| ())
                .ok_or("none yet".to_owned())
        });
        let notice = &state.notices()[0];
        assert_eq!(notice.level, NoticeLevel::Error);
        assert!(notice.text.starts_with("The terminal was not saved to "));
    }
}
