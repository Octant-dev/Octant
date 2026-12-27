//! # Look Door
//!
//! The part of [`AppState`] that changes how a view or a channel looks, not
//! what it holds: a plot's stacking, ranges, rows, legend and hover, the
//! highlight and the state colors of a channel in a plot, a channel's color,
//! width and limits, a card's style, and the camera and layers of a 3D view or
//! a map.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/look_door.rs` | State | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`AppState::apply_look`] | fn | a plot's and a channel's look |
//! | [`AppState::apply_limits`] | fn | a channel's own limits, a card's style, a plot's limit lines |
//! | [`AppState::apply_picture`] | fn | what a 3D view or a map shows, and from where |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ChannelDisplay`](crate::state::ChannelDisplay); [`PlotView`](crate::state::views::PlotView); [`Highlight`] |
//! | Used by | [`AppState::apply`], and the other doors |
//!
//! ## What each change does
//!
//! | Change | Effect |
//! |---|---|
//! | `apply(SetValueRange { view, channel, range })` | the lane's value range in that view is fixed, or automatic with `None`; an unknown view or a channel the view does not show changes nothing |
//! | `apply(SetChannelStyle { channel, trace, width })` | the channel's color (modulo the palette) and width change where given; an unknown channel changes nothing; later channels' colors do not shift |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{misrouted, AppState};
use crate::state::display::TRACE_COLORS;
use crate::state::state_levels::names;
use crate::state::views::{CardStyle, Highlight};
use crate::state::{Intent, Rgb, ViewId, ViewKind};
use octant_origin::{Channel, ChannelId, ValueType};

impl AppState {
    /// Applies an intent that changes how a view or a channel looks (its
    /// stacking, ranges, rows, highlights, colors, legend and hover), not
    /// what it holds. [`AppState::apply`] hands these here.
    pub(super) fn apply_look(&mut self, intent: Intent) {
        match intent {
            Intent::SetStacking { view, stacking } => {
                if let Some(plot) = self.plot_of(view) {
                    plot.stacking = stacking;
                }
            }
            Intent::SetPlotRange { view, range } => {
                if let Some(plot) = self.plot_of(view) {
                    plot.range = range;
                }
            }
            Intent::SetShowSamples { view, shown } => {
                if let Some(plot) = self.plot_of(view) {
                    plot.show_samples = shown;
                }
            }
            Intent::SetPlotFill { view, filled } => {
                if let Some(plot) = self.plot_of(view) {
                    plot.fill = filled;
                }
            }
            Intent::SetChannelHidden {
                view,
                channel,
                hidden,
            } => {
                if let Some(plot) = self.plot_of(view) {
                    plot.set_hidden(&channel, hidden);
                }
            }
            Intent::SetRows { view, rows } => {
                if let Some(plot) = self.plot_of(view) {
                    plot.rows = rows;
                }
            }
            Intent::SetHighlight {
                view,
                channel,
                states,
                only,
            } => self.set_highlight(view, &channel, states, only),
            Intent::SetChannelStyle {
                channel,
                trace,
                width,
            } => {
                if let Some(display) = self.display.get_mut(&channel) {
                    if let Some(trace) = trace {
                        display.trace = trace % TRACE_COLORS;
                        display.color = None;
                    }
                    if let Some(width) = width {
                        display.width = width;
                    }
                }
            }
            limits @ (Intent::SetChannelLimits { .. }
            | Intent::SetStateLevel { .. }
            | Intent::SetCardStyle { .. }
            | Intent::SetReadoutsLook { .. }
            | Intent::SetLimitLines { .. }) => self.apply_limits(limits),
            Intent::SetChannelColor { channel, color } => {
                if let Some(display) = self.display.get_mut(&channel) {
                    display.color = color;
                }
            }
            Intent::SetStateColor {
                view,
                channel,
                state,
                color,
            } => self.set_state_color(view, &channel, state, color),
            Intent::SetLegend { view, legend } => {
                if let Some(plot) = self.plot_of(view) {
                    plot.legend = legend;
                }
            }
            Intent::SetHoverInfo { view, hover } => {
                if let Some(plot) = self.plot_of(view) {
                    plot.hover = hover;
                }
            }
            Intent::SetBasis { view, basis } => {
                if let Some(plot) = self.plot_of(view) {
                    plot.basis = basis;
                }
            }
            other => misrouted(&other),
        }
    }

