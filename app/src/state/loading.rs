//! # Loading
//!
//! What happens while files open, as plain data: [`LoadEvent`]s report a
//! load starting, finishing or being refused; [`Opening`] is a load still
//! running; [`Notice`] is a message the user should see, such as why a file
//! did not open.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/loading.rs` | State | Arturo de los Rios | 2026-11-14 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`LoadId`] | struct | identifies one load from start to finish |
//! | [`LoadEvent`] | enum | `Started`, `Finished`, `Refused`, and the workspace events `WorkspacePending` (a workspace is being read, or no longer), `WorkspaceOpened`, `LayoutRead`, `TemplateRead`, `TemplateSaved`, `WorkspaceSaved`, `WorkspaceNotSaved`, applied by [`AppState::receive`](super::AppState::receive) |
//! | [`PendingWorkspace`] | struct | a workspace being read on a worker: its file name, and the names of the files waiting behind it |
//! | [`LoadError`] | enum | why a file did not open: unreadable, not a recording, already open, unsupported, a folder, too large for the free memory, not a usable workspace, a recording still being made, too many recordings, too many channels |
//! | [`Opening`] | struct | a load in progress: its id, source name, file and path |
//! | [`Notice`], [`NoticeLevel`] | struct, enum | a message for the user: an error, a warning or an Info that closes itself |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Source`]; [`WorkspaceDocument`]; [`crate::numbers::count`] (the channel cap in its message); [`CsvError`] from `octant_origin` |
//! | Used by | [`AppState`](super::AppState); [`crate::files`] (emits events); the welcome page, Sources panel and top bar (show openings and notices) |
//!
//! ## Why events, not intents
//!
//! An [`Intent`](super::Intent) is something the user asked for and stays
//! small, plain data. A finished load carries a whole recording, and it
//! arrives from a worker thread, not from a click. Keeping the two apart
//! (intents that carried data could not be recorded or replayed) leaves two doors into the state, both in
//! [`AppState`](super::AppState): `apply` for intents and `receive` for
//! load events.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::Source;
use crate::state::ViewId;
use crate::workspace_file::WorkspaceDocument;
use octant_origin::csv::CsvError;
use std::fmt;
use std::path::PathBuf;

/// Identifies one load from its start to its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LoadId(pub(crate) u64);

/// Something that happened to a load.
#[derive(Debug)]
pub(crate) enum LoadEvent {
    /// A file began loading under the source name `name`.
    Started {
        /// The load.
        id: LoadId,
        /// The source name its channels will get.
        name: String,
        /// The file name, for display.
        file: String,
        /// The path it was asked for with: the source has the canonical one.
        path: PathBuf,
    },
    /// A load ended, with the recording or the reason it failed.
    Finished {
        /// The load.
        id: LoadId,
        /// The recording, or why it did not open.
        result: Result<Box<Source>, LoadError>,
    },
    /// A file was not loaded at all, for `reason`.
    Refused {
        /// The file name, for display.
        file: String,
        /// Why.
        reason: LoadError,
    },
    /// A workspace is being read on a worker (`Some`), with the files that
    /// wait behind it, or no longer is (`None`: it was refused, or a newer
    /// one cancelled it). The state it will replace stays as it is.
    WorkspacePending(Option<PendingWorkspace>),
    /// A workspace file was read: the state is reset to it, and its
    /// recordings load next, each under its saved name.
    WorkspaceOpened {
        /// The workspace file's canonical path.
        path: PathBuf,
        /// What it holds.
        document: Box<WorkspaceDocument>,
    },
    /// A workspace file was read for its layout: the open data is arranged as
    /// its own is.
    LayoutRead {
        /// The workspace file's name, for messages.
        file: String,
        /// What it holds.
        document: Box<WorkspaceDocument>,
    },
    /// A template was read: the open data is shown in views like its own.
    TemplateRead {
        /// The template file's name, for messages.
        file: String,
        /// What it holds.
        document: Box<WorkspaceDocument>,
        /// The view its views go beside.
        beside: ViewId,
    },
    /// A view was written as a template, or was not.
    TemplateSaved {
        /// The file name, for display.
        file: String,
        /// Why it was not, as the end of a sentence.
        refused: Option<String>,
    },
    /// The workspace was written to `path`.
    WorkspaceSaved {
        /// The workspace file's canonical path.
        path: PathBuf,
    },
    /// The workspace could not be written.
    WorkspaceNotSaved {
        /// The file name, for display.
        file: String,
        /// Why, as the end of a sentence.
        reason: String,
    },
}

