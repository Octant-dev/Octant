//! # Load Door
//!
//! The part of [`AppState`] that takes what loads deliver ([`LoadEvent`]s): a
//! file that starts to open, the source it becomes, in the order the loads
//! started, or the refusal; and a workspace that was read or saved. A new
//! source's channels get their colors here and their plots from `placing`.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/load_door.rs` | State | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`AppState::receive`] | fn | applies one [`LoadEvent`] |
//! | [`AppState::add`] | fn | adds an opened source, or a live one at its first samples |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`LoadEvent`], [`LoadError`], [`Opening`], [`Source`]; [`grouping`]; `workspace_door`, `placing`, `window_door`, `notices` |
//! | Used by | [`crate::app::OctantApp`], with every event of [`crate::files`]; `live_door` (`add`) |
//!
//! ## What each change does
//!
//! | Change | Effect |
//! |---|---|
//! | `receive(Started)` | a new [`Opening`] |
//! | `receive(Finished(Ok))` | once every load that started before it has ended (a later one that ends first waits), the opening becomes a [`Source`], and each numeric channel gets a [`ChannelDisplay`] with the next trace index and goes to a plot by [`grouping::plan`] (one plot per unit, at most 32 channels a plot and more as further plots of the unit, on/off and state channels together in lanes; a plot already open for the unit takes it while it has room; the first file replaces the starting empty plot with a two-column grid, later plots are tabs in the last panel); the time window widens to it (the first source shows whole); a warning notice if rows or cells were unreadable |
//! | `receive(Finished(Err))` | the opening goes; an error notice says why |
//! | `receive(Refused)` | an error notice says why |
//! | `receive(WorkspacePending(pending))` | a workspace is being read on a worker (or no longer is): [`AppState::pending_workspace`] holds its file name and the names of the files waiting behind it; nothing else changes |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::workspace_door::Settled;
use super::AppState;
use crate::numbers;
use crate::state::{
    align, grouping, ChannelDisplay, LoadError, LoadEvent, LoadId, NoticeLevel, Opening, Source,
};
use crate::workspace_file::MAX_CHANNELS;
use octant_origin::Channel;
use std::path::Path;

/// Describes the unreadable parts of a file: `"3 rows skipped (unreadable
/// time) and 1 unreadable cell"`.
fn problems_text(skipped_rows: usize, bad_cells: usize) -> String {
    let plural = |count: usize, one: &str, many: &str| {
        format!("{count} {}", if count == 1 { one } else { many })
    };
    let rows = (skipped_rows > 0)
        .then(|| plural(skipped_rows, "row", "rows") + " skipped (unreadable time)");
    let cells = (bad_cells > 0).then(|| plural(bad_cells, "unreadable cell", "unreadable cells"));
    match (rows, cells) {
        (Some(rows), Some(cells)) => format!("{rows} and {cells}"),
        (Some(text), None) | (None, Some(text)) => text,
        (None, None) => "no problems".to_owned(),
    }
}

impl AppState {
    /// Applies one load event.
    pub(crate) fn receive(&mut self, event: LoadEvent) {
        match event {
            LoadEvent::Started {
                id,
                name,
                file,
                path,
            } => {
                // The load of one of the opened workspace's recordings is
                // remembered by its id, so only it settles the workspace.
                if let Some(item) = self
                    .restoring
                    .iter_mut()
                    .find(|item| item.load.is_none() && item.name == name)
                {
                    item.load = Some(id);
                }
                self.opening.push(Opening {
                    id,
                    name,
                    file,
                    path,
                });
            }
            LoadEvent::Finished { id, result } => {
                if self.opening.iter().any(|opening| opening.id == id) {
                    self.ended.push((id, result));
                    self.take_ended();
                } else {
                    self.conclude(id, result);
                }
            }
            LoadEvent::Refused { file, reason } => {
                self.refuse(&file, &reason);
                self.settle_workspace(Settled::Refused(&file));
            }
            LoadEvent::WorkspacePending(pending) => self.pending_workspace = pending,
            LoadEvent::WorkspaceOpened { path, document } => self.open_workspace(path, *document),
            LoadEvent::LayoutRead { file, document } => {
                self.pending_workspace = None;
                self.use_layout(&file, *document);
            }
            LoadEvent::TemplateRead {
                file,
                document,
                beside,
            } => {
                self.pending_workspace = None;
                self.use_template(&file, *document, beside);
            }
            LoadEvent::TemplateSaved { file, refused } => match refused {
                None => self.notify(NoticeLevel::Info, format!("The template {file} is saved.")),
                Some(reason) => self.notify(
                    NoticeLevel::Error,
                    format!("{file} was not saved: {reason}."),
                ),
            },
            LoadEvent::WorkspaceSaved { path } => {
                self.recent.add(&path);
                self.workspace = Some(path);
            }
            LoadEvent::WorkspaceNotSaved { file, reason } => self.notify(
                NoticeLevel::Error,
                format!("{file} was not saved: {reason}."),
            ),
        }
    }

