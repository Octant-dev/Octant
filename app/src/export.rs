//! # Export
//!
//! Writes a source's channels to a CSV file on a worker thread (D16): the
//! channels are a snapshot taken when the export starts, so a live source
//! exports what it held then and goes on filling; the file is written to a
//! temporary name beside the chosen one and renamed when it is whole, so a
//! cancelled or failed export leaves nothing behind. The worker reports how
//! many samples it has written, and stops when asked.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/export.rs` | Entry | Arturo de los Rios | 2026-11-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Export`] | struct | a running export: [`Export::start`], [`Export::progress`], [`Export::cancel`], [`Export::finished`] |
//! | [`Finished`] | enum | how it ended: written (rows, samples), cancelled, or failed |
//! | `Drop for Export` | trait impl | cancels the worker and joins it, so the `.part` file is gone |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`part_path`]; `octant_origin::csv::export`, [`octant_origin::Channel`]; [`Worker`] |
//! | Used by | [`crate::files`] (starts one for the Export to CSV command and hands its end to the state) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::disk::part_path;
use crate::worker::Worker;
use eframe::egui;
use octant_origin::csv::{self, ExportError};
use octant_origin::{Channel, Timestamp};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The most an export that was stopped is waited for: it stops at its next
/// report, but the disk may be busy with what it wrote.
const LONGEST_END: Duration = Duration::from_secs(60);

/// How an export ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Finished {
    /// The file is written: its rows and samples.
    Written {
        /// Rows, the header not counted.
        rows: u64,
        /// Samples.
        samples: u64,
    },
    /// The user stopped it; no file was left.
    Cancelled,
    /// It failed; says why. No file was left.
    Failed(String),
}

/// The counters the worker and the interface share.
#[derive(Debug, Default)]
struct Shared {
    /// Samples written.
    done: AtomicU64,
    /// Samples to write.
    total: AtomicU64,
    /// Set to stop it.
    cancel: AtomicBool,
}

/// An export running on a worker thread.
#[derive(Debug)]
pub(crate) struct Export {
    /// The name of the source being exported.
    pub(crate) source: String,
    /// The file it writes, once it is whole.
    pub(crate) path: PathBuf,
    /// What the worker reports.
    shared: Arc<Shared>,
    /// Answers with its end.
    worker: Worker<Finished>,
}

impl Export {
    /// Starts writing `channels` (a snapshot), over `range` if given, to
    /// `path`. `context` is asked to repaint as the work goes on and when it
    /// ends.
    pub(crate) fn start(
        source: String,
        channels: Vec<Channel>,
        range: Option<(Timestamp, Timestamp)>,
        path: PathBuf,
        context: &egui::Context,
    ) -> Self {
        let shared = Arc::new(Shared::default());
        let (counters, target, frames) = (Arc::clone(&shared), path.clone(), context.clone());
        let worker = Worker::start("octant-export", context, move || {
            write(&channels, range, &target, &counters, &frames)
        });
        Self {
            source,
            path,
            shared,
            worker,
        }
    }

    /// Returns the samples written and the samples to write (`0` until the
    /// worker has counted them).
    pub(crate) fn progress(&self) -> (u64, u64) {
        (
            self.shared.done.load(Ordering::Relaxed),
            self.shared.total.load(Ordering::Relaxed),
        )
    }

    /// Asks the worker to stop; it does at its next report.
    pub(crate) fn cancel(&self) {
        self.shared.cancel.store(true, Ordering::Relaxed);
    }

    /// Returns how it ended, once it has.
    pub(crate) fn finished(&self) -> Option<Finished> {
        let answer = self.worker.answer()?;
        Some(answer.unwrap_or_else(Finished::Failed))
    }
}

impl Drop for Export {
    /// Stops the worker and waits for it, so that closing the app during an
    /// export leaves no `.part` file: the worker removes it when it stops.
    fn drop(&mut self) {
        self.cancel();
        let _ = self.worker.wait(Instant::now() + LONGEST_END);
    }
}

