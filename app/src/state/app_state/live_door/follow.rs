//! # Live Door: Following
//!
//! The part of the live door about following: the shared window that moves with
//! the newest data, at a length the user chose or whole, and what a pan, a zoom
//! or a show-all of a linked plot does to it. A pan pauses following unless it
//! ends at the newest data (the length is kept); a zoom keeps following with
//! the zoomed span as the length (all when it reaches the whole extent, at
//! least 100 ms); show all follows all.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/live_door/follow.rs` | State | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`AppState::follow`], [`AppState::follow_paused`], [`AppState::follows_live_data`], [`AppState::plot_follows`], [`AppState::has_live_source`] | fn | whether the shared window, or what a plot shows, moves with the newest data |
//! | [`AppState::set_follow`], [`AppState::follow_all`], [`AppState::resume_follow`] | fn | choose the length (or all) and jump to the newest data; go back to it |
//! | [`AppState::pan_follows`], [`AppState::zoom_follows`], [`AppState::show_all_follows`] | fn | what a gesture on the shared window does to following |
//! | [`AppState::apply_follow`] | fn | moves the window to the newest data |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Follow`]; [`TimeWindow`](octant_origin::TimeWindow) |
//! | Used by | [`AppState::apply`], `window_door`, `replay`, the live door; the timeline and the plots (whether they follow) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::live::MIN_FOLLOW_LENGTH;
use crate::state::{AppState, Follow, Source, ViewId};

impl AppState {
    /// Returns whether the shared window follows the newest live data, and
    /// for how long.
    pub(crate) fn follow(&self) -> Follow {
        self.follow
    }

    /// Returns whether following is on but paused because the user moved the
    /// window.
    pub(crate) fn follow_paused(&self) -> bool {
        self.follow_paused
    }

    /// Returns whether a view that follows live data is at the newest data
    /// now: following is on, a live source is open and the user has not
    /// paused it.
    pub(crate) fn follows_live_data(&self) -> bool {
        self.following() && !self.follow_paused
    }

    /// Returns whether what the plot `view` shows of the time moves with the
    /// newest live data: it shows the shared window, and that does.
    pub(crate) fn plot_follows(&self, view: ViewId) -> bool {
        let time = self
            .views()
            .get(view)
            .and_then(|view| view.kind.plot_time());
        self.follows_live_data() && time.is_some_and(|time| time.is_linked())
    }

    /// Returns whether any source is a live connection's.
    pub(crate) fn has_live_source(&self) -> bool {
        self.sources.iter().any(Source::is_live)
    }

    /// Returns whether the shared window is being followed: following is on
    /// and a live source is open. A file-only session never is, so a gesture
    /// on a file leaves the follow setting alone.
    fn following(&self) -> bool {
        matches!(self.follow, Follow::On(_) | Follow::All) && self.has_live_source()
    }

    /// Chooses the follow length (`None`, or zero, stops following), resumes
    /// from a pause and jumps to the newest data.
    pub(in crate::state::app_state) fn set_follow(&mut self, length: Option<std::time::Duration>) {
        self.leave_replay();
        self.follow = match length {
            Some(length) if !length.is_zero() => Follow::On(length),
            _ => Follow::Off,
        };
        self.follow_paused = false;
        self.apply_follow();
    }

    /// Follows all the data: the window is the whole extent, and grows with
    /// it. Un-pauses.
    pub(in crate::state::app_state) fn follow_all(&mut self) {
        self.leave_replay();
        self.follow = Follow::All;
        self.follow_paused = false;
        self.apply_follow();
    }

    /// Un-pauses following and jumps to the newest data.
    pub(in crate::state::app_state) fn resume_follow(&mut self) {
        if matches!(self.follow, Follow::Playhead(_)) {
            self.resume_from_replay();
        } else if matches!(self.follow, Follow::On(_) | Follow::All) {
            self.follow_paused = false;
            self.apply_follow();
        }
    }

    /// Show all on the shared window while following: follow all the data,
    /// whether it was paused or not.
    pub(in crate::state::app_state) fn show_all_follows(&mut self) {
        if matches!(self.follow, Follow::Playhead(_)) {
            // Show all leaves the replay, as it leaves live follow's length.
            self.leave_replay();
            self.follow = Follow::Off;
        } else if self.following() {
            self.follow_all();
        }
    }

    /// A zoom of the shared window while following and not paused: the
    /// zoomed span is the new length (at least [`MIN_FOLLOW_LENGTH`]) and the
    /// right edge goes back to the newest data, the zoom's anchor having
    /// decided only the length. A zoom out to the whole extent follows all
    /// of it. While paused the zoom is just a zoom, as for a file.
    pub(in crate::state::app_state) fn zoom_follows(&mut self) {
        if matches!(self.follow, Follow::Playhead(_)) {
            self.replay_gesture();
            return;
        }
        if !self.following() || self.follow_paused {
            return;
        }
        let Some(time) = &self.time else {
            return;
        };
        let span = time.visible().end().duration_since(*time.visible().start());
        let whole = time.extent().end().duration_since(*time.extent().start());
        self.follow = if span >= whole {
            Follow::All
        } else {
            Follow::On(span.max(MIN_FOLLOW_LENGTH))
        };
        self.apply_follow();
    }

    /// A pan of the shared window while following: it pauses following,
    /// unless the pan ended with the right edge at the newest data, where it
    /// is (or goes back to) following, the length unchanged.
    pub(in crate::state::app_state) fn pan_follows(&mut self) {
        if matches!(self.follow, Follow::Playhead(_)) {
            self.replay_gesture();
            return;
        }
        if !self.following() {
            return;
        }
        let Some(time) = &self.time else {
            return;
        };
        self.follow_paused = time.visible().end() < time.extent().end();
    }

    /// While following and not paused, with a live source open, makes the
    /// shared visible range the newest `length` of the extent, or all of it.
    pub(in crate::state::app_state) fn apply_follow(&mut self) {
        if !self.following() || self.follow_paused {
            return;
        }
        let Some(time) = &mut self.time else {
            return;
        };
        let end = *time.extent().end();
        let start = match self.follow {
            Follow::On(length) => end.saturating_sub(length).max(*time.extent().start()),
            Follow::All | Follow::Off | Follow::Playhead(_) => *time.extent().start(),
        };
        time.set_visible(start..=end);
    }
}

#[cfg(test)]
mod tests;
