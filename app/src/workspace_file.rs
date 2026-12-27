//! # Workspace File
//!
//! Describes a workspace as a versioned JSON document and back: which
//! recordings are open (by the name their channels carry and by path), each
//! channel's trace color, the views with the channels they show, the active
//! view and the visible time range. Pure: it reads the state and
//! parses text, and does no file I/O (the commands in [`crate::files`] do).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/workspace_file.rs` | Persistence | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`FORMAT_VERSION`] | const | the version this build writes and reads: 1 |
//! | [`WorkspaceDocument`] | struct | the saved form: `format_version`, `sources`, `channels`, `views`, `active_view`, `visible` |
//! | [`SavedSource`], [`SavedDifference`], [`SavedLimits`] | structs | the document's parts, from [`saved`] |
//! | [`WorkspaceDocument::capture`] | fn | the document for the current state (see [`capture`]) |
//! | [`WorkspaceDocument::to_json`] | fn | pretty JSON, keys in field order, a trailing newline |
//! | [`WorkspaceDocument::from_json`] | fn | parses and checks a document (see [`read`] and [`check`]) |
//! | [`WorkspaceFileError`] | enum | `NewerVersion(found)` or `Invalid(why)`, worded as the end of a sentence |
//!
//! ```json
//! {
//!   "format_version": 1,
//!   "sources": [{ "name": "hop_test", "path": "C:/data/hop_test.csv", "relative_path": "data/hop_test.csv" }],
//!   "channels": [{ "id": "hop_test/p1", "trace": 0, "width": "thick" }],
//!   "views": [{ "id": 1, "title": "Plot 1", "kind": "plot", "channels": ["hop_test/p1"] }],
//!   "active_view": 1,
//!   "visible": { "start": 1767225600000000000, "end": 1767225660000000000 }
//! }
//! ```
//!
//! ## Rules
//!
//! - **Versioning.** `format_version` is read first. A higher version is
//!   refused ("made by a newer Octant"); a missing or zero one is not a
//!   workspace. Unknown fields are ignored, so additive changes need no new
//!   version.
//! - **Views are tagged by kind** (`"kind": "plot"`). A view of a kind this
//!   build does not know is skipped and counted in
//!   [`WorkspaceDocument::skipped_views`], so a file from a newer Octant that
//!   only added a kind still opens. Any other fault in a view fails the file.
//! - **Paths use forward slashes** on every system, so the file diffs
//!   cleanly. `relative_path` (from the workspace folder, or one folder up
//!   for a sibling) is written when it exists; the built-in sample keeps its
//!   reserved path and has none. A 3D view's `relative_file` does the same for
//!   its scene file.
//! - **Limits** refuse a file that names more than `MAX_VIEWS` (256) views
//!   (unknown kinds counted), `MAX_VIEW_CHANNELS` (4 096) channel ids in a
//!   view (before duplicates go), `MAX_SOURCES` (256) recordings or
//!   `MAX_CHANNELS` (1 000 000) channel entries, naming the limit; `files.rs`
//!   refuses a file over `MAX_WORKSPACE_BYTES` (64 MiB) unread. They add no
//!   field to the format.
//! - **A plot's `stacking`** (`"overlay"`, `"lanes"` or `"channels"`) is written always and
//!   defaults to lanes when absent, which is what a file from before overlays
//!   meant; any other string is refused, naming the plot. Its overlay `range`
//!   is optional, and refused when not finite with `low` below `high`.
//! - **A plot's `ranges`** (`{ "a/x": { "low": 0.0, "high": 10.0 } }`) is optional and
//!   written only when not empty; a range that is not finite with `low` below
//!   `high` is refused, naming the channel, and one for a channel the plot does
//!   not show is dropped.
//! - **A plot's `hidden`** (`["a/y"]`, the channels its legend has switched off) is
//!   optional and written only when not empty; one for a channel the plot does
//!   not show is dropped.
//! - **A plot's `rows`** (`"steps"`) is optional and written only when not bars. **`highlight`**
//!   (`{ "a/m": { "states": ["BURN"], "only": true } }`) holds the highlights that are not the
//!   default (on/off: `true`; state: none), `only` written only when on; more than 64 states or a
//!   label over 128 bytes is refused naming the plot, and a channel the plot does not show is
//!   dropped.
//! - **A plot's `show_samples`** and its **`fill`** are optional and written only when on.
//! - **A readouts view's `look`** (`"chart"`) is optional and written only when
//!   not cards.
//! - **A channel's `width`** (`"thin"`, `"normal"`, `"thick"`) is optional and
//!   written only when not normal; any other string is refused, naming the
//!   channel.
//! - **Unloaded recordings stay.** A recording a reopened workspace could not
//!   find stays in `sources` as it was saved, and its channels in the views
//!   and `channels`, so saving never forgets them.
//! - **Not saved:** the theme and the panels (preferences), the hover and
//!   the notices.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`View`], [`ViewId`], [`Layout`], [`Compared`]; [`saved`], [`acknowledged`], [`capture`], [`read`], [`check`]; `serde`, `serde_json` |
//! | Used by | [`crate::files`] (reads and writes the file around it) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod acknowledged;
pub(crate) mod capture;
pub(crate) mod check;
pub(crate) mod read;
pub(crate) mod saved;