    /// Concludes the ended loads from the oldest start on, up to the first
    /// load still running: a later load that ended first waits for the
    /// earlier ones only, so the sources, their colors and plots, and their
    /// unique names do not depend on which worker finished first.
    fn take_ended(&mut self) {
        while let Some(first) = self.opening.first().map(|opening| opening.id) {
            let Some(at) = self.ended.iter().position(|(id, _)| *id == first) else {
                break;
            };
            let (id, result) = self.ended.remove(at);
            self.conclude(id, result);
        }
    }

    /// Ends the load `id`: its source is added, or its refusal said, and the
    /// workspace being opened is told.
    fn conclude(&mut self, id: LoadId, result: Result<Box<Source>, LoadError>) {
        let file = self.finish(id);
        let sample = Path::new(crate::state::source::SAMPLE_PATH);
        match result {
            // The same file through two paths, opened at one moment.
            Ok(source) if source.path().is_some_and(|path| self.has_open(path)) => {
                self.refuse(&file, &LoadError::AlreadyOpen);
            }
            Ok(source) if self.over_the_channel_cap(&source) => {
                self.refuse(&file, &LoadError::TooManyChannels);
            }
            Ok(source) => {
                // A workspace's recordings are reached through it, and the
                // built-in sample has its own link.
                let restored = self.restoring.iter().any(|item| item.load == Some(id));
                if let Some(path) = source.path().filter(|path| !restored && *path != sample) {
                    self.recent.add(path);
                }
                self.add(*source);
            }
            Err(reason) => self.refuse(&file, &reason),
        }
        self.settle_workspace(Settled::Load(id));
    }

    /// Ends the opening `id` and returns its file name.
    fn finish(&mut self, id: LoadId) -> String {
        match self.opening.iter().position(|opening| opening.id == id) {
            Some(index) => self.opening.remove(index).file,
            None => String::from("A file"),
        }
    }

    /// Adds an opened source, with a warning when parts of it were
    /// unreadable.
    pub(super) fn add(&mut self, mut source: Source) {
        if let Some(problem) = source.run_problem.take() {
            self.notify(NoticeLevel::Warning, problem);
        }
        if source.problems() > 0 {
            let text = format!(
                "Opened {} with {}.",
                source.file,
                problems_text(source.skipped_rows, source.bad_cells)
            );
            self.notify(NoticeLevel::Warning, text);
        }
        // A channel a workspace file already described keeps its color and its
        // place in the views; a new one gets the next color, and a plot by the
        // grouping rule unless the views were arranged for its source.
        let fresh: Vec<&Channel> = source
            .channels
            .iter()
            .filter(|channel| channel.is_numeric() && !self.display.contains_key(channel.id()))
            .collect();
        // Views that already show some of its channels were arranged for it: what
        // they leave out is in Sources, and in no plot.
        let is_shown = |channel: &Channel| {
            let views = self.views.iter();
            let mut shown = views.filter_map(|view| view.kind.channels());
            shown.any(|shown| shown.contains(channel.id()))
        };
        let placement = if source.channels.iter().any(is_shown) {
            grouping::Plan::default()
        } else {
            grouping::plan(&fresh, &self.open_groups())
        };
        let starting = self.sources.is_empty() && self.starting_plot().is_some();
        for channel in &fresh {
            self.display
                .insert(channel.id().clone(), ChannelDisplay::new(self.next_trace));
            self.next_trace = self.next_trace.saturating_add(1);
        }
        let left_out = self.place(&placement, starting);
        if left_out > 0 {
            let text = format!(
                "{} of {} {} not in any plot: the last plot is full.",
                numbers::counted(left_out, "channel", "channels"),
                source.name,
                if left_out == 1 { "is" } else { "are" }
            );
            self.notify(NoticeLevel::Warning, text);
        }
        if let Some(saved) = self
            .unresolved
            .iter()
            .find(|saved| saved.name == source.name)
        {
            if !source.is_live()
                && source
                    .span()
                    .is_none_or(|span| align::fits(&span, saved.offset_ns))
            {
                source.offset_ns = saved.offset_ns;
            }
        }
        self.unresolved.retain(|saved| saved.name != source.name);
        let first = self.sources.is_empty();
        let position = self.sources.len();
        for (at, channel) in source.channels.iter().enumerate() {
            self.channel_index
                .entry(channel.id().clone())
                .or_insert((position, at));
        }
        self.sources.push(source);
        self.update_time(first);
        self.resolve_pending_differences();
    }

    /// Returns whether adding `source` would bring the channel entries a
    /// workspace saves over [`MAX_CHANNELS`]: each numeric channel has one.
    pub(super) fn over_the_channel_cap(&self, source: &Source) -> bool {
        let new = source
            .channels
            .iter()
            .filter(|channel| channel.is_numeric() && !self.display.contains_key(channel.id()))
            .count();
        self.display.len() + new > MAX_CHANNELS
    }

    /// Notes that `file` did not open, for `reason`.
    fn refuse(&mut self, file: &str, reason: &LoadError) {
        self.notify(
            NoticeLevel::Error,
            format!("{file} did not open: {reason}."),
        );
    }
}

#[cfg(test)]
mod tests;
