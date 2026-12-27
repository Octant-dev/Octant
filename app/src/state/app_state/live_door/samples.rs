//! # Live Door: Samples
//!
//! The part of the live door about samples: the first of a connection make its
//! source, with its channels in plots as a file's are; later ones are appended
//! in place; and what is said of a board that sent data without its names.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/live_door/samples.rs` | State | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`AppState::live_samples`] | fn | takes a batch: the first makes the source, the later ones append to it |
//! | [`AppState::live_quiet`], [`AppState::live_begins_again`] | fn | a stretch with no samples, and a source that goes on after one |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`append_batches`], [`typed_channel`]; `load_door` (adds the source); notices |
//! | Used by | the live door |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::app_state::live_door::memory::mib_bytes;
use crate::state::live::LiveReply;
use crate::state::{AppState, LinkHealth, LiveId, LiveInfo, NoticeLevel, Source};
use octant_origin::ingest::{ChannelNames, ChannelSamples, LiveStats};
use octant_origin::{
    Channel, ChannelData, ChannelDescription, ChannelId, ChannelKind, ChannelMeta, Timestamp,
};
use std::sync::Arc;

/// Makes an empty channel of the kind and limits `description` gives, with
/// the label and unit it is shown with.
fn typed_channel(
    id: ChannelId,
    description: &ChannelDescription,
    label: String,
    unit: Option<String>,
) -> Option<Channel> {
    let none = std::iter::empty::<(Timestamp, f64)>();
    let channel = match &description.kind {
        ChannelKind::Number => Channel::float(id, none),
        ChannelKind::Boolean => Channel::boolean(id, std::iter::empty::<(Timestamp, bool)>()),
        ChannelKind::State(labels) => {
            Channel::state(id, labels.to_vec(), std::iter::empty::<(Timestamp, u32)>()).ok()?
        }
    };
    Some(channel.with_label(label).with_meta(ChannelMeta {
        unit,
        description: None,
        warning: description.warning,
        alarm: description.alarm,
        range: description.range,
    }))
}

/// Appends each batch to its channel of `source` in place, refusing (and
/// counting) one that starts before its channel's last time, and returns the
/// newest time appended. Nothing is cloned and nothing is trimmed.
fn append_batches(source: &mut Source, batches: Vec<ChannelSamples>) -> Option<Timestamp> {
    let mut newest = None;
    let mut refused = 0_u64;
    let mut rejected = 0_u64;
    for batch in batches {
        let Some(channel) = source.channels.get_mut(batch.channel) else {
            continue;
        };
        let kind = channel.kind();
        if kind == ChannelKind::Number {
            let count = batch.times.len() as u64;
            let last = batch.times.last().copied();
            match channel.append(&batch.times, ChannelData::Float(batch.values)) {
                Ok(()) => newest = newest.max(last),
                Err(_) => refused += count,
            }
            continue;
        }
        // On/off and state channels take only what their kind allows, the
        // same rule as a recording's; the labels of a state grow to a new
        // code first.
        let made = octant_origin::convert(&kind, &batch.times, batch.values);
        rejected += made.rejected;
        if let ChannelData::State { labels, .. } = &made.data {
            if channel
                .state_labels()
                .is_some_and(|held| held.len() < labels.len())
                && channel.grow_state_labels(Arc::clone(labels)).is_err()
            {
                refused += made.times.len() as u64;
                continue;
            }
        }
        let count = made.times.len() as u64;
        let last = made.times.last().copied();
        match channel.append(&made.times, made.data) {
            Ok(()) => newest = newest.max(last),
            Err(_) => refused += count,
        }
    }
    source.rows = source.channels.iter().map(Channel::len).max().unwrap_or(0);
    if let Some(info) = source.live_info_mut() {
        info.refused += refused;
        info.rejected += rejected;
    }
    newest
}

impl AppState {
    /// Makes the source of the connection at `position` from its first
    /// samples, or appends to it.
    pub(super) fn live_samples(&mut self, id: LiveId, batches: Vec<ChannelSamples>) -> LiveReply {
        let Some(position) = self.live_position(id) else {
            return LiveReply::Continue;
        };
        if self.live.connections[position].layout.is_none()
            || batches.iter().all(|batch| batch.values.is_empty())
        {
            return LiveReply::Continue;
        }
        let reply = match self.live.connections[position].source {
            Some(source) => {
                if !self.live.connections[position].delivered {
                    self.live_begins_again(source);
                }
                self.grow_live_source(source, batches);
                LiveReply::Continue
            }
            None => match self.create_live_source(position, batches) {
                LiveReply::Continue => LiveReply::Continue,
                // Refused: the connection is gone, and nothing else changes.
                LiveReply::Stop => return LiveReply::Stop,
            },
        };
        // The budget the user has chosen is in force from here on, not from
        // the start: a connection that fails to open, says nothing or is
        // refused must not cost the other sources their history.
        if !std::mem::replace(&mut self.live.connections[position].delivered, true) {
            self.live.budget = mib_bytes(self.live.chosen_mib);
        }
        self.apply_follow();
        reply
    }

