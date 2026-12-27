//! # Plot View
//!
//! Defines [`PlotView`], the state of one plot: which channels it shows and
//! the manual value range of any lane ([`ValueRange`]). A new kind of view
//! gets a module beside this one (see [`super`]).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/views/plot.rs` | State | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`PlotView`] | struct | the channels a plot shows, in lane order, by [`ChannelId`]; `set_member` refuses a channel past [`MAX_VIEW_CHANNELS`] |
//! | [`ValueRange`] | struct | a lane's manual value axis, `low` to `high`; `new` refuses non-finite or unordered bounds |
//! | `PlotView::hidden` | field | the channels hidden in this plot, saved when there are any |
//! | `PlotView::show_samples` | field | whether the plot dots each sample, saved when on |
//! | `PlotView::fill` | field | whether the area between each number trace and zero is filled, saved when on |
//! | `PlotView::hide_limit_lines` | field | whether the plot leaves out the dashed lines at its channels' limits (they show by default), saved when on |
//! | [`RowStyle`], [`Highlight`] | enum, struct | how on/off and state rows draw (bars or steps), and which states a channel highlights and in which colors, with the limits a file may hold |
//! | [`LegendOptions`], [`Marker`] | struct, enum | what a legend shows (names, values) and how it marks colors (dash or dot); `PlotView::legend`, saved when not the default |
//! | [`Basis`] | enum | what the measurement table weighs by, time or sample; `PlotView::basis`, saved when not by time |
//! | [`HoverInfo`] | enum | the values under the pointer as a tooltip, pinned to a corner, or off; `PlotView::hover`, saved when not the tooltip |
//! | `PlotView::rows`, `PlotView::highlight` | field | the row style, saved when steps, and the highlights that are not the default |
//! | [`Stacking`] | enum | `Overlay` (one value axis, a legend) or `Lanes` (one lane per channel); `PlotView::overlay()` is a new plot |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ChannelId`] from `octant_origin`; [`MAX_VIEW_CHANNELS`]; `serde` |
//! | Used by | [`super::ViewKind`] (its `Plot` variant); the plot drawing code reads it through [`super::ViewKind::channels`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::super::cursors::Cursors;
use super::super::display::Rgb;
use super::{hold, MAX_VIEW_CHANNELS};
use octant_origin::{ChannelId, Timestamp};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A fixed range for a lane's value axis, from `low` to `high`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ValueRange {
    /// The value at the lane's bottom.
    pub(crate) low: f64,
    /// The value at the lane's top.
    pub(crate) high: f64,
}

impl ValueRange {
    /// Returns the range from `low` to `high`, or `None` unless both are
    /// finite and `low < high`.
    pub(crate) fn new(low: f64, high: f64) -> Option<Self> {
        (low.is_finite() && high.is_finite() && low < high).then_some(Self { low, high })
    }

    /// Returns whether the range is valid, as [`ValueRange::new`] decides:
    /// for one that was read from a file.
    pub(crate) fn is_valid(&self) -> bool {
        Self::new(self.low, self.high).is_some()
    }
}

/// How a plot draws its channels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Stacking {
    /// Every numeric channel on one shared value axis, with a legend.
    Overlay,
    /// A lane for each unit of the number channels, one for the on/off channels
    /// and one for the state channels. What a file from before overlays meant,
    /// so it is the serde default; new plots ask for [`Stacking::Overlay`].
    #[default]
    Lanes,
    /// A lane for each channel, in the plot's order, which the same channel of
    /// several sources shares: how two runs of one thing are compared.
    Channels,
}

impl Stacking {
    /// Returns whether each channel has a lane of its own.
    pub(crate) fn by_channel(self) -> bool {
        match self {
            Self::Channels => true,
            Self::Overlay | Self::Lanes => false,
        }
    }
}

/// How a plot in lanes draws its on/off and state rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum RowStyle {
    /// A bar or a band per state, the chosen states highlighted.
    #[default]
    Bars,
    /// A line stepping between the states' levels.
    Steps,
}

impl RowStyle {
    /// Returns whether this is the default, which a file leaves out.
    // `skip_serializing_if` calls it with a reference.
    #[allow(clippy::trivially_copy_pass_by_ref)]
    pub(crate) fn is_bars(&self) -> bool {
        matches!(self, Self::Bars)
    }
}

