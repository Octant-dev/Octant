//! # Live connections
//!
//! Runs the app's live connections beside [`crate::files`]: [`Live`] owns each
//! connection's reader ([`link::Link`], a thread of `octant_origin::ingest`),
//! starts them on [`LiveCommand::Connect`], stops them on [`LiveCommand::Disconnect`],
//! and in each `App::logic` (before every frame, and while the window is
//! hidden) turns what the threads queued into [`LiveEvent`]s for the
//! state. No other module touches a reader; the state knows nothing of threads
//! or sockets.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/live.rs` | Entry | Arturo de los Rios | 2026-11-21 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Live`] | struct | the open connections; [`Live::run`] carries out connect and disconnect, [`Live::poll`] hands the frame's messages to the state, [`Drop`] stops all and joins |
//! | [`ConnectRequest`], [`DeviceRef`], [`ask_for_ports`] | re-exports | what a connection is asked for, and the serial ports there are |
//! | [`MESSAGES_PER_FRAME`] | const | the most messages one connection hands to the state in one frame: 64 |
//! | [`MAX_CONNECTIONS`] | const | the most connections open at once: 16 |
//!
//! ## The parts
//!
//! | File | What it holds |
//! |---|---|
//! | `request` | what a connection is asked for |
//! | `link` | an open connection, and the reader behind it |
//! | `tracker` | a link's state and rate, from what arrived |
//! | `recording` | the recordings, each following its source across reconnects |
//! | `terminal`, `capture` | the open terminal's feed, and its capture to a file |
//! | `remember` | device files made from a connected source |
//! | `folders` | where all of these write |
//!
//! ## Design
//!
//! ```mermaid
//! flowchart LR
//!     ui["Sources panel"] -- "LiveCommand::Connect" --> live["Live::run"]
//!     live -- spawn --> thread["reader thread"]
//!     live -- "LiveEvent::Started" --> state["AppState"]
//!     thread -- "bounded queue" --> poll["Live::poll, in App::logic"]
//!     poll -- "at most 64 messages: LiveEvent" --> state
//!     ui -- "LiveCommand::Disconnect" --> stop["handle.stop() (no join)"]
//!     poll -- "is_finished: join, report" --> ended["LiveEvent::Ended"]
//! ```
//!
//! Each poll also measures every link ([`Tracker`], with the frame's `Instant` passed in, never read by the state) and hands the result to the state as a
//! `LiveEvent::Link`. While a link is receiving a frame is asked for every 30 ms so the plot keeps up; with only idle links, every 250 ms, so
//! `Stale` shows without input; with no connection open, never.
//!
//! No frame ever waits: `stop` only sets a flag, a connection is joined by
//! [`Live::poll`] only once its thread has finished, the file of a recording
//! or a capture that ends is finished by its own thread, and a burst of messages
//! is spread over frames by [`MESSAGES_PER_FRAME`] (a repaint is requested
//! while more are waiting). The end of a link is the thread's report, read
//! when it is joined: its final counters, then the end; a thread that panicked
//! has no counters, so the source keeps the last it received. [`Live::poll`]
//! runs in `App::logic`, so it runs while the window is hidden too. A
//! connection the state has forgotten (a workspace was opened) is stopped.
//! Dropping [`Live`] stops every thread first and then joins them, so they end
//! together.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::ingest` ([`LiveSource`], [`LiveMessage`]); [`AppState::receive_live`], [`LiveEvent`] |
//! | Used by | [`crate::app::OctantApp`] (owns it, polls it in `logic`, runs the commands); [`crate::requests`] (carries [`ConnectRequest`]) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod capture;
mod folders;
mod link;
mod recording;
mod remember;
mod request;
mod terminal;
mod tracker;

use crate::requests::{LiveCommand, Requests};
use crate::state::{AppState, LiveEvent, LiveId, LiveReply};
use eframe::egui;
use folders::Folders;
use link::{events, take, Connection};
use octant_origin::ingest::{Control, LiveMessage, LiveSource};
use recording::{End, Recordings};
use remember::Remembering;
use std::time::{Duration, Instant};
use terminal::Terminal;
use tracker::Tracker;

#[cfg(test)]
pub(crate) use folders::Kept;
pub(crate) use request::{ask_for_ports, ConnectRequest, DeviceRef};

/// The most messages one connection hands to the state in one frame, so a
/// burst cannot stall a frame.
const MESSAGES_PER_FRAME: usize = 64;

/// The most connections open at once.
const MAX_CONNECTIONS: usize = 16;

/// How often a frame is asked for while a link is receiving, so the plot
/// keeps up with the data.
const BUSY_EVERY: Duration = Duration::from_millis(30);

/// How often a frame is asked for while connections are open but nothing is
/// arriving, so that `Stale` shows without input.
const IDLE_EVERY: Duration = Duration::from_millis(250);

