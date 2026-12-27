//! # App State and Reducer
//!
//! Defines [`AppState`], everything the user has chosen and opened, and its
//! two main doors: [`AppState::apply`] for what the user asks
//! ([`Intent`]s) and [`AppState::receive`] for what loads deliver
//! ([`LoadEvent`](super::LoadEvent)s). This file holds the state itself, what can be read of
//! it, and `apply`, which hands each intent to the part it is about: a file of
//! its own under `app_state/`, called a door. Live connections come in through `receive_live`, and the
//! runtime changes it through a few more functions of its own: the replay's
//! `advance_replay`, the staged `trim_live_sources` and
//! `trim_live_sources_following_intake`, `set_live_window`, `set_exports`,
//! `set_source_rows`, `tell` and `tell_info` (notices), and the terminal's
//! `open_terminal`, `close_terminal`, `terminal_push`, `terminal_sent`,
//! `terminal_dropped`, `terminal_connection` and `terminal_remember`. Nothing
//! else changes it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state.rs` | State | Arturo de los Rios | 2026-10-30 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`AppState`] | struct | the color scheme, the open sources, how each numeric channel is displayed, the time window over them, the loads in progress, the notices |
//! | [`AppState::color_scheme`], [`AppState::welcome_picture`], [`AppState::sources`], [`AppState::channel`], [`AppState::display`], [`AppState::displays`], [`AppState::views`], [`AppState::layout`], [`AppState::time_for`], [`AppState::cursors_for`], [`AppState::table_time`], [`AppState::time`], [`AppState::opening`], [`AppState::notices`] | fn | read accessors |
//! | [`AppState::channel_count`], [`AppState::row_count`] | fn | totals over every source |
//! | [`AppState::holds`] | fn | whether a path is open or opening |
//! | [`AppState::unique_name`] | fn | a source name not taken by any open or opening source |
//! | [`AppState::apply`] | fn | applies one [`Intent`] |
//! | [`AppState::receive`] | fn | applies one [`LoadEvent`](super::LoadEvent) (`load_door`) |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Intent`], [`ColorScheme`], [`WelcomePicture`](super::WelcomePicture), [`ChannelDisplay`], [`Views`], [`Source`], [`Opening`], [`Notice`]; the doors |
//! | Used by | [`crate::app::OctantApp`] (owns it, calls `apply` and `receive`); [`crate::files`] (asks `holds` and `unique_name`); the regions (read it); the GUI tests in `app/src/tests/` (assert on it) |
//!
//! ## What each change does
//!
//! The other changes are described where they are made: see the doors below.
//!
//! | Change | Effect |
//! |---|---|
//! | `apply(SetColorScheme(scheme))` | `color_scheme = scheme` |
//! | `apply(SetWelcomePicture(picture))` | `welcome_picture = picture` |
//! | `apply(SetLiveMemory(mib))` | the live memory budget chosen is `mib`, from 256 to the ceiling; it is in force, for every live source, once the next connection delivers samples |
//! | `apply(ForgetRecent(path))` | `path` goes from the files opened last |
//! | `channel(id)` | looks the channel up in an index kept beside the sources (appended in `receive(Finished(Ok))`, cleared when a workspace opens), not by a scan |
//!
//! ## The doors
//!
//! | File | What it changes |
//! |---|---|
//! | `load_door`, `workspace_door`, `placing` | what loads deliver: files, workspaces, and the plots their channels go to |
//! | `live_door`, `replay`, `terminal_door` | what connections deliver, following it, the playhead, the terminal |
//! | `views_door`, `page_door`, `window_door`, `look_door` | the views and the layout, the pages, the time shown and the cursors, how views and channels look |
//! | `source_door`, `align_door`, `compare_door`, `flights_door` | the sources: removed, moved in time, compared, flown against each other |
//! | `run_door`, `mark`, `alerts_door`, `notices` | runs and their events, the Mark button, the alerts, the messages |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod alerts_door;
mod align_door;
mod compare_door;
mod flights_door;
mod live_door;
mod load_door;
mod look_door;
mod mark;
mod notices;
mod page_door;
mod placing;
mod replay;
mod reuse_door;
mod run_door;
mod source_door;
mod terminal_door;
#[cfg(test)]
pub(crate) mod testing;
mod views_door;
mod window_door;
mod workspace_door;

