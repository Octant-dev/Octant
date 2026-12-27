//! # Worker
//!
//! One piece of work on a thread of its own, and where its answer arrives.
//! The interface never waits for a file, a port or a long computation (D16):
//! it starts a [`Worker`], and looks at each frame whether it has answered.
//!
//! A worker always answers: with what the work returned, or with why there is
//! none, when the thread could not be started or stopped (a panic) before its
//! end. So whoever asks has one failure to tell, in one place. A frame is asked
//! for whenever an answer is there to be read, a failure included.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/worker.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Worker::start`] | fn | runs a function on a thread of its own, which is given a name |
//! | [`Worker::answer`] | fn | the answer, once it is there: never waits |
//! | [`Worker::wait`] | fn | the answer, waited for until a deadline |
//! | [`Worker::see_out`] | fn | at the app's exit: waits for a file to be written, and logs one that was not |
//! | [`EXIT_WAIT`] | const | how long an exit waits at most |
//! | [`STOPPED`] | const | what is said of a thread that ended without an answer |
//! | [`Listing`], [`Asked`] | enum, struct | a list read by a worker when it is asked for (the serial ports, the device files), and what is known of it meanwhile |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std::thread`, `std::sync::mpsc`; `egui::Context` (to ask for a frame) |
//! | Used by | [`crate::files`] (loads, workspaces, run files, pictures, the terminal's text, differences); [`crate::live`] (the ports, remembering a device); [`crate::devices`] (the device files); the Connect form; [`crate::drawing`] ([`STOPPED`]) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use eframe::egui;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The most the app waits at its exit for the files that are being written, in
/// each part of it that writes some.
pub(crate) const EXIT_WAIT: Duration = Duration::from_secs(2);

/// Said when the thread ended without an answer.
pub(crate) const STOPPED: &str = "the thread stopped before its end";

/// Work running on a thread of its own.
#[derive(Debug)]
pub(crate) struct Worker<T> {
    /// Where the answer arrives.
    receiver: Receiver<Result<T, String>>,
}

/// Asks for a frame when it goes: when the thread ends, however it ends.
struct Wake(egui::Context);

impl Drop for Wake {
    fn drop(&mut self) {
        self.0.request_repaint();
    }
}

impl<T: Send + 'static> Worker<T> {
    /// Runs `work` on a thread called `name`; `context` is asked for a frame
    /// when it ends. A thread that cannot be started is an answer too.
    pub(crate) fn start(
        name: &str,
        context: &egui::Context,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Self {
        let (sender, receiver) = mpsc::channel();
        let (answer, wake) = (sender.clone(), Wake(context.clone()));
        let started = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                // Dropped in the opposite order: the frame is asked for once
                // the answer, or the end of the channel, is there to be read.
                let _wake = wake;
                let answer = answer;
                // Nobody may be left to tell: the app may have closed.
                let _ = answer.send(Ok(work()));
            });
        if let Err(error) = started {
            let _ = sender.send(Err(format!("the thread did not start: {error}")));
        }
        Self { receiver }
    }
}

impl<T> Worker<T> {
    /// Returns the answer, once, when it is there; `None` until then. An
    /// error is why there is none.
    pub(crate) fn answer(&self) -> Option<Result<T, String>> {
        match self.receiver.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(STOPPED.to_owned())),
        }
    }

    /// Returns the answer, waiting for it until `deadline`; `None` when it
    /// had not come by then.
    pub(crate) fn wait(&self, deadline: Instant) -> Option<Result<T, String>> {
        let left = deadline.saturating_duration_since(Instant::now());
        match self.receiver.recv_timeout(left) {
            Ok(answer) => Some(answer),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(Err(STOPPED.to_owned())),
        }
    }
}

impl<T> Worker<Result<T, String>> {
    /// Waits at the app's exit, until `deadline`, for `file` to be written: the
    /// thread would end with the app, and what the user asked for would not be
    /// there. Logs what went wrong, since no window is left to say it, and
    /// returns whether the thread is done with the file.
    pub(crate) fn see_out(&self, file: &str, deadline: Instant) -> bool {
        let answer = self.wait(deadline);
        let ended = answer.is_some();
        match answer.map(|answer| answer.and_then(|written| written)) {
            Some(Ok(_)) => {}
            Some(Err(reason)) => tracing::warn!(%file, %reason, "a file was not written at exit"),
            None => tracing::warn!(%file, "a file was still being written at exit"),
        }
        ended
    }
}

/// What is known of a list a worker reads.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Listing<T> {
    /// Not asked for yet.
    Idle,
    /// Asked for; the answer has not come.
    Loading,
    /// What was found: shared, so that a frame that shows it copies nothing.
    Found(Arc<[T]>),
    /// It could not be read; says why.
    Failed(String),
}

impl<T> Clone for Listing<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Idle => Self::Idle,
            Self::Loading => Self::Loading,
            Self::Found(found) => Self::Found(Arc::clone(found)),
            Self::Failed(reason) => Self::Failed(reason.clone()),
        }
    }
}

/// A list read by a worker each time it is asked for. No frame waits for it.
#[derive(Debug)]
pub(crate) struct Asked<T> {
    /// What was last said.
    listing: Listing<T>,
    /// The worker whose answer is awaited.
    worker: Option<Worker<Result<Vec<T>, String>>>,
}

impl<T> Default for Asked<T> {
    fn default() -> Self {
        Self {
            listing: Listing::Idle,
            worker: None,
        }
    }
}

impl<T> Asked<T> {
    /// Returns what is known of the list, taking in the answer if it has come.
    pub(crate) fn listing(&mut self) -> Listing<T> {
        if let Some(answer) = self.worker.as_ref().and_then(Worker::answer) {
            self.worker = None;
            self.listing = match answer.and_then(|found| found) {
                Ok(found) => Listing::Found(found.into()),
                Err(reason) => Listing::Failed(reason),
            };
        }
        self.listing.clone()
    }

