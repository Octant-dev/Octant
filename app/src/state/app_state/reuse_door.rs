//! # Application State: Reused Layouts
//!
//! The views, pages, colors and limits of a saved workspace, used for the data
//! that is open in place of the workspace's own.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/reuse_door.rs` | State | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `AppState::use_layout` | fn | arranges the open data as a workspace has its own |
//! | `AppState::use_template` | fn | adds views of the open data like those of a template |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`WorkspaceDocument`]; [`ViewKind::refit`](crate::state::ViewKind::refit); [`Views`] |
//! | Used by | [`AppState::receive`] ([`LoadEvent::LayoutRead`](crate::state::LoadEvent::LayoutRead)) |
//!
//! ## Design
//!
//! **Which source stands for which.** Recordings of one device have the same
//! channels under another source name. Each source of the workspace is matched
//! with the open one that has the most of its channels, by their names below the
//! source; of two that have as many, the one of the same name. An open source
//! stands for one at most.
//!
//! **What is left out.** A channel that no open source has is left out of the
//! views, and a view that had channels and keeps none goes. Times belong to the
//! data they were set in: the plots follow the shared range again. When no view
//! would have a channel, nothing changes and a notice says so.
//!
//! **A template** is a workspace of one view. Its view is added beside the others,
//! and only that: the colors and limits of the open channels stay as they are,
//! since a limit that came with a look would raise alerts nobody asked for.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::AppState;
use crate::numbers::count;
use crate::state::views::View;
use crate::state::{ChannelDisplay, NoticeLevel, Place, Source, ViewId, Views};
use crate::workspace_file::{state_levels, SavedChannel, SavedLimits, WorkspaceDocument};
use octant_origin::ChannelId;
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};

/// The part of a channel's id below its source.
fn below(id: &ChannelId) -> &str {
    let rest = &id.as_str()[id.source().len()..];
    rest.strip_prefix('/').unwrap_or(rest)
}

/// Returns, for each source `saved` names, the open one that stands for it.
fn matched(saved: &[SavedChannel], open: &[Source]) -> HashMap<String, String> {
    let mut wanted: HashMap<&str, HashSet<&str>> = HashMap::new();
    for channel in saved {
        let of_source = wanted.entry(channel.id.source()).or_default();
        of_source.insert(below(&channel.id));
    }
    let mut pairs = Vec::new();
    for (place, source) in open.iter().enumerate() {
        for (name, channels) in &wanted {
            let ids = source.channels.iter().map(octant_origin::Channel::id);
            let shared = ids.filter(|id| channels.contains(below(id))).count();
            if shared > 0 {
                let other = *name != source.name;
                pairs.push((Reverse(shared), other, *name, place));
            }
        }
    }
    pairs.sort_unstable();
    let (mut found, mut taken) = (HashMap::new(), HashSet::new());
    for (_, _, name, place) in pairs {
        if !found.contains_key(name) && taken.insert(place) {
            found.insert(name.to_owned(), open[place].name.clone());
        }
    }
    found
}

/// Refits `views` with `to_open`, which says which open channel stands for one
/// of theirs. Returns those that keep a channel or had none, the ids of the
/// others, and the channels left out.
fn refitted(
    views: Vec<View>,
    to_open: &impl Fn(&ChannelId) -> Option<ChannelId>,
) -> (Vec<View>, Vec<ViewId>, BTreeSet<ChannelId>) {
    let (mut kept, mut gone, mut missing) = (Vec::new(), Vec::new(), BTreeSet::new());
    for mut view in views {
        let had = view.kind.channels().unwrap_or_default().to_vec();
        missing.extend(had.iter().filter(|id| to_open(id).is_none()).cloned());
        view.kind.refit(to_open);
        let left = view.kind.channels().map_or(0, <[ChannelId]>::len);
        if !had.is_empty() && left == 0 {
            gone.push(view.id);
        } else {
            kept.push(view);
        }
    }
    (kept, gone, missing)
}