pub(crate) use self::mark::{MarkPlan, MARK_NEEDS_CURSOR};
pub(crate) use self::replay::SPEEDS;

use self::live_door::LiveState;
use self::workspace_door::Restoring;
use super::cursors::Cursors;
use super::limits::LimitSet;
use super::state_levels::StateLevels;
use super::views::PlotTime;
use super::{
    ChannelDisplay, ColorScheme, CursorId, Follow, Intent, Layout, LoadError, LoadId, Notice,
    Opening, Source, View, ViewId, Views,
};
use crate::workspace_file::{SavedDifference, SavedSource};
use octant_origin::{Channel, ChannelId, TimeRange, TimeWindow, Timestamp};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

/// Everything the user has chosen and opened. Changed only by
/// [`AppState::apply`] and [`AppState::receive`].
#[derive(Debug, Default)]
pub(crate) struct AppState {
    /// Whether the workbench is shown dark or light.
    color_scheme: ColorScheme,
    /// The picture chosen for the welcome page.
    welcome_picture: super::WelcomePicture,
    /// The time the open recordings cover and the part shown; `None` until
    /// one is open.
    time: Option<TimeWindow>,
    /// The open recordings, in the order their loads started.
    sources: Vec<Source>,
    /// Where each loaded channel is: its source's position and its own, so
    /// `channel` is a lookup, not a scan. Appended to where `sources` grows and
    /// cleared where it is; if a source is ever removed, rebuild it there.
    channel_index: HashMap<ChannelId, (usize, usize)>,
    /// How each numeric channel is shown, by id (text channels have no
    /// entry).
    display: BTreeMap<ChannelId, ChannelDisplay>,
    /// The states that are to be told of, of the channels that have some.
    state_levels: BTreeMap<ChannelId, StateLevels>,
    /// The views, and which one is active.
    views: Views,
    /// Where the views sit.
    layout: Layout,
    /// The trace index the next numeric channel gets. Only grows, so no
    /// channel's color ever changes.
    next_trace: usize,
    /// The workspace file the state was opened from or last saved to.
    workspace: Option<PathBuf>,
    /// The recordings and workspaces opened last.
    recent: super::RecentFiles,
    /// The visible range a workspace file asked for, applied once its
    /// recordings have loaded.
    pending_visible: Option<TimeRange>,
    /// The opened workspace's recordings that have not loaded (yet, or at
    /// all), kept so that saving does not forget them.
    unresolved: Vec<SavedSource>,
    /// The differences made between channels, shown in the derived source.
    differences: Vec<super::difference::Difference>,
    /// The differences an opened workspace named whose sources have not
    /// opened yet.
    pending_differences: Vec<SavedDifference>,
    /// The differences that wait for a job, by the channel that shows them.
    difference_queue: VecDeque<ChannelId>,
    /// The ids in `difference_queue`, to ask whether one waits in O(1).
    difference_queued: HashSet<ChannelId>,
    /// Where each difference is in `differences`, by the channel that shows
    /// it, and by the pair it reads: both kept in step with the list.
    difference_at: HashMap<ChannelId, usize>,
    /// See `difference_at`: the position by the pair `(a, b)`.
    difference_pairs: HashMap<(ChannelId, ChannelId), usize>,
    /// The next number to try for a difference id, by its base
    /// (`derived/p_diff`), so a free id is found without trying the taken.
    difference_suffix: HashMap<String, u32>,
    /// The number of the newest job started for a difference.
    next_generation: u64,
    /// The sources chosen for a comparison, the first being the reference.
    selected_sources: Vec<String>,
    /// The flights shown and compared.
    compared: super::flights::Compared,
    /// The opened workspace's recordings still to load or fail; the pending
    /// range is applied when none is left. Files opened meanwhile are not in
    /// it, so they do not count.
    restoring: Vec<Restoring>,
    /// Loads still running, in the order they started.
    opening: Vec<Opening>,
    /// The workspace being read on a worker, with the files waiting behind
    /// it; the state it will replace stays as it is until it is applied.
    pending_workspace: Option<super::PendingWorkspace>,
    /// Loads that have ended but wait, still in `opening`, for a load that
    /// started before them: a source is added in the order its load started.
    ended: Vec<(LoadId, Result<Box<Source>, LoadError>)>,
    /// Messages for the user, oldest first.
    notices: Vec<Notice>,
    /// The id the next notice gets.
    next_notice: u64,
    /// The live connections the state knows.
    live: LiveState,
    /// Whether the shared window follows the newest live data.
    follow: Follow,
    /// Whether the user moved the window since following began: the chosen
    /// length is kept while it is.
    follow_paused: bool,
    /// The terminal that is open, if one is. While it is popped out this is
    /// its shell (source, connection, kind); the model is in `window`.
    terminal: Option<super::Terminal>,
    /// What a popped-out terminal shares with its window, once the runtime
    /// has made it.
    window: Option<crate::terminal_window::Shared>,
    /// When each Info notice was first seen by [`expire_notices`](Self::expire_notices)
    /// (the state reads no clock: the frame's time is passed in), by id.
    notice_seen: Vec<(u64, std::time::Instant)>,
    /// The exports to CSV that are running, as the runner last said.
    exports: Vec<super::ExportStatus>,
    /// The run files the state wants written, until the app takes them.
    run_saves: Vec<super::RunSave>,
    /// When the channels were outside their limits.
    alerts: super::alerts::Alerts,
    /// The replay's playhead, once one was begun.
    playhead: Option<replay::Playhead>,
    /// When the playhead last advanced, while it plays.
    replay_tick: Option<std::time::Instant>,
}