/// How a legend marks each channel's color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Marker {
    /// A short horizontal line, like a piece of the trace.
    #[default]
    Dash,
    /// A filled circle.
    Dot,
}

/// What a plot's legend says: the channels' names, their values, and how
/// their color is marked. Each part can be switched off, so a narrow panel
/// keeps its plot readable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LegendOptions {
    /// Whether the names show.
    #[serde(default = "shown", skip_serializing_if = "is_shown")]
    pub(crate) names: bool,
    /// Whether the values (at the hover, A or the last sample) show.
    #[serde(default = "shown", skip_serializing_if = "is_shown")]
    pub(crate) values: bool,
    /// How each channel's color is marked.
    #[serde(default, skip_serializing_if = "Marker::is_dash")]
    pub(crate) marker: Marker,
}

impl Default for LegendOptions {
    fn default() -> Self {
        Self {
            names: true,
            values: true,
            marker: Marker::Dash,
        }
    }
}

impl LegendOptions {
    /// Returns whether these are the defaults, which a file leaves out.
    // `skip_serializing_if` calls it with a reference.
    #[allow(clippy::trivially_copy_pass_by_ref)]
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl Marker {
    /// Returns whether this is the default, which a file leaves out.
    #[allow(clippy::trivially_copy_pass_by_ref)]
    fn is_dash(&self) -> bool {
        matches!(self, Self::Dash)
    }
}

/// The serde default of a part of the legend: shown.
fn shown() -> bool {
    true
}

/// Whether a part of the legend is shown, which a file leaves out.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_shown(value: &bool) -> bool {
    *value
}

/// What the plot shows of the values under the pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum HoverInfo {
    /// A box beside the pointer with the time and every channel's value.
    #[default]
    Tooltip,
    /// The same box, pinned to the plot's top-right corner, so it never
    /// covers what is under the pointer.
    Pinned,
    /// No box: the crosshair, and the legend's values follow the pointer.
    Off,
}

impl HoverInfo {
    /// Every choice, in menu order.
    pub(crate) const ALL: [Self; 3] = [Self::Tooltip, Self::Pinned, Self::Off];

    /// Returns the choice's name, as menus show it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Tooltip => "Tooltip",
            Self::Pinned => "Pinned",
            Self::Off => "Off",
        }
    }

    /// Returns whether this is the default, which a file leaves out.
    #[allow(clippy::trivially_copy_pass_by_ref)]
    pub(crate) fn is_tooltip(&self) -> bool {
        matches!(self, Self::Tooltip)
    }
}

/// What the measurement table between the cursors weighs its mean, RMS and
/// spread by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Basis {
    /// Every value weighted by how long it held.
    #[default]
    Time,
    /// Every sample counted once.
    Sample,
}

impl Basis {
    /// Returns the name the table's switch shows.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Time => "By time",
            Self::Sample => "By sample",
        }
    }

    /// Returns whether this is the default, which a file leaves out.
    #[allow(clippy::trivially_copy_pass_by_ref)]
    pub(crate) fn is_time(&self) -> bool {
        matches!(self, Self::Time)
    }
}

/// Most states a highlight may name, when read from a file.
pub(crate) const MAX_HIGHLIGHT_STATES: usize = 64;
/// Longest a highlighted state's label may be, in bytes, when read from a file.
pub(crate) const MAX_STATE_LABEL: usize = 128;

/// Which states of an on/off or state channel a plot highlights, and what it
/// does with the others.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Highlight {
    /// The highlighted states' labels (`true` and `false` for an on/off
    /// channel). A label the data does not contain is kept: it may appear in
    /// a later recording.
    #[serde(default)]
    pub(crate) states: BTreeSet<String>,
    /// Whether the other states are reduced to a hairline instead of shown
    /// muted. Meaningless without a highlight, so then it is off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) only: bool,
    /// A color per state the user chose; a state not listed takes the
    /// channel's color. Like `states`, a label the data does not contain is
    /// kept.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) colors: BTreeMap<String, Rgb>,
}

