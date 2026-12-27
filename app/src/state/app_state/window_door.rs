//! # Time and Cursors Door
//!
//! The part of [`AppState`] that changes the time shown: the shared window and
//! a plot's own range (show all, zoom, pan, a chosen range), linking a plot to
//! the shared one, the cursors, and the window that grows with the recordings.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/window_door.rs` | State | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`AppState::apply_window`] | fn | show all, zoom and pan, of the shared window or of a plot's own range |
//! | [`AppState::set_visible_range`] | fn | shows a range in the shared window |
//! | [`AppState::set_plot_time`] | fn | links a plot to the shared window, or gives it its own range |
//! | [`AppState::set_cursor`], [`AppState::clear_cursors`] | fn | places a cursor, takes both away |
//! | [`AppState::update_time`] | fn | the window over every open recording |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`TimeWindow`]; [`PlotTime`]; following (`live_door`) |
//! | Used by | [`AppState::apply`], and the other doors |
//!
//! ## What each change does
//!
//! | Change | Effect |
//! |---|---|
//! | `apply(SetVisibleRange(range))` | the time window shows `range`, clamped to the extent; while a live source is followed it pauses following as a pan does (a range that ends at the newest data does not) |
//! | `apply(ShowAll { view })` | the shared window (or that plot's own) shows its whole extent |
//! | `apply(Zoom { view, factor, around })` | the plot's time window (the shared one when linked) scales its visible span (see `TimeWindow::zoom`) |
//! | `apply(Pan { view, shift })` | the plot's time window (the shared one when linked) moves its visible range (see `TimeWindow::pan`) |
//! | `apply(SetCursor { view, which, at })` | cursor A or B of that plot is placed at `at`, clamped to the extent; nothing before a recording is open |
//! | `apply(ClearCursors { view })` | both cursors of that plot go |
//! | `apply(SetPlotTime { view, linked })` | the plot follows the shared range, or keeps its own, starting from what it shows now |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{misrouted, AppState};
use crate::state::cursors::CursorId;
use crate::state::views::PlotTime;
use crate::state::{Intent, Source, ViewId, ViewKind};
use octant_origin::{TimeRange, TimeWindow, Timestamp};

impl AppState {
    /// Puts the cursor `which` of `view` at `at`, within the recordings.
    pub(super) fn set_cursor(&mut self, view: ViewId, which: CursorId, at: Timestamp) {
        let Some(time) = &self.time else { return };
        let extent = time.extent().clone();
        if let Some(cursors) = self.views.kind_mut(view).and_then(ViewKind::cursors_mut) {
            cursors.set(which, at, &extent);
        }
    }

    /// Takes both cursors of `view` away.
    pub(super) fn clear_cursors(&mut self, view: ViewId) {
        if let Some(cursors) = self.views.kind_mut(view).and_then(ViewKind::cursors_mut) {
            cursors.clear();
        }
    }

    /// Shows `range` in the shared window. The timeline's brush asks for
    /// ranges: a range moves the window as a pan does, and tells following
    /// so. With no recording open nothing changes.
    pub(super) fn set_visible_range(&mut self, range: TimeRange) {
        if let Some(time) = &mut self.time {
            time.set_visible(range);
            self.pan_follows();
        }
    }

    /// Applies a show-all, zoom or pan to a time window, and tells following
    /// when it was the shared window that moved.
    pub(super) fn apply_window(&mut self, intent: &Intent) {
        let (moved, then): (bool, fn(&mut Self)) = match intent {
            Intent::ShowAll { view } => (
                self.change_window(*view, |time| time.set_visible(time.extent().clone())),
                Self::show_all_follows,
            ),
            Intent::Zoom {
                view,
                factor,
                around,
            } => (
                self.change_window(Some(*view), |time| time.zoom(*factor, *around)),
                Self::zoom_follows,
            ),
            Intent::Pan { view, shift } => (
                self.change_window(Some(*view), |time| time.pan(*shift)),
                Self::pan_follows,
            ),
            other => return misrouted(other),
        };
        if moved {
            then(self);
        }
    }

    /// Applies `change` to the time window of the plot `view` (the shared
    /// one when `view` is `None` or the plot is linked), or to the plot's own
    /// range, which then moves alone. Returns whether the shared window was
    /// the one changed (so following has to be told).
    fn change_window(
        &mut self,
        view: Option<ViewId>,
        change: impl FnOnce(&mut TimeWindow),
    ) -> bool {
        let own = view
            .and_then(|view| self.views.get(view))
            .and_then(|view| view.kind.plot_time())
            .filter(|time| !time.is_linked());
        match (own, view) {
            (Some(PlotTime::Own(start, end)), Some(view)) => {
                let Some(shared) = &self.time else {
                    return false;
                };
                let mut window = TimeWindow::new(shared.extent().clone());
                window.set_visible(start..=end);
                change(&mut window);
                let visible = window.visible();
                if let Some(plot) = self.plot_of(view) {
                    plot.time = PlotTime::Own(*visible.start(), *visible.end());
                }
                false
            }
            _ => {
                if let Some(time) = &mut self.time {
                    change(time);
                    true
                } else {
                    false
                }
            }
        }
    }

    /// Makes the plot `view` follow the shared range, or keep its own, which
    /// starts as the range it shows now so nothing jumps.
    pub(super) fn set_plot_time(&mut self, view: ViewId, linked: bool) {
        let shown = self.time.as_ref().map(|time| time.visible().clone());
        let Some(time) = self.views.kind_mut(view).and_then(ViewKind::plot_time_mut) else {
            return;
        };
        if linked {
            *time = PlotTime::Linked;
        } else if let (PlotTime::Linked, Some(shown)) = (*time, shown) {
            *time = PlotTime::Own(*shown.start(), *shown.end());
        }
    }

    /// Widens the time window to every open source. The first source shows
    /// whole; later ones keep the range the user was looking at. Cursors are
    /// clamped to it at once; plots' own ranges only when no recording of an
    /// opened workspace is still to come (see [`Self::settle_workspace`]).
    pub(super) fn update_time(&mut self, first: bool) {
        let spans = self.sources.iter().filter_map(Source::aligned_span);
        let (Some(start), Some(end)) = (
            spans.clone().map(|span| *span.start()).min(),
            spans.map(|span| *span.end()).max(),
        ) else {
            return;
        };
        let visible = self.time.as_ref().map(|time| time.visible().clone());
        let mut time = TimeWindow::new(start..=end);
        if let (false, Some(visible)) = (first, visible) {
            time.set_visible(visible);
        }
        self.views.clamp_cursors(time.extent());
        // A saved own range waits for the last recording of the workspace, so
        // the first one to finish does not cut it to its own span.
        if self.restoring.is_empty() {
            self.views.clamp_own_ranges(time.extent());
        }
        self.time = Some(time);
    }
}

#[cfg(test)]
mod tests;
