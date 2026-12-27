//! # Channel Sets
//!
//! Defines [`ChannelSet`], the channels loaded into a workspace: unique by
//! [`ChannelId`], kept in insertion order, with the time extent they cover
//! together.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/channel_set.rs` | Core | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ChannelSet`] | struct | channels in insertion order, unique by id |
//! | [`ChannelSet::insert`] | fn | appends a channel; rejects a duplicate id |
//! | [`ChannelSet::get`], [`ChannelSet::contains`] | fn | lookup by [`ChannelId`], `O(1)` |
//! | [`ChannelSet::channels`], [`ChannelSet::first`] | fn | all channels in order, or the first |
//! | [`ChannelSet::len`], [`ChannelSet::is_empty`] | fn | channel count |
//! | [`ChannelSet::extent`] | fn | union of all channel time spans; zero-length at the epoch when empty |
//! | `TryFrom<Vec<Channel>>` | trait impl | builds a set; fails on the first duplicate |
//! | [`DuplicateChannel`] | struct | error naming the repeated id |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`] (elements, [`Channel::time_span`]), [`ChannelId`] (index keys), [`TimeRange`] |
//! | Used by | not used by the app yet |
//!
//! ## Design
//!
//! Channels keep the order they were added in, which is the order the
//! interface lists them. Identity is the [`ChannelId`]: an index from id to
//! position gives `O(1)` lookup, and inserting an id that is already present
//! is an error rather than a silent replacement. The set's
//! [extent](ChannelSet::extent) is the union of every non-empty channel's
//! [time span](Channel::time_span); it seeds the [`TimeWindow`].
//!
//! [`TimeWindow`]: crate::TimeWindow
//!
//! ```mermaid
//! flowchart LR
//!     A["Channel a/x<br/>2 s … 7 s"] --> U{{"union of time spans"}}
//!     B["Channel a/y<br/>5 s … 11 s"] --> U
//!     C["Channel a/z<br/>(empty)"] -. ignored .-> U
//!     U --> E["extent<br/>2 s … 11 s"]
//!     E --> W["TimeWindow::new(extent)"]
//! ```
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::{Channel, ChannelId, TimeRange, Timestamp};
use std::collections::HashMap;
use std::fmt;

/// The channels loaded into a workspace: unique by id, in insertion order.
///
/// # Examples
///
/// ```
/// use octant_origin::{Channel, ChannelId, ChannelSet, Timestamp};
/// use std::time::Duration;
///
/// let seconds = |s| Timestamp::UNIX_EPOCH + Duration::from_secs(s);
/// let id = |path| ChannelId::parse(path).unwrap();
/// let set = ChannelSet::try_from(vec![
///     Channel::float(id("a/x"), [(seconds(2), 0.0), (seconds(7), 0.0)]),
///     Channel::float(id("a/y"), [(seconds(11), 0.0)]),
/// ])
/// .unwrap();
///
/// assert_eq!(set.len(), 2);
/// assert!(set.contains(&id("a/y")));
/// assert_eq!(set.extent(), seconds(2)..=seconds(11));
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelSet {
    /// Channels in insertion order.
    channels: Vec<Channel>,
    /// Position of each channel in `channels`, by id.
    index: HashMap<ChannelId, usize>,
}

impl ChannelSet {
    /// Appends `channel` after the existing ones.
    ///
    /// # Errors
    ///
    /// Returns [`DuplicateChannel`] when a channel with the same id is
    /// already in the set; the set is left unchanged.
    pub fn insert(&mut self, channel: Channel) -> Result<(), DuplicateChannel> {
        if self.index.contains_key(channel.id()) {
            return Err(DuplicateChannel(channel.id().clone()));
        }
        self.index.insert(channel.id().clone(), self.channels.len());
        self.channels.push(channel);
        Ok(())
    }

    /// Returns the loaded channels in insertion order.
    #[must_use]
    pub fn channels(&self) -> &[Channel] {
        &self.channels
    }

    /// Returns the first channel, if any.
    #[must_use]
    pub fn first(&self) -> Option<&Channel> {
        self.channels.first()
    }

    /// Returns the channel with `id`, if it is loaded.
    #[must_use]
    pub fn get(&self, id: &ChannelId) -> Option<&Channel> {
        self.index
            .get(id)
            .and_then(|&position| self.channels.get(position))
    }

    /// Returns `true` when a channel with `id` is loaded.
    #[must_use]
    pub fn contains(&self, id: &ChannelId) -> bool {
        self.index.contains_key(id)
    }

