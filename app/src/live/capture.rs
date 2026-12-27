//! # Terminal Capture Control
//!
//! Starts and ends the capture of the open terminal's lines to a file in the
//! captures folder. It ends by Stop capture, Close terminal, the source going,
//! a write error or the app closing. The capture is in the terminal's feed,
//! wherever that is, so it goes on across a reconnect and in the popped-out
//! window.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/live/capture.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Terminal::capture`] | fn | starts a capture, or says why not |
//! | [`Terminal::stop_capture`], [`Terminal::report_ended_captures`] | fn | ends it, without waiting for the disk, and says how it went once its file is whole |
//! | [`Terminal::report_capture`] | fn | tells the state what it has done, and ends one whose writer failed |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Capture`] (the writer thread); [`Folders`]; [`create_capture_file`] |
//! | Used by | [`super::Live`], `terminal` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::folders::{Folders, Kept};
use super::terminal::Terminal;
use crate::numbers::counted;
use crate::paths::file_name;
use crate::recordings::create_capture_file;
use crate::state::terminal::CaptureStatus;
use crate::state::{AppState, NoticeLevel};
use crate::terminal_capture::Capture;
use octant_origin::ingest::recorder::wall_now;

impl Terminal {
    /// Starts capturing the open terminal's lines to a file in the captures
    /// folder, or says in a notice why not.
    pub(super) fn capture(&mut self, folders: &Folders, state: &mut AppState) {
        let Some(name) = self.source().map(str::to_owned) else {
            return;
        };
        if self.with_feed(|feed| feed.capture.is_some()) == Some(true) {
            return;
        }
        let seconds = wall_now().as_nanos().div_euclid(1_000_000_000);
        let made = folders.get(Kept::Captures).and_then(|(folder, warning)| {
            create_capture_file(&folder, &name, seconds).map(|(path, file)| (path, file, warning))
        });
        let (path, file, warning) = match made {
            Ok(made) => made,
            Err(reason) => {
                return state.notify(
                    NoticeLevel::Error,
                    format!("The capture of {name} did not start: {reason}."),
                );
            }
        };
        if let Some(warning) = warning {
            state.notify(NoticeLevel::Warning, warning);
        }
        self.start_capture_with(Box::new(file), file_name(&path), state);
        state.notify(
            NoticeLevel::Info,
            format!("Capturing the terminal to {}.", path.display()),
        );
    }

    /// Starts a capture of the open terminal to `writer`, a file called
    /// `file`.
    pub(super) fn start_capture_with(
        &mut self,
        writer: Box<dyn std::io::Write + Send>,
        file: String,
        state: &mut AppState,
    ) {
        let capture = Capture::start(writer, file);
        state.terminal_capture(Some(capture.status()));
        self.with_feed(|feed| feed.capture = Some(capture));
    }

    /// Ends the capture, if one runs: its writer flushes and closes the file on
    /// its own thread, and [`report_ended_captures`](Self::report_ended_captures)
    /// says how it went; `how` says why it ended.
    pub(super) fn stop_capture(&mut self, state: &mut AppState, how: &'static str) {
        let Some(mut capture) = self.with_feed(|feed| feed.capture.take()).flatten() else {
            return;
        };
        capture.end();
        self.ending.push((capture, how));
        state.terminal_capture(None);
    }

    /// Returns `true` while the file of a capture is being finished.
    pub(super) fn is_ending(&self) -> bool {
        !self.ending.is_empty()
    }

    /// Says how each capture whose file is finished went.
    pub(super) fn report_ended_captures(&mut self, state: &mut AppState) {
        for (capture, how) in std::mem::take(&mut self.ending) {
            if !capture.is_finished() {
                self.ending.push((capture, how));
                continue;
            }
            let CaptureStatus { file, lines, .. } = capture.status();
            let lines = counted(lines, "line", "lines");
            match capture.finish() {
                Ok(()) => state.notify(
                    NoticeLevel::Info,
                    format!("The capture {how}: {lines} in {file}."),
                ),
                Err(error) => state.notify(
                    NoticeLevel::Warning,
                    format!("The capture to {file} stopped: {error}."),
                ),
            }
        }
    }

    /// Tells the state what the capture has done, and ends a capture whose
    /// writer failed.
    pub(super) fn report_capture(&mut self, state: &mut AppState) {
        let Some((failed, status)) = self
            .with_feed(|feed| {
                feed.capture
                    .as_ref()
                    .map(|capture| (capture.failure().is_some(), capture.status()))
            })
            .flatten()
        else {
            return;
        };
        if failed {
            self.stop_capture(state, "stopped");
        } else {
            state.terminal_capture(Some(status));
        }
    }
}

#[cfg(test)]
mod tests;