impl AppState {
    /// Returns the open channel that stands for `id` of a workspace, whose
    /// sources the open ones `stands` stand for.
    fn stand_in(&self, stands: &HashMap<String, String>, id: &ChannelId) -> Option<ChannelId> {
        let source = stands.get(id.source())?;
        let id = ChannelId::parse(&format!("{source}/{}", below(id))).ok()?;
        self.channel(&id).is_some().then_some(id)
    }

    /// Says that `what` is used, and how many channels are `missing` of it.
    fn say_used(&mut self, what: &str, missing: usize) {
        let left_out = match missing {
            0 => String::new(),
            1 => " 1 channel of it is not in the open data.".to_owned(),
            more => format!(" {} channels of it are not in the open data.", count(more)),
        };
        let level = if missing == 0 {
            NoticeLevel::Info
        } else {
            NoticeLevel::Warning
        };
        self.notify(level, format!("{what} is used.{left_out}"));
    }

    /// Adds the views of `document`, the template in the file called `file`,
    /// that show channels, as tabs beside the view `beside`, with the open
    /// channels that stand for theirs.
    pub(super) fn use_template(&mut self, file: &str, document: WorkspaceDocument, beside: ViewId) {
        let stands = matched(&document.channels, &self.sources);
        let (views, _, missing) = refitted(document.views, &|id| self.stand_in(&stands, id));
        let shows = |view: &View| view.kind.channels().is_some_and(|all| !all.is_empty());
        let views: Vec<View> = views.into_iter().filter(shows).collect();
        if views.is_empty() {
            let text = format!("The template {file} was not used: no channel of it is open.");
            self.notify(NoticeLevel::Warning, text);
            return;
        }
        let before = self.views.iter().count();
        for view in views {
            self.add_view(view.kind, Place::Tab(beside));
        }
        if self.views.iter().count() == before {
            let text = format!("The template {file} was not used: no more views have room.");
            self.notify(NoticeLevel::Warning, text);
            return;
        }
        self.say_used(&format!("The template {file}"), missing.len());
    }

    /// Arranges the open data as `document`, the workspace in the file called
    /// `file`, has its own: its views and pages, and the colors, widths, limits
    /// and levels of states of its channels.
    pub(super) fn use_layout(&mut self, file: &str, document: WorkspaceDocument) {
        let stands = matched(&document.channels, &self.sources);
        let to_open = |id: &ChannelId| self.stand_in(&stands, id);
        let (views, gone, missing) = refitted(document.views, &to_open);
        let mut shown = views.iter().filter_map(|view| view.kind.channels());
        if shown.all(<[ChannelId]>::is_empty) {
            let text =
                format!("The layout of {file} was not used: no channel of its views is open.");
            self.notify(NoticeLevel::Warning, text);
            return;
        }
        let looks = document.channels.iter();
        let looks: Vec<_> = looks
            .filter_map(|channel| Some((to_open(&channel.id)?, channel)))
            .collect();
        for (id, channel) in looks {
            let Some(display) = self.display.get_mut(&id) else {
                continue;
            };
            *display = ChannelDisplay {
                color: channel.color,
                width: channel.width,
                limits: channel.limits.and_then(SavedLimits::to_set),
                ..*display
            };
            // One with no color of its own has the palette's at its place.
            display.trace = channel.trace;
            self.next_trace = self.next_trace.max(channel.trace.saturating_add(1));
            let levels = state_levels(channel);
            if levels.is_empty() {
                self.state_levels.remove(&id);
            } else {
                self.state_levels.insert(id, levels);
            }
        }
        self.views = Views::restore(views, document.active_view);
        self.layout = document.layout;
        self.layout.drop_views(&gone);
        self.layout.show(self.views.active().id);
        // Its views went with the others; its connection stays.
        self.terminal = None;
        self.window = None;
        self.say_used(&format!("The layout of {file}"), missing.len());
    }
}

#[cfg(test)]
mod tests;