    /// Says that `device`, over the connection `id`, names its channels
    /// otherwise than its file does.
    pub(super) fn live_header_mismatch(&mut self, id: LiveId, device: &str) {
        let Some(position) = self.live_position(id) else {
            return;
        };
        let name = self.live.connections[position].name.clone();
        let text = format!(
            "{device} sent a header that differs from its device file; the file's names are kept."
        );
        self.notify_about(NoticeLevel::Warning, text, &name);
    }

    /// Notes that no sample had come from the connection `id` by `until`.
    pub(super) fn live_quiet(&mut self, id: LiveId, until: Timestamp) {
        let connection = self.live.connections.iter().find(|item| item.id == id);
        let source = connection.and_then(|item| self.sources.get_mut(item.source?));
        if let Some(listened) = source.and_then(|source| source.listened.as_mut()) {
            listened.note_quiet(until);
        }
    }

    /// Notes that the samples of the source at `index` come over a new
    /// connection from here on.
    fn live_begins_again(&mut self, index: usize) {
        let Some(source) = self.sources.get_mut(index) else {
            return;
        };
        let newest = source.span().map(|span| *span.end());
        if let (Some(listened), Some(newest)) = (&mut source.listened, newest) {
            listened.begin_again(newest);
        }
    }

    /// Makes the source of the connection at `position`, with the first
    /// `batches` in it, and adds it as a file would be.
    fn create_live_source(&mut self, position: usize, batches: Vec<ChannelSamples>) -> LiveReply {
        let connection = &self.live.connections[position];
        let Some(layout) = connection.layout.as_ref() else {
            return LiveReply::Continue;
        };
        let name = connection.name.clone();
        let ChannelNames {
            names,
            labels,
            units,
        } = &layout.channels;
        let described = layout.descriptions.clone().unwrap_or_default();
        let plain = ChannelDescription::default();
        let channels: Option<Vec<Channel>> = names
            .iter()
            .enumerate()
            .map(|(at, column)| {
                let id = ChannelId::parse(&format!("{name}/{column}")).ok()?;
                typed_channel(
                    id,
                    described.get(at).unwrap_or(&plain),
                    labels.get(at).unwrap_or(column).clone(),
                    units.get(at).cloned().flatten(),
                )
            })
            .collect();
        let info = LiveInfo {
            id: connection.id,
            kind: connection.kind,
            description: connection.description.clone(),
            connected: true,
            stats: LiveStats::default(),
            connections: 1,
            link: LinkHealth::default(),
            refused: 0,
            rejected: 0,
            described,
            trimmed: false,
            recording: None,
            device: connection.device.clone(),
        };
        let Some(channels) = channels else {
            return self.refuse_live(position, "its channel names are not usable");
        };
        // It is called what its device file calls the device; the channels keep
        // the connection's name, so what refers to them still finds them.
        let label = info.device.as_ref().map(|(device, _)| device.clone());
        let mut source = Source::live(name, info, channels);
        if let Some(label) = label.filter(|label| self.sources.iter().all(|s| s.file != *label)) {
            source.file = label;
        }
        append_batches(&mut source, batches);
        if self.over_the_channel_cap(&source) {
            return self.refuse_live(position, "it has more channels than Octant can show");
        }
        let index = self.sources.len();
        let name = source.name.clone();
        let count = source.channels.len();
        self.add(source);
        self.live.connections[position].source = Some(index);
        self.say_no_header(&name, count);
        LiveReply::Continue
    }

    /// Tells the user, once for the connection that made the source `name`,
    /// that its channels are named from data because it sent no header, when
    /// a view holds channels of that name that are not loaded: they are
    /// missing for that reason, and a late header or a device file resolves
    /// them. No bytes are sent to the device.
    fn say_no_header(&mut self, name: &str, count: usize) {
        if self.header_less_source(name).is_none() {
            return;
        }
        let waiting = self.views().iter().any(|view| {
            view.kind.channels().is_some_and(|channels| {
                channels
                    .iter()
                    .any(|id| id.source() == name && self.channel(id).is_none())
            })
        });
        if waiting {
            self.notify_about(
                NoticeLevel::Info,
                format!(
                    "{name} sent no header, so its channels are named ch1 to ch{count} and this workspace's {name} channels are missing. Connect it with its device file, or have the device send its header."
                ),
                name,
            );
        }
    }

    /// Appends `batches` to the channels of the source at `index`, in place,
    /// and extends the time extent. Nothing is trimmed here: that is
    /// [`trim_live_sources`](Self::trim_live_sources), once a poll.
    fn grow_live_source(&mut self, index: usize, batches: Vec<ChannelSamples>) {
        let Some(source) = self.sources.get_mut(index) else {
            return;
        };
        let newest = append_batches(source, batches);
        if self.time.is_none() {
            // The source was made before any channel had a sample.
            self.update_time(true);
        } else if let (Some(time), Some(end)) = (&mut self.time, newest) {
            time.extend_to(end);
        }
    }
}

#[cfg(test)]
mod tests;