impl AppState {
    /// Returns the color scheme the workbench is shown in.
    pub(crate) fn color_scheme(&self) -> ColorScheme {
        self.color_scheme
    }

    /// Returns the picture chosen for the welcome page.
    pub(crate) fn welcome_picture(&self) -> super::WelcomePicture {
        self.welcome_picture
    }

    /// Returns the open recordings.
    pub(crate) fn sources(&self) -> &[Source] {
        &self.sources
    }

    /// Returns how every numeric channel is shown, by id.
    pub(crate) fn displays(&self) -> impl Iterator<Item = (&ChannelId, &ChannelDisplay)> {
        self.display.iter()
    }

    /// Returns the recordings and workspaces opened last, the newest first.
    pub(crate) fn recent(&self) -> &super::RecentFiles {
        &self.recent
    }

    /// Starts with `recent` as the files opened last: what the settings file
    /// remembered.
    pub(crate) fn start_recent(&mut self, recent: super::RecentFiles) {
        self.recent = recent;
    }

    /// Returns the workspace file the state was opened from or last saved
    /// to, if any.
    pub(crate) fn workspace(&self) -> Option<&Path> {
        self.workspace.as_deref()
    }

    /// Returns the opened workspace's recordings that are not loaded: still
    /// loading, or failed. Saving keeps them.
    pub(crate) fn unresolved_sources(&self) -> &[SavedSource] {
        &self.unresolved
    }

    /// Returns the measurement cursors of the view `view`: none for an
    /// unknown view or a kind without.
    pub(crate) fn cursors_for(&self, view: ViewId) -> &Cursors {
        self.views
            .get(view)
            .and_then(|view| view.kind.cursors())
            .unwrap_or(&Cursors::NONE)
    }

    /// Returns the time a table view marks: the playhead while a recording is
    /// replayed, else cursor A of the active plot, else of the first plot that
    /// has one placed.
    pub(crate) fn table_time(&self) -> Option<Timestamp> {
        if self.replaying() {
            return self.playhead().map(|playhead| playhead.time);
        }
        let placed = |view: &View| {
            view.kind
                .cursors()
                .and_then(|cursors| cursors.get(CursorId::A))
        };
        placed(self.views.active()).or_else(|| self.views.iter().find_map(placed))
    }

    /// Returns where the views sit.
    pub(crate) fn layout(&self) -> &Layout {
        &self.layout
    }

