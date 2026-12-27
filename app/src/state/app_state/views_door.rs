//! # Views Door
//!
//! The part of [`AppState`] that adds, moves and removes views, keeping the
//! views and the layout in step, and that puts channels in a view and takes
//! them out: within what the view may hold, and with a notice when an XY view
//! cannot take one.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/views_door.rs` | State | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`AppState::add_view`], [`AppState::move_view`], [`AppState::remove_view`] | fn | a view in the layout: added, moved, removed |
//! | [`AppState::set_member`] | fn | shows a channel in a view, or no longer |
//! | [`AppState::apply_xy`] | fn | an XY view's X channel, style and scales |
//! | [`AppState::plot_of`], [`AppState::map_of`] | fn | a view as a plot or as a map, to change it |
//! | [`XY_FULL`], [`xy_needs_a_number`] | const, fn | why an XY view does not take a channel |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Views`](crate::state::Views), [`Layout`](crate::state::Layout), [`ViewKind`]; notices (`notices`) |
//! | Used by | [`AppState::apply`], and the other doors |
//!
//! ## What each change does
//!
//! | Change | Effect |
//! |---|---|
//! | `apply(AddView { kind, place })` | a new view of that kind, active, placed in the layout as a tab or a split beside a view (an unknown target: the active view) |
//! | `apply(ResizeSplit { path, fractions })` | the split at `path` takes those shares (clamped, renormalized; a wrong path changes nothing) |
//! | `apply(MoveView { view, target, dock })` | the view moves into the tabs of `target`'s panel or a new panel along one of its edges, and becomes active; a move that would change nothing or break the layout changes nothing |
//! | `apply(RemoveView(id))` | the view goes (and leaves the layout, collapsing what it empties), unless it is the last; the active view moves to the previous one |
//! | `apply(SetActiveView(id))` | the Sources panel adds channels to that view; its tab is shown |
//! | `apply(SetChannelInView { view, channel, shown })` | the view shows or stops showing the channel; an unknown view or channel changes nothing |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{misrouted, AppState};
use crate::state::layout::Dock;
use crate::state::views::xy::MAX_Y;
use crate::state::views::{MapView, PlotView, MAX_VIEWS};
use crate::state::{Intent, NoticeLevel, Place, ViewId, ViewKind};
use octant_origin::{ChannelId, ValueType};

/// The notice for a channel an XY view holds no room for.
pub(crate) const XY_FULL: &str =
    "An XY view holds one X channel and at most 8 Y channels; remove one first";

/// Returns the notice for a channel `label` of type `kind` that an XY view
/// does not take.
pub(crate) fn xy_needs_a_number(label: &str, kind: ValueType) -> String {
    let what = match kind {
        ValueType::Boolean => "an on/off channel",
        ValueType::State => "a state channel",
        ValueType::Text => "text",
        ValueType::Float | ValueType::Integer => "a number",
    };
    format!("{label} is {what}; an XY view takes number channels")
}

impl AppState {
    /// Adds a view of `kind` at `place` in the layout and makes it active.
    pub(super) fn add_view(&mut self, kind: ViewKind, place: Place) {
        if self.views.iter().count() >= MAX_VIEWS {
            return;
        }
        let active = self.views.active().id;
        let target = |view: ViewId| {
            if self.views.get(view).is_some() {
                view
            } else {
                active
            }
        };
        let (place, target) = match place {
            Place::Tab(view) => (Place::Tab(target(view)), target(view)),
            Place::Split(view, axis) => (Place::Split(target(view), axis), target(view)),
            Place::Page => (Place::Page, active),
        };
        let Some(id) = self.views.add(kind) else {
            return;
        };
        match place {
            Place::Tab(beside) => self.layout.add_tab(id, beside),
            Place::Split(beside, axis) => self.layout.add_split(id, beside, axis),
            Place::Page => self.layout.add_page(id),
        }
        if !self.layout.contains(id) {
            // A split too crowded to take it: a tab always fits.
            self.layout.add_tab(id, target);
        }
        self.layout.select(id);
        self.views.set_active(id);
    }

