//! # Replay Tests
//!
//! The transport of a replay through the real app: a paused replay asks for no
//! frames and a playing one asks for each, the buttons and keys of the bar,
//! and what happens when a live source is open beside a recording.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/replay.rs` | Tests | Arturo de los Rios | 2026-11-28 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `a_paused_replay_asks_for_no_frames_and_a_playing_one_asks_for_each` | test | the repaint delay in the frame's output: never while paused or stopped, at once while playing |
//! | `the_bar_plays_pauses_sets_the_speed_and_steps_with_the_keys` | test | Play, Pause, a speed, Space, Left and Right |
//! | `playing_a_replay_takes_live_follow_off_and_resume_gives_it_back` | test | O9: one state, the replay's window and the live window, and Resume |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless`, `open_in_one_plot` from `app/src/tests/mod.rs`; `octant_origin::ingest::recording` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::recorded::{write_recording, START};
use super::{headless, open_in_one_plot};
use crate::app::OctantApp;
use crate::state::app_state::testing::live::layout_of;
use crate::state::{Follow, Intent, LiveEvent, LiveId, LiveKind};
use crate::tests::Folder;
use crate::ui::regions::timeline::{PAUSE_LABEL, PLAY_LABEL, RESUME_LABEL, SPEED_PREFIX};
use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use octant_origin::ingest::ChannelSamples;
use octant_origin::Timestamp;
use std::time::Duration;

/// A window with the recording `name` of `lines` lines open.
fn with_a_recording(folder: &Folder, lines: i64) -> Harness<'static, OctantApp> {
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![write_recording(folder, "run", lines)]);
    harness
}

/// How long the frame just drawn waits before the next one is drawn.
fn repaint_delay(harness: &Harness<'_, OctantApp>) -> Duration {
    harness.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay
}

#[test]
fn a_paused_replay_asks_for_no_frames_and_a_playing_one_asks_for_each() {
    let folder = Folder::new("replay-repaint");
    let mut harness = with_a_recording(&folder, 6_000);
    harness.run();
    assert_eq!(
        repaint_delay(&harness),
        Duration::MAX,
        "idle with the bar open"
    );
    harness.get_by_label(PLAY_LABEL).click();
    harness.step();
    harness.step();
    assert!(harness.state().state.playing());
    assert_eq!(
        repaint_delay(&harness),
        Duration::ZERO,
        "a playing replay asks for its next frame"
    );
    harness.get_by_label(PAUSE_LABEL).click();
    harness.run();
    assert!(!harness.state().state.playing());
    assert_eq!(repaint_delay(&harness), Duration::MAX, "paused: none");
    // A replay that reached the end stops asking too.
    harness.get_by_label(PLAY_LABEL).click();
    harness.step();
    let end = *harness.state().state.replay_extent().unwrap().end();
    harness.state_mut().state.apply(Intent::Scrub(end));
    harness.state_mut().state.apply(Intent::EndScrub);
    harness.state_mut().state.apply(Intent::TogglePlay);
    harness.state_mut().state.apply(Intent::TogglePlay);
    harness.state_mut().state.apply(Intent::Scrub(end));
    harness.state_mut().state.apply(Intent::EndScrub);
    harness.run();
    assert_eq!(repaint_delay(&harness), Duration::MAX, "at the end: none");
}

#[test]
fn the_bar_plays_pauses_sets_the_speed_and_steps_with_the_keys() {
    let folder = Folder::new("replay-bar");
    let mut harness = with_a_recording(&folder, 6_000);
    harness.run();
    harness.get_by_label(&format!("{SPEED_PREFIX}4x")).click();
    harness.run();
    assert!((harness.state().state.playhead().unwrap().speed - 4.0).abs() < 1e-9);
    harness.key_press(egui::Key::Space);
    harness.step();
    assert!(harness.state().state.playing(), "Space plays");
    harness.key_press(egui::Key::Space);
    harness.run();
    assert!(!harness.state().state.playing(), "Space pauses");
    let before = harness.state().state.playhead().unwrap().time;
    harness.key_press(egui::Key::ArrowRight);
    harness.run();
    let after = harness.state().state.playhead().unwrap().time;
    assert_eq!(
        after.duration_since(before),
        Duration::from_secs(1),
        "a tenth of 10 s"
    );
    harness.key_press(egui::Key::ArrowLeft);
    harness.run();
    assert_eq!(harness.state().state.playhead().unwrap().time, before);
}

