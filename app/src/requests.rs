//! # Requests
//!
//! What one frame of the interface asks for. The regions and views draw from
//! the state and change nothing: they push what the user did here, and the app
//! carries it out once the frame is laid out. An [`Intent`] changes the state;
//! a [`Command`] is work outside it, for the files or for the live
//! connections, each a type of its own so that neither can be handed the
//! other's.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/requests.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Requests`] | struct | what a frame asks for: intents and commands, in order |
//! | [`Command`] | enum | work for the files or for the live connections |
//! | [`FileCommand`] | enum | open, save, export: carried out by [`crate::files::Files`] |
//! | [`LiveCommand`] | enum | connect, record, the terminal: carried out by [`crate::live::Live`] |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Intent`]; [`ConnectRequest`] |
//! | Used by | every region and view (pushes them); [`crate::terminal_window`] (keeps what the terminal's window asked for); [`crate::app::OctantApp`] (carries them out) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::live::ConnectRequest;
use crate::state::{Intent, LiveId, ViewId};
use std::path::PathBuf;

/// What one frame asks for, collected from every region and carried out by
/// [`crate::app::OctantApp`] once the frame is laid out.
#[derive(Debug, Default)]
pub(crate) struct Requests {
    /// State changes, applied in order by [`crate::state::AppState::apply`].
    pub(crate) intents: Vec<Intent>,
    /// Work outside the state, run in order after them.
    pub(crate) commands: Vec<Command>,
}

impl Requests {
    /// Returns `true` when the frame asked for nothing.
    pub(crate) fn is_empty(&self) -> bool {
        self.intents.is_empty() && self.commands.is_empty()
    }

    /// Asks for what `later` does, after what is asked for already.
    pub(crate) fn append(&mut self, later: Self) {
        self.intents.extend(later.intents);
        self.commands.extend(later.commands);
    }

    /// Asks for `command`.
    pub(crate) fn run(&mut self, command: impl Into<Command>) {
        self.commands.push(command.into());
    }
}

/// Work outside the state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    /// Work with files.
    File(FileCommand),
    /// Work with live connections.
    Live(LiveCommand),
}

impl From<FileCommand> for Command {
    fn from(command: FileCommand) -> Self {
        Self::File(command)
    }
}

impl From<LiveCommand> for Command {
    fn from(command: LiveCommand) -> Self {
        Self::Live(command)
    }
}

/// What the user asks to be done with files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FileCommand {
    /// Show the Open dialog, then open what the user picks.
    ChooseFiles,
    /// Show a dialog for a scene file, then show it in a 3D view beside this
    /// view.
    ChooseScene(ViewId),
    /// Open these files.
    Open(Vec<PathBuf>),
    /// Open the built-in sample recording.
    OpenSample,
    /// Open this workspace file: reset to it and reload its recordings.
    OpenWorkspace(PathBuf),
    /// Show a dialog for a workspace file, then arrange the open data as that
    /// workspace has its own.
    ChooseLayout,
    /// Show a dialog for a template, then show the open data as it says beside
    /// this view.
    ChooseTemplate(ViewId),
    /// Ask where to save, then write this view as a template.
    SaveTemplate(ViewId),
    /// Save the workspace to the file it came from; with none yet, as
    /// [`FileCommand::SaveWorkspaceAs`].
    SaveWorkspace,
    /// Ask where to save the workspace, then save it there.
    SaveWorkspaceAs,
    /// Ask where to save, then write the source with this name to a CSV file
    /// on a worker thread: all of it, or only the visible range.
    ExportCsv {
        /// The source's name.
        source: String,
        /// Whether to write only the samples in the shared visible range.
        visible: bool,
    },
    /// Ask where to save, then write what this plot shows to a PNG or SVG
    /// file on a worker thread.
    ExportPicture(ViewId),
    /// Stop the export of the source with this name.
    CancelExport(String),
    /// Ask where to save, then write the terminal's lines to a file on a
    /// worker thread.
    SaveTerminal,
}

/// What the user asks to be done with live connections, what they record and
/// their terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LiveCommand {
    /// Start a live connection.
    Connect(ConnectRequest),
    /// The same, recorded from its first sample on.
    ConnectAndRecord(ConnectRequest),
    /// Ask a live connection to stop.
    Disconnect(LiveId),
    /// Start recording the live source the connection feeds to an Octant
    /// recording.
    Record(LiveId),
    /// Stop that recording (the id is the source's latest connection).
    StopRecording(LiveId),
    /// Mark the recording of the live source whose latest connection is the
    /// id: the recorder writes the event, and the state then holds it. A mark
    /// the recorder cannot take at once says so in a Warning notice.
    MarkRecording(LiveId, octant_origin::run::Event),
    /// Show the folder recordings go in.
    OpenRecordingsFolder,
    /// Show the folder device files go in.
    OpenDevicesFolder,
    /// Write a device file from the live source the connection feeds, or
    /// rewrite the one it is read as (`update`).
    RememberDevice {
        /// The source's latest connection.
        id: LiveId,
        /// Whether to rewrite the device file the source came from.
        update: bool,
    },
    /// Open the terminal of the live source the connection feeds: the raw
    /// lines start to flow, for as long as it is open.
    OpenTerminal(LiveId),
    /// Close the terminal: the raw feed closes with it.
    CloseTerminal,
    /// Start writing every line the terminal receives to a file in
    /// `Documents/Octant/Captures`.
    CaptureTerminal,
    /// End the terminal's capture, its file closed.
    StopCapture,
    /// Show the captures folder in the file manager.
    OpenCapturesFolder,
    /// Send bytes to the transport of the connection (serial only); `typed`
    /// is what the user typed, for the history.
    TerminalSend {
        /// The connection.
        id: LiveId,
        /// What to write.
        bytes: Vec<u8>,
        /// The send as the user typed it.
        typed: String,
    },
}
