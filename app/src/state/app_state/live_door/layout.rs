//! # Live Door: Layouts
//!
//! The part of the live door about a connection's channels: their names, units
//! and kinds, given to a new source, or checked against the source the
//! connection continues, which gets back what it was when they are not its own.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/live_door/layout.rs` | State | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`AppState::live_layout`] | fn | takes the channels of a connection |
//! | [`AppState::live_relabel`] | fn | gives the channels the names of a header that came after the data |
//! | [`AppState::give_back`], [`AppState::stop_continuing`] | fn | lets go of a source whose channels are not this connection's |
//! | [`AppState::refuse_live`] | fn | ends a connection whose layout cannot be taken |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`LiveState`](super::LiveState); notices |
//! | Used by | the live door |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::live::{LiveReply, MAX_LIVE_CHANNELS};
use crate::state::{AppState, LiveId, NoticeLevel, Source};
use crate::workspace_file::MAX_CHANNELS;
use octant_origin::ingest::{ChannelNames, Layout};
use octant_origin::{Channel, ChannelDescription, ChannelId};

/// Returns whether two lists of descriptions say the same: an empty one says
/// every channel is a plain number.
fn same_descriptions(held: &[ChannelDescription], incoming: &[ChannelDescription]) -> bool {
    let plain = ChannelDescription::default();
    let length = held.len().max(incoming.len());
    (0..length).all(|at| held.get(at).unwrap_or(&plain) == incoming.get(at).unwrap_or(&plain))
}

/// Returns whether `labels` are `ch1`, `ch2`, ... in order: channels named
/// from data, before any header named them.
fn is_generic(labels: &[&str]) -> bool {
    labels
        .iter()
        .enumerate()
        .all(|(at, label)| *label == format!("ch{}", at + 1))
}

impl AppState {
    /// Keeps the channel names of `id`, or refuses the connection when there
    /// are more channels than can be shown.
    pub(super) fn live_layout(&mut self, id: LiveId, layout: Layout) -> LiveReply {
        let Some(position) = self.live_position(id) else {
            return LiveReply::Continue;
        };
        if self.live.connections[position].layout.is_some() {
            return LiveReply::Continue;
        }
        if self.live.connections[position].continuing.is_some() {
            if self.continued_layout_matches(position, &layout) {
                // A source named from data (`ch1`, ...) takes the real names
                // of a reconnect that has them.
                if let Some(index) = self.live.connections[position].source {
                    self.name_source(index, &layout.channels);
                }
                let connection = &mut self.live.connections[position];
                connection.continuing = None;
                connection.layout = Some(layout);
                return LiveReply::Continue;
            }
            self.stop_continuing(position);
        }
        let count = layout.channels.names.len();
        if count > MAX_LIVE_CHANNELS {
            let reason = format!(
                "it sends {count} channels; a live source holds at most {MAX_LIVE_CHANNELS}"
            );
            return self.refuse_live(position, &reason);
        }
        if self.display.len() + count > MAX_CHANNELS {
            return self.refuse_live(position, "it has more channels than Octant can show");
        }
        self.live.connections[position].layout = Some(layout);
        LiveReply::Continue
    }

    /// Names channels that were first named from data: the connection's
    /// layout, and its source's channels if it has one, take the new names and
    /// units. The channels' ids, colors and plots do not change.
    pub(super) fn live_relabel(&mut self, id: LiveId, channels: &ChannelNames) {
        let Some(position) = self.live_position(id) else {
            return;
        };
        let connection = &mut self.live.connections[position];
        let Some(layout) = &mut connection.layout else {
            return;
        };
        if layout.channels.names.len() != channels.names.len() {
            return;
        }
        layout.channels.clone_from(channels);
        if let Some(index) = connection.source {
            self.name_source(index, channels);
        }
    }

    /// Gives the channels of the source at `index` the names that came for
    /// them after its data: a source whose labels are real already, and not
    /// these, keeps its own, and answers to these beside them.
    fn name_source(&mut self, index: usize, channels: &ChannelNames) {
        self.relabel_source(index, &channels.labels, &channels.units);
        self.alias_late_names(index, &channels.names);
    }