    /// Returns the time window the plot `view` shows: the shared one when it
    /// is linked, otherwise one of its own over the same extent. A later time
    /// group would change only this function.
    pub(crate) fn time_for(&self, view: ViewId) -> Option<TimeWindow> {
        let shared = self.time.as_ref()?;
        let own = self.views.get(view).and_then(|view| view.kind.plot_time());
        let Some(PlotTime::Own(start, end)) = own else {
            return Some(shared.clone());
        };
        let mut window = TimeWindow::new(shared.extent().clone());
        window.set_visible(start..=end);
        Some(window)
    }

    /// Returns the views and which one is active.
    pub(crate) fn views(&self) -> &Views {
        &self.views
    }

    /// Returns the loaded channel `id`, from whichever source holds it.
    pub(crate) fn channel(&self, id: &ChannelId) -> Option<&Channel> {
        let (source, channel) = *self.channel_index.get(id)?;
        self.sources.get(source)?.channels.get(channel)
    }

    /// Returns the connection that feeds the channel `id` now, when it is a
    /// live source's.
    pub(crate) fn live_id_of(&self, id: &ChannelId) -> Option<super::live::LiveId> {
        let (source, _) = *self.channel_index.get(id)?;
        self.sources.get(source)?.live_info().map(|info| info.id)
    }

    /// Returns why the channel `id` is not loaded, when a live source of its
    /// name is the reason: the source's channels are named from its data
    /// (`ch1`, `ch2`, ...) because it sent no header and no device file names
    /// them. `None` for a loaded channel and for any other cause.
    pub(crate) fn missing_reason(&self, id: &ChannelId) -> Option<String> {
        if self.channel(id).is_some() {
            return None;
        }
        self.header_less_source(id.source())
            .map(|name| format!("{name} sent no header"))
    }

    /// Returns what a view says of the channel `id` that is not loaded:
    /// `missing`, and `missing: ` and the reason when one is known.
    pub(crate) fn missing_text(&self, id: &ChannelId) -> String {
        self.missing_reason(id).map_or_else(
            || "missing".to_owned(),
            |reason| format!("missing: {reason}"),
        )
    }

    /// Returns the name of the live source called `name` when its channels
    /// are named from data: no header yet, and no device file.
    pub(crate) fn header_less_source(&self, name: &str) -> Option<&str> {
        self.sources
            .iter()
            .find(|source| source.name == name)
            .filter(|source| source.live_info().is_some_and(|info| info.device.is_none()))
            .filter(|source| {
                source
                    .channels
                    .iter()
                    .enumerate()
                    .all(|(at, channel)| channel.label() == format!("ch{}", at + 1))
            })
            .map(|source| source.name.as_str())
    }

    /// Returns how the numeric channel `id` is shown, or `None` for an
    /// unknown or text channel.
    pub(crate) fn display(&self, id: &ChannelId) -> Option<&ChannelDisplay> {
        self.display.get(id)
    }

    /// Returns the limits and the range of the channel `id`: the set the user
    /// made in the workspace when there is one, else what its source says.
    /// Empty for an unknown channel.
    pub(crate) fn limits_of(&self, id: &ChannelId) -> LimitSet {
        self.display
            .get(id)
            .and_then(|display| display.limits)
            .or_else(|| {
                self.channel(id)
                    .map(|channel| LimitSet::of_meta(channel.meta()))
            })
            .unwrap_or_default()
    }

    /// Returns which states of the channel `id` are to be told of; `None` when
    /// none is.
    pub(crate) fn state_levels_of(&self, id: &ChannelId) -> Option<&StateLevels> {
        self.state_levels.get(id)
    }

    /// Returns how many recordings are held or being opened: the sources
    /// that are neither live nor derived, and the loads running. A live source is not one,
    /// so connections never use up the room for opening files.
    pub(crate) fn recordings_held(&self) -> usize {
        self.sources
            .iter()
            .filter(|source| !source.is_live() && !source.is_derived())
            .count()
            + self.opening.len()
    }

    /// Returns the loads still running.
    pub(crate) fn opening(&self) -> &[Opening] {
        &self.opening
    }

    /// Returns the workspace being read on a worker, if one is, with the
    /// files that wait behind it.
    pub(crate) fn pending_workspace(&self) -> Option<&super::PendingWorkspace> {
        self.pending_workspace.as_ref()
    }

