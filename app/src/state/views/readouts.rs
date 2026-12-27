//! # Readouts View
//!
//! Defines [`ReadoutsView`], the state of one readouts view: the channels it
//! shows as cards or as one bar chart, in order. It has no time axis, and no
//! cursors: a card shows one value of its channel, chosen by
//! the pointer or the last sample (see `ui::views::readouts`).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/views/readouts.rs` | State | Arturo de los Rios | 2026-11-20 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ReadoutsView`] | struct | the channels of a readouts view, by [`ChannelId`], one card each, in list order |
//! | [`ReadoutsView::styles`], [`CardStyle`] | field, enum | how each card is drawn: a number (the default and absent), a gauge or a bar |
//! | [`ReadoutsView::look`], [`ReadoutsLook`] | field, enum | whether the channels show as cards (the default) or as a bar chart, saved when a chart |
//! | [`ReadoutsView::set_member`] | fn | adds a channel (held once, at the end, never past [`MAX_VIEW_CHANNELS`]) or removes it; called by the reducer only |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ChannelId`] from `octant_origin`; [`MAX_VIEW_CHANNELS`]; `serde` |
//! | Used by | [`super::ViewKind`] (its `Readouts` variant); the card drawing code reads it through [`super::ViewKind::channels`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{hold, MAX_VIEW_CHANNELS};
use octant_origin::ChannelId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The state of a readouts view: one card per channel.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ReadoutsView {
    /// The channels shown, in card order, each once. A channel that is not
    /// loaded keeps its card, drawn as missing.
    #[serde(default)]
    pub(crate) channels: Vec<ChannelId>,
    /// How each card is drawn when it is not a number; only channels the view
    /// shows are listed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) styles: BTreeMap<ChannelId, CardStyle>,
    /// How the channels are laid out; saved when not as cards.
    #[serde(default, skip_serializing_if = "ReadoutsLook::is_cards")]
    pub(crate) look: ReadoutsLook,
}

/// How a readouts view lays its channels out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ReadoutsLook {
    /// A card for each.
    #[default]
    Cards,
    /// A bar for each, in one chart.
    Chart,
}

impl ReadoutsLook {
    /// Returns whether it is the default, which a file does not name.
    #[allow(clippy::trivially_copy_pass_by_ref, reason = "serde asks for it")]
    fn is_cards(&self) -> bool {
        *self == Self::Cards
    }
}

/// How a readout card shows its value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum CardStyle {
    /// A large number.
    #[default]
    Number,
    /// An arc filled to the value.
    Gauge,
    /// A bar filled to the value.
    Bar,
}

impl CardStyle {
    /// Every style, in the order a card's menu lists them.
    pub(crate) const ALL: [Self; 3] = [Self::Number, Self::Gauge, Self::Bar];
}

impl ReadoutsView {
    /// Adds `channel` at the end, or removes it. A channel is held once.
    /// Returns `false`, changing nothing, for an add when the view already
    /// holds [`MAX_VIEW_CHANNELS`] other channels; `true` otherwise.
    pub(crate) fn set_member(&mut self, channel: &ChannelId, shown: bool) -> bool {
        if !shown {
            self.styles.remove(channel);
        }
        hold(&mut self.channels, channel, shown, MAX_VIEW_CHANNELS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(path: &str) -> ChannelId {
        ChannelId::parse(path).unwrap()
    }

    #[test]
    fn readout_channels_are_held_once_in_insertion_order() {
        let mut readouts = ReadoutsView::default();
        for path in ["a/x", "a/y", "a/x"] {
            readouts.set_member(&id(path), true);
        }
        assert_eq!(readouts.channels, [id("a/x"), id("a/y")]);
        readouts.set_member(&id("a/x"), false);
        readouts.set_member(&id("a/never"), false);
        assert_eq!(readouts.channels, [id("a/y")]);
    }
}
