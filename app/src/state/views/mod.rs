//! # Views
//!
//! Defines the views of the workbench: [`Views`], the list of [`View`]s and
//! which one is active; a [`View`] is an id, a title and a [`ViewKind`], an
//! enum with one variant per kind of view: the plot, the readouts, the table, the XY, the terminal, the 3D view and the map.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/views/mod.rs` | State | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ViewId`] | struct | the stable identity of a view; never reused |
//! | [`View`] | struct | `id`, `title` and `kind`; [`View::name`]: the title, when it is a name it was given |
//! | [`ViewKind`] | enum | the state of each kind of view; `channels`, `cursors`, `plot_time`, the clamps and the file checks answer for every kind; `set_member` adds or removes a channel as the kind does; `refit` puts other channels in place of all; `plot` and `plot_mut` reach the plot's own settings (`None` for another kind), which the reducer assigns or changes through [`PlotView`]'s methods (`set_member`, `set_hidden`, `set_highlight`, `set_value_range`, `move_channel`) |
//! | [`Views`] | struct | the views in order, and the active one |
//! | [`Views::active`], [`Views::get`], [`Views::iter`] | fn | read accessors |
//! | [`Views::add`], [`Views::remove`], [`Views::set_active`], [`Views::set_member`] | fn | changes, called by the reducer only; `set_member` returns `false` for an add a full view refused |
//! | [`MAX_VIEWS`], [`MAX_VIEW_CHANNELS`] | const | 256 views; 4 096 channels in one view, enforced by every kind's `set_member` |
//! | [`Views::restore`] | fn | the views of a workspace file, with their ids kept |
//! | [`plot`], [`readouts`], [`table`], [`xy`], [`terminal`], [`scene`], [`map`], [`alerts`] | module | [`PlotView`], [`ReadoutsView`], [`TableView`], [`XyView`], [`TerminalView`], [`SceneView`], [`MapView`] and [`AlertsView`]: the state of each kind (the terminal's has no fields) |
//! | [`Views::terminal`], [`Views::would_leave_no_channels`], [`Views::set_title`], [`Views::data_view`] | fn | the terminal view's id, whether a removal would leave only terminals, a view's retitling, and the view the channel swatches act on: the active view, or, while a terminal is active, the last active view that is not one |
//!
//! ## Adding a kind of view
//!
//! 1. A module `state/views/<kind>.rs` with the kind's state, and one
//!    variant of [`ViewKind`] holding it.
//! 2. The `match`es in [`ViewKind`] have no wildcard arm, so the compiler
//!    asks the new variant to answer each of them.
//! 3. A module `ui/views/<kind>/` that draws it, and one arm in the
//!    dispatch `match` of `ui::views`.
//! 4. Its saved form, tagged by kind, in the workspace file.
//!
//! The decision and when to revisit it are in `docs/ARCHITECTURE.md` (D7).
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ChannelId`] from `octant_origin`; [`PlotView`], [`ReadoutsView`], [`TableView`], [`XyView`], [`TerminalView`], [`SceneView`], [`MapView`], [`AlertsView`]; `serde` (the saved form of a view) |
//! | Used by | [`AppState`](super::AppState) (owns a [`Views`]); the Sources panel and the views' drawing code (read it) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod alerts;
pub(crate) mod map;
pub(crate) mod plot;
pub(crate) mod readouts;
pub(crate) mod scene;
pub(crate) mod table;
pub(crate) mod terminal;
pub(crate) mod xy;

use super::cursors::Cursors;
use octant_origin::ChannelId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(crate) use alerts::AlertsView;
pub(crate) use map::{MapCamera, MapLook, MapPlace, MapView};
pub(crate) use plot::{
    Basis, Highlight, HoverInfo, LegendOptions, Marker, PlotTime, PlotView, RowStyle, Stacking,
    ValueRange,
};
pub(crate) use readouts::{CardStyle, ReadoutsLook, ReadoutsView};
pub(crate) use scene::{SceneCamera, SceneView, WholeCamera};
pub(crate) use table::TableView;
pub(crate) use terminal::TerminalView;
pub(crate) use xy::{XyStyle, XyView};

/// Most views a plot window holds, and most a workspace file may name; a
/// request for more is ignored and a file with more is refused, so the app
/// never saves a file it would not open.
pub(crate) const MAX_VIEWS: usize = 256;

/// Most channels one view holds, and most one view of a workspace file may
/// list; every kind's `set_member` refuses a channel past it, so the app
/// never saves a file it would not open.
pub(crate) const MAX_VIEW_CHANNELS: usize = 4_096;

/// The identity of a view. Ids are handed out in order and never reused, so
/// a saved or pending reference to a removed view cannot reach another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct ViewId(pub(crate) u64);

/// What a view is, with the state of that kind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum ViewKind {
    /// Channels as lanes over time.
    Plot(PlotView),
    /// Channels as cards, one value each.
    Readouts(ReadoutsView),
    /// Channels as columns of rows, one row for each distinct time.
    Table(TableView),
    /// One channel against others, a point for each pair.
    Xy(XyView),
    /// The terminal of a live source: its model is `AppState::terminal`.
    Terminal(TerminalView),
    /// A 3D model whose parts follow the data, as a scene file says.
    Scene(SceneView),
    /// The Earth from above, with where the vehicles are and have been.
    Map(MapView),
    /// When the channels were outside their limits, as a list.
    Alerts(AlertsView),
}

impl ViewKind {
    /// Returns the plot this view is, if it is one: the seam for the settings
    /// only a plot has. Another kind answers `None`, so a plot setting for it
    /// changes nothing.
    pub(crate) fn plot(&self) -> Option<&PlotView> {
        match self {
            Self::Plot(plot) => Some(plot),
            Self::Readouts(_)
            | Self::Table(_)
            | Self::Xy(_)
            | Self::Terminal(_)
            | Self::Scene(_)
            | Self::Map(_)
            | Self::Alerts(_) => None,
        }
    }

    /// Returns the plot this view is, to change it, if it is one.
    pub(crate) fn plot_mut(&mut self) -> Option<&mut PlotView> {
        match self {
            Self::Plot(plot) => Some(plot),
            Self::Readouts(_)
            | Self::Table(_)
            | Self::Xy(_)
            | Self::Terminal(_)
            | Self::Scene(_)
            | Self::Map(_)
            | Self::Alerts(_) => None,
        }
    }

    /// Returns whether new plots leave the view alone: they neither take its
    /// place nor cover it.
    pub(crate) fn is_apart(&self) -> bool {
        self.is_picture() || matches!(self, Self::Alerts(_))
    }

    /// Returns whether the view is a picture, which shows something before
    /// there is any data.
    pub(crate) fn is_picture(&self) -> bool {
        match self {
            Self::Scene(_) | Self::Map(_) => true,
            Self::Plot(_)
            | Self::Readouts(_)
            | Self::Table(_)
            | Self::Xy(_)
            | Self::Terminal(_)
            | Self::Alerts(_) => false,
        }
    }

    /// Returns whether the view is a map.
    pub(crate) fn is_map(&self) -> bool {
        matches!(self, Self::Map(_))
    }

    /// Returns what kind of view this is, as the Selection panel's header
    /// says it.
    pub(crate) fn kind_label(&self) -> &'static str {
        match self {
            Self::Plot(_) => "time series",
            Self::Readouts(readouts) => match readouts.look {
                ReadoutsLook::Cards => "readouts",
                ReadoutsLook::Chart => "bar chart",
            },
            Self::Table(_) => "table",
            Self::Xy(_) => "xy",
            Self::Terminal(_) => "terminal",
            Self::Scene(_) => "3d",
            Self::Map(_) => "map",
            Self::Alerts(_) => "alerts",
        }
    }

    /// Returns the view's measurement cursors, or `None` for a kind without.
    pub(crate) fn cursors(&self) -> Option<&Cursors> {
        match self {
            Self::Plot(plot) => Some(&plot.cursors),
            Self::Readouts(_)
            | Self::Table(_)
            | Self::Xy(_)
            | Self::Terminal(_)
            | Self::Scene(_)
            | Self::Map(_)
            | Self::Alerts(_) => None,
        }
    }

    /// Returns the view's measurement cursors to change them.
    pub(crate) fn cursors_mut(&mut self) -> Option<&mut Cursors> {
        match self {
            Self::Plot(plot) => Some(&mut plot.cursors),
            Self::Readouts(_)
            | Self::Table(_)
            | Self::Xy(_)
            | Self::Terminal(_)
            | Self::Scene(_)
            | Self::Map(_)
            | Self::Alerts(_) => None,
        }
    }

    /// Returns which time range the view shows, or `None` for a kind
    /// without a time axis.
    pub(crate) fn plot_time(&self) -> Option<PlotTime> {
        match self {
            Self::Plot(plot) => Some(plot.time),
            Self::Xy(xy) => Some(xy.time),
            Self::Readouts(_)
            | Self::Table(_)
            | Self::Terminal(_)
            | Self::Scene(_)
            | Self::Map(_)
            | Self::Alerts(_) => None,
        }
    }

    /// Returns which time range the view shows, to change it, or `None` for a
    /// kind without a time axis.
    pub(crate) fn plot_time_mut(&mut self) -> Option<&mut PlotTime> {
        match self {
            Self::Plot(plot) => Some(&mut plot.time),
            Self::Xy(xy) => Some(&mut xy.time),
            Self::Readouts(_)
            | Self::Table(_)
            | Self::Terminal(_)
            | Self::Scene(_)
            | Self::Map(_)
            | Self::Alerts(_) => None,
        }
    }

    /// Returns whether the view hides its limit lines, to change it, or `None`
    /// for a kind that has none.
    pub(crate) fn hide_limit_lines_mut(&mut self) -> Option<&mut bool> {
        match self {
            Self::Plot(plot) => Some(&mut plot.hide_limit_lines),
            Self::Xy(xy) => Some(&mut xy.hide_limit_lines),
            Self::Readouts(_)
            | Self::Table(_)
            | Self::Terminal(_)
            | Self::Scene(_)
            | Self::Map(_)
            | Self::Alerts(_) => None,
        }
    }

    /// Clamps the view's cursors to `extent`, after the recordings' extent
    /// changed.
    pub(crate) fn clamp_cursors(&mut self, extent: &octant_origin::TimeRange) {
        match self {
            Self::Plot(plot) => plot.cursors.clamp_to(extent),
            Self::Readouts(_)
            | Self::Table(_)
            | Self::Xy(_)
            | Self::Terminal(_)
            | Self::Scene(_)
            | Self::Map(_)
            | Self::Alerts(_) => {}
        }
    }

    /// Clamps the view's own time range to `extent` (a range that follows the
    /// shared one has nothing to clamp).
    pub(crate) fn clamp_own_range(&mut self, extent: &octant_origin::TimeRange) {
        if let Some(time) = self.plot_time_mut() {
            if let PlotTime::Own(start, end) = *time {
                let (low, high) = (*extent.start(), *extent.end());
                *time = PlotTime::Own(start.clamp(low, high), end.clamp(low, high));
            }
        }
    }

    /// Returns whether the view's own time range runs backwards, for a file
    /// read back.
    pub(crate) fn has_backwards_time(&self) -> bool {
        match self {
            Self::Plot(plot) => plot.time.is_backwards(),
            Self::Xy(xy) => xy.time.is_backwards(),
            Self::Readouts(_)
            | Self::Table(_)
            | Self::Terminal(_)
            | Self::Scene(_)
            | Self::Map(_)
            | Self::Alerts(_) => false,
        }
    }

    /// Returns the word new views of this kind are titled with: `Plot` for
    /// `Plot 2`.
    pub(crate) fn title_stem(&self) -> &'static str {
        match self {
            Self::Plot(_) => "Plot",
            Self::Readouts(readouts) => match readouts.look {
                ReadoutsLook::Cards => "Readouts",
                ReadoutsLook::Chart => "Bar chart",
            },
            Self::Table(_) => "Table",
            Self::Xy(_) => "XY",
            Self::Terminal(_) => "Terminal",
            Self::Scene(_) => "3D",
            Self::Map(_) => "Map",
            Self::Alerts(_) => "Alerts",
        }
    }

    /// Returns the channels this view shows, or `None` for a kind that does
    /// not show channels.
    pub(crate) fn channels(&self) -> Option<&[ChannelId]> {
        match self {
            Self::Plot(plot) => Some(&plot.channels),
            Self::Readouts(readouts) => Some(&readouts.channels),
            Self::Table(table) => Some(&table.channels),
            Self::Xy(xy) => Some(&xy.channels),
            Self::Terminal(_) | Self::Scene(_) | Self::Map(_) | Self::Alerts(_) => None,
        }
    }

    /// Returns the channels this view shows, to change them, or `None` for a
    /// kind that does not show channels.
    pub(crate) fn channels_mut(&mut self) -> Option<&mut Vec<ChannelId>> {
        match self {
            Self::Plot(plot) => Some(&mut plot.channels),
            Self::Readouts(readouts) => Some(&mut readouts.channels),
            Self::Table(table) => Some(&mut table.channels),
            Self::Xy(xy) => Some(&mut xy.channels),
            Self::Terminal(_) | Self::Scene(_) | Self::Map(_) | Self::Alerts(_) => None,
        }
    }

    /// Puts other channels in place of the view's, with what it keeps for each:
    /// `to` says which one, and `None` leaves the channel out. What belongs to
    /// the times of the data it had goes: a plot follows the shared range.
    pub(crate) fn refit(&mut self, to: &impl Fn(&ChannelId) -> Option<ChannelId>) {
        fn keys<T: Clone>(
            kept: &BTreeMap<ChannelId, T>,
            to: impl Fn(&ChannelId) -> Option<ChannelId>,
        ) -> BTreeMap<ChannelId, T> {
            let kept = kept.iter();
            kept.filter_map(|(id, value)| Some((to(id)?, value.clone())))
                .collect()
        }
        if let Some(channels) = self.channels_mut() {
            *channels = channels.iter().filter_map(to).collect();
        }
        match self {
            Self::Plot(plot) => {
                plot.ranges = keys(&plot.ranges, to);
                plot.highlight = keys(&plot.highlight, to);
                plot.hidden = plot.hidden.iter().filter_map(to).collect();
                plot.time = PlotTime::Linked;
            }
            Self::Readouts(readouts) => readouts.styles = keys(&readouts.styles, to),
            Self::Xy(xy) => xy.time = PlotTime::Linked,
            Self::Map(map) => {
                map.hidden = map.hidden.iter().filter_map(to).collect();
                map.camera.follow = map.camera.follow.as_ref().and_then(to);
            }
            Self::Table(_) | Self::Terminal(_) | Self::Scene(_) | Self::Alerts(_) => {}
        }
    }

    /// Adds `channel` to the view, or removes it, as its kind does: a plot
    /// also drops what only a shown channel has. Returns `false`, changing
    /// nothing, when the view already holds [`MAX_VIEW_CHANNELS`] others.
    pub(crate) fn set_member(&mut self, channel: &ChannelId, shown: bool) -> bool {
        match self {
            Self::Plot(plot) => plot.set_member(channel, shown),
            Self::Readouts(readouts) => readouts.set_member(channel, shown),
            Self::Table(table) => table.set_member(channel, shown),
            Self::Xy(xy) => xy.set_member(channel, shown),
            // These show no channels of their own: an add is refused.
            Self::Terminal(_) | Self::Scene(_) | Self::Map(_) | Self::Alerts(_) => !shown,
        }
    }

    /// Puts the view's camera back within its limits, for a file read back.
    pub(crate) fn keep_camera(&mut self) {
        match self {
            Self::Scene(scene) => scene.camera = std::mem::take(&mut scene.camera).kept(),
            Self::Map(map) => map.camera = std::mem::take(&mut map.camera).kept(),
            Self::Plot(_)
            | Self::Readouts(_)
            | Self::Table(_)
            | Self::Xy(_)
            | Self::Terminal(_)
            | Self::Alerts(_) => {}
        }
    }

    /// Returns whether the view's one value range is not valid, for a file
    /// read back.
    pub(crate) fn has_invalid_plot_range(&self) -> bool {
        match self {
            Self::Plot(plot) => plot.range.is_some_and(|range| !range.is_valid()),
            Self::Readouts(_)
            | Self::Table(_)
            | Self::Xy(_)
            | Self::Terminal(_)
            | Self::Scene(_)
            | Self::Map(_)
            | Self::Alerts(_) => false,
        }
    }

    /// Returns the first channel whose manual value range is not valid
    /// (non-finite bounds, or `low` not below `high`), for a file read back.
    pub(crate) fn invalid_range(&self) -> Option<&ChannelId> {
        match self {
            Self::Plot(plot) => plot
                .ranges
                .iter()
                .find(|(_, range)| !range.is_valid())
                .map(|(id, _)| id),
            Self::Readouts(_)
            | Self::Table(_)
            | Self::Xy(_)
            | Self::Terminal(_)
            | Self::Scene(_)
            | Self::Map(_)
            | Self::Alerts(_) => None,
        }
    }

    /// Returns the stored highlight of `channel` in this view, if any.
    pub(crate) fn highlight(&self, channel: &ChannelId) -> Option<&Highlight> {
        self.plot()?.highlight.get(channel)
    }

    /// Returns whether a highlight is beyond the limits a file may hold, for
    /// a file read back.
    pub(crate) fn has_hostile_highlight(&self) -> bool {
        match self {
            Self::Plot(plot) => plot
                .highlight
                .values()
                .any(|highlight| !highlight.is_within_limits()),
            Self::Readouts(_)
            | Self::Table(_)
            | Self::Xy(_)
            | Self::Terminal(_)
            | Self::Scene(_)
            | Self::Map(_)
            | Self::Alerts(_) => false,
        }
    }
}

/// One view of the workbench.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct View {
    /// Its identity.
    pub(crate) id: ViewId,
    /// What it is called: `Plot 1`, `Plot 2`, and so on, or as someone named
    /// it.
    pub(crate) title: String,
    /// What it is, with its state.
    #[serde(flatten)]
    pub(crate) kind: ViewKind,
}

impl View {
    /// Returns the name it was given: its title, unless that is only the word
    /// for its kind and a number.
    pub(crate) fn name(&self) -> Option<&str> {
        let number = self.title.strip_prefix(self.kind.title_stem());
        let counts = |number: &str| number.chars().all(|c| c == ' ' || c.is_ascii_digit());
        (!number.is_some_and(counts)).then_some(self.title.as_str())
    }
}

/// The views, in order, and which one is active: the one the Sources panel
/// adds channels to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Views {
    /// The views in the order shown. Never empty.
    list: Vec<View>,
    /// The active view; always one of `views`.
    active: ViewId,
    /// The number the next view gets.
    next_id: u64,
    /// The last active view that shows channels (not a terminal, a 3D view or a map): where the Sources panel's
    /// swatches add and remove channels, so that using the terminal does not
    /// take them away. Always one of `views`.
    data: ViewId,
}

impl Default for Views {
    /// One empty plot, `Plot 1`, active.
    fn default() -> Self {
        let first = View {
            id: ViewId(1),
            title: "Plot 1".to_owned(),
            kind: ViewKind::Plot(PlotView::overlay()),
        };
        Self {
            active: first.id,
            data: first.id,
            list: vec![first],
            next_id: 2,
        }
    }
}

impl Views {
    /// Returns the views a workspace file held: `views` in order, with
    /// `active` active (the first when `active` is not among them). Ids
    /// handed out later continue after the highest one.
    pub(crate) fn restore(views: Vec<View>, active: ViewId) -> Self {
        if views.is_empty() {
            return Self::default();
        }
        let active = if views.iter().any(|view| view.id == active) {
            active
        } else {
            views[0].id
        };
        let next_id = views
            .iter()
            .map(|view| view.id.0)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let mut restored = Self {
            data: active,
            list: views,
            active,
            next_id,
        };
        restored.data = restored.data_after(active);
        restored
    }

    /// Returns `preferred` when it is a view that shows channels, else the
    /// first that is, else `preferred`.
    fn data_after(&self, preferred: ViewId) -> ViewId {
        let data = |view: &&View| view.kind.channels().is_some();
        self.get(preferred)
            .filter(data)
            .or_else(|| self.list.iter().find(|view| data(view)))
            .map_or(preferred, |view| view.id)
    }

    /// Returns the view the channel swatches act on: the active view, unless
    /// it is a terminal, which shows no channels; then the last active view
    /// that is not a terminal. Derived from the active view, so that no way of
    /// changing which view is active (a removal included) can leave the two
    /// disagreeing.
    pub(crate) fn data_view(&self) -> &View {
        let active = self.active();
        if active.kind.channels().is_none() {
            self.get(self.data).unwrap_or(active)
        } else {
            active
        }
    }
    /// Returns the views in order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &View> {
        self.list.iter()
    }

    /// Returns the active view.
    pub(crate) fn active(&self) -> &View {
        // `active` is always one of the views; the list is never empty, so
        // the first is a safe fallback.
        self.get(self.active).unwrap_or(&self.list[0])
    }

    /// Returns the view `id`, if there is one.
    pub(crate) fn get(&self, id: ViewId) -> Option<&View> {
        self.list.iter().find(|view| view.id == id)
    }

    /// Adds a view of `kind` at the end and returns its id, or `None` (and
    /// changes nothing) when the ids have run out. Titles count up with the
    /// ids, so a removed view's title is not reused.
    pub(crate) fn add(&mut self, kind: ViewKind) -> Option<ViewId> {
        let id = ViewId(self.next_id);
        self.next_id = self.next_id.checked_add(1)?;
        self.list.push(View {
            id,
            title: format!("{} {}", kind.title_stem(), id.0),
            kind,
        });
        Some(id)
    }

    /// Removes the view `id`. The last view stays, and so does any unknown
    /// id. When the active view goes, the one before it becomes active, or
    /// the first when it was first.
    pub(crate) fn remove(&mut self, id: ViewId) {
        if self.list.len() < 2 {
            return;
        }
        let Some(position) = self.list.iter().position(|view| view.id == id) else {
            return;
        };
        self.list.remove(position);
        if self.active == id {
            self.active = self.list[position.saturating_sub(1)].id;
        }
        if self.data == id {
            self.data = self.data_after(self.active);
        }
    }

    /// Returns the terminal's view, if there is one (at most one exists).
    pub(crate) fn terminal(&self) -> Option<ViewId> {
        self.list
            .iter()
            .find(|view| matches!(view.kind, ViewKind::Terminal(_)))
            .map(|view| view.id)
    }

    /// Returns whether removing the view `id` would leave only views
    /// without channels, which the dock cannot be left with.
    pub(crate) fn would_leave_no_channels(&self, id: ViewId) -> bool {
        self.list
            .iter()
            .filter(|view| view.id != id)
            .all(|view| view.kind.channels().is_none())
    }

    /// Gives the view `id` a new title; an unknown id changes nothing.
    pub(crate) fn set_title(&mut self, id: ViewId, title: String) {
        if let Some(view) = self.list.iter_mut().find(|view| view.id == id) {
            view.title = title;
        }
    }

    /// Makes the view `id` active; an unknown id changes nothing.
    pub(crate) fn set_active(&mut self, id: ViewId) {
        if let Some(without) = self.get(id).map(|view| view.kind.channels().is_none()) {
            // The view being left, if it shows channels, is the target the
            // swatches keep while a view without channels is active, however the next one
            // became active (a removal does not come through here).
            if self.active().kind.channels().is_some() {
                self.data = self.active;
            }
            // Such a view becomes active but is not a target for channels.
            if !without {
                self.data = id;
            }
            self.active = id;
        }
    }

    /// Returns the view `id`'s kind, to change it, if there is one.
    pub(crate) fn kind_mut(&mut self, id: ViewId) -> Option<&mut ViewKind> {
        self.list
            .iter_mut()
            .find(|view| view.id == id)
            .map(|view| &mut view.kind)
    }

    /// Clamps every view's cursors to `extent`.
    pub(crate) fn clamp_cursors(&mut self, extent: &octant_origin::TimeRange) {
        for view in &mut self.list {
            view.kind.clamp_cursors(extent);
        }
    }

    /// Clamps every view's own time range to `extent`.
    pub(crate) fn clamp_own_ranges(&mut self, extent: &octant_origin::TimeRange) {
        for view in &mut self.list {
            view.kind.clamp_own_range(extent);
        }
    }

    /// Takes every channel of `ids` out of every view, with what a plot keeps
    /// for a shown channel (its range, hidden flag and highlight).
    pub(crate) fn forget_channels(&mut self, ids: &[ChannelId]) {
        for view in &mut self.list {
            for id in ids {
                view.kind.set_member(id, false);
            }
        }
    }

    /// Adds `channel` to the view `view`, or removes it. A channel is held
    /// once, new ones at the end. Returns whether the view now holds it as
    /// asked: `false`, changing nothing, for an unknown view, or for an add
    /// to a view that already holds [`MAX_VIEW_CHANNELS`] others.
    pub(crate) fn set_member(&mut self, view: ViewId, channel: &ChannelId, shown: bool) -> bool {
        self.kind_mut(view)
            .is_some_and(|kind| kind.set_member(channel, shown))
    }
}

/// Adds `channel` at the end of `held`, the channels of a view, once, or takes
/// it out. Returns `false`, changing nothing, for an add when `held` has
/// `most` others already; `true` otherwise.
fn hold(held: &mut Vec<ChannelId>, channel: &ChannelId, shown: bool, most: usize) -> bool {
    if !shown {
        held.retain(|member| member != channel);
    } else if !held.contains(channel) {
        if held.len() >= most {
            return false;
        }
        held.push(channel.clone());
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(path: &str) -> ChannelId {
        ChannelId::parse(path).unwrap()
    }

    fn plot() -> ViewKind {
        ViewKind::Plot(PlotView::default())
    }

    #[test]
    fn adding_a_view_when_the_ids_have_run_out_changes_nothing() {
        let mut views = Views::restore(
            vec![View {
                id: ViewId(u64::MAX - 2),
                title: "Plot".to_owned(),
                kind: ViewKind::Plot(PlotView::default()),
            }],
            ViewId(u64::MAX - 2),
        );
        assert_eq!(
            views.add(ViewKind::Plot(PlotView::default())),
            Some(ViewId(u64::MAX - 1))
        );
        let before = views.clone();
        assert_eq!(views.add(ViewKind::Plot(PlotView::default())), None);
        assert_eq!(views, before);
    }

    #[test]
    fn a_word_and_a_number_are_no_name() {
        let named = |title: &str| View {
            id: ViewId(1),
            title: title.to_owned(),
            kind: plot(),
        };
        for title in ["Plot", "Plot 1", "Plot 12"] {
            assert_eq!(named(title).name(), None, "{title}");
        }
        for title in ["Ascent", "Plot of heat", "Table 2"] {
            assert_eq!(named(title).name(), Some(title));
        }
    }

    #[test]
    fn the_default_is_one_active_plot() {
        let views = Views::default();
        assert_eq!(views.iter().count(), 1);
        assert_eq!(views.active().title, "Plot 1");
        assert_eq!(views.active().id, ViewId(1));
    }

    #[test]
    fn added_views_are_numbered_in_order_and_never_reuse_a_title() {
        let mut views = Views::default();
        let second = views.add(plot()).unwrap();
        let third = views.add(plot()).unwrap();
        assert_eq!(views.get(second).unwrap().title, "Plot 2");
        assert_eq!(views.get(third).unwrap().title, "Plot 3");
        views.remove(second);
        let fourth = views.add(plot()).unwrap();
        assert_eq!(views.get(fourth).unwrap().title, "Plot 4");
    }

    #[test]
    fn the_last_view_cannot_be_removed() {
        let mut views = Views::default();
        views.remove(ViewId(1));
        assert_eq!(views.iter().count(), 1);
    }

    #[test]
    fn removing_the_active_view_activates_the_previous_or_the_first() {
        let mut views = Views::default();
        let second = views.add(plot()).unwrap();
        let third = views.add(plot()).unwrap();
        views.set_active(third);
        views.remove(third);
        assert_eq!(views.active().id, second, "the previous");

        views.set_active(ViewId(1));
        views.remove(ViewId(1));
        assert_eq!(views.active().id, second, "the first, when it was first");
    }

    #[test]
    fn removing_another_view_keeps_the_active_one() {
        let mut views = Views::default();
        let second = views.add(plot()).unwrap();
        views.set_active(second);
        views.remove(ViewId(1));
        assert_eq!(views.active().id, second);
    }

    #[test]
    fn unknown_views_change_nothing() {
        let mut views = Views::default();
        let before = views.clone();
        views.remove(ViewId(99));
        views.set_active(ViewId(99));
        views.set_member(ViewId(99), &id("a/x"), true);
        assert_eq!(views, before);
    }

    #[test]
    fn members_are_held_once_in_insertion_order() {
        let mut views = Views::default();
        for path in ["a/x", "a/y", "a/x"] {
            views.set_member(ViewId(1), &id(path), true);
        }
        let held = |views: &Views| views.active().kind.channels().unwrap().to_vec();
        assert_eq!(held(&views), [id("a/x"), id("a/y")]);
        views.set_member(ViewId(1), &id("a/x"), false);
        views.set_member(ViewId(1), &id("a/missing"), false);
        assert_eq!(held(&views), [id("a/y")]);
    }

    #[test]
    fn set_member_works_on_a_readouts_view_as_on_a_plot() {
        let mut views = Views::default();
        let cards = views
            .add(ViewKind::Readouts(ReadoutsView::default()))
            .unwrap();
        for path in ["a/x", "a/y", "a/x"] {
            views.set_member(cards, &id(path), true);
        }
        let held = |views: &Views| views.get(cards).unwrap().kind.channels().unwrap().to_vec();
        assert_eq!(held(&views), [id("a/x"), id("a/y")]);
        views.set_member(cards, &id("a/x"), false);
        assert_eq!(held(&views), [id("a/y")]);
        assert_eq!(views.get(cards).unwrap().title, "Readouts 2");
    }

    #[test]
    fn every_kind_refuses_a_channel_past_the_cap_and_says_so() {
        let mut views = Views::default();
        let cards = views
            .add(ViewKind::Readouts(ReadoutsView::default()))
            .unwrap();
        for view in [ViewId(1), cards] {
            for n in 0..MAX_VIEW_CHANNELS {
                assert!(views.set_member(view, &id(&format!("a/c{n}")), true));
            }
            assert!(
                !views.set_member(view, &id("a/over"), true),
                "a 4 097th channel is refused"
            );
            assert!(
                views.set_member(view, &id("a/c0"), true),
                "one it holds is still held"
            );
            let held = views.get(view).unwrap().kind.channels().unwrap();
            assert_eq!(held.len(), MAX_VIEW_CHANNELS);
            assert!(!held.contains(&id("a/over")));
            assert!(
                views.set_member(view, &id("a/c0"), false),
                "leaving is allowed"
            );
            assert!(
                views.set_member(view, &id("a/over"), true),
                "then there is room"
            );
        }
        assert!(
            !views.set_member(ViewId(99), &id("a/x"), true),
            "an unknown view"
        );
    }

    #[test]
    fn a_table_view_holds_its_columns_once_in_order_and_has_no_plot_settings() {
        let mut views = Views::default();
        let table = views.add(ViewKind::Table(TableView::default())).unwrap();
        for path in ["a/y", "a/x", "a/y"] {
            views.set_member(table, &id(path), true);
        }
        let held = |views: &Views| views.get(table).unwrap().kind.channels().unwrap().to_vec();
        assert_eq!(held(&views), [id("a/y"), id("a/x")]);
        views.set_member(table, &id("a/y"), false);
        assert_eq!(held(&views), [id("a/x")]);
        assert_eq!(views.get(table).unwrap().title, "Table 2");
        let mut kind = ViewKind::Table(TableView::default());
        assert_eq!(kind.kind_label(), "table");
        assert!(kind.plot().is_none() && kind.plot_mut().is_none());
        assert!(kind.cursors().is_none() && kind.plot_time().is_none());
        assert!(!kind.has_backwards_time() && !kind.has_invalid_plot_range());
        for n in 0..MAX_VIEW_CHANNELS {
            assert!(kind.set_member(&id(&format!("a/c{n}")), true));
        }
        assert!(
            !kind.set_member(&id("a/over"), true),
            "a 4 097th is refused"
        );
    }

    #[test]
    fn a_readouts_view_has_no_plot_settings() {
        let mut kind = ViewKind::Readouts(ReadoutsView::default());
        assert!(kind.plot().is_none());
        assert!(kind.plot_mut().is_none());
        assert!(kind.cursors().is_none());
        assert!(kind.plot_time().is_none());
        assert!(!kind.has_backwards_time());
        assert!(kind.highlight(&id("a/x")).is_none());
    }

    #[test]
    fn the_swatches_target_is_the_last_active_view_that_is_not_a_terminal() {
        let mut views = Views::default();
        let second = views.add(plot()).unwrap();
        let terminal = views.add(ViewKind::Terminal(TerminalView)).unwrap();
        views.set_active(second);
        assert_eq!(views.data_view().id, second);
        views.set_active(terminal);
        assert_eq!(views.active().id, terminal, "the terminal is active");
        assert_eq!(views.data_view().id, second, "the target stays");
        views.set_active(ViewId(1));
        assert_eq!(views.data_view().id, ViewId(1));
        // The target goes: the first view that is not a terminal.
        views.set_active(second);
        views.set_active(terminal);
        views.remove(second);
        assert_eq!(
            views.data_view().id,
            ViewId(1),
            "falls back to the first plot"
        );
    }

    #[test]
    fn the_swatches_follow_the_active_view_after_a_terminal_closes() {
        let mut views = Views::default();
        let second = views.add(plot()).unwrap();
        let terminal = views.add(ViewKind::Terminal(TerminalView)).unwrap();
        views.set_active(ViewId(1));
        views.set_active(terminal);
        // Closing the terminal makes its neighbour active, whichever it is.
        views.remove(terminal);
        assert_eq!(views.active().id, second);
        assert_eq!(
            views.data_view().id,
            second,
            "the swatches act on the view that is active, not on an earlier one"
        );
    }

    #[test]
    fn the_swatches_target_is_the_view_left_last_when_the_terminal_opens_again() {
        let mut views = Views::default();
        let second = views.add(plot()).unwrap();
        let terminal = views.add(ViewKind::Terminal(TerminalView)).unwrap();
        views.set_active(ViewId(1));
        views.set_active(terminal);
        views.remove(terminal);
        assert_eq!(views.active().id, second);
        let again = views.add(ViewKind::Terminal(TerminalView)).unwrap();
        views.set_active(again);
        assert_eq!(
            views.data_view().id,
            second,
            "the plot left last, not an older one"
        );
    }
}