use crate::state::flights::Compared;
use crate::state::views::{View, ViewId};
use crate::state::Layout;
use acknowledged::Acknowledged;
use saved::SavedRange;
pub(crate) use saved::{state_levels, SavedChannel, SavedDifference, SavedLimits, SavedSource};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt;

/// The format version this build writes and reads.
pub(crate) const FORMAT_VERSION: u32 = 1;
/// Most views a workspace file may name (counting views of unknown kinds).
pub(crate) const MAX_VIEWS: usize = crate::state::views::MAX_VIEWS;
/// Most channel ids one view of a workspace file may list, counted before
/// duplicates are dropped: the most a view holds.
pub(crate) const MAX_VIEW_CHANNELS: usize = crate::state::views::MAX_VIEW_CHANNELS;
/// Most recordings a workspace file may list.
pub(crate) const MAX_SOURCES: usize = 256;
/// Most channel entries (colors and widths) a workspace file may hold.
pub(crate) const MAX_CHANNELS: usize = 1_000_000;

/// A workspace, as saved.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct WorkspaceDocument {
    /// The format version.
    pub(crate) format_version: u32,
    /// The open recordings.
    pub(crate) sources: Vec<SavedSource>,
    /// The differences between channels, computed again when it opens;
    /// absent when there are none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) differences: Vec<SavedDifference>,
    /// The flights shown and compared; absent when none was chosen.
    #[serde(skip_serializing_if = "Compared::is_empty")]
    pub(crate) flights: Compared,
    /// The alerts the user has acknowledged; absent when there are none.
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        serialize_with = "acknowledged::write"
    )]
    pub(crate) acknowledged: Acknowledged,
    /// The trace color of each numeric channel, in the order they were added.
    pub(crate) channels: Vec<SavedChannel>,
    /// The views, in order.
    pub(crate) views: Vec<View>,
    /// Where the views sit.
    pub(crate) layout: Layout,
    /// The active view; one of `views`.
    pub(crate) active_view: ViewId,
    /// The visible time range; absent when nothing was open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) visible: Option<SavedRange>,
    /// How many views of an unknown kind `from_json` skipped. Not saved.
    #[serde(skip)]
    pub(crate) skipped_views: usize,
    /// Whether the saved layout did not fit its views and was replaced by the
    /// default arrangement. Not saved.
    #[serde(skip)]
    pub(crate) layout_reset: bool,
}

impl WorkspaceDocument {
    /// Returns the document as pretty JSON, keys in field order, ending in a
    /// newline.
    pub(crate) fn to_json(&self) -> String {
        // Plain data: serializing it cannot fail.
        let mut text = serde_json::to_string_pretty(self).unwrap_or_default();
        text.push('\n');
        text
    }
}

/// Why a workspace file could not be used. Each reads as the end of a
/// sentence: `workspace.octant did not open: <this>.`
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WorkspaceFileError {
    /// Made by an Octant with a newer format.
    NewerVersion(u32),
    /// Not a workspace, or damaged.
    Invalid(String),
}

impl fmt::Display for WorkspaceFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NewerVersion(found) => {
                write!(f, "it was made by a newer Octant (format {found})")
            }
            Self::Invalid(why) => write!(f, "it is not an Octant workspace ({why})"),
        }
    }
}

impl std::error::Error for WorkspaceFileError {}

impl From<serde_json::Error> for WorkspaceFileError {
    fn from(error: serde_json::Error) -> Self {
        Self::Invalid(error.to_string())
    }
}

#[cfg(test)]
mod tests;
