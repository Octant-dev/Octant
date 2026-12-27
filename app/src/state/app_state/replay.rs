//! # Replay
//!
//! The playhead: replay is follow mode on a time of its own. One playhead time
//! drives the shared window the way the newest sample does live: with
//! [`Follow::Playhead`] the window ends at the playhead and is the follow
//! length long, so later data is not shown and the cards read the value at the
//! playhead. While playing, the playhead advances by the frame's time times
//! the speed, and stops at the end of the recordings' extent. Which state the
//! window is in is one enum, [`Follow`], so replay and live follow cannot
//! disagree: playing a replay takes the window off the newest live data, and
//! Resume puts it back and pauses the replay. The playhead and the speed are
//! not saved in a workspace.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/replay.rs` | State | Arturo de los Rios | 2026-11-28 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Playhead`], [`SPEEDS`] | struct, const | the time, whether it plays, the speed (0.25x to 16x) |
//! | `AppState::playhead`, `has_recording`, `replay_extent`, `replaying` | fn | what the transport bar shows |
//! | `TogglePlay`, `SetSpeed`, `StepPlayhead`, `Scrub`, `EndScrub` | intents | the transport's controls |
//! | `AppState::advance_replay` | fn | moves the playhead by the frame's time; says whether to ask for a frame |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`], [`Follow`], [`TimeWindow`](octant_origin::TimeWindow) |
//! | Used by | [`AppState::apply`] (the intents), `App::logic` (the clock), the transport bar |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::AppState;
use crate::state::{Follow, FOLLOW_LENGTHS};
use octant_origin::{TimeRange, Timestamp};
use std::time::{Duration, Instant};

/// The speeds the transport offers.
pub(crate) const SPEEDS: [f64; 7] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];

/// The longest time one frame may advance the playhead: a stall of the app
/// (a drag of the window, a debugger) does not make the replay jump.
const MAX_TICK: Duration = Duration::from_secs(1);

/// Where a replay is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Playhead {
    /// The time the window ends at.
    pub(crate) time: Timestamp,
    /// Whether it advances with the frames.
    pub(crate) playing: bool,
    /// How many seconds of recording pass in a second.
    pub(crate) speed: f64,
    /// Whether a scrub paused it and it should go on when the scrub ends.
    resume_after_scrub: bool,
}

impl AppState {
    /// Returns the playhead, once a replay has been begun.
    pub(crate) fn playhead(&self) -> Option<&Playhead> {
        self.playhead.as_ref()
    }

    /// Returns whether a recording (a file written by Octant's recorder) is
    /// open: the transport bar shows then.
    pub(crate) fn has_recording(&self) -> bool {
        self.sources.iter().any(|source| source.recorded.is_some())
    }

    /// Returns the time the recordings cover together, or `None`.
    pub(crate) fn replay_extent(&self) -> Option<TimeRange> {
        let spans = self
            .sources
            .iter()
            .filter(|source| source.recorded.is_some())
            .filter_map(super::super::Source::span);
        let start = spans.clone().map(|span| *span.start()).min()?;
        let end = spans.map(|span| *span.end()).max()?;
        Some(start..=end)
    }

    /// Returns whether the window is driven by the playhead.
    pub(crate) fn replaying(&self) -> bool {
        matches!(self.follow, Follow::Playhead(_)) && self.playhead.is_some()
    }

    /// Returns whether the playhead is advancing.
    pub(crate) fn playing(&self) -> bool {
        self.replaying() && self.playhead.is_some_and(|playhead| playhead.playing)
    }

    /// Takes the window off the newest live data and onto the playhead, which
    /// starts at the beginning of the recordings the first time. The window
    /// keeps the length it had (the live follow length, or its span).
    fn begin_replay(&mut self) {
        let Some(extent) = self.replay_extent() else {
            return;
        };
        if self.replaying() {
            return;
        }
        let length = match self.follow {
            Follow::On(length) | Follow::Playhead(length) => length,
            Follow::All | Follow::Off => {
                let span = self.time.as_ref().map_or(Duration::ZERO, |time| {
                    time.visible().end().duration_since(*time.visible().start())
                });
                if span.is_zero() {
                    FOLLOW_LENGTHS[0]
                } else {
                    span
                }
            }
        };
        self.follow = Follow::Playhead(length);
        self.follow_paused = false;
        if self.playhead.is_none() {
            self.playhead = Some(Playhead {
                time: *extent.start(),
                playing: false,
                speed: 1.0,
                resume_after_scrub: false,
            });
        }
        self.apply_replay();
    }

    /// Ends a replay: the window stays where it is, and the playhead stops.
    pub(super) fn leave_replay(&mut self) {
        if let Some(playhead) = &mut self.playhead {
            playhead.playing = false;
            playhead.resume_after_scrub = false;
        }
        self.replay_tick = None;
    }