impl Highlight {
    /// Returns the highlight a channel of `value_type` has until the user
    /// chooses one: `true` for an on/off channel, none for the rest.
    pub(crate) fn default_for(value_type: octant_origin::ValueType) -> Self {
        let states = if value_type == octant_origin::ValueType::Boolean {
            BTreeSet::from(["true".to_owned()])
        } else {
            BTreeSet::new()
        };
        Self {
            states,
            only: false,
            colors: BTreeMap::new(),
        }
    }

    /// Returns the highlight with `only` cleared when no state is chosen.
    #[must_use]
    pub(crate) fn normalized(mut self) -> Self {
        self.only &= !self.states.is_empty();
        self
    }

    /// Returns whether it is within the limits a file may hold: at most
    /// [`MAX_HIGHLIGHT_STATES`] highlighted states and as many colored ones,
    /// no label over [`MAX_STATE_LABEL`] bytes.
    pub(crate) fn is_within_limits(&self) -> bool {
        self.states.len() <= MAX_HIGHLIGHT_STATES
            && self.colors.len() <= MAX_HIGHLIGHT_STATES
            && self
                .states
                .iter()
                .chain(self.colors.keys())
                .all(|label| label.len() <= MAX_STATE_LABEL)
    }

    /// Returns the color the user chose for `state`, if any.
    pub(crate) fn color_of(&self, state: &str) -> Option<Rgb> {
        self.colors.get(state).copied()
    }

    /// Returns the text of the legend's chip: the state, or `n states`, with
    /// ` only` when the others are hidden; `None` without a highlight.
    pub(crate) fn chip(&self) -> Option<String> {
        let what = match self.states.len() {
            0 => return None,
            1 => self.states.iter().next().cloned().unwrap_or_default(),
            count => format!("{count} states"),
        };
        Some(if self.only {
            format!("{what} only")
        } else {
            what
        })
    }
}

/// Which time range a plot shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum PlotTime {
    /// The shared range: zooming or panning it moves every linked plot.
    #[default]
    Linked,
    /// Its own range, from the first time to the second: it moves alone.
    Own(Timestamp, Timestamp),
}

impl PlotTime {
    /// Returns whether the plot follows the shared range.
    pub(crate) fn is_linked(&self) -> bool {
        matches!(self, Self::Linked)
    }

    /// Returns whether the own range runs backwards, for a file read back.
    pub(crate) fn is_backwards(&self) -> bool {
        matches!(self, Self::Own(start, end) if start > end)
    }
}

/// The state of one plot.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct PlotView {
    /// The channels shown, one lane each, in lane order. Never repeats an id.
    pub(crate) channels: Vec<ChannelId>,
    /// The lanes with a manual value range; a lane not listed is automatic.
    /// Only channels the plot shows have one.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) ranges: BTreeMap<ChannelId, ValueRange>,
    /// How the channels are drawn. A file without it meant lanes.
    #[serde(default)]
    pub(crate) stacking: Stacking,
    /// The overlay's one value range; automatic when `None`. Lanes use
    /// `ranges` instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) range: Option<ValueRange>,
    /// The channels hidden in this plot (their legend entry was clicked off);
    /// only channels the plot shows are listed. A hidden channel stays in the
    /// plot, so its legend entry can bring it back.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) hidden: BTreeSet<ChannelId>,
    /// Whether the plot draws a dot on each sample (when there are few).
    /// Off by default; saved only when on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) show_samples: bool,
    /// Whether the plot fills the area between each number trace and zero.
    /// Off by default; saved only when on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) fill: bool,
    /// How the on/off and state rows are drawn in lanes; saved when not bars.
    #[serde(default, skip_serializing_if = "RowStyle::is_bars")]
    pub(crate) rows: RowStyle,
    /// The highlight of each on/off or state channel that has other than the
    /// default one; only channels the plot shows are listed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) highlight: BTreeMap<ChannelId, Highlight>,
    /// What the legend says and how it marks colors; saved when not the
    /// default.
    #[serde(default, skip_serializing_if = "LegendOptions::is_default")]
    pub(crate) legend: LegendOptions,
    /// What the plot shows of the values under the pointer; saved when not
    /// the tooltip.
    #[serde(default, skip_serializing_if = "HoverInfo::is_tooltip")]
    pub(crate) hover: HoverInfo,
    /// Whether the plot leaves out the limit lines of its channels: they show
    /// unless the user turned them off. Saved when off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) hide_limit_lines: bool,
    /// What the measurement table weighs by; saved when not by time.
    #[serde(default, skip_serializing_if = "Basis::is_time")]
    pub(crate) basis: Basis,
    /// Which time range the plot shows; a file without it meant linked.
    #[serde(default, skip_serializing_if = "PlotTime::is_linked")]
    pub(crate) time: PlotTime,
    /// The plot's own measurement cursors. Not saved.
    #[serde(skip)]
    pub(crate) cursors: Cursors,
}

