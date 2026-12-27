//! # Intents
//!
//! Defines [`Intent`], every state change a region can request. Regions push
//! intents while they draw; [`AppState::apply`](super::AppState::apply)
//! applies them after the frame.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/intent.rs` | State | Arturo de los Rios | 2026-10-30 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Intent`] | enum | `SetColorScheme`, `SetWelcomePicture`, `SetLiveMemory`, `DismissNotice`, `ForgetRecent`, `SetVisibleRange`, `ShowAll`, `Zoom`, `Pan`, `AddView`, `MoveView`, `TurnPage`, `MoveToPage`, `ResizeSplit`, `RemoveView`, `SetActiveView`, `SetChannelInView`, `SetCursor`, `ClearCursors`, `SetPlotTime`, `SetChannelStyle`, `SetChannelLimits`, `SetStateLevel`, `SetCardStyle`, `SetLimitLines`, `SetXyX`, `SetXyStyle`, `SetXyEqualAspect`, `SetSceneCamera`, `SetScenePath`, `SetMapCamera`, `SetMapLook`, `SetMapShown`, `SetValueRange`, `SetStacking`, `SetPlotRange`, `SetChannelHidden`, `SetShowSamples`, `SetRows`, `SetHighlight`, `SetChannelColor`, `SetStateColor`, `SetLegend`, `SetHoverInfo`, `SetBasis`, `MoveChannelInView`, `SetFlight`, `PlotFlights`, `SetFollow`, `FollowAll`, `ResumeFollow`, `HoldNotice`, `TogglePlay`, `SetSpeed`, `StepPlayhead`, `Scrub`, `EndScrub`, `SetTerminalPaused`, `ClearTerminal`, `PopOutTerminal`, `DockTerminal`, `RemoveSource`, `SetOffset`, `ToggleSourceSelected`, `Compare`, `SetRunDetails`, `AddEvent`, `RenameEvent`, `SetEventNote`, `DeleteEvent`, `AddEvents`, `AcknowledgeAlert`, `AcknowledgeAlerts`, `GoToAlert`, `SetAlertsListed`, `RemoveDisconnectedSources` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ColorScheme`], [`WelcomePicture`], [`CursorId`], [`Place`], [`ViewId`], [`ViewKind`]; [`ChannelId`], [`TimeRange`], [`Timestamp`] |
//! | Used by | every region that changes state (pushes intents), [`crate::app::OctantApp`] (collects them), [`AppState::apply`](super::AppState::apply) (applies them) |
//!
//! ## Who emits what
//!
//! ```mermaid
//! flowchart LR
//!     bar["top bar theme toggle"] --> scheme["SetColorScheme"]
//!     notice["a notice's close button"] --> dismiss["DismissNotice"]
//!     scroll["the plot: scroll"] --> zoom["Zoom"]
//!     drag["the plot: drag"] --> pan["Pan"]
//!     dock["the dock: tab + and menu, tabs, dragging a tab, dividers; the pages' buttons"] --> views["AddView · MoveView · RemoveView · SetActiveView · ResizeSplit · TurnPage · MoveToPage"]
//!     swatch["a Sources channel swatch"] --> member["SetChannelInView"]
//!     fit["the plot: double-click"] --> all["ShowAll"]
//!     place["the views page: click, Shift click, drag a cursor, Escape"] --> cursors["SetCursor · ClearCursors"]
//!     menu["a lane's right-click menu"] --> style["SetChannelStyle · SetValueRange"]
//! ```
//!
//! `SetVisibleRange` is emitted by the timeline's overview (its brush); tests also use it to set a view up.
//!
//! Panel visibility is not an intent: it is widget state, flipped directly
//! by the top bar (see [`crate::ui::PanelVisibility`]). Opening a file is
//! not one either: it is a command the app carries out ([`crate::files`]),
//! and what it delivers reaches the state as a
//! [`LoadEvent`](super::LoadEvent).
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::limits::LimitSet;
use super::views::{
    Basis, CardStyle, HoverInfo, LegendOptions, ReadoutsLook, RowStyle, Stacking, ValueRange,
    XyStyle,
};
use super::{ColorScheme, CursorId, Dock, LineWidth, Place, Rgb, ViewId, ViewKind, WelcomePicture};
use octant_origin::{ChannelId, LimitLevel, TimeRange, Timestamp};

