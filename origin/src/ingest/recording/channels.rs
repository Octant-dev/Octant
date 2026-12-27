//! # The Channels of a Recording
//!
//! Makes channels of what a recording holds, so that a replay looks like the
//! live session did.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recording/channels.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Recording::take_channels`] | fn | the recorded channels as channels, moved and not copied |
//! | [`OpenedChannels`] | struct | the channels, and what was left out |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`], [`convert()`], [`SharedColumns`] |
//! | Used by | the app's recording opener |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{RecordedChannel, Recording};
use crate::column::SharedColumns;
use crate::{
    convert, Channel, ChannelData, ChannelDescription, ChannelId, ChannelKind, ChannelMeta,
    Timestamp,
};
use std::collections::HashSet;

/// The channels of a recording, made by [`Recording::take_channels`].
#[derive(Debug, Default)]
pub struct OpenedChannels {
    /// One channel for each recorded channel that could be made.
    pub channels: Vec<Channel>,
    /// Samples left out for being earlier than the one before them.
    pub out_of_order: u64,
    /// Recorded channels left out: one whose id is not valid, or whose id an
    /// earlier channel has.
    pub left_out_channels: u64,
    /// Values left out because the kind the file gives a channel does not
    /// allow them: not 0 or 1 for an on/off channel, not a whole number from
    /// 0 to 255 for a state.
    pub rejected: u64,
}

impl Recording {
    /// Moves the recorded channels out of the recording and makes a channel of
    /// each, with the id `<source>/<segment>`, its label and its unit, holding
    /// its samples as the kind the file's `Channels` frame gives it (floats
    /// when the file has none), by the rule of [`convert()`]. The recording
    /// keeps its other facts and has no channels afterwards.
    ///
    /// - The columns are moved, not copied, when the times are in order (the
    ///   common case), and each recorded channel is freed as it is converted,
    ///   so the recording and its channels are never all held at once.
    /// - Channels whose times are equal share one time column, so a recording
    ///   of a board that samples every channel together costs one column of
    ///   times; a column equal to one already built is freed at once.
    /// - A sample earlier than the one before it in its channel (a reconnect
    ///   of a device that restarted its clock) is left out, as a live source
    ///   leaves it out.
    /// - A channel whose id is not valid, or is one an earlier channel has (a
    ///   file is untrusted input: the writer allows it), is left out.
    #[must_use]
    pub fn take_channels(&mut self, source: &str) -> OpenedChannels {
        let mut descriptions = self.descriptions.take().unwrap_or_default().into_iter();
        let mut opening = Opening::default();
        for recorded in std::mem::take(&mut self.channels) {
            let description = descriptions.next().unwrap_or_default();
            match opening.open(source, recorded, &description) {
                Some(channel) => opening.opened.channels.push(channel),
                None => opening.opened.left_out_channels += 1,
            }
        }
        opening.opened
    }
}

/// The channels of a recording while they are made.
#[derive(Default)]
struct Opening {
    /// What has been made.
    opened: OpenedChannels,
    /// The ids of the channels made.
    taken: HashSet<ChannelId>,
    /// The time columns of the channels made, each once.
    times: SharedColumns<Timestamp>,
}

impl Opening {
    /// Makes the channel of `recorded`, as `description` says it is, or
    /// returns `None` when it is to be left out.
    fn open(
        &mut self,
        source: &str,
        recorded: RecordedChannel,
        description: &ChannelDescription,
    ) -> Option<Channel> {
        let RecordedChannel {
            info,
            mut times,
            mut values,
        } = recorded;
        let id = self.free_id(source, &info.segment)?;
        // The columns grew by doubling while the frames were read: give the
        // spare room back, one column at a time (a copy of one column, never
        // of the file).
        times.shrink_to_fit();
        values.shrink_to_fit();
        if !times.is_sorted() {
            let before = times.len();
            (times, values) = in_order(&times, &values);
            self.opened.out_of_order += (before - times.len()) as u64;
        }
        let data = if description.kind == ChannelKind::Number {
            ChannelData::Float(values)
        } else {
            let made = convert(&description.kind, &times, values);
            self.opened.rejected += made.rejected;
            times = made.times;
            made.data
        };
        let times = self.times.column(times);
        let channel = Channel::with_shared_times(id.clone(), times, data).ok()?;
        self.taken.insert(id);
        let meta = ChannelMeta {
            unit: info.unit,
            description: None,
            warning: description.warning,
            alarm: description.alarm,
            range: description.range,
        };
        Some(channel.with_label(info.label).with_meta(meta))
    }

    /// Returns the id of the channel `segment`, if it is valid and no channel
    /// made has it.
    fn free_id(&self, source: &str, segment: &str) -> Option<ChannelId> {
        // A segment is one step of the path: a `/` in it would make two.
        if segment.contains('/') {
            return None;
        }
        let id = ChannelId::parse(&format!("{source}/{segment}")).ok()?;
        (!self.taken.contains(&id)).then_some(id)
    }
}

/// Returns the samples of `times` and `values` that are not earlier than the
/// one kept before them.
fn in_order(times: &[Timestamp], values: &[f64]) -> (Vec<Timestamp>, Vec<f64>) {
    let mut kept_times: Vec<Timestamp> = Vec::with_capacity(times.len());
    let mut kept_values = Vec::with_capacity(values.len());
    for (time, value) in times.iter().zip(values) {
        if kept_times.last().is_none_or(|last| time >= last) {
            kept_times.push(*time);
            kept_values.push(*value);
        }
    }
    (kept_times, kept_values)
}