    /// Lets the channels of the source at `index` be found by the names a
    /// late header gave them, beside their own ids: a workspace holds
    /// `source/mode`, and the channel the board's data named `source/ch5`
    /// answers to both. The ids themselves do not change.
    fn alias_late_names(&mut self, index: usize, names: &[String]) {
        let Some(source) = self.sources.get_mut(index) else {
            return;
        };
        if source.channels.len() != names.len() {
            return;
        }
        let aliases: Option<Vec<ChannelId>> = names
            .iter()
            .map(|name| ChannelId::parse(&format!("{}/{name}", source.name)).ok())
            .collect();
        // Kept on the source, so every build of the index has them.
        source.aliases = aliases.unwrap_or_default();
        self.rebuild_channel_index();
    }

    /// Gives the channels of the source at `index` the labels and units
    /// `labels` and `units`, when they are the same channels: as many, and
    /// either named from data so far or already named so.
    fn relabel_source(&mut self, index: usize, labels: &[String], units: &[Option<String>]) {
        let Some(source) = self.sources.get_mut(index) else {
            return;
        };
        let held: Vec<&str> = source.channels.iter().map(Channel::label).collect();
        let same = held.len() == labels.len()
            && (is_generic(&held) || held.iter().zip(labels).all(|(held, label)| held == label));
        if !same {
            return;
        }
        for (at, channel) in source.channels.iter_mut().enumerate() {
            channel.set_label(labels[at].clone());
            channel.set_unit(units.get(at).cloned().flatten());
        }
    }

    /// Returns whether `layout` has the channels of the source the connection
    /// at `position` continues, in the same order.
    fn continued_layout_matches(&self, position: usize, layout: &Layout) -> bool {
        let Some(source) = self.live.connections[position]
            .source
            .and_then(|index| self.sources.get(index))
        else {
            return false;
        };
        let held: Vec<&str> = source.channels.iter().map(Channel::label).collect();
        let incoming: Vec<&str> = layout.channels.labels.iter().map(String::as_str).collect();
        // The same kinds, limits and ranges: a device file that says other
        // kinds is another layout, as other channels are.
        let same_kinds = source.live_info().is_some_and(|info| {
            let incoming = layout.descriptions.as_deref().unwrap_or_default();
            same_descriptions(&info.described, incoming)
        });
        // The same channels in the same order; or as many, when either side
        // is only named from data (`ch1`, ...): a board that sends its header
        // only after a reset is connected to with real names or without them.
        held.len() == incoming.len()
            && same_kinds
            && (held == incoming || is_generic(&held) || is_generic(&incoming))
    }

    /// The layout of the connection at `position` is not that of the source
    /// it was to continue: the source goes back to how it was, and the
    /// connection gets a name of its own, with a notice.
    fn stop_continuing(&mut self, position: usize) {
        if !self.give_back(position) {
            return;
        }
        let asked = self.live.connections[position].name.clone();
        let name = self.unique_name(&asked);
        self.live.connections[position].name.clone_from(&name);
        self.notify_about(
            NoticeLevel::Warning,
            format!("{asked} sent different channels, so it opened as {name}."),
            &name,
        );
    }

    /// Gives the source that the connection at `position` was to continue
    /// back what it was before: disconnected, its link, latest connection,
    /// transport, device file and counters; the connection has no source
    /// then. Returns whether it was continuing one.
    pub(super) fn give_back(&mut self, position: usize) -> bool {
        let connection = &mut self.live.connections[position];
        let Some(previous) = connection.continuing.take() else {
            return false;
        };
        let earlier = connection.earlier;
        if let Some(info) = connection
            .source
            .take()
            .and_then(|index| self.sources.get_mut(index))
            .and_then(Source::live_info_mut)
        {
            info.connected = false;
            info.link = previous.link;
            info.id = previous.id;
            info.description = previous.description;
            info.device = previous.device;
            info.stats = earlier;
            info.connections -= 1;
        }
        true
    }

    /// Ends the connection at `position` with a notice and asks the runtime
    /// to stop it.
    pub(super) fn refuse_live(&mut self, position: usize, reason: &str) -> LiveReply {
        let connection = self.live.connections.remove(position);
        self.notify_about(
            NoticeLevel::Error,
            connection
                .kind
                .could_not_start(&connection.description, reason),
            &connection.name,
        );
        LiveReply::Stop
    }
}

#[cfg(test)]
mod tests;
