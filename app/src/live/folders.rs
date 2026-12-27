//! # Live Folders
//!
//! Where what the live connections write goes: recordings, terminal captures
//! and device files, each in the user's own folder under `Documents/Octant`
//! unless a test gives another.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/live/folders.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Folders`] | struct | the folder of each [`Kept`], and showing it in the file manager |
//! | [`Kept`] | enum | what a folder holds: recordings, captures, devices |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::recordings`] and [`crate::devices::folder::devices_folder`] (the user's folders); [`AppState::notify`] |
//! | Used by | [`super::Live`], `recording`, `capture`, `remember` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::{AppState, NoticeLevel};
use std::path::PathBuf;

/// What a folder holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kept {
    /// The recordings of live sources.
    Recordings,
    /// The captures of terminals.
    Captures,
    /// The device files.
    Devices,
}

impl Kept {
    /// Returns the folder's name in a sentence.
    fn words(self) -> &'static str {
        match self {
            Self::Recordings => "recordings",
            Self::Captures => "captures",
            Self::Devices => "devices",
        }
    }
}

/// The folders, each the user's own unless another was given.
#[derive(Default)]
pub(super) struct Folders {
    /// The folders a test gave: it must not touch the user's.
    given: Vec<(Kept, PathBuf)>,
}

impl Folders {
    /// Makes what `kept` names go in `folder`.
    #[cfg(test)]
    pub(super) fn give(&mut self, kept: Kept, folder: PathBuf) {
        self.given.insert(0, (kept, folder));
    }

    /// Returns the folder of what `kept` names, made if need be, and a warning
    /// when it is not where it was expected.
    pub(super) fn get(&self, kept: Kept) -> Result<(PathBuf, Option<String>), String> {
        if let Some((_, folder)) = self.given.iter().find(|(given, _)| *given == kept) {
            return Ok((folder.clone(), None));
        }
        match kept {
            Kept::Recordings => crate::recordings::recordings_folder(),
            Kept::Captures => crate::recordings::captures_folder(),
            Kept::Devices => crate::devices::folder::devices_folder(),
        }
    }

    /// Shows the folder of what `kept` names in the file manager, or says in a
    /// notice why it could not.
    pub(super) fn show(&self, kept: Kept, state: &mut AppState) {
        let shown = self
            .get(kept)
            .and_then(|(folder, _)| crate::recordings::open_folder(&folder));
        if let Err(reason) = shown {
            state.notify(
                NoticeLevel::Error,
                format!("The {} folder could not be shown: {reason}.", kept.words()),
            );
        }
    }
}
