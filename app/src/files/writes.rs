//! # Writes
//!
//! Files being written on workers, one write of a file at a time. A later write
//! of the same file waits, and of those that wait only the latest is done: two
//! workers never write the same temporary file, and the last edit wins.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/files/writes.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Writes::start`] | fn | writes a file, now or after the write of it that is running |
//! | [`Writes::ended`] | fn | how the writes that ended went; starts those that waited |
//! | [`Writes::finish`] | fn | at exit: waits for the writes, and does what waited, until a deadline |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Worker`] |
//! | Used by | `run_files`, `workspaces`; [`super::Files`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::paths::file_name;
use crate::worker::Worker;
use eframe::egui;
use std::path::PathBuf;
use std::time::Instant;

/// What a worker does to write a file: returns what is known of it once it is
/// written, or why it is not.
type Work<T> = Box<dyn FnOnce() -> Result<T, String> + Send>;

/// A file being written, and the write that follows.
struct Write<T> {
    /// The file.
    path: PathBuf,
    /// Answers when it is written.
    worker: Worker<Result<T, String>>,
    /// A later write of the same file, held until this one ends.
    next: Option<Work<T>>,
    /// To ask for a frame when the next one is written.
    context: egui::Context,
}

impl<T: Send + 'static> Write<T> {
    /// Starts `work` on a worker.
    fn start(path: PathBuf, work: Work<T>, context: egui::Context) -> Self {
        Self {
            path,
            worker: Worker::start("octant-save", &context, work),
            next: None,
            context,
        }
    }

    /// Starts the write that waited, once this one has ended.
    fn follow(self) -> Option<Self> {
        let next = self.next?;
        Some(Self::start(self.path, next, self.context))
    }
}

/// The files being written.
pub(super) struct Writes<T> {
    /// One for each file.
    running: Vec<Write<T>>,
}

impl<T> Default for Writes<T> {
    fn default() -> Self {
        Self {
            running: Vec::new(),
        }
    }
}

impl<T: Send + 'static> Writes<T> {
    /// Does `work`, which writes the file at `path`: now, or after the write of
    /// the same file that is running, in place of one that waits for it.
    pub(super) fn start(
        &mut self,
        path: PathBuf,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
        context: &egui::Context,
    ) {
        let work: Work<T> = Box::new(work);
        match self.running.iter_mut().find(|write| write.path == path) {
            Some(running) => running.next = Some(work),
            None => self.running.push(Write::start(path, work, context.clone())),
        }
    }

    /// Returns each file that is no longer being written, and how its last
    /// write went. One that another follows is not told of: the one after it
    /// says how the file is.
    pub(super) fn ended(&mut self) -> Vec<(PathBuf, Result<T, String>)> {
        let mut ended = Vec::new();
        for write in std::mem::take(&mut self.running) {
            match write.worker.answer() {
                None => self.running.push(write),
                Some(_) if write.next.is_some() => self.running.extend(write.follow()),
                Some(answer) => ended.push((write.path, answer.and_then(|written| written))),
            }
        }
        ended
    }

    /// Waits for the files still being written and does what waited behind
    /// them, until `deadline`: what is past that is given up.
    pub(super) fn finish(&mut self, deadline: Instant) {
        for write in std::mem::take(&mut self.running) {
            let file = file_name(&write.path);
            // Never two threads on one file: what waited follows the other.
            if write.worker.see_out(&file, deadline) {
                if let Some(next) = write.follow() {
                    next.worker.see_out(&file, deadline);
                }
            }
        }
    }

    /// The number of files being written.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.running.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn the_latest_write_of_a_file_follows_the_running_one_and_says_how_it_went() {
        let context = egui::Context::default();
        let mut writes = Writes::default();
        let (release, held) = channel::<()>();
        let (done, order) = channel();
        let write = |number: u32, answer: Result<u32, String>| {
            let done = done.clone();
            move || {
                done.send(number).unwrap();
                answer
            }
        };
        let first = write(1, Err("a full disk".to_owned()));
        let path = PathBuf::from("a.txt");
        let work = move || {
            held.recv().unwrap();
            first()
        };
        writes.start(path.clone(), work, &context);
        writes.start(path.clone(), write(2, Ok(2)), &context);
        writes.start(path.clone(), write(3, Ok(3)), &context);
        assert_eq!(writes.len(), 1, "one write of a file at a time");
        assert!(writes.ended().is_empty());
        release.send(()).unwrap();
        let mut ended = Vec::new();
        crate::tests::wait_until("the writes to end", || {
            ended.extend(writes.ended());
            if writes.len() == 0 {
                Ok(())
            } else {
                Err("still writing".to_owned())
            }
        });
        assert_eq!(ended, [(path, Ok(3))], "the first is not told of");
        assert_eq!(order.try_iter().collect::<Vec<_>>(), [1, 3]);
    }
}
