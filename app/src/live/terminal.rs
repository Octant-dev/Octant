//! # Terminal Feed
//!
//! The terminal of a live source: its raw feed is open only while the terminal
//! is, and follows the source across a reconnect. While the terminal is popped
//! out the feed is in the cell it shares with its window, which drains it too.
//! Its capture to a file is in `capture`.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/live/terminal.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Terminal`] | struct | the open terminal, its feed, and the cell of its window |
//! | [`Terminal::open`], [`Terminal::close`] | fn | opens the raw feed of a source, closes it with its capture |
//! | [`Terminal::follow`] | fn | a new feed on the connection that continues the source |
//! | [`Terminal::poll`] | fn | hands the state at most [`LINES_PER_FRAME`] lines, moves the feed between the main window and the terminal's, closes it when its source is gone |
//! | [`Terminal::send`] | fn | sends bytes to a serial port |
//! | [`Terminal::window_requests`] | fn | what the terminal's window asked for |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`RawFeed`]; [`crate::terminal_window`]; [`Connection`]; [`AppState`] |
//! | Used by | [`super::Live`], `capture` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::link::{find, Connection};
use crate::requests::Requests;
use crate::state::{AppState, LiveId, LiveKind, NoticeLevel};
use crate::terminal_capture::Capture;
use crate::terminal_window::{drain_shared, lock, Feed, Popped, Shared, LINES_PER_DRAIN};
use octant_origin::ingest::{Control, ControlFull, RawFeed, RawLines};
use std::sync::Arc;

/// The most raw lines handed to the terminal in one frame.
const LINES_PER_FRAME: usize = 2_048;

/// The terminal that is open: its source and its feed (the raw lines, and the
/// capture to a file, which goes on across a reconnect of the source).
struct Open {
    /// The source's name.
    source: String,
    /// The connection the feed is on.
    id: LiveId,
    /// The feed; empty while it is in the window's cell.
    feed: Feed,
}

/// The terminal, open or not.
#[derive(Default)]
pub(super) struct Terminal {
    /// The terminal that is open, if one is.
    open: Option<Open>,
    /// What the popped-out terminal shares with its window: the feed is in it
    /// while the terminal is popped out.
    window: Option<Shared>,
    /// The captures told to end, while their threads finish the files, and
    /// why each ended.
    pub(super) ending: Vec<(Capture, &'static str)>,
}

impl Terminal {
    /// Returns `true` while the terminal is open.
    pub(super) fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Returns the name of the source whose terminal is open.
    pub(super) fn source(&self) -> Option<&str> {
        self.open.as_ref().map(|open| open.source.as_str())
    }

    /// Opens the terminal of the source the connection `id` feeds: the raw
    /// feed opens on that connection, and the state is told. A terminal that
    /// was open closes first.
    pub(super) fn open(&mut self, id: LiveId, connections: &[Connection], state: &mut AppState) {
        let (Some(name), Some(kind)) = (state.live_source_name(id), state.live_kind(id)) else {
            return state.notify_about_connection(
                NoticeLevel::Error,
                "There is nothing to show in a terminal yet.".to_owned(),
                id,
            );
        };
        self.close(connections, state);
        let Some(connection) = find(connections, id) else {
            return state.notify_about_connection(
                NoticeLevel::Error,
                format!("{name} is not connected, so it has no terminal."),
                id,
            );
        };
        let (feed, lines) = RawFeed::open();
        if connection.link.control(Control::Raw(Some(feed))).is_err() {
            return state.notify_about_connection(
                NoticeLevel::Error,
                format!("The terminal of {name} did not open: the connection is busy or ending."),
                id,
            );
        }
        self.open = Some(Open {
            source: name.clone(),
            id,
            feed: Feed {
                lines: Some(lines),
                ..Feed::default()
            },
        });
        state.open_terminal(name, id, kind);
    }

    /// Closes the terminal and its raw feed; a capture ends with it.
    pub(super) fn close(&mut self, connections: &[Connection], state: &mut AppState) {
        self.stop_capture(state, "ended with the terminal");
        if let Some(terminal) = self.open.take() {
            if let Some(connection) = find(connections, terminal.id) {
                let _ = connection.link.control(Control::Raw(None));
            }
        }
        self.window = None;
        state.close_terminal();
    }