    /// Returns the time window, once a recording is open.
    pub(crate) fn time(&self) -> Option<&TimeWindow> {
        self.time.as_ref()
    }

    /// Returns the notices, oldest first.
    pub(crate) fn notices(&self) -> &[Notice] {
        &self.notices
    }

    /// Returns the number of channels over every source.
    pub(crate) fn channel_count(&self) -> usize {
        self.sources
            .iter()
            .map(|source| source.channels.len())
            .sum()
    }

    /// Returns the number of rows over every source.
    pub(crate) fn row_count(&self) -> usize {
        self.sources.iter().map(|source| source.rows).sum()
    }

    /// Returns `true` when the file at `path` is open, by its canonical path,
    /// or opening, by the path it was asked for with.
    pub(crate) fn holds(&self, path: &Path) -> bool {
        self.has_open(path) || self.opening.iter().any(|opening| opening.path == path)
    }

    /// Returns `true` when the file at the canonical `path` is open.
    fn has_open(&self, path: &Path) -> bool {
        self.sources
            .iter()
            .any(|source| source.path() == Some(path))
    }

    /// Returns `base`, or `base_2`, `base_3`, … : the first that no open or
    /// opening source uses, so every channel id stays unique.
    pub(crate) fn unique_name(&self, base: &str) -> String {
        let taken = |name: &str| {
            self.sources.iter().any(|source| source.name == name)
                || self.opening.iter().any(|opening| opening.name == name)
                || self.live.reserves(name)
        };
        if !taken(base) {
            return base.to_owned();
        }
        // At most one name per open or opening source is taken, so a free
        // one is always found within that many tries.
        let mut count = 2;
        loop {
            let name = format!("{base}_{count}");
            if !taken(&name) {
                return name;
            }
            count += 1;
        }
    }