    /// Makes the shared window end at the playhead, with the follow length,
    /// and the cards (the cursor) read there.
    pub(super) fn apply_replay(&mut self) {
        let Follow::Playhead(length) = self.follow else {
            return;
        };
        let Some(playhead) = self.playhead else {
            return;
        };
        let Some(time) = &mut self.time else {
            return;
        };
        let end = playhead.time;
        let start = end.saturating_sub(length).max(*time.extent().start());
        time.set_visible(start..=end);
        time.set_current(end);
    }

    /// Plays or pauses; a replay that is at its end starts again from the
    /// beginning.
    pub(super) fn toggle_play(&mut self) {
        self.begin_replay();
        let Some(extent) = self.replay_extent() else {
            return;
        };
        let Some(playhead) = &mut self.playhead else {
            return;
        };
        if playhead.playing {
            playhead.playing = false;
        } else {
            if playhead.time >= *extent.end() {
                playhead.time = *extent.start();
            }
            playhead.playing = true;
        }
        self.replay_tick = None;
        self.apply_replay();
    }

    /// Sets the speed to the nearest of [`SPEEDS`].
    pub(super) fn set_speed(&mut self, speed: f64) {
        let nearest = SPEEDS
            .iter()
            .copied()
            .min_by(|a, b| (a - speed).abs().total_cmp(&(b - speed).abs()))
            .unwrap_or(1.0);
        self.begin_replay();
        if let Some(playhead) = &mut self.playhead {
            playhead.speed = nearest;
        }
    }

    /// Moves the playhead to `time` (inside the recordings' extent) and shows
    /// it; play is not changed.
    pub(super) fn set_playhead(&mut self, time: Timestamp) {
        self.begin_replay();
        let Some(extent) = self.replay_extent() else {
            return;
        };
        if let Some(playhead) = &mut self.playhead {
            playhead.time = time.clamp(*extent.start(), *extent.end());
        }
        self.apply_replay();
    }

    /// Steps the playhead by a tenth of the window, `direction` times (a
    /// negative one goes back); play is paused.
    pub(super) fn step_playhead(&mut self, direction: i32) {
        self.begin_replay();
        let Follow::Playhead(length) = self.follow else {
            return;
        };
        let step = length / 10;
        let Some(playhead) = self.playhead else {
            return;
        };
        let magnitude = step * direction.unsigned_abs();
        let target = if direction < 0 {
            playhead.time.saturating_sub(magnitude)
        } else {
            playhead.time.saturating_add(magnitude)
        };
        self.leave_replay_playing();
        self.set_playhead(target);
    }

    /// Pauses play without leaving the replay.
    fn leave_replay_playing(&mut self) {
        if let Some(playhead) = &mut self.playhead {
            playhead.playing = false;
        }
        self.replay_tick = None;
    }

    /// A scrub of the bar: the playhead goes to `time`, and play pauses for
    /// as long as the scrub lasts.
    pub(super) fn scrub(&mut self, time: Timestamp) {
        self.begin_replay();
        if let Some(playhead) = &mut self.playhead {
            if playhead.playing {
                playhead.resume_after_scrub = true;
            }
            playhead.playing = false;
        }
        self.replay_tick = None;
        self.set_playhead(time);
    }

    /// The scrub ended: play goes on if it was playing before it.
    pub(super) fn end_scrub(&mut self) {
        if let Some(playhead) = &mut self.playhead {
            if playhead.resume_after_scrub {
                playhead.playing = true;
            }
            playhead.resume_after_scrub = false;
        }
        self.replay_tick = None;
    }

    /// A pan or zoom of the shared window during a replay: play pauses, and
    /// the window is where the gesture left it, so the playhead is its end
    /// and its span the length.
    pub(super) fn replay_gesture(&mut self) {
        self.leave_replay_playing();
        let Some(time) = &self.time else {
            return;
        };
        let end = *time.visible().end();
        let span = end.duration_since(*time.visible().start());
        if let Some(playhead) = &mut self.playhead {
            playhead.time = end;
        }
        if !span.is_zero() {
            self.follow = Follow::Playhead(span);
        }
    }

    /// Goes back to the newest live data: the window follows it again with
    /// the replay's length, and the replay pauses.
    pub(super) fn resume_from_replay(&mut self) {
        let Follow::Playhead(length) = self.follow else {
            return;
        };
        self.leave_replay();
        self.follow = Follow::On(length);
        self.follow_paused = false;
        self.apply_follow();
    }