/// The app's live connections.
#[derive(Default)]
pub(crate) struct Live {
    /// The open connections, in the order they started.
    connections: Vec<Connection>,
    /// The id the next connection gets.
    next_id: u64,
    /// The recordings.
    recordings: Recordings,
    /// The terminal, open or not.
    terminal: Terminal,
    /// What device files can be made from, and those being written.
    remembering: Remembering,
    /// Where files go.
    folders: Folders,
}

impl Live {
    /// Carries out `command`. A disconnect only asks the thread to stop:
    /// [`Live::poll`] joins it once it has finished.
    pub(crate) fn run(
        &mut self,
        command: LiveCommand,
        state: &mut AppState,
        context: &egui::Context,
    ) {
        let (connections, folders) = (&self.connections, &self.folders);
        match command {
            LiveCommand::Connect(request) => self.connect(&request, false, state),
            LiveCommand::ConnectAndRecord(request) => self.connect(&request, true, state),
            LiveCommand::Disconnect(id) => {
                if let Some(connection) = self.connections.iter_mut().find(|item| item.id == id) {
                    connection.link.stop();
                }
            }
            LiveCommand::Record(id) => {
                let mut open = connections.iter();
                if open.any(|item| item.id == id && item.continues.is_some()) {
                    // Which source it feeds is known only with its channels.
                    self.recordings.ask(id, false);
                } else {
                    self.recordings
                        .start(id, false, connections, folders, state);
                }
            }
            LiveCommand::StopRecording(id) => {
                self.recordings.stop(id, End::Asked, connections, state);
            }
            LiveCommand::MarkRecording(id, event) => self.recordings.mark(id, event, state),
            LiveCommand::OpenRecordingsFolder => folders.show(folders::Kept::Recordings, state),
            LiveCommand::OpenDevicesFolder => folders.show(folders::Kept::Devices, state),
            LiveCommand::RememberDevice { id, update } => {
                self.remembering.start(id, update, folders, state, context);
            }
            LiveCommand::OpenTerminal(id) => self.terminal.open(id, connections, state),
            LiveCommand::CloseTerminal => self.terminal.close(connections, state),
            LiveCommand::CaptureTerminal => self.terminal.capture(folders, state),
            LiveCommand::StopCapture => self.terminal.stop_capture(state, "stopped"),
            LiveCommand::OpenCapturesFolder => folders.show(folders::Kept::Captures, state),
            LiveCommand::TerminalSend { id, bytes, typed } => {
                Terminal::send(id, (bytes, typed), connections, state);
            }
        }
        context.request_repaint();
    }

    /// Returns what the terminal's window asked for since the last time, for
    /// the main window to carry out.
    pub(crate) fn window_requests(&self) -> Requests {
        self.terminal.window_requests()
    }

    /// Starts a connection for `request`, or says in a notice why not.
    ///
    /// With `record` the source is recorded from its first sample on: the
    /// reader holds what it decodes until the recording starts.
    fn connect(&mut self, request: &ConnectRequest, record: bool, state: &mut AppState) {
        if self.connections.len() >= MAX_CONNECTIONS {
            let _ = state.receive_live(LiveEvent::Refused {
                kind: request.kind(),
                description: request.description(),
                reason: format!("{MAX_CONNECTIONS} connections are already open"),
            });
            return;
        }
        let id = LiveId(self.next_id);
        self.next_id += 1;
        let _ = state.receive_live(LiveEvent::Started {
            id,
            name: request.base_name(),
            kind: request.kind(),
            description: request.description(),
        });
        if let Some(device) = request.device() {
            let _ = state.receive_live(LiveEvent::Device {
                id,
                name: device.name().to_owned(),
                file: device.file_name(),
            });
        }
        self.remembering.keep(id, request.clone());
        // A connection that may continue a source takes on its recording and
        // terminal only once its layout is known to be the source's. When the
        // source is being recorded, its reader holds what the recording would
        // get until then, so the recording has the connection from its first
        // sample.
        let continues = state.live_source_name(id);
        let mut config = request.config();
        config.hold_for_tap = record
            || continues
                .as_ref()
                .is_some_and(|name| self.recordings.records(name));
        if record {
            self.recordings.ask(id, true);
        }
        let link = Box::new(LiveSource::spawn(config));
        self.connections.push(Connection {
            id,
            link,
            tracker: Tracker::default(),
            description: request.description(),
            device: request.device().map(|device| device.name().to_owned()),
            device_file: request
                .device()
                .map(|device| (device.file_name(), device.text.clone())),
            continues,
        });
    }