    /// Applies one intent.
    pub(crate) fn apply(&mut self, intent: Intent) {
        match intent {
            Intent::SetColorScheme(scheme) => self.color_scheme = scheme,
            Intent::SetWelcomePicture(picture) => self.welcome_picture = picture,
            Intent::SetLiveMemory(mib) => self.choose_live_memory(mib),
            Intent::DismissNotice(id) => self.notices.retain(|notice| notice.id != id),
            Intent::ForgetRecent(path) => self.recent.remove(&path),
            Intent::HoldNotice(id) => self.notice_seen.retain(|(seen, _)| *seen != id),
            Intent::SetVisibleRange(range) => self.set_visible_range(range),
            Intent::ShowAll { .. } | Intent::Zoom { .. } | Intent::Pan { .. } => {
                self.apply_window(&intent);
            }
            Intent::SetFollow(length) => self.set_follow(length),
            Intent::FollowAll => self.follow_all(),
            Intent::ResumeFollow => self.resume_follow(),
            Intent::TogglePlay => self.toggle_play(),
            Intent::SetSpeed(speed) => self.set_speed(speed),
            Intent::StepPlayhead(direction) => self.step_playhead(direction),
            Intent::Scrub(time) => self.scrub(time),
            Intent::EndScrub => self.end_scrub(),
            picture @ (Intent::SetSceneCamera { .. }
            | Intent::SetScenePath { .. }
            | Intent::SetMapCamera { .. }
            | Intent::SetMapLook { .. }
            | Intent::SetMapShown { .. }) => self.apply_picture(picture),
            Intent::SetTerminalPaused(paused) => self.set_terminal_paused(paused),
            Intent::ClearTerminal => self.clear_terminal(),
            Intent::PopOutTerminal => self.pop_out_terminal(),
            Intent::DockTerminal => self.dock_terminal(),
            Intent::AddView { kind, place } => self.add_view(kind, place),
            Intent::ResizeSplit { path, fractions } => self.layout.resize(&path, &fractions),
            Intent::MoveView { view, target, dock } => self.move_view(view, target, dock),
            Intent::TurnPage(page) => self.turn_page(page),
            Intent::MoveToPage { view, page } => self.move_to_page(view, page),
            Intent::RemoveView(id) => self.remove_view(id),
            Intent::RemoveSource(name) => self.remove_source(&name),
            Intent::SetOffset { source, offset_ns } => self.set_offset(&source, offset_ns),
            Intent::ToggleSourceSelected(name) => self.toggle_source_selected(&name),
            Intent::Compare { a, b } => self.compare(&a, &b),
            Intent::SetFlight { side, source } => self.set_flight(side, source),
            Intent::PlotFlights { under, pairs } => self.plot_flights(under, &pairs),
            Intent::SetRunDetails {
                source,
                operator,
                notes,
            } => self.set_run_details(&source, &operator, &notes),
            event @ (Intent::AddEvent { .. }
            | Intent::RenameEvent { .. }
            | Intent::SetEventNote { .. }
            | Intent::AddEvents { .. }
            | Intent::DeleteEvent { .. }) => self.apply_event(event),
            alert @ (Intent::AcknowledgeAlert(_)
            | Intent::AcknowledgeAlerts
            | Intent::GoToAlert(_)
            | Intent::SetAlertsListed { .. }) => self.apply_alert(alert),
            Intent::RemoveDisconnectedSources => self.remove_disconnected_sources(),
            Intent::SetActiveView(id) => self.set_active_view(id),
            Intent::SetCursor { view, which, at } => self.set_cursor(view, which, at),
            Intent::ClearCursors { view } => self.clear_cursors(view),
            Intent::SetPlotTime { view, linked } => self.set_plot_time(view, linked),
            Intent::SetValueRange {
                view,
                channel,
                range,
            } => {
                if let Some(plot) = self.plot_of(view) {
                    plot.set_value_range(&channel, range);
                }
            }
            Intent::MoveChannelInView { view, channel, to } => {
                if let Some(plot) = self.plot_of(view) {
                    plot.move_channel(&channel, to);
                }
            }
            look @ (Intent::SetStacking { .. }
            | Intent::SetPlotRange { .. }
            | Intent::SetShowSamples { .. }
            | Intent::SetPlotFill { .. }
            | Intent::SetChannelHidden { .. }
            | Intent::SetRows { .. }
            | Intent::SetHighlight { .. }
            | Intent::SetChannelStyle { .. }
            | Intent::SetChannelLimits { .. }
            | Intent::SetStateLevel { .. }
            | Intent::SetCardStyle { .. }
            | Intent::SetReadoutsLook { .. }
            | Intent::SetLimitLines { .. }
            | Intent::SetChannelColor { .. }
            | Intent::SetStateColor { .. }
            | Intent::SetLegend { .. }
            | Intent::SetHoverInfo { .. }
            | Intent::SetBasis { .. }) => self.apply_look(look),
            xy @ (Intent::SetXyX { .. }
            | Intent::SetXyStyle { .. }
            | Intent::SetXyEqualAspect { .. }) => self.apply_xy(xy),
            Intent::SetChannelInView {
                view,
                channel,
                shown,
            } => self.set_member(view, &channel, shown),
        }
    }

    /// Keeps the exports to CSV that are running, for the top bar and the
    /// Sources menus.
    pub(crate) fn set_exports(&mut self, exports: Vec<super::ExportStatus>) {
        self.exports = exports;
    }

    /// Returns the exports to CSV that are running.
    pub(crate) fn exports(&self) -> &[super::ExportStatus] {
        &self.exports
    }
}

/// Says that `intent` came to a door that does not know it: a slip in
/// [`AppState::apply`], which any test that sends the intent then finds.
fn misrouted(intent: &Intent) {
    debug_assert!(false, "no door for {intent:?}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_workbench_starts_dark_and_empty() {
        let state = AppState::default();
        assert_eq!(state.color_scheme(), ColorScheme::Dark);
        assert!(state.sources().is_empty() && state.opening().is_empty());
        assert!(state.notices().is_empty());
    }

    #[test]
    fn set_color_scheme_changes_the_scheme_both_ways() {
        let mut state = AppState::default();
        state.apply(Intent::SetColorScheme(ColorScheme::Light));
        assert_eq!(state.color_scheme(), ColorScheme::Light);
        state.apply(Intent::SetColorScheme(ColorScheme::Dark));
        assert_eq!(state.color_scheme(), ColorScheme::Dark);
    }
}
