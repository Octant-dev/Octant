//! # Source door
//!
//! The state's side of removing a source: the intents `RemoveSource` and
//! `RemoveDisconnectedSources`. A source that is not connected can go, one by
//! one or every disconnected live source at once; it is forgotten everywhere
//! (its channels leave every view, its colors and styles go, its terminal
//! closes) and the memory it held goes back to the live sources that remain.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/source_door.rs` | State | Arturo de los Rios | 2026-11-30 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `remove_source`, `remove_disconnected_sources` | fn | the two intents |
//! | `AppState::source_removable` (tests), [`AppState::disconnected_live_count`] | fn | whether a source may go now, and how many disconnected live sources there are (for the menu) |
//!
//! ## What removing does
//!
//! | Forgotten | How |
//! |---|---|
//! | the source | leaves `sources`; the channel index is rebuilt, and the live connections' positions move up |
//! | its channels | leave every plot and readouts view (a plot also drops their ranges, hidden flags and highlights, with the colors of their states); a view left with no channel stays, empty |
//! | their colors and styles | leave the display map; `next_trace` is never lowered, so a later source of the same name gets a new color |
//! | its terminal | closes, docked or popped out; the runtime ends the capture as for Close terminal |
//! | its time | the extent is recomputed from the sources that remain (none: no time window); with no recording left the replay ends (no playhead, the default follow), with one left it goes on, the playhead kept inside it |
//! | its live window | follows from the channels that remain: [`AppState::live_window`] counts only them, and the staged trim gives the freed memory back |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::AppState`], [`crate::state::Source`] |
//! | Used by | [`AppState::apply`](super::AppState), the Sources panel |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::AppState;
use crate::state::difference::DERIVED;
use crate::state::{Follow, Source};
use octant_origin::ChannelId;

impl AppState {
    /// Returns whether the source called `name` may be removed now: it is
    /// open, it is not a connected live source, and it is not being exported.
    #[cfg(test)]
    pub(crate) fn source_removable(&self, name: &str) -> bool {
        self.sources
            .iter()
            .find(|source| source.name == name)
            .is_some_and(|source| self.removable(source))
    }

    /// Returns how many live sources are disconnected.
    pub(crate) fn disconnected_live_count(&self) -> usize {
        self.sources
            .iter()
            .filter(|source| Self::is_disconnected_live(source))
            .count()
    }

    /// Returns whether `source` is a live source with no connection.
    fn is_disconnected_live(source: &Source) -> bool {
        source.live_info().is_some_and(|info| !info.connected)
    }

    /// Returns whether `source` may be removed: not a connected live source,
    /// and not being exported.
    fn removable(&self, source: &Source) -> bool {
        let connected = source.live_info().is_some_and(|info| info.connected);
        !connected
            && !self
                .exports
                .iter()
                .any(|export| export.source == source.name)
    }

    /// The intent `RemoveSource`: removes the source called `name` when it
    /// may go, and says so in an Info notice.
    pub(super) fn remove_source(&mut self, name: &str) {
        let Some(label) = self
            .sources
            .iter()
            .find(|source| source.name == name)
            .filter(|source| self.removable(source))
            .map(|source| source.file.clone())
        else {
            return;
        };
        self.forget_source(name);
        self.notify(crate::state::NoticeLevel::Info, format!("Removed {label}"));
    }

    /// The intent `RemoveDisconnectedSources`: removes every live source that
    /// is not connected and not being exported, in one step.
    pub(super) fn remove_disconnected_sources(&mut self) {
        let names: Vec<(String, String)> = self
            .sources
            .iter()
            .filter(|source| Self::is_disconnected_live(source) && self.removable(source))
            .map(|source| (source.name.clone(), source.file.clone()))
            .collect();
        for (name, _) in &names {
            self.forget_source(name);
        }
        let text = match names.as_slice() {
            [] => return,
            [(_, label)] => format!("Removed {label}"),
            many => format!("Removed {} sources", many.len()),
        };
        self.notify(crate::state::NoticeLevel::Info, text);
    }

    /// Forgets the source called `name` everywhere.
    pub(super) fn forget_source(&mut self, name: &str) {
        if name == DERIVED {
            self.drop_all_differences();
        } else {
            // The differences that read it go first: they leave the derived
            // source, which may go too and move the others' places.
            self.drop_differences_of(name);
        }
        self.selected_sources.retain(|chosen| chosen != name);
        self.compared
            .forget(name, &crate::state::flights::flights(&self.sources));
        let Some(index) = self.sources.iter().position(|source| source.name == name) else {
            return;
        };
        self.forget_notices_about(Some(name));
        let source = self.sources.remove(index);
        let ids: Vec<ChannelId> = source
            .channels
            .iter()
            .map(|channel| channel.id().clone())
            .collect();
        for id in &ids {
            self.display.remove(id);
            self.state_levels.remove(id);
        }
        self.alerts.forget_source(name);
        self.views.forget_channels(&ids);
        self.rebuild_channel_index();
        self.live.source_removed(index);
        if self
            .terminal
            .as_ref()
            .is_some_and(|terminal| terminal.source == name)
        {
            self.close_terminal();
        }
        self.recompute_time();
    }

    /// Recomputes the time window after a source went: the extent of the
    /// sources that remain, the visible range kept as far as it fits; none
    /// left, no window (and no replay of what is gone).
    fn recompute_time(&mut self) {
        if self.sources.iter().any(|source| source.span().is_some()) {
            self.update_time(false);
        } else {
            self.time = None;
        }
        // A replay belongs to the recordings: with none left it ends as if
        // none had been opened; with some left it goes on over them, the
        // playhead kept inside what they cover.
        match self.replay_extent() {
            None => {
                self.playhead = None;
                self.replay_tick = None;
                if matches!(self.follow, Follow::Playhead(_)) {
                    self.follow = Follow::default();
                }
            }
            Some(extent) => {
                if let Some(playhead) = &mut self.playhead {
                    playhead.time = playhead.time.clamp(*extent.start(), *extent.end());
                }
                self.apply_replay();
            }
        }
        self.apply_follow();
    }
}

#[cfg(test)]
mod tests;