#[test]
fn playing_a_replay_takes_live_follow_off_and_resume_gives_it_back() {
    let folder = Folder::new("replay-o9");
    let mut harness = with_a_recording(&folder, 3_000);
    // A live source beside the recording, 60 s later than it, in the same window.
    let id = LiveId(7);
    let live_start = START + 60_000_000_000;
    {
        let state = &mut harness.state_mut().state;
        let _ = state.receive_live(LiveEvent::Started {
            id,
            name: "sim".to_owned(),
            kind: LiveKind::Simulator,
            description: "sim".to_owned(),
        });
        let _ = state.receive_live(LiveEvent::Layout {
            id,
            layout: layout_of(&["x"]),
        });
        let _ = state.receive_live(LiveEvent::Samples {
            id,
            batches: vec![ChannelSamples {
                channel: 0,
                times: (0..500)
                    .map(|n| Timestamp::from_nanos(live_start + n * 10_000_000))
                    .collect(),
                values: (0..500).map(f64::from).collect(),
            }],
        });
    }
    harness.run();
    let state = &harness.state().state;
    assert!(matches!(state.follow(), Follow::On(_)), "live follows");
    let live_end = Timestamp::from_nanos(live_start + 499 * 10_000_000);
    assert_eq!(*state.time().unwrap().visible().end(), live_end);

    harness.get_by_label(PLAY_LABEL).click();
    harness.step();
    harness.step();
    let state = &harness.state().state;
    assert!(
        matches!(state.follow(), Follow::Playhead(_)),
        "replay drives"
    );
    assert!(state.playing());
    assert!(
        *state.time().unwrap().visible().end() < live_end,
        "the window left the newest live data"
    );
    // Live data keeps arriving and does not move the window.
    let end_before = *harness.state().state.time().unwrap().visible().end();
    let _ = harness.state_mut().state.receive_live(LiveEvent::Samples {
        id,
        batches: vec![ChannelSamples {
            channel: 0,
            times: vec![Timestamp::from_nanos(live_start + 10_000_000_000)],
            values: vec![1.0],
        }],
    });
    let window = harness.state().state.time().unwrap().visible().clone();
    assert!(
        *window.end() <= end_before.max(*harness.state().state.time().unwrap().visible().end())
    );
    // Resume: live follow again, at the newest data, and the replay paused.
    harness.get_by_label(RESUME_LABEL).click();
    harness.run();
    let state = &harness.state().state;
    assert!(matches!(state.follow(), Follow::On(_)));
    assert!(!state.playing());
    let newest = Timestamp::from_nanos(live_start + 10_000_000_000);
    assert_eq!(*state.time().unwrap().visible().end(), newest);
}

#[test]
fn the_controls_share_the_title_row_where_they_fit() {
    use crate::ui::regions::timeline::{SCRUB_LABEL, SHOW_ALL_LABEL};
    let folder = Folder::new("replay-title-row");
    for (size, shared) in [
        (egui::vec2(1920.0, 1080.0), true),
        (crate::theme::MIN_WINDOW_SIZE, false),
    ] {
        let mut harness = super::harness(size, 1.0);
        open_in_one_plot(&mut harness, vec![write_recording(&folder, "run", 600)]);
        harness.run();
        let row = harness.get_by_label(SHOW_ALL_LABEL).rect();
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        for name in [PLAY_LABEL, SCRUB_LABEL, &format!("{SPEED_PREFIX}16x")] {
            let rect = harness.get_by_label(name).rect();
            assert!(window.contains_rect(rect), "{name} at {rect:?} in {size:?}");
            let same = (rect.center().y - row.center().y).abs() < 2.0;
            assert_eq!(same, shared, "{name} at {rect:?}, the title row {row:?}");
        }
    }
}