    /// Advances the playhead to the frame at `now`, by the time since the last
    /// frame times the speed, and stops it at the end of the extent. Returns
    /// whether it is still playing, which is whether a frame is wanted: an
    /// idle or paused replay asks for none.
    pub(crate) fn advance_replay(&mut self, now: Instant) -> bool {
        if !self.playing() {
            self.replay_tick = None;
            return false;
        }
        let last = self.replay_tick.replace(now);
        let Some(extent) = self.replay_extent() else {
            return false;
        };
        let Some(last) = last else {
            // The first frame of a play: nothing has elapsed yet.
            return true;
        };
        let elapsed = now.saturating_duration_since(last).min(MAX_TICK);
        let Some(playhead) = &mut self.playhead else {
            return false;
        };
        let step = elapsed.mul_f64(playhead.speed);
        let end = *extent.end();
        playhead.time = playhead.time.saturating_add(step).min(end);
        if playhead.time >= end {
            playhead.playing = false;
            self.replay_tick = None;
        }
        self.apply_replay();
        self.playing()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::source::tests::source;

    /// A state with one open recording of 100 s, its window 10 s at its end.
    fn state_with_a_recording() -> AppState {
        let mut state = AppState::default();
        let mut recorded = source("rec", "time,a\n0,1\n100,2\n");
        recorded.recorded = Some(crate::state::RecordingFacts {
            device: None,
            source: "x".to_owned(),
            description: String::new(),
            version: String::new(),
            started: 0,
            connections: 1,
            ended_cleanly: true,
            tail: 0,
            lost: 0,
            out_of_order: 0,
            rejected: 0,
            left_out_channels: 0,
        });
        state.add(recorded);
        state
    }

    fn seconds(state: &AppState) -> f64 {
        let time = state.time().unwrap();
        state
            .playhead()
            .unwrap()
            .time
            .duration_since(*time.extent().start())
            .as_secs_f64()
    }

    #[test]
    fn at_4x_for_2_5_seconds_of_frames_the_playhead_moves_10_seconds_and_stops_at_the_end() {
        let mut state = state_with_a_recording();
        state.apply(crate::state::Intent::SetSpeed(4.0));
        state.apply(crate::state::Intent::TogglePlay);
        assert!(state.playing());
        let begun = Instant::now();
        assert!(state.advance_replay(begun), "the first frame");
        for frame in 1..=150 {
            let wanted = state.advance_replay(begun + Duration::from_micros(frame * 16_667));
            assert!(wanted);
        }
        let moved = seconds(&state);
        assert!((moved - 10.0).abs() < 0.01, "{moved}");
        // The window ends at the playhead, with the follow length.
        let time = state.time().unwrap();
        assert_eq!(*time.visible().end(), state.playhead().unwrap().time);
        assert_eq!(time.current(), state.playhead().unwrap().time);
        // Pause holds it.
        state.apply(crate::state::Intent::TogglePlay);
        let held = seconds(&state);
        assert!(!state.advance_replay(begun + Duration::from_secs(5)));
        assert!((seconds(&state) - held).abs() < 1e-12);
        // Play on to the end: it stops there, and asks for no more frames.
        state.apply(crate::state::Intent::TogglePlay);
        let mut at = begun + Duration::from_secs(10);
        let mut wanted = true;
        for _ in 0..200 {
            at += Duration::from_millis(500);
            wanted = state.advance_replay(at);
            if !wanted {
                break;
            }
        }
        assert!(!wanted && !state.playing());
        assert!((seconds(&state) - 100.0).abs() < 1e-9);
        // Play at the end starts again from the beginning.
        state.apply(crate::state::Intent::TogglePlay);
        assert!(seconds(&state) < 1e-9 && state.playing());
    }

    #[test]
    fn a_scrub_pauses_play_and_the_end_of_it_resumes_what_was_playing() {
        use crate::state::Intent;
        let mut state = state_with_a_recording();
        state.apply(Intent::TogglePlay);
        let origin = *state.time().unwrap().extent().start();
        let at = |s: u64| origin + Duration::from_secs(s);
        state.apply(Intent::Scrub(at(40)));
        assert!(!state.playing(), "paused while dragging");
        state.apply(Intent::Scrub(at(60)));
        assert!((seconds(&state) - 60.0).abs() < 1e-9);
        state.apply(Intent::EndScrub);
        assert!(state.playing(), "released: it plays again");
        // A scrub of a paused replay leaves it paused.
        state.apply(Intent::TogglePlay);
        state.apply(Intent::Scrub(at(10)));
        state.apply(Intent::EndScrub);
        assert!(!state.playing());
        // A step is a tenth of the 10 s window and pauses.
        state.apply(Intent::StepPlayhead(1));
        assert!((seconds(&state) - 11.0).abs() < 1e-9);
        state.apply(Intent::StepPlayhead(-3));
        assert!((seconds(&state) - 8.0).abs() < 1e-9);
        // Beyond the extent it stops at the ends.
        state.apply(Intent::Scrub(at(500)));
        assert!((seconds(&state) - 100.0).abs() < 1e-9);
    }

    #[test]
    fn a_pan_or_zoom_pauses_play_and_keeps_the_window_where_it_was_put() {
        use crate::state::Intent;
        let mut state = state_with_a_recording();
        state.apply(Intent::SetSpeed(2.0));
        state.apply(Intent::TogglePlay);
        let view = state.views().active().id;
        state.apply(Intent::Pan {
            view,
            shift: -5_000_000_000,
        });
        assert!(!state.playing());
        let time = state.time().unwrap();
        assert_eq!(state.playhead().unwrap().time, *time.visible().end());
    }
}