/// A state change requested by the user through a region.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Intent {
    /// Show the workbench in this color scheme.
    SetColorScheme(ColorScheme),
    /// Show this picture behind the welcome page.
    SetWelcomePicture(WelcomePicture),
    /// Choose the memory live sources share, in MiB, from the least to the
    /// ceiling. It is in force, for every live source, once the next
    /// connection delivers samples.
    SetLiveMemory(u64),
    /// Remove the notice with this id.
    DismissNotice(u64),
    /// Take this file off the list of files opened last. The file itself is
    /// not touched.
    ForgetRecent(std::path::PathBuf),
    /// Show this time range, clamped to the recordings' extent. The timeline's
    /// brush asks for ranges with it; as a pan does, it pauses following
    /// unless the range ends at the newest data.
    SetVisibleRange(TimeRange),
    /// Show the whole extent of the open recordings: of the shared range
    /// with `None`, or of the plot `view` (its own range if unlinked).
    ShowAll {
        /// The plot, or `None` for the shared range.
        view: Option<ViewId>,
    },
    /// Scale the visible time span by `factor` (below one zooms in), keeping
    /// the time `around` where it is on screen.
    Zoom {
        /// The plot zoomed: the shared range moves when it is linked.
        view: ViewId,
        /// What the visible span is multiplied by.
        factor: f64,
        /// The time that keeps its place.
        around: Timestamp,
    },
    /// Move the visible time range by `shift` nanoseconds (negative is
    /// earlier), stopped at the recordings' ends.
    Pan {
        /// The plot panned: the shared range moves when it is linked.
        view: ViewId,
        /// How far to move, in nanoseconds.
        shift: i64,
    },
    /// Add a view of this kind at `place`; it becomes the active view. An
    /// unknown target view falls back to the active view. Once there are
    /// `MAX_VIEWS` (256) views nothing is added, so the app never saves a file
    /// it would refuse; the buttons stay and the request is ignored.
    AddView {
        /// What kind of view.
        kind: ViewKind,
        /// Where it goes in the layout.
        place: Place,
    },
    /// Move a view to a panel by dragging its tab: into the panel's tabs, or
    /// into a new panel along one of its edges, and make it the active view.
    /// A move that would change nothing or break the layout changes nothing
    /// (see [`super::Layout::move_view`]).
    MoveView {
        /// The view dragged.
        view: ViewId,
        /// A view of the panel it is dropped on.
        target: ViewId,
        /// Where on that panel.
        dock: Dock,
    },
    /// Show the page of views at this place, counted from 0, with the view last
    /// chosen on it active. No such page changes nothing.
    TurnPage(usize),
    /// Move a view to another page, as a tab of the panel last used there, and
    /// show it there (see [`super::Layout::move_to_page`]).
    MoveToPage {
        /// The view.
        view: ViewId,
        /// The page's place, counted from 0; past the last one is a new page.
        page: usize,
    },
    /// Set the shares of the split at `path` in the layout (child indices
    /// from the root); see [`super::Layout::resize`].
    ResizeSplit {
        /// The split's place in the tree.
        path: Vec<usize>,
        /// The new shares.
        fractions: Vec<f32>,
    },
    /// Remove the view `id`. The last view cannot be removed.
    RemoveView(ViewId),
    /// Remove the source called `name`, and everything kept for its channels.
    /// A connected live source, and one being exported, are not removed.
    RemoveSource(String),
    /// Show the source called `source` `offset_ns` nanoseconds from its own
    /// times. A live source is the reference and is not moved; neither is a
    /// source that an offset would push past the limits of time.
    SetOffset {
        /// The source's name.
        source: String,
        /// The offset, in nanoseconds: what is added to the source's own
        /// times to get the views'.
        offset_ns: i64,
    },
    /// Set the operator and notes of the run of the source called
    /// `source`, which keeps them in its run file. A source with no run gets
    /// one. Texts longer than a run keeps are cut.
    SetRunDetails {
        /// The source's name.
        source: String,
        /// Who ran it.
        operator: String,
        /// What was written about it.
        notes: String,
    },
    /// Choose the source called `name` for a comparison, or take it out of the
    /// choice. The first chosen is the reference.
    ToggleSourceSelected(String),
    /// Compare the source called `a` (the reference) with the one called `b`:
    /// open plots of the channels they have in common, with `b`'s dashed, and
    /// the difference of each pair of number channels under them, computed on
    /// a worker. A Notice says so, and nothing opens, when they have no channel
    /// in common.
    Compare {
        /// The reference source's name.
        a: String,
        /// The other source's name.
        b: String,
    },
    /// Add an event to the run of the source called `source` (a source with
    /// no run gets one) and queue its run file. On a live source that is not
    /// recording the event is held in the session only and an Info notice
    /// says so. Refused with a Warning notice past 10 000 events.
    AddEvent {
        /// The source's name.
        source: String,
        /// The event, with the id the caller made.
        event: octant_origin::run::Event,
    },
    /// Add a batch of events to the run of the source called `source` in one
    /// step, with one save of its run file. Refused with a Warning notice, and
    /// none added, when the batch would take the run past 10 000 events. On a
    /// live source they are held in the session only, and an Info notice
    /// says so (a recording has its own marks).
    AddEvents {
        /// The source's name.
        source: String,
        /// The events, each with the id the caller made.
        events: Vec<octant_origin::run::Event>,
    },
    /// Give the event `id` of the source's run a new label (1 to 128
    /// characters, not blank).
    RenameEvent {
        /// The source's name.
        source: String,
        /// The event.
        id: octant_origin::run::EventId,
        /// The new label.
        label: String,
    },
    /// Give the event `id` of the source's run a note; empty clears it.
    SetEventNote {
        /// The source's name.
        source: String,
        /// The event.
        id: octant_origin::run::EventId,
        /// The note.
        note: String,
    },
    /// Delete the event `id` of the source's run (the recording is never
    /// rewritten: a recorded event is hidden by the run file).
    DeleteEvent {
        /// The source's name.
        source: String,
        /// The event.
        id: octant_origin::run::EventId,
    },
    /// The user has seen the alert, as severe as it is now.
    AcknowledgeAlert(super::alerts::AlertId),
    /// The user has seen every alert, as severe as each is now.
    AcknowledgeAlerts,
    /// Show the time of the alert: a replay goes to where it was worst, else
    /// the time shown moves to it.
    GoToAlert(super::alerts::AlertId),
    /// List only the alerts that wait, or all of them. A view that is not a
    /// list of alerts is left as it is.
    SetAlertsListed {
        /// The list.
        view: ViewId,
        /// Whether only those that wait are listed.
        only_waiting: bool,
    },
    /// Remove every live source that is not connected and is not being
    /// exported, in one step.
    RemoveDisconnectedSources,
    /// Make the view `id` the one the Sources panel adds channels to.
    SetActiveView(ViewId),
    /// Add the channel to the view, or remove it. Adding a channel that is
    /// not loaded, a view that does not exist or a view of a kind that shows
    /// no channels changes nothing.
    SetChannelInView {
        /// The view.
        view: ViewId,
        /// The channel.
        channel: ChannelId,
        /// Whether the view shows it.
        shown: bool,
    },
    /// Place a measurement cursor at this time, clamped to the recordings'
    /// extent. Does nothing before a recording is open.
    SetCursor {
        /// The plot whose cursor it is.
        view: ViewId,
        /// Which cursor.
        which: CursorId,
        /// Where it goes.
        at: Timestamp,
    },
    /// Remove both measurement cursors of the plot `view`.
    ClearCursors {
        /// The plot.
        view: ViewId,
    },
    /// Make the plot `view` follow the shared time range (`linked`), or keep
    /// its own, starting from the range it shows now. An unknown view or a
    /// kind without a time axis changes nothing.
    SetPlotTime {
        /// The plot.
        view: ViewId,
        /// Whether it follows the shared range.
        linked: bool,
    },
    /// Change how a numeric channel is drawn everywhere it is shown. A part
    /// that is `None` stays as it is; an unknown channel changes nothing. A
    /// trace index is taken modulo the palette's size, and choosing one
    /// clears a color the user picked.
    SetChannelStyle {
        /// The channel.
        channel: ChannelId,
        /// Its new trace color index.
        trace: Option<usize>,
        /// Its new line width.
        width: Option<LineWidth>,
    },
    /// Set the limits and range of a numeric channel in the workspace, in place
    /// of the source's (an empty part is none), or go back to the source's
    /// with `None`. An unknown channel, or a set that [`LimitSet::check`]
    /// refuses, changes nothing.
    SetChannelLimits {
        /// The channel.
        channel: ChannelId,
        /// The set, or `None` for the source's.
        limits: Option<LimitSet>,
    },
    /// Give a state of an on/off or state channel a level: entering it is an
    /// alert then. Normal takes it away. An unknown channel, or a state it does
    /// not have, changes nothing.
    SetStateLevel {
        /// The channel.
        channel: ChannelId,
        /// The state's name; `false` or `true` for an on/off channel.
        state: String,
        /// The level.
        level: LimitLevel,
    },
    /// Show the channels of a readouts view as cards or as one bar chart. An
    /// unknown view or one of another kind changes nothing.
    SetReadoutsLook {
        /// The readouts view.
        view: ViewId,
        /// How they show.
        look: ReadoutsLook,
    },
    /// Draw a card of a readouts view as a number, a gauge or a bar. An unknown
    /// view or a channel it does not show changes nothing.
    SetCardStyle {
        /// The readouts view.
        view: ViewId,
        /// The card's channel.
        channel: ChannelId,
        /// How the card shows its value.
        style: CardStyle,
    },
    /// Make a number channel the X channel of an XY view; it leaves the Y
    /// channels if it was one. A channel that is not a number, one not loaded
    /// or an unknown view changes nothing (a channel that is not a number
    /// says why in a notice).
    SetXyX {
        /// The XY view.
        view: ViewId,
        /// The channel.
        channel: ChannelId,
    },
    /// Draw an XY view's pairs as points or as lines. A view that is not an XY
    /// view changes nothing.
    SetXyStyle {
        /// The XY view.
        view: ViewId,
        /// How its pairs are drawn.
        style: XyStyle,
    },
    /// Give an XY view equal scales on both axes, or let each fill the view.
    /// A view that is not an XY view changes nothing.
    SetXyEqualAspect {
        /// The XY view.
        view: ViewId,
        /// Whether a unit of X and of Y are as long on the screen.
        equal: bool,
    },
    /// Put a 3D view's camera somewhere, within its limits. A view that is not
    /// a 3D view changes nothing.
    SetSceneCamera {
        /// The 3D view.
        view: ViewId,
        /// The camera.
        camera: super::views::SceneCamera,
    },
    /// Show the path flown in a 3D view, or leave it out. A view that is not a
    /// 3D view changes nothing.
    SetScenePath {
        /// The 3D view.
        view: ViewId,
        /// Whether it is shown.
        shown: bool,
    },
    /// Show a flight as A or as B, the one compared with it, in every view: that
    /// with the source called `source`, or none.
    SetFlight {
        /// Which of the two.
        side: super::flights::Side,
        /// One of the flight's sources.
        source: Option<String>,
    },
    /// Plot channels of the two flights compared against each other, in a new
    /// view under another: a lane for each, and last how far B is from A in the
    /// first that is a number. Where a plot holds just that, it is shown instead.
    PlotFlights {
        /// The view it goes under.
        under: ViewId,
        /// Each channel, as A has it and as B does.
        pairs: Vec<[ChannelId; 2]>,
    },
    /// Show a part of the Earth on a map, within its limits. This and the other
    /// intents about a map change nothing for a view that is not one.
    SetMapCamera {
        /// The map.
        view: ViewId,
        /// What it shows.
        camera: super::views::MapCamera,
    },
    /// Draw a map's Earth, or show it as photographed.
    SetMapLook {
        /// The map.
        view: ViewId,
        /// How it looks.
        look: super::views::MapLook,
    },
    /// Show a position on a map, or leave it out.
    SetMapShown {
        /// The map.
        view: ViewId,
        /// The position's latitude channel.
        position: ChannelId,
        /// Whether it is shown.
        shown: bool,
    },
    /// Show the dashed lines at a plot's channels' limits, or leave them out.
    /// An unknown view changes nothing.
    SetLimitLines {
        /// The view.
        view: ViewId,
        /// Whether the lines show.
        shown: bool,
    },
    /// Draw a numeric channel in a color the user picked, everywhere it is
    /// shown, or go back to its palette color with `None`. An unknown channel
    /// changes nothing.
    SetChannelColor {
        /// The channel.
        channel: ChannelId,
        /// The color, or `None` for the palette's.
        color: Option<Rgb>,
    },
    /// Give one state of an on/off or state channel its own color in a plot,
    /// or return it to the channel's color with `None`. An unknown view, a
    /// channel the view does not show or that is not on/off or state, or a
    /// label over the limit of a file changes nothing.
    SetStateColor {
        /// The view.
        view: ViewId,
        /// The channel.
        channel: ChannelId,
        /// The state's label (`true` or `false` for an on/off channel).
        state: String,
        /// The color, or `None` for the channel's.
        color: Option<Rgb>,
    },
    /// Choose what a plot's legend shows (names, values) and how it marks
    /// colors. An unknown view changes nothing.
    SetLegend {
        /// The view.
        view: ViewId,
        /// The options.
        legend: LegendOptions,
    },
    /// Choose how a plot shows the values under the pointer: a tooltip, a
    /// box pinned to its corner, or nothing. An unknown view changes nothing.
    SetHoverInfo {
        /// The view.
        view: ViewId,
        /// The choice.
        hover: HoverInfo,
    },
    /// Choose what a plot's measurement table weighs by: time or sample. An
    /// unknown view changes nothing.
    SetBasis {
        /// The view.
        view: ViewId,
        /// The choice.
        basis: Basis,
    },
    /// Move a channel of a view to a place in its order (clamped to the last).
    /// An unknown view or channel changes nothing.
    MoveChannelInView {
        /// The view.
        view: ViewId,
        /// The channel.
        channel: ChannelId,
        /// Its new place, counted from zero.
        to: usize,
    },
    /// Make the shared time window follow the newest live data over the given
    /// length, or stop following with `None` (a zero length also stops it).
    /// It chooses the length and un-pauses, and jumps to the newest data when
    /// a live source is open; with none open nothing shows.
    SetFollow(Option<std::time::Duration>),
    /// Make the shared time window follow all the data: its range is the whole
    /// extent, and grows with it. Un-pauses; with no live source open nothing
    /// shows.
    FollowAll,
    /// Go back to the newest data after the user moved the window (or after a
    /// replay took the window to its playhead); changes nothing unless
    /// following is on or a replay drives the window.
    ResumeFollow,
    /// Play or pause the replay of the open recordings; the first time it
    /// takes the window to the playhead.
    TogglePlay,
    /// Set the replay's speed to the nearest of 0.25x to 16x.
    SetSpeed(f64),
    /// Step the playhead by this many tenths of the window; pauses play.
    StepPlayhead(i32),
    /// A drag on the scrub bar reached this time: the playhead goes there and
    /// play pauses while the drag lasts.
    Scrub(octant_origin::Timestamp),
    /// The drag on the scrub bar ended: play goes on if it was playing.
    EndScrub,
    /// Stop (or start again) the terminal's view from scrolling; the buffer
    /// fills either way.
    SetTerminalPaused(bool),
    /// Forget the terminal's lines.
    ClearTerminal,
    /// Move the terminal out of the dock into a window of its own; its lines
    /// and its capture go on.
    PopOutTerminal,
    /// Put the terminal back in the dock, split below the active view: the
    /// window's Dock button, or its close box.
    DockTerminal,
    /// The pointer is over the Info notice with this id: its time to close
    /// starts again, so it stays while the pointer does.
    HoldNotice(u64),
    /// Draw a view's channels overlaid on one axis, in lanes, or by channel. An unknown
    /// view or a kind without a stacking changes nothing.
    SetStacking {
        /// The view.
        view: ViewId,
        /// How it draws.
        stacking: Stacking,
    },
    /// Fix the one value range of an overlaid plot, or return it to automatic
    /// with `None`. An unknown view or a kind without one changes nothing.
    SetPlotRange {
        /// The view.
        view: ViewId,
        /// The range, or `None` for automatic.
        range: Option<ValueRange>,
    },
    /// Show a dot on each sample of a plot, or stop. An unknown view changes
    /// nothing.
    SetShowSamples {
        /// The view.
        view: ViewId,
        /// Whether the dots show.
        shown: bool,
    },
    /// Fill the area between each number trace of a plot and zero, or stop. An
    /// unknown view changes nothing.
    SetPlotFill {
        /// The view.
        view: ViewId,
        /// Whether the areas are filled.
        filled: bool,
    },
    /// Hide a channel in one plot, or show it again: what clicking its legend
    /// entry does. An unknown view or a channel the view does not show
    /// changes nothing.
    SetChannelHidden {
        /// The view.
        view: ViewId,
        /// The channel.
        channel: ChannelId,
        /// Whether it is hidden.
        hidden: bool,
    },
    /// Choose how a plot in lanes draws its on/off and state rows. An unknown
    /// view changes nothing.
    SetRows {
        /// The view.
        view: ViewId,
        /// Bars or steps.
        rows: RowStyle,
    },
    /// Choose which states of an on/off or state channel a plot highlights,
    /// and whether the others show muted or only as a hairline. The default
    /// highlight is stored as nothing. An unknown view, a channel the view
    /// does not show, a channel that is not on/off or state, or a choice
    /// beyond the limits of a file (64 states, 128 bytes a label) changes
    /// nothing.
    SetHighlight {
        /// The view.
        view: ViewId,
        /// The channel.
        channel: ChannelId,
        /// The highlighted states' labels.
        states: Vec<String>,
        /// Whether the others show only as a hairline.
        only: bool,
    },
    /// Fix the value range of a lane, or return it to automatic with `None`.
    /// An unknown view, a kind without lanes or a channel the view does not
    /// show changes nothing.
    SetValueRange {
        /// The view.
        view: ViewId,
        /// The channel whose lane it is.
        channel: ChannelId,
        /// The range, or `None` for automatic.
        range: Option<ValueRange>,
    },
}

#[cfg(test)]
impl Intent {
    /// An empty plot beside the active view, stacked: what "Add plot" asked
    /// for before the layout (an unknown target falls back to the active view).
    pub(crate) fn add_plot() -> Self {
        use super::SplitAxis;
        use crate::state::views::PlotView;
        Self::AddView {
            kind: ViewKind::Plot(PlotView::overlay()),
            place: Place::Split(ViewId(0), SplitAxis::Column),
        }
    }
}