    /// For a connection that may continue a source: once the state knows its
    /// layout, hands it the source's recording and terminal if it continues
    /// the source, and nothing if it opened as a source of its own (or the
    /// state forgot it).
    fn hand_over(&mut self, connection: &mut Connection, state: &mut AppState) {
        let id = connection.id;
        if connection.continues.is_none() || (state.live_known(id) && !state.live_layout_known(id))
        {
            return;
        }
        let Some(name) = connection.continues.take() else {
            return;
        };
        // What a connection to be recorded holds is for its own recording.
        let release = !self.recordings.is_asked(id);
        if state.live_source_name(id).as_deref() != Some(name.as_str()) {
            // It opened as a source of its own: what its reader held for the
            // recording is not the recording's.
            if release {
                let _ = connection.link.control(Control::Release);
            }
            return;
        }
        // A connection that continues a source that is being recorded takes
        // the recording on; one whose source is no longer recorded lets go of
        // what it held.
        if !self.recordings.follow(&name, connection) && release {
            let _ = connection.link.control(Control::Release);
        }
        // So does an open terminal: a new feed on the new connection.
        self.terminal.follow(&name, connection, state);
    }

    /// Hands what the threads queued to the state, at most
    /// [`MESSAGES_PER_FRAME`] messages a connection, and joins the threads
    /// that have finished, reporting their end. Asks for a repaint while more
    /// is waiting, and from time to time while a connection is open. `now` is
    /// the frame's time, for the links' health.
    pub(crate) fn poll(&mut self, state: &mut AppState, context: &egui::Context, now: Instant) {
        let mut more = false;
        for connection in std::mem::take(&mut self.connections) {
            more |= self.poll_connection(connection, state, now);
        }
        self.recordings
            .start_asked(&self.connections, &self.folders, state);
        self.recordings.poll(&self.connections, state, now);
        self.remembering.poll(state);
        more |= self.terminal.poll(&self.connections, state);
        // The one place live history is trimmed: every live channel, connected
        // or not, once a poll; a trim frees whole chunks and moves nothing.
        state.trim_live_sources();
        if more {
            context.request_repaint();
        } else if let Some(delay) = self.repaint_after(now) {
            context.request_repaint_after(delay);
        }
    }

    /// Hands what `connection` queued to the state, and keeps it unless its
    /// thread has finished and nothing of it is left. Returns whether more is
    /// waiting.
    fn poll_connection(
        &mut self,
        mut connection: Connection,
        state: &mut AppState,
        now: Instant,
    ) -> bool {
        let id = connection.id;
        if !state.live_known(id) {
            // The state forgot it (a workspace was opened).
            connection.link.stop();
        }
        // Read before draining: a thread that is finished now has queued
        // everything it ever will, so an empty queue then means done.
        let finished = connection.link.is_finished();
        let messages = take(connection.link.receiver(), MESSAGES_PER_FRAME);
        let drained = messages.len() < MESSAGES_PER_FRAME;
        for message in messages {
            if let LiveMessage::Samples { channels, .. } = &message {
                connection.tracker.on_samples(now, channels);
            }
            if let (LiveMessage::HeaderMismatch { .. }, Some(device)) =
                (&message, &connection.device)
            {
                let _ = state.receive_live(LiveEvent::HeaderMismatch {
                    id,
                    device: device.clone(),
                });
                continue;
            }
            for event in events(id, message) {
                if state.receive_live(event) == LiveReply::Stop {
                    connection.link.stop();
                }
            }
            self.hand_over(&mut connection, state);
        }
        if finished && drained {
            let report = connection.link.join();
            // A thread that panicked left no counters: the source keeps the
            // last ones it received.
            if let Some(stats) = report.stats {
                let _ = state.receive_live(LiveEvent::Health { id, stats });
            }
            let _ = state.receive_live(LiveEvent::Ended {
                id,
                end: report.end,
            });
        } else {
            let health = connection.tracker.health(now);
            let _ = state.receive_live(LiveEvent::Link { id, health });
            self.connections.push(connection);
        }
        !drained
    }

    /// Returns when the next frame is wanted without input: soon while a link
    /// is receiving or a file is being finished, a quarter of a second while connections are open and
    /// quiet, and never with none open.
    fn repaint_after(&self, now: Instant) -> Option<Duration> {
        let mut links = self.connections.iter();
        let receiving = links.any(|connection| connection.tracker.receiving(now));
        if receiving || self.recordings.is_ending() || self.terminal.is_ending() {
            Some(BUSY_EVERY)
        } else if self.connections.is_empty()
            && self.recordings.is_empty()
            && !self.terminal.is_open()
        {
            None
        } else {
            Some(IDLE_EVERY)
        }
    }
}

impl Drop for Live {
    /// Stops every thread, then waits for them, so they end together.
    fn drop(&mut self) {
        for connection in &mut self.connections {
            connection.link.stop();
        }
        self.connections.clear();
        // Each recorder, dropped, writes its end and makes its file durable.
        self.recordings = Recordings::default();
        self.terminal = Terminal::default();
    }
}

#[cfg(test)]
mod testing;
#[cfg(test)]
mod tests;