impl PlotView {
    /// Returns an empty plot that overlays its channels: what a new plot is.
    pub(crate) fn overlay() -> Self {
        Self {
            stacking: Stacking::Overlay,
            ..Self::default()
        }
    }

    /// Adds `channel` to the plot, or removes it. A channel is held once, new
    /// ones at the end. Removing it drops what only a shown channel can have:
    /// its range, hidden flag and highlight. Returns `false`, changing
    /// nothing, for an add when the plot already holds
    /// [`MAX_VIEW_CHANNELS`] other channels; `true` otherwise.
    pub(crate) fn set_member(&mut self, channel: &ChannelId, shown: bool) -> bool {
        let done = hold(&mut self.channels, channel, shown, MAX_VIEW_CHANNELS);
        if !shown {
            self.drop_foreign_ranges();
        }
        done
    }

    /// Moves `channel` to place `to` (clamped to the last) among the plot's
    /// channels. Changes nothing for a channel the plot does not show.
    pub(crate) fn move_channel(&mut self, channel: &ChannelId, to: usize) {
        let Some(from) = self.channels.iter().position(|member| member == channel) else {
            return;
        };
        let item = self.channels.remove(from);
        self.channels.insert(to.min(self.channels.len()), item);
    }

    /// Hides or shows `channel`. Changes nothing for a channel the plot does
    /// not show.
    pub(crate) fn set_hidden(&mut self, channel: &ChannelId, hidden: bool) {
        if !self.channels.contains(channel) {
            return;
        }
        if hidden {
            self.hidden.insert(channel.clone());
        } else {
            self.hidden.remove(channel);
        }
    }

    /// Sets the highlight of `channel`, or returns it to the default with
    /// `None`. Changes nothing for a channel the plot does not show.
    pub(crate) fn set_highlight(&mut self, channel: &ChannelId, highlight: Option<Highlight>) {
        if !self.channels.contains(channel) {
            return;
        }
        match highlight {
            Some(highlight) => self.highlight.insert(channel.clone(), highlight),
            None => self.highlight.remove(channel),
        };
    }

    /// Sets the manual value range of the lane `channel`, or returns it to
    /// automatic with `None`. Changes nothing for a channel the plot does not
    /// show; returns whether it is shown.
    pub(crate) fn set_value_range(
        &mut self,
        channel: &ChannelId,
        range: Option<ValueRange>,
    ) -> bool {
        if !self.channels.contains(channel) {
            return false;
        }
        match range {
            Some(range) => self.ranges.insert(channel.clone(), range),
            None => self.ranges.remove(channel),
        };
        true
    }

    /// Drops the ranges, hidden flags and highlights of channels the plot does
    /// not show, for a file read back or a channel just removed.
    pub(crate) fn drop_foreign_ranges(&mut self) {
        let shown = &self.channels;
        self.ranges.retain(|id, _| shown.contains(id));
        self.hidden.retain(|id| shown.contains(id));
        self.highlight.retain(|id, _| shown.contains(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_needs_finite_bounds_in_order() {
        assert!(ValueRange::new(0.0, 10.0).is_some());
        assert!(ValueRange::new(-5.0, -1.0).is_some());
        assert!(ValueRange::new(1.0, 1.0).is_none(), "low == high");
        assert!(ValueRange::new(2.0, 1.0).is_none(), "low > high");
        assert!(ValueRange::new(f64::NAN, 1.0).is_none());
        assert!(ValueRange::new(0.0, f64::INFINITY).is_none());
        assert!(ValueRange::new(f64::NEG_INFINITY, 0.0).is_none());
    }
}