/// Writes the file: to a temporary name, renamed when whole.
fn write(
    channels: &[Channel],
    range: Option<(Timestamp, Timestamp)>,
    path: &std::path::Path,
    shared: &Shared,
    context: &egui::Context,
) -> Finished {
    let temporary = part_path(path);
    let mut file = match std::fs::File::create(&temporary) {
        Ok(file) => file,
        Err(error) => return Finished::Failed(format!("{} ({error})", path.display())),
    };
    let refs: Vec<&Channel> = channels.iter().collect();
    let mut report = |done: u64, total: u64| {
        shared.done.store(done, Ordering::Relaxed);
        shared.total.store(total, Ordering::Relaxed);
        context.request_repaint();
        !shared.cancel.load(Ordering::Relaxed)
    };
    let result = csv::export(&refs, range, &mut file, &mut report).and_then(|outcome| {
        file.sync_all()
            .map_err(ExportError::Io)
            .and_then(|()| {
                drop(file);
                std::fs::rename(&temporary, path).map_err(ExportError::Io)
            })
            .map(|()| outcome)
    });
    match result {
        Ok(outcome) => Finished::Written {
            rows: outcome.rows,
            samples: outcome.samples,
        },
        Err(error) => {
            let _ = std::fs::remove_file(&temporary);
            match error {
                ExportError::Cancelled => Finished::Cancelled,
                ExportError::Io(error) => Finished::Failed(error.to_string()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::wait_until;
    use crate::tests::Folder;
    use octant_origin::ChannelId;

    fn wait(export: &Export) -> Finished {
        let mut finished = None;
        wait_until("the export to finish", || {
            finished = export.finished();
            if finished.is_some() {
                Ok(())
            } else {
                Err(format!("{} of its rows written", export.progress().0))
            }
        });
        finished.expect("the wait ended with the export finished")
    }

    fn channels(samples: i64) -> Vec<Channel> {
        let id = ChannelId::parse("s/a").unwrap();
        vec![Channel::float(
            id,
            (0..samples).map(|n| (Timestamp::from_nanos(n), n as f64)),
        )]
    }

    #[test]
    fn a_file_is_written_whole_and_renamed_and_progress_reaches_the_total() {
        let folder = Folder::new("export-whole");
        let path = folder.0.join("a.csv");
        let export = Export::start(
            "s".to_owned(),
            channels(150_000),
            None,
            path.clone(),
            &egui::Context::default(),
        );
        assert_eq!(
            wait(&export),
            Finished::Written {
                rows: 150_000,
                samples: 150_000
            }
        );
        assert_eq!(export.progress(), (150_000, 150_000));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("time [ns],a\n0,0.0\n1,1.0\n"));
        assert!(!part_path(&path).exists());
    }

    #[test]
    fn a_cancelled_export_leaves_no_file() {
        let folder = Folder::new("export-cancel");
        let path = folder.0.join("a.csv");
        let export = Export::start(
            "s".to_owned(),
            channels(5_000_000),
            None,
            path.clone(),
            &egui::Context::default(),
        );
        export.cancel();
        assert_eq!(wait(&export), Finished::Cancelled);
        assert!(!path.exists());
        assert!(!part_path(&path).exists());
    }

    #[test]
    fn dropping_a_running_export_stops_it_and_leaves_no_part_file() {
        let folder = Folder::new("export-drop");
        let path = folder.0.join("a.csv");
        let part = part_path(&path);
        let export = Export::start(
            "s".to_owned(),
            channels(20_000_000),
            None,
            path.clone(),
            &egui::Context::default(),
        );
        // Wait until the worker has made its part file.
        wait_until("the export to begin", || {
            if part.exists() || export.progress().0 > 0 {
                Ok(())
            } else {
                Err("no part file and no rows yet".to_owned())
            }
        });
        drop(export);
        assert!(!part.exists(), "the part file is gone");
        assert!(!path.exists(), "no file was written");
    }

    #[test]
    fn a_folder_that_is_not_there_is_a_failure_with_the_path() {
        let path = std::env::temp_dir().join("octant-no-such-folder-9/a.csv");
        let export = Export::start(
            "s".to_owned(),
            channels(10),
            None,
            path,
            &egui::Context::default(),
        );
        assert!(matches!(wait(&export), Finished::Failed(text) if text.contains("a.csv")));
    }
}