/// A workspace being read on a worker. The state it replaces stays live and
/// usable until its result is applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PendingWorkspace {
    /// The workspace file's name, for display.
    pub(crate) file: String,
    /// The names of the files asked for meanwhile, in the order asked: each
    /// starts when the workspace is applied or refused, and goes if a newer
    /// workspace cancels this one.
    pub(crate) waiting: Vec<String>,
}

/// Why a file did not open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LoadError {
    /// The file could not be read; the system's reason.
    Unreadable(String),
    /// The file was read but holds no recording.
    NotARecording(CsvError),
    /// The same file is already open or opening.
    AlreadyOpen,
    /// A live source is being recorded to this file right now.
    StillRecording,
    /// The file's type is not one Octant opens.
    Unsupported,
    /// A folder was given instead of a file.
    Folder,
    /// Opening it needs more memory than is free.
    TooLarge,
    /// The file is not a usable workspace; the reason, as the end of a
    /// sentence.
    NotAWorkspace(String),
    /// Octant already holds as many recordings as a workspace may name.
    TooManyRecordings,
    /// Its channels would bring the saved channel entries over what a
    /// workspace may hold.
    TooManyChannels,
}

impl fmt::Display for LoadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(reason) => write!(formatter, "it could not be read ({reason})"),
            Self::NotARecording(error) => write!(formatter, "{error}"),
            Self::AlreadyOpen => formatter.write_str("it is already open"),
            Self::StillRecording => {
                formatter.write_str("it is still being recorded; stop the recording first")
            }
            Self::Unsupported => formatter.write_str(
                "Octant opens CSV recordings (.csv, .tsv or .txt) and Octant recordings (.octrec)",
            ),
            Self::Folder => formatter.write_str("it is a folder; open the files inside it"),
            Self::TooLarge => formatter.write_str("there is not enough free memory to open it"),
            Self::NotAWorkspace(reason) => formatter.write_str(reason),
            Self::TooManyRecordings => write!(
                formatter,
                "Octant holds at most {} recordings at once",
                crate::workspace_file::MAX_SOURCES
            ),
            Self::TooManyChannels => write!(
                formatter,
                "Octant holds at most {} channels at once",
                crate::numbers::count(crate::workspace_file::MAX_CHANNELS)
            ),
        }
    }
}

/// A load in progress.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Opening {
    /// The load.
    pub(crate) id: LoadId,
    /// The source name its channels will get.
    pub(crate) name: String,
    /// The file name, for display.
    pub(crate) file: String,
    /// The path it was asked for with.
    pub(crate) path: PathBuf,
}

/// How serious a notice is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoticeLevel {
    /// Something did not happen.
    Error,
    /// Something happened, with problems worth knowing.
    Warning,
    /// Something happened as asked, worth knowing (where a file went): it
    /// closes itself after [`INFO_NOTICE_TIME`], unless the pointer is over it.
    Info,
}

/// How long an Info notice stays before it closes itself.
pub(crate) const INFO_NOTICE_TIME: std::time::Duration = std::time::Duration::from_secs(6);

/// One export to CSV that is running: what the top bar shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExportStatus {
    /// The name of the source.
    pub(crate) source: String,
    /// The file being written.
    pub(crate) file: String,
    /// Samples written.
    pub(crate) done: u64,
    /// Samples to write; `0` until counted.
    pub(crate) total: u64,
}

/// A message for the user: an error or a warning stays until dismissed, an
/// Info notice closes itself (see [`INFO_NOTICE_TIME`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Notice {
    /// Identifies it, for dismissing.
    pub(crate) id: u64,
    /// How serious it is.
    pub(crate) level: NoticeLevel,
    /// The message, one sentence.
    pub(crate) text: String,
    /// The live source it is about, by name, which stays the same through
    /// reconnects: the notice goes when the source is removed or a workspace
    /// is opened. `None` for a notice about anything else.
    pub(crate) about: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reason_reads_as_the_end_of_a_sentence() {
        for reason in [
            LoadError::Unreadable("access is denied".to_owned()),
            LoadError::NotARecording(CsvError::NoRows),
            LoadError::AlreadyOpen,
            LoadError::Unsupported,
            LoadError::Folder,
            LoadError::TooLarge,
            LoadError::NotAWorkspace("it was made by a newer Octant (format 2)".to_owned()),
        ] {
            let text = reason.to_string();
            assert!(!text.is_empty() && !text.ends_with('.'), "{text:?}");
        }
    }
}
