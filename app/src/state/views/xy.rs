//! # XY View
//!
//! Defines [`XyView`], the state of one XY view: an X channel and up to
//! [`MAX_Y`] Y channels drawn against it, over the time the view shows (the
//! shared range or its own, as a plot's), as points or as lines, with equal
//! scales on both axes if asked, and with or without the limit lines.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/views/xy.rs` | State | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`XyView`] | struct | the channels (the first is X, the rest are Y), the time, the style, the equal-scales setting and whether the limit lines are hidden |
//! | [`XyStyle`] | enum | `Points` or `Lines` |
//! | [`XyView::x`], [`XyView::ys`] | fn | the X channel, and the Y channels |
//! | [`XyView::set_member`] | fn | adds a channel (the first is X, the next ones Y, never more than [`MAX_Y`] of them) or removes it; called by the reducer only |
//! | [`XyView::set_x`] | fn | makes a channel the X channel, taking it out of the Y channels |
//! | [`MAX_Y`] | const | 8 |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ChannelId`] from `octant_origin`; [`PlotTime`]; `serde` |
//! | Used by | [`super::ViewKind`] (its `Xy` variant); `ui::views::xy` |
//!
//! ## Design
//!
//! The channels are one list, X first, so that every place that asks a view
//! which channels it holds (the Sources panel's swatches, removing a source, a
//! workspace read back) answers for an XY view as for the others. Only number
//! channels can be in the view; the reducer refuses others with a reason, since
//! the view does not know what a channel is.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{hold, PlotTime};
use octant_origin::ChannelId;
use serde::{Deserialize, Serialize};

/// Most Y channels one XY view draws.
pub(crate) const MAX_Y: usize = 8;

/// How an XY view draws its pairs when there are few enough to draw one by
/// one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum XyStyle {
    /// A dot for each pair.
    #[default]
    Points,
    /// A line through the pairs in time order.
    Lines,
}

/// The state of an XY view.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct XyView {
    /// The X channel, then the Y channels, each once.
    #[serde(default)]
    pub(crate) channels: Vec<ChannelId>,
    /// Which time range the pairs are taken over.
    #[serde(default)]
    pub(crate) time: PlotTime,
    /// How the pairs are drawn.
    #[serde(default)]
    pub(crate) style: XyStyle,
    /// Whether a unit of X and a unit of Y are as long on the screen.
    #[serde(default, skip_serializing_if = "is_false")]
    pub(crate) equal_aspect: bool,
    /// Whether the limit lines are not drawn; stored this way round so that a
    /// view shows them unless told not to.
    #[serde(default, skip_serializing_if = "is_false")]
    pub(crate) hide_limit_lines: bool,
}

/// Returns whether `value` is false, for leaving a setting at its default out
/// of the file.
#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
fn is_false(value: &bool) -> bool {
    !*value
}

impl XyView {
    /// Returns the X channel, if the view has one.
    pub(crate) fn x(&self) -> Option<&ChannelId> {
        self.channels.first()
    }

    /// Returns the Y channels.
    pub(crate) fn ys(&self) -> &[ChannelId] {
        self.channels.get(1..).unwrap_or(&[])
    }

    /// Adds `channel` (the X channel when the view has none, else a Y channel)
    /// or removes it. Removing the X channel makes the first Y channel X.
    /// Returns `false`, changing nothing, for an add when the view already
    /// holds [`MAX_Y`] Y channels.
    pub(crate) fn set_member(&mut self, channel: &ChannelId, shown: bool) -> bool {
        // The X channel and those of the Y axis.
        hold(&mut self.channels, channel, shown, MAX_Y + 1)
    }

    /// Makes `channel` the X channel: it goes first, and leaves the Y
    /// channels if it was one. Returns `false`, changing nothing, when it is
    /// new and the view already holds [`MAX_Y`] Y channels.
    pub(crate) fn set_x(&mut self, channel: &ChannelId) -> bool {
        let known = self.channels.contains(channel);
        if !known && self.channels.len() > MAX_Y {
            return false;
        }
        self.channels.retain(|member| member != channel);
        self.channels.insert(0, channel.clone());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(path: &str) -> ChannelId {
        ChannelId::parse(path).unwrap()
    }

    #[test]
    fn the_first_channel_is_x_and_the_rest_are_y_each_held_once() {
        let mut view = XyView::default();
        assert_eq!((view.x(), view.ys()), (None, &[][..]));
        for path in ["a/x", "a/y", "a/z", "a/y"] {
            assert!(view.set_member(&id(path), true));
        }
        assert_eq!(view.x(), Some(&id("a/x")));
        assert_eq!(view.ys(), [id("a/y"), id("a/z")]);
        // Removing X makes the next channel X.
        view.set_member(&id("a/x"), false);
        assert_eq!((view.x(), view.ys()), (Some(&id("a/y")), &[id("a/z")][..]));
        view.set_member(&id("a/never"), false);
        assert_eq!(view.channels.len(), 2);
    }

    #[test]
    fn a_view_takes_one_x_and_no_more_than_eight_y() {
        let mut view = XyView::default();
        for n in 0..=MAX_Y {
            assert!(view.set_member(&id(&format!("a/c{n}")), true));
        }
        assert_eq!(view.ys().len(), MAX_Y);
        assert!(
            !view.set_member(&id("a/over"), true),
            "a ninth Y is refused"
        );
        assert!(!view.set_x(&id("a/over")), "and so is a new X past the cap");
        assert!(
            view.set_member(&id("a/c3"), true),
            "one it holds is still held"
        );
        // Leaving makes room.
        assert!(view.set_member(&id("a/c3"), false));
        assert!(view.set_member(&id("a/over"), true));
    }

    #[test]
    fn choosing_x_moves_a_channel_to_the_front_and_out_of_the_y_channels() {
        let mut view = XyView::default();
        for path in ["a/x", "a/y", "a/z"] {
            view.set_member(&id(path), true);
        }
        assert!(view.set_x(&id("a/z")));
        assert_eq!(view.channels, [id("a/z"), id("a/x"), id("a/y")]);
        assert!(view.set_x(&id("a/new")));
        assert_eq!(view.x(), Some(&id("a/new")));
        assert_eq!(view.ys().len(), 3);
    }

    #[test]
    fn a_default_view_saves_only_its_channels_and_time() {
        let json = serde_json::to_string(&XyView::default()).unwrap();
        assert_eq!(json, r#"{"channels":[],"time":"linked","style":"points"}"#);
        let back: XyView = serde_json::from_str("{}").unwrap();
        assert_eq!(back, XyView::default());
    }
}