    /// Returns the number of channels.
    #[must_use]
    pub fn len(&self) -> usize {
        self.channels.len()
    }

    /// Returns `true` when no channel is loaded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.channels.is_empty()
    }

    /// Returns the time covered by all samples, from the earliest to the latest.
    ///
    /// Empty channels do not contribute. When no channel has samples, the
    /// extent is the zero-length range at [`Timestamp::UNIX_EPOCH`], so a [`TimeWindow`]
    /// built from it is always valid.
    ///
    /// [`TimeWindow`]: crate::TimeWindow
    #[must_use]
    pub fn extent(&self) -> TimeRange {
        self.channels
            .iter()
            .filter_map(Channel::time_span)
            .reduce(|union, span| {
                (*union.start()).min(*span.start())..=(*union.end()).max(*span.end())
            })
            .unwrap_or(Timestamp::UNIX_EPOCH..=Timestamp::UNIX_EPOCH)
    }
}

impl TryFrom<Vec<Channel>> for ChannelSet {
    type Error = DuplicateChannel;

    /// Builds a set from `channels`, keeping their order.
    fn try_from(channels: Vec<Channel>) -> Result<Self, Self::Error> {
        let mut set = Self::default();
        for channel in channels {
            set.insert(channel)?;
        }
        Ok(set)
    }
}

/// A channel id that is already present in a [`ChannelSet`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuplicateChannel(pub ChannelId);

impl fmt::Display for DuplicateChannel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "channel '{}' is already loaded", self.0)
    }
}

impl std::error::Error for DuplicateChannel {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn seconds(value: u64) -> Timestamp {
        Timestamp::UNIX_EPOCH + Duration::from_secs(value)
    }

    fn id(path: &str) -> ChannelId {
        ChannelId::parse(path).unwrap()
    }

    fn channel(path: &str, times: &[u64]) -> Channel {
        Channel::float(id(path), times.iter().map(|&time| (seconds(time), 0.0)))
    }

    #[test]
    fn empty_set_has_a_zero_extent() {
        let set = ChannelSet::default();
        assert!(set.is_empty());
        assert_eq!(set.len(), 0);
        assert_eq!(set.first(), None);
        assert_eq!(set.extent(), Timestamp::UNIX_EPOCH..=Timestamp::UNIX_EPOCH);
    }

    #[test]
    fn extent_is_the_union_of_channel_spans() {
        let set =
            ChannelSet::try_from(vec![channel("a", &[2, 7]), channel("b", &[5, 11])]).unwrap();
        assert_eq!(set.extent(), seconds(2)..=seconds(11));
    }

    #[test]
    fn empty_channels_do_not_affect_the_extent() {
        let set = ChannelSet::try_from(vec![channel("empty", &[]), channel("a", &[3, 4])]).unwrap();
        assert_eq!(set.extent(), seconds(3)..=seconds(4));
    }

    #[test]
    fn a_set_of_only_empty_channels_has_a_zero_extent() {
        let set = ChannelSet::try_from(vec![channel("empty", &[])]).unwrap();
        assert_eq!(set.extent(), Timestamp::UNIX_EPOCH..=Timestamp::UNIX_EPOCH);
    }

    #[test]
    fn insertion_order_is_kept_and_lookup_is_by_id() {
        let mut set = ChannelSet::try_from(vec![channel("z/last", &[1])]).unwrap();
        set.insert(channel("a/first", &[2])).unwrap();
        let ids: Vec<_> = set.channels().iter().map(|c| c.id().as_str()).collect();
        assert_eq!(ids, ["z/last", "a/first"], "insertion order, not sorted");
        assert_eq!(set.get(&id("a/first")).map(Channel::len), Some(1));
        assert!(set.contains(&id("z/last")));
        assert_eq!(set.get(&id("missing")), None);
    }

    #[test]
    fn duplicate_ids_are_rejected_and_leave_the_set_unchanged() {
        let mut set = ChannelSet::try_from(vec![channel("a", &[1])]).unwrap();
        let error = set.insert(channel("a", &[1, 2, 3])).unwrap_err();
        assert_eq!(error, DuplicateChannel(id("a")));
        assert_eq!(error.to_string(), "channel 'a' is already loaded");
        assert_eq!(set.len(), 1);
        assert_eq!(set.get(&id("a")).map(Channel::len), Some(1));
        assert!(ChannelSet::try_from(vec![channel("b", &[]), channel("b", &[])]).is_err());
    }
}