    /// Hands the terminal the lines that arrived (at most
    /// [`LINES_PER_FRAME`]) and the count of those dropped; closes it
    /// when the state no longer has it or its source is gone. Returns whether
    /// more lines are waiting.
    pub(super) fn poll(&mut self, connections: &[Connection], state: &mut AppState) -> bool {
        self.report_ended_captures(state);
        let gone = self.open.as_ref().is_some_and(|terminal| {
            state.terminal().is_none() || !state.has_source_named(&terminal.source)
        });
        if gone {
            self.close(connections, state);
            return false;
        }
        self.move_feed(state);
        if let Some(cell) = self.window.clone() {
            return self.poll_window(&cell, state);
        }
        let Some(terminal) = &mut self.open else {
            return false;
        };
        let (lines, dropped) = terminal.feed.take(LINES_PER_FRAME);
        let more = lines.len() == LINES_PER_FRAME;
        if !lines.is_empty() {
            state.terminal_push(lines);
        }
        state.terminal_dropped(dropped);
        self.report_capture(state);
        more
    }

    /// Moves the feed between the runtime and the window's cell as the state
    /// says: out to the cell when the terminal has been popped out, back, with
    /// the model the window kept, when it is docked again. Nothing is lost or
    /// repeated: the cell has every line the window took, and the feed goes
    /// with the lines still waiting.
    fn move_feed(&mut self, state: &mut AppState) {
        match (state.terminal_popped(), self.window.is_some()) {
            (true, false) => {
                let Some(model) = state.terminal().cloned() else {
                    return;
                };
                let feed = self
                    .open
                    .as_mut()
                    .map(|terminal| std::mem::take(&mut terminal.feed))
                    .unwrap_or_default();
                let cell = Popped::new(model, feed);
                state.set_terminal_window(Arc::clone(&cell));
                self.window = Some(cell);
            }
            (false, true) => {
                self.window = None;
                if let Some(cell) = state.take_terminal_window() {
                    let feed = std::mem::take(&mut lock(&cell).feed);
                    if let Some(terminal) = &mut self.open {
                        terminal.feed = feed;
                    }
                }
            }
            _ => {}
        }
    }

    /// The popped-out terminal in the main window's `logic`: drains what the
    /// window has not, and ends a capture whose writer failed. Returns whether
    /// more lines are waiting.
    fn poll_window(&mut self, cell: &Shared, state: &mut AppState) -> bool {
        let taken = drain_shared(cell);
        let failed = lock(cell)
            .feed
            .capture
            .as_ref()
            .is_some_and(|capture| capture.failure().is_some());
        if failed {
            self.stop_capture(state, "stopped");
        }
        taken == LINES_PER_DRAIN
    }

    /// Returns what the terminal's window asked for since the last time, for
    /// the main window to carry out.
    pub(super) fn window_requests(&self) -> Requests {
        self.window
            .as_ref()
            .map_or_else(Requests::default, |cell| lock(cell).take_requests())
    }

    /// Runs `change` on the terminal's feed, wherever it is: in the window's
    /// cell while the terminal is popped out, else with the terminal. The
    /// lock is held for `change` only.
    pub(super) fn with_feed<R>(&mut self, change: impl FnOnce(&mut Feed) -> R) -> Option<R> {
        if let Some(cell) = &self.window {
            return Some(change(&mut lock(cell).feed));
        }
        self.open
            .as_mut()
            .map(|terminal| change(&mut terminal.feed))
    }

    /// Sends `bytes` to the transport of the connection `id`, which must be
    /// one that takes bytes; `typed` goes into the history. The result comes back as a
    /// [`LiveEvent::Sent`](crate::state::LiveEvent::Sent).
    pub(super) fn send(
        id: LiveId,
        (bytes, typed): (Vec<u8>, String),
        connections: &[Connection],
        state: &mut AppState,
    ) {
        if !state.live_kind(id).is_some_and(LiveKind::takes_bytes) {
            return state.notify_about_connection(
                NoticeLevel::Error,
                "Only a serial port or a TCP connection can be sent to.".to_owned(),
                id,
            );
        }
        let Some(connection) = find(connections, id) else {
            return state.notify_about_connection(
                NoticeLevel::Error,
                "The source is not connected, so nothing can be sent.".to_owned(),
                id,
            );
        };
        match connection.link.control(Control::Send(bytes)) {
            Ok(()) => state.terminal_remember(typed),
            Err(ControlFull) => state.notify_about_connection(
                NoticeLevel::Error,
                "The connection is busy: try the send again.".to_owned(),
                id,
            ),
        }
    }

    /// Opens a new feed on `connection`, which continues the source called
    /// `name`, if the open terminal is that source's.
    pub(super) fn follow(&mut self, name: &str, connection: &Connection, state: &mut AppState) {
        let Some(open) = self.open.as_mut().filter(|open| open.source == name) else {
            return;
        };
        let (feed, lines) = RawFeed::open();
        if connection.link.control(Control::Raw(Some(feed))).is_err() {
            return;
        }
        open.id = connection.id;
        self.with_feed(|held| {
            held.dropped_before += held.lines.as_ref().map_or(0, RawLines::dropped);
            held.lines = Some(lines);
        });
        state.terminal_connection(connection.id);
    }
}

#[cfg(test)]
mod tests;
