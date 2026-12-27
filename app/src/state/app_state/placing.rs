//! # Channel Placing
//!
//! Where the numeric channels of a new source go: into the plots
//! [`grouping::plan`] chooses, one for each unit, with the starting empty plot
//! taken first and later plots as tabs of the last panel.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/placing.rs` | State | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`AppState::place`] | fn | puts a plan's channels in their plots, and says how many found no room |
//! | [`AppState::open_groups`] | fn | the plots already open, as the planner needs them |
//! | [`AppState::starting_plot`] | fn | the empty plot a new workspace starts with |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`grouping`]; [`Views`](crate::state::Views), [`Layout`] |
//! | Used by | `load_door`; `run_door` and `live_door`, for a source that comes alive |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::AppState;
use crate::state::grouping::{self, Group};
use crate::state::views::{PlotView, Stacking, MAX_VIEWS};
use crate::state::{Layout, View, ViewId, ViewKind};
use octant_origin::ChannelId;

/// Whether new plots leave `view` alone, such as a 3D view or a map.
fn is_apart(view: &View) -> bool {
    view.kind.is_apart()
}

impl AppState {
    /// Carries out a grouping plan: channels join the plots that hold their
    /// group, and each new group gets a plot. Over the starting empty plot
    /// the new plots form a grid, or tabs in its panel beside a 3D view or a map;
    /// otherwise they are tabs in the last panel that is not a 3D view's.
    /// Returns how many channels are in no plot: at the most views the rest
    /// join the last plot, and once it holds `MAX_VIEW_CHANNELS` it takes no
    /// more, as a channel added by hand.
    pub(super) fn place(&mut self, plan: &grouping::Plan, starting: bool) -> usize {
        let mut left_out = 0;
        for (view, channel) in &plan.joins {
            if !self.views.set_member(*view, channel, true) {
                left_out += 1;
            }
        }
        let start = self.starting_plot().filter(|_| starting);
        let grid = start.is_some() && !self.views.iter().any(is_apart);
        let mut opened = Vec::new();
        for (index, (group, channels)) in plan.opens.iter().enumerate() {
            let view = if let Some(view) = start.filter(|_| index == 0) {
                view
            } else {
                // At the most views, the rest join the last plot.
                if self.views.iter().count() >= MAX_VIEWS {
                    left_out += match self.layout.order().last().copied() {
                        Some(last) => self.join_all(last, channels),
                        None => channels.len(),
                    };
                    continue;
                }
                let Some(view) = self.views.add(ViewKind::Plot(PlotView::overlay())) else {
                    left_out += channels.len();
                    continue;
                };
                if !grid {
                    let last = start.or_else(|| self.last_for_plots()).unwrap_or(view);
                    self.layout.add_tab(view, last);
                }
                view
            };
            if *group == Group::Discrete {
                if let Some(plot) = self.plot_of(view) {
                    plot.stacking = Stacking::Lanes;
                }
            }
            left_out += self.join_all(view, channels);
            opened.push(view);
        }
        if let (Some(start), false) = (start, grid) {
            self.layout.select(start);
        }
        if grid && !opened.is_empty() {
            self.layout = Layout::grid(&opened);
        }
        left_out
    }

    /// Returns the plots a new channel may join, in layout order, with the group
    /// each holds: its first channel's (`None` for an empty plot or a missing
    /// channel).
    pub(super) fn open_groups(&self) -> Vec<grouping::OpenPlot> {
        self.layout
            .order()
            .into_iter()
            .filter_map(|id| {
                let view = self.views.get(id)?;
                // One with a name of its own was made for what it holds.
                if view.name().is_some() {
                    return None;
                }
                let channels = &view.kind.plot()?.channels;
                let group = channels
                    .first()
                    .and_then(|first| self.channel(first))
                    .and_then(Group::of);
                Some((id, group, channels.len()))
            })
            .collect()
    }

    /// Returns the starting plot: the only view but for those that stand apart, and empty.
    pub(super) fn starting_plot(&self) -> Option<ViewId> {
        let mut views = self.views.iter().filter(|view| !is_apart(view));
        let (Some(only), None) = (views.next(), views.next()) else {
            return None;
        };
        only.kind
            .plot()
            .filter(|plot| plot.channels.is_empty())
            .map(|_| only.id)
    }

    /// Returns the last view that new plots may be tabs beside, on the page
    /// shown rather than another: a 3D view or a map is not covered by them.
    fn last_for_plots(&self) -> Option<ViewId> {
        let free = |id: &&ViewId| !self.views.get(**id).is_some_and(is_apart);
        let last_in = |order: &[ViewId]| order.iter().rev().find(free).copied();
        let order = self.layout.order();
        last_in(&self.layout.page().order())
            .or_else(|| last_in(&order))
            .or(order.last().copied())
    }

    /// Adds `channels` to `view` and returns how many it refused.
    fn join_all(&mut self, view: ViewId, channels: &[ChannelId]) -> usize {
        channels
            .iter()
            .filter(|channel| !self.views.set_member(view, channel, true))
            .count()
    }
}

#[cfg(test)]
mod tests;