    /// Moves the view `view` to `dock` of `target`, and makes it the active one
    /// when it moved.
    pub(super) fn move_view(&mut self, view: ViewId, target: ViewId, dock: Dock) {
        if self.layout.move_view(view, target, dock) {
            self.layout.select(view);
            self.views.set_active(view);
        }
    }

    /// Removes the view `id` and what it leaves in the layout, unless it is
    /// the last (or the last that shows channels); a terminal view's going
    /// closes the terminal, so the two go together.
    pub(super) fn remove_view(&mut self, id: ViewId) {
        let is_terminal = self.views.terminal() == Some(id);
        if !is_terminal && self.views.would_leave_no_channels(id) {
            return;
        }
        if self.take_view_out(id) && is_terminal {
            self.terminal = None;
        }
    }

    /// Takes the view `id` out of the views and the layout, and shows the
    /// tab of the view that is active then. Returns whether it went (the
    /// last view stays).
    pub(super) fn take_view_out(&mut self, id: ViewId) -> bool {
        let before = self.views.iter().count();
        self.views.remove(id);
        let gone = self.views.iter().count() < before;
        if gone {
            self.layout.remove(id);
            self.keep_active_on_page();
        }
        // The active view may have changed: show its tab.
        self.layout.select(self.views.active().id);
        gone
    }

    /// Adds `channel` to the view `view` or takes it out. Only loaded channels
    /// join a view, and an XY view refuses one it cannot draw; leaving is
    /// always allowed. `set_member` keeps a view within what a workspace file
    /// may list (`MAX_VIEW_CHANNELS`).
    pub(super) fn set_member(&mut self, view: ViewId, channel: &ChannelId, shown: bool) {
        if shown && !self.display.contains_key(channel) {
            return;
        }
        if shown && self.xy_refuses(view, channel) {
            return;
        }
        let _ = self.views.set_member(view, channel, shown);
    }

    /// Applies the intents about an XY view: its X channel, its style and its
    /// scales.
    pub(super) fn apply_xy(&mut self, intent: Intent) {
        match intent {
            Intent::SetXyX { view, channel } => {
                if !self.xy_refuses(view, &channel) && self.display.contains_key(&channel) {
                    if let Some(ViewKind::Xy(xy)) = self.views.kind_mut(view) {
                        let _ = xy.set_x(&channel);
                    }
                }
            }
            Intent::SetXyStyle { view, style } => {
                if let Some(ViewKind::Xy(xy)) = self.views.kind_mut(view) {
                    xy.style = style;
                }
            }
            Intent::SetXyEqualAspect { view, equal } => {
                if let Some(ViewKind::Xy(xy)) = self.views.kind_mut(view) {
                    xy.equal_aspect = equal;
                }
            }
            other => misrouted(&other),
        }
    }

    /// Returns whether the view `view` is an XY view that does not take
    /// `channel`, and says why in a notice: a channel that is not a number,
    /// or one more than the view holds.
    fn xy_refuses(&mut self, view: ViewId, channel: &ChannelId) -> bool {
        let Some(ViewKind::Xy(xy)) = self.views.get(view).map(|view| &view.kind) else {
            return false;
        };
        let held = xy.channels.contains(channel);
        let full = xy.channels.len() > MAX_Y;
        let Some(loaded) = self.channel(channel) else {
            return false;
        };
        let reason = match loaded.value_type() {
            ValueType::Float | ValueType::Integer if held || !full => return false,
            ValueType::Float | ValueType::Integer => XY_FULL.to_owned(),
            other => xy_needs_a_number(loaded.label(), other),
        };
        self.notify(NoticeLevel::Warning, reason);
        true
    }

    /// Returns the plot `view`, to change it; `None` for an unknown view or
    /// one that is not a plot, so a setting for it changes nothing.
    pub(super) fn plot_of(&mut self, view: ViewId) -> Option<&mut PlotView> {
        self.views.kind_mut(view).and_then(ViewKind::plot_mut)
    }

    /// Returns the map `view`, or `None` for a view of another kind.
    pub(super) fn map_of(&mut self, view: ViewId) -> Option<&mut MapView> {
        match self.views.kind_mut(view)? {
            ViewKind::Map(map) => Some(map),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
