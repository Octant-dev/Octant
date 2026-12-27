//! # Workspace Door
//!
//! The part of [`AppState`] that opens a workspace: everything the user had
//! goes and what the file says takes its place, with its recordings still to
//! load; once the last has loaded or failed, the time range it was saved with
//! is shown.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/workspace_door.rs` | State | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`AppState::open_workspace`] | fn | the state becomes what the document says |
//! | [`AppState::settle_workspace`], [`Settled`] | fn, enum | one of its recordings has loaded or failed |
//! | [`Restoring`] | struct | a recording it still waits for |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`WorkspaceDocument`]; [`Views`], [`ChannelDisplay`]; `notices`, `compare_door`, `live_door` |
//! | Used by | `load_door` |
//!
//! ## What each change does
//!
//! | Change | Effect |
//! |---|---|
//! | `receive(WorkspaceOpened)` | the state resets to the document; the cursors go; plots' own time ranges stay as saved until the last recording of the workspace has loaded (then they are clamped to the extent once) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::AppState;
use crate::paths::file_name;
use crate::state::{ChannelDisplay, Follow, LoadId, NoticeLevel, Views};
use crate::workspace_file::WorkspaceDocument;
use std::path::{Path, PathBuf};

/// One of an opened workspace's recordings that has not loaded yet.
#[derive(Debug)]
pub(super) struct Restoring {
    /// The name its channels carry.
    pub(super) name: String,
    /// Its file's name, to match a refusal.
    pub(super) file: String,
    /// The load started for it, once it has started.
    pub(super) load: Option<LoadId>,
}

/// What ended one of a workspace's recordings: its load, or a refusal.
#[derive(Clone, Copy)]
pub(super) enum Settled<'a> {
    /// The load with this id finished.
    Load(LoadId),
    /// The file with this name was refused before a load started.
    Refused(&'a str),
}

impl AppState {
    /// Resets the state to the workspace `document` read from `path`: no
    /// sources (they load next, under their saved names), the saved views,
    /// colors and active view, and the visible range kept until the last
    /// recording has loaded.
    pub(super) fn open_workspace(&mut self, path: PathBuf, document: WorkspaceDocument) {
        self.recent.add(&path);
        self.sources.clear();
        // Every connection goes with the sources: so do the notices about them.
        self.forget_notices_about(None);
        self.channel_index.clear();
        self.opening.clear();
        self.ended.clear();
        self.pending_workspace = None;
        self.live.clear();
        self.time = None;
        // A replay belongs to the sources that went: no playhead survives,
        // and the window is not left following one.
        self.playhead = None;
        self.replay_tick = None;
        if matches!(self.follow, Follow::Playhead(_)) {
            self.follow = Follow::default();
        }
        self.next_trace = document
            .channels
            .iter()
            .map(|channel| channel.trace.saturating_add(1))
            .max()
            .unwrap_or(0);
        let levels = document.channels.iter().map(|channel| {
            let levels = crate::workspace_file::state_levels(channel);
            (channel.id.clone(), levels)
        });
        self.state_levels = levels.filter(|(_, levels)| !levels.is_empty()).collect();
        // The entries are taken by value: their ids move into the map.
        self.display = document
            .channels
            .into_iter()
            .map(|channel| {
                let display = ChannelDisplay {
                    color: channel.color,
                    width: channel.width,
                    dashed: channel.dashed,
                    // A set the file holds that a channel may not have is
                    // dropped: the source's stands.
                    limits: channel
                        .limits
                        .and_then(crate::workspace_file::SavedLimits::to_set),
                    ..ChannelDisplay::new(channel.trace)
                };
                (channel.id, display)
            })
            .collect();
        self.views = Views::restore(document.views, document.active_view);
        self.layout = document.layout;
        self.layout.show(self.views.active().id);
        // A workspace has no terminal, and its views none of the terminal.
        self.terminal = None;
        self.window = None;
        self.workspace = Some(path);
        self.unresolved = document.sources;
        self.differences.clear();
        self.difference_queue.clear();
        self.difference_queued.clear();
        self.reindex_differences();
        self.selected_sources.clear();
        self.compared = document.flights;
        self.pending_differences = document.differences;
        self.alerts.restore(document.acknowledged);
        self.restoring = self
            .unresolved
            .iter()
            .map(|saved| Restoring {
                name: saved.name.clone(),
                file: file_name(Path::new(&saved.path)),
                load: None,
            })
            .collect();
        self.pending_visible = document
            .visible
            .map(|range| range.start..=range.end)
            .filter(|_| !self.restoring.is_empty());
        if document.layout_reset {
            self.notify(
                NoticeLevel::Warning,
                "The saved layout did not match its views, so the views were arranged again."
                    .to_owned(),
            );
        }
        if document.skipped_views > 0 {
            let skipped = document.skipped_views;
            let text = if skipped == 1 {
                "1 view of a kind this Octant does not know was skipped.".to_owned()
            } else {
                format!("{skipped} views of a kind this Octant does not know were skipped.")
            };
            self.notify(NoticeLevel::Warning, text);
        }
    }

    /// Notes that one of the opened workspace's recordings has loaded or
    /// failed (`done`); after the last, the saved visible range is applied
    /// (clamped as usual) and forgotten, and plots' own ranges are clamped to
    /// the full extent (left as saved when nothing loaded). Any other load or refusal is not
    /// the workspace's and changes nothing here.
    pub(super) fn settle_workspace(&mut self, done: Settled<'_>) {
        let position = self.restoring.iter().position(|item| match done {
            Settled::Load(id) => item.load == Some(id),
            Settled::Refused(file) => item.load.is_none() && item.file == file,
        });
        let Some(position) = position else {
            return;
        };
        self.restoring.remove(position);
        if self.restoring.is_empty() {
            if let (Some(range), Some(time)) = (self.pending_visible.take(), &mut self.time) {
                time.set_visible(range);
            }
            // Now the extent is complete: clamp the own ranges, once. With no
            // recording loaded they stay as saved.
            if let Some(time) = &self.time {
                self.views.clamp_own_ranges(time.extent());
            }
        }
    }
}

#[cfg(test)]
mod tests;