    /// Applies the intents about limits: a channel's own, the levels of its
    /// states, how a card draws it
    /// and whether a plot shows the lines.
    fn apply_limits(&mut self, intent: Intent) {
        match intent {
            Intent::SetChannelLimits { channel, limits } => {
                if limits.is_none_or(|set| set.check().is_ok()) {
                    if let Some(display) = self.display.get_mut(&channel) {
                        display.limits = limits;
                    }
                }
            }
            Intent::SetStateLevel {
                channel,
                state,
                level,
            } => {
                let known = self.channel(&channel);
                if known.is_some_and(|one| names(one).any(|name| name == state)) {
                    let levels = self.state_levels.entry(channel.clone()).or_default();
                    levels.set(&state, level);
                    if levels.is_empty() {
                        self.state_levels.remove(&channel);
                    }
                }
            }
            Intent::SetReadoutsLook { view, look } => {
                if let Some(ViewKind::Readouts(readouts)) = self.views.kind_mut(view) {
                    readouts.look = look;
                }
            }
            Intent::SetCardStyle {
                view,
                channel,
                style,
            } => {
                if let Some(ViewKind::Readouts(readouts)) = self.views.kind_mut(view) {
                    if readouts.channels.contains(&channel) {
                        if style == CardStyle::Number {
                            readouts.styles.remove(&channel);
                        } else {
                            readouts.styles.insert(channel, style);
                        }
                    }
                }
            }
            Intent::SetLimitLines { view, shown } => {
                if let Some(hidden) = self
                    .views
                    .kind_mut(view)
                    .and_then(ViewKind::hide_limit_lines_mut)
                {
                    *hidden = !shown;
                }
            }
            other => misrouted(&other),
        }
    }

    /// Applies the intents about a 3D view or a map: what it shows, and a map's
    /// look and positions. A view of another kind is left as it is.
    pub(super) fn apply_picture(&mut self, intent: Intent) {
        match intent {
            Intent::SetSceneCamera { view, camera } => {
                if let Some(ViewKind::Scene(scene)) = self.views.kind_mut(view) {
                    scene.camera = camera.kept();
                }
            }
            Intent::SetScenePath { view, shown } => {
                if let Some(ViewKind::Scene(scene)) = self.views.kind_mut(view) {
                    scene.path = shown;
                }
            }
            Intent::SetMapCamera { view, camera } => {
                if let Some(map) = self.map_of(view) {
                    map.camera = camera.kept();
                }
            }
            Intent::SetMapLook { view, look } => {
                if let Some(map) = self.map_of(view) {
                    map.look = look;
                }
            }
            Intent::SetMapShown {
                view,
                position,
                shown,
            } => {
                if let Some(map) = self.map_of(view) {
                    map.set_shown(position, shown);
                }
            }
            other => misrouted(&other),
        }
    }

    /// Sets the highlight of an on/off or state channel in a plot; the default
    /// highlight is stored as nothing. Ignores a channel that is not loaded or
    /// not on/off or state, and a choice beyond the limits of a file.
    fn set_highlight(
        &mut self,
        view: ViewId,
        channel: &ChannelId,
        states: Vec<String>,
        only: bool,
    ) {
        let Some(value_type) = self.channel(channel).map(Channel::value_type) else {
            return;
        };
        if !matches!(value_type, ValueType::Boolean | ValueType::State) {
            return;
        }
        // The states' colors are kept: choosing a highlight does not change them.
        let colors = self.stored_highlight(view, channel).colors;
        let chosen = Highlight {
            states: states.into_iter().collect(),
            only,
            colors,
        }
        .normalized();
        self.store_highlight(view, channel, value_type, chosen);
    }

    /// Gives `state` of an on/off or state channel its own color in a plot,
    /// or returns it to the channel's with `None`, keeping the highlight.
    fn set_state_color(
        &mut self,
        view: ViewId,
        channel: &ChannelId,
        state: String,
        color: Option<Rgb>,
    ) {
        let Some(value_type) = self.channel(channel).map(Channel::value_type) else {
            return;
        };
        if !matches!(value_type, ValueType::Boolean | ValueType::State) {
            return;
        }
        let mut chosen = self.stored_highlight(view, channel);
        match color {
            Some(color) => chosen.colors.insert(state, color),
            None => chosen.colors.remove(&state),
        };
        self.store_highlight(view, channel, value_type, chosen);
    }

    /// Returns the highlight of `channel` in `view` as stored, else the
    /// default for its kind.
    fn stored_highlight(&self, view: ViewId, channel: &ChannelId) -> Highlight {
        let value_type = self
            .channel(channel)
            .map_or(ValueType::State, Channel::value_type);
        self.views
            .get(view)
            .and_then(|view| view.kind.highlight(channel))
            .cloned()
            .unwrap_or_else(|| Highlight::default_for(value_type))
    }

    /// Stores `chosen` as the highlight of `channel` in `view`: nothing when
    /// it is the default, and nothing changes when it is beyond the limits of
    /// a file.
    fn store_highlight(
        &mut self,
        view: ViewId,
        channel: &ChannelId,
        value_type: ValueType,
        chosen: Highlight,
    ) {
        if !chosen.is_within_limits() {
            return;
        }
        let stored = (chosen != Highlight::default_for(value_type)).then_some(chosen);
        if let Some(plot) = self.plot_of(view) {
            plot.set_highlight(channel, stored);
        }
    }
}

#[cfg(test)]
mod tests;