    /// Says what the list holds, in place of the answer awaited: a test asks
    /// neither the system nor the user's folders.
    #[cfg(test)]
    pub(crate) fn set(&mut self, listing: Listing<T>) {
        self.listing = listing;
        self.worker = None;
    }

    /// Forgets the list, so that whoever shows it asks again; one that is
    /// being read is still awaited.
    pub(crate) fn invalidate(&mut self) {
        if self.worker.is_none() {
            self.listing = Listing::Idle;
        }
    }
}

impl<T: Send + 'static> Asked<T> {
    /// Asks for the list, read by `read` on a thread called `name`. Does
    /// nothing while an answer is awaited.
    pub(crate) fn ask(
        &mut self,
        name: &str,
        context: &egui::Context,
        read: impl FnOnce() -> Result<Vec<T>, String> + Send + 'static,
    ) {
        if self.worker.is_none() {
            self.listing = Listing::Loading;
            self.worker = Some(Worker::start(name, context, read));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::wait_until;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Waits for the answer of `worker`, as the frames of the app do.
    fn answer_of<T>(worker: &Worker<T>) -> Result<T, String> {
        let mut answer = None;
        wait_until("the worker to answer", || {
            answer = worker.answer();
            answer
                .as_ref()
                .map(|_| ())
                .ok_or("no answer yet".to_owned())
        });
        answer.expect("the wait ended with an answer")
    }

    /// A context whose requests for a frame are counted.
    fn counted() -> (egui::Context, Arc<AtomicUsize>) {
        let context = egui::Context::default();
        let asked = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&asked);
        context.set_request_repaint_callback(move |_| {
            count.fetch_add(1, Ordering::SeqCst);
        });
        (context, asked)
    }

    #[test]
    fn a_worker_answers_once_and_asks_for_a_frame() {
        let (context, asked) = counted();
        let (go, wait) = mpsc::channel::<()>();
        let worker = Worker::start("test", &context, move || {
            wait.recv().expect("the test lets it go");
            7
        });
        assert_eq!(worker.answer(), None, "it is still at work");
        assert_eq!(asked.load(Ordering::SeqCst), 0);
        go.send(()).expect("the worker waits");
        assert_eq!(answer_of(&worker), Ok(7));
        wait_until("a frame to be asked for", || {
            match asked.load(Ordering::SeqCst) {
                0 => Err("none yet".to_owned()),
                _ => Ok(()),
            }
        });
    }

    #[test]
    fn a_worker_that_panics_says_so_and_asks_for_a_frame() {
        let (context, asked) = counted();
        let worker = Worker::<u8>::start("test panics", &context, || {
            std::panic::resume_unwind(Box::new("said by the test"))
        });
        assert_eq!(answer_of(&worker), Err(STOPPED.to_owned()));
        assert_eq!(
            worker.wait(Instant::now()),
            Some(Err(STOPPED.to_owned())),
            "waiting says the same"
        );
        wait_until("a frame to be asked for", || {
            match asked.load(Ordering::SeqCst) {
                0 => Err("none yet".to_owned()),
                _ => Ok(()),
            }
        });
    }

    #[test]
    fn waiting_ends_at_the_answer_or_at_the_deadline() {
        let context = egui::Context::default();
        let quick = Worker::start("test quick", &context, || 1);
        let far = Instant::now() + Duration::from_mins(1);
        assert_eq!(quick.wait(far), Some(Ok(1)));
        let (go, wait) = mpsc::channel::<()>();
        let slow = Worker::start("test slow", &context, move || wait.recv().is_ok());
        assert_eq!(slow.wait(Instant::now()), None, "the deadline is past");
        go.send(()).expect("the worker waits");
        assert_eq!(slow.wait(far), Some(Ok(true)));
    }

    #[test]
    fn a_list_is_loading_until_its_answer_and_is_asked_for_once_at_a_time() {
        let context = egui::Context::default();
        let mut list = Asked::default();
        assert_eq!(list.listing(), Listing::Idle);
        let (go, wait) = mpsc::channel::<()>();
        list.ask("test list", &context, move || {
            wait.recv().map_err(|error| error.to_string())?;
            Ok(vec!["COM5"])
        });
        assert_eq!(list.listing(), Listing::Loading);
        list.ask("test list again", &context, || Ok(vec!["another"]));
        list.invalidate();
        assert_eq!(list.listing(), Listing::Loading, "the first is awaited");
        go.send(()).expect("the worker waits");
        wait_until("the list", || match list.listing() {
            Listing::Loading => Err("still loading".to_owned()),
            _ => Ok(()),
        });
        assert_eq!(list.listing(), Listing::Found(Arc::from(["COM5"])));
        list.invalidate();
        assert_eq!(list.listing(), Listing::Idle, "it is asked for again");
    }

    #[test]
    fn a_list_that_cannot_be_read_says_why() {
        let context = egui::Context::default();
        let mut list = Asked::<u8>::default();
        list.ask("test list", &context, || Err("no such folder".to_owned()));
        wait_until("the list", || match list.listing() {
            Listing::Loading => Err("still loading".to_owned()),
            _ => Ok(()),
        });
        assert_eq!(list.listing(), Listing::Failed("no such folder".to_owned()));
        // A thread that ends without an answer is a failure too.
        list.ask("test list", &context, || {
            std::panic::resume_unwind(Box::new("said by the test"))
        });
        wait_until("the list", || match list.listing() {
            Listing::Loading => Err("still loading".to_owned()),
            _ => Ok(()),
        });
        assert_eq!(list.listing(), Listing::Failed(STOPPED.to_owned()));
    }
}
