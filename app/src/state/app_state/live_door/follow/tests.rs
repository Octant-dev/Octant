//! # Live Door: Following Tests
//!
//! The shared window that follows the newest data, and what each gesture does
//! to it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/live_door/follow/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | the tests | `#[test]` fns | named for what they show, each traced by an LLR in `requirements/` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`]; [`crate::state::app_state::testing::live`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::state::app_state::testing::channel_id;
use crate::state::app_state::testing::live::{at, batch, connected, data, samples, secs, visible};
use crate::state::Follow;
use octant_origin::ingest::ChannelSamples;
use octant_origin::Timestamp;

#[test]
fn the_extent_follows_the_newest_sample_and_the_visible_range_stays() {
    // Not following: the user's range is what stays.
    let mut state = connected();
    state.apply(crate::state::Intent::SetFollow(None));
    samples(&mut state, 1, vec![batch(0, 0, 10)]);
    state.apply(crate::state::Intent::SetVisibleRange(at(2)..=at(5)));
    samples(&mut state, 1, vec![batch(0, 10, 90)]);
    let time = state.time().unwrap();
    assert_eq!(*time.extent(), at(0)..=at(99));
    assert_eq!(*time.visible(), at(2)..=at(5));
}

#[test]
fn following_keeps_the_visible_range_on_the_newest_data() {
    let mut state = connected();
    state.apply(crate::state::Intent::SetFollow(Some(
        std::time::Duration::from_secs(10),
    )));
    for step in 0..5 {
        let from = step * secs(4);
        let batch = ChannelSamples {
            channel: 0,
            times: vec![at(from), at(from + secs(4) - 1)],
            values: vec![1.0, 2.0],
        };
        samples(&mut state, 1, vec![batch]);
        let end = from + secs(4) - 1;
        let start = (end - secs(10)).max(0);
        assert_eq!(visible(&state), at(start)..=at(end), "after batch {step}");
    }
    assert_eq!(
        state.follow(),
        Follow::On(std::time::Duration::from_secs(10))
    );
    assert!(!state.follow_paused());
}

fn two_batches(state: &mut AppState, ends: [i64; 2]) {
    for (index, end) in ends.into_iter().enumerate() {
        let from = if index == 0 { 0 } else { ends[0] + 1 };
        let batch = ChannelSamples {
            channel: 0,
            times: vec![at(from), at(end)],
            values: vec![1.0, 2.0],
        };
        samples(state, 1, vec![batch]);
    }
}

fn follow_ten(state: &mut AppState) {
    state.apply(crate::state::Intent::SetFollow(Some(
        std::time::Duration::from_secs(10),
    )));
}

#[test]
fn a_pan_on_a_linked_plot_pauses_following_and_keeps_the_range() {
    use crate::state::{Intent, ViewId};
    let mut state = connected();
    follow_ten(&mut state);
    two_batches(&mut state, [secs(30), secs(40)]);
    assert_eq!(visible(&state), at(secs(30))..=at(secs(40)));
    state.apply(Intent::Pan {
        view: ViewId(1),
        shift: secs(-2),
    });
    assert!(state.follow_paused(), "a pan pauses");
    let made = visible(&state);
    two_batches_after(&mut state, secs(50));
    assert_eq!(visible(&state), made, "the user's range stays");
    assert_eq!(
        state.time().unwrap().extent().end(),
        &at(secs(50)),
        "the extent still grows"
    );
    assert_eq!(
        state.follow(),
        Follow::On(std::time::Duration::from_secs(10)),
        "the length is kept"
    );
}

fn two_batches_after(state: &mut AppState, end: i64) {
    let last = state
        .channel(&channel_id("sim/a"))
        .unwrap()
        .times()
        .last()
        .copied()
        .unwrap();
    let batch = ChannelSamples {
        channel: 0,
        times: vec![Timestamp::from_nanos(last.as_nanos() + 1), at(end)],
        values: vec![1.0, 2.0],
    };
    samples(state, 1, vec![batch]);
}

#[test]
fn a_range_asked_for_by_the_timeline_pauses_following_as_a_pan_does() {
    use crate::state::{Intent, ViewId};
    // The brush's range, by `SetVisibleRange`, and the plot's pan of the same
    // range leave following in the same state with the same window.
    let asked = |intent: &dyn Fn(&AppState) -> Intent| {
        let mut state = connected();
        follow_ten(&mut state);
        two_batches(&mut state, [secs(30), secs(40)]);
        let made = intent(&state);
        state.apply(made);
        (state.follow_paused(), visible(&state))
    };
    let by_range = asked(&|_| Intent::SetVisibleRange(at(secs(28))..=at(secs(38))));
    let by_pan = asked(&|_| Intent::Pan {
        view: ViewId(1),
        shift: secs(-2),
    });
    assert_eq!(by_range, by_pan);
    assert!(by_range.0, "an earlier range pauses");
    // A range that ends at the newest data keeps following.
    let kept = asked(&|_| Intent::SetVisibleRange(at(secs(32))..=at(secs(40))));
    assert!(!kept.0, "a range at the newest data does not pause");
}

#[test]
fn the_same_gestures_on_an_unlinked_plot_do_not_pause() {
    use crate::state::{Intent, ViewId};
    let mut state = connected();
    follow_ten(&mut state);
    two_batches(&mut state, [secs(30), secs(40)]);
    state.apply(Intent::SetPlotTime {
        view: ViewId(1),
        linked: false,
    });
    for intent in [
        Intent::Pan {
            view: ViewId(1),
            shift: secs(-2),
        },
        Intent::Zoom {
            view: ViewId(1),
            factor: 0.5,
            around: at(secs(35)),
        },
        Intent::ShowAll {
            view: Some(ViewId(1)),
        },
    ] {
        state.apply(intent);
        assert!(!state.follow_paused());
    }
    two_batches_after(&mut state, secs(50));
    assert_eq!(
        visible(&state),
        at(secs(40))..=at(secs(50)),
        "the shared window still follows"
    );
}

#[test]
fn resuming_or_choosing_a_length_jumps_back_to_the_newest_data() {
    use crate::state::{Intent, ViewId};
    let mut state = connected();
    follow_ten(&mut state);
    two_batches(&mut state, [secs(30), secs(40)]);
    state.apply(Intent::Pan {
        view: ViewId(1),
        shift: secs(-5),
    });
    two_batches_after(&mut state, secs(60));
    assert!(state.follow_paused());
    state.apply(Intent::ResumeFollow);
    assert!(!state.follow_paused());
    assert_eq!(visible(&state), at(secs(50))..=at(secs(60)));
    // Paused again: choosing another length resumes with it.
    state.apply(Intent::Pan {
        view: ViewId(1),
        shift: secs(-5),
    });
    assert!(state.follow_paused());
    state.apply(Intent::SetFollow(Some(std::time::Duration::from_secs(20))));
    assert!(!state.follow_paused());
    assert_eq!(visible(&state), at(secs(40))..=at(secs(60)));
    // Off: no following, nothing paused, the window stays.
    state.apply(Intent::SetFollow(None));
    assert_eq!(state.follow(), Follow::Off);
    two_batches_after(&mut state, secs(70));
    assert_eq!(visible(&state), at(secs(40))..=at(secs(60)));
}

#[test]
fn a_window_longer_than_the_data_shows_it_all_and_a_zero_length_is_off() {
    use crate::state::Intent;
    let mut state = connected();
    state.apply(Intent::SetFollow(Some(std::time::Duration::from_secs(600))));
    two_batches(&mut state, [secs(30), secs(40)]);
    assert_eq!(visible(&state), at(0)..=at(secs(40)));
    state.apply(Intent::SetFollow(Some(std::time::Duration::ZERO)));
    assert_eq!(state.follow(), Follow::Off);
}

#[test]
fn following_with_no_live_source_changes_nothing_and_a_file_session_is_untouched() {
    use crate::state::Intent;
    let mut state = AppState::default();
    assert_eq!(
        state.follow(),
        Follow::On(std::time::Duration::from_secs(10)),
        "following the newest 10 s is the default"
    );
    state.apply(Intent::SetFollow(Some(std::time::Duration::from_secs(10))));
    state.apply(Intent::ResumeFollow);
    assert!(state.time().is_none() && !state.has_live_source());
    // A file opens: the window shows it whole, as ever.
    let source = crate::state::source::tests::source("run", "time_s,a\n0,1\n5,2\n9,3\n");
    state.receive(crate::state::LoadEvent::Started {
        id: crate::state::LoadId(1),
        name: "run".to_owned(),
        file: "run.csv".to_owned(),
        path: std::path::PathBuf::from("/data/run.csv"),
    });
    state.receive(crate::state::LoadEvent::Finished {
        id: crate::state::LoadId(1),
        result: Ok(Box::new(source)),
    });
    let time = state.time().unwrap();
    assert_eq!(time.visible(), time.extent());
    // A zoom on a file is a file's zoom, and leaves the follow setting alone.
    state.apply(Intent::Zoom {
        view: crate::state::ViewId(1),
        factor: 0.5,
        around: at(secs(5)),
    });
    assert_eq!(
        state.follow(),
        Follow::On(std::time::Duration::from_secs(10)),
        "no live source: following is not touched"
    );
    assert!(!state.follow_paused());
    state.apply(Intent::ShowAll { view: None });
    assert_eq!(
        state.follow(),
        Follow::On(std::time::Duration::from_secs(10))
    );
}

#[test]
fn a_new_live_source_follows_the_newest_ten_seconds_without_an_intent() {
    use crate::state::Intent;
    let mut state = connected();
    for step in 0..3 {
        let from = step * secs(5);
        let batch = ChannelSamples {
            channel: 0,
            times: vec![at(from), at(from + secs(5) - 1)],
            values: vec![1.0, 2.0],
        };
        samples(&mut state, 1, vec![batch]);
    }
    // 15 s of data: the window is the newest 10 s, with no intent sent.
    let end = secs(15) - 1;
    assert_eq!(visible(&state), at(end - secs(10))..=at(end));
    assert!(!state.follow_paused());
    // A pan pauses it, Resume brings it back.
    state.apply(Intent::Pan {
        view: crate::state::ViewId(1),
        shift: -secs(2),
    });
    assert!(state.follow_paused());
    state.apply(Intent::ResumeFollow);
    assert_eq!(visible(&state), at(end - secs(10))..=at(end));
}

#[test]
fn opening_a_workspace_keeps_the_follow_setting_and_off_stays_off() {
    use crate::state::{Intent, LoadEvent};
    use crate::workspace_file::WorkspaceDocument;
    let mut state = connected();
    samples(&mut state, 1, vec![batch(0, 0, 10)]);
    state.apply(Intent::SetFollow(None));
    let document = WorkspaceDocument::capture(&state);
    let text = document.to_json();
    let reopened = WorkspaceDocument::from_json(&text).unwrap();
    state.receive(LoadEvent::WorkspaceOpened {
        path: std::path::PathBuf::from("/w/a.octant"),
        document: Box::new(reopened),
    });
    assert_eq!(state.follow(), Follow::Off, "choosing Off stays Off");
    state.apply(Intent::SetFollow(Some(std::time::Duration::from_secs(60))));
    let document = WorkspaceDocument::capture(&state);
    let reopened = WorkspaceDocument::from_json(&document.to_json()).unwrap();
    state.receive(LoadEvent::WorkspaceOpened {
        path: std::path::PathBuf::from("/w/b.octant"),
        document: Box::new(reopened),
    });
    assert_eq!(
        state.follow(),
        Follow::On(std::time::Duration::from_secs(60))
    );
}

fn ten() -> std::time::Duration {
    std::time::Duration::from_secs(10)
}

fn newest(state: &AppState) -> Timestamp {
    *state.time().unwrap().extent().end()
}

/// A state following the newest 10 s of 30 s of data.
fn thirty() -> AppState {
    let mut state = connected();
    data(&mut state, 30);
    assert_eq!(visible(&state), at(secs(20))..=at(secs(30)));
    state
}

fn zoom(state: &mut AppState, factor: f64, around: i64) {
    state.apply(crate::state::Intent::Zoom {
        view: crate::state::ViewId(1),
        factor,
        around: at(secs(around)),
    });
}

#[test]
fn a_zoom_out_keeps_following_with_the_zoomed_length_and_the_newest_end() {
    let mut state = thirty();
    zoom(&mut state, 2.0, 25);
    assert_eq!(
        state.follow(),
        Follow::On(std::time::Duration::from_secs(20))
    );
    assert!(!state.follow_paused());
    assert_eq!(
        *visible(&state).end(),
        newest(&state),
        "the right edge is the newest data"
    );
    assert_eq!(visible(&state), at(secs(10))..=at(secs(30)));
    // More data arrives: the window moves with it, still 20 s.
    data(&mut state, 40);
    assert_eq!(visible(&state), at(secs(20))..=at(secs(40)));
}

#[test]
fn a_zoom_in_with_the_anchor_in_the_middle_keeps_the_right_edge_at_the_newest_sample() {
    let mut state = thirty();
    zoom(&mut state, 0.5, 25);
    assert_eq!(
        state.follow(),
        Follow::On(std::time::Duration::from_secs(5))
    );
    assert_eq!(visible(&state), at(secs(25))..=at(secs(30)));
    data(&mut state, 33);
    assert_eq!(visible(&state), at(secs(28))..=at(secs(33)));
}

#[test]
fn zooming_out_past_the_extent_follows_all_and_grows_with_the_data() {
    let mut state = thirty();
    zoom(&mut state, 4.0, 25);
    assert_eq!(state.follow(), Follow::All);
    assert!(!state.follow_paused());
    assert_eq!(visible(&state), at(0)..=at(secs(30)));
    data(&mut state, 40);
    assert_eq!(
        visible(&state),
        at(0)..=at(secs(40)),
        "the window is the whole extent"
    );
}

#[test]
fn show_all_follows_all_while_following_and_while_paused() {
    use crate::state::{Intent, ViewId};
    for paused in [false, true] {
        let mut state = thirty();
        if paused {
            state.apply(Intent::Pan {
                view: ViewId(1),
                shift: -secs(5),
            });
            assert!(state.follow_paused());
        }
        state.apply(Intent::ShowAll { view: None });
        assert_eq!(state.follow(), Follow::All, "paused: {paused}");
        assert!(!state.follow_paused());
        assert_eq!(visible(&state), at(0)..=at(secs(30)));
        data(&mut state, 45);
        assert_eq!(
            visible(&state),
            at(0)..=at(secs(45)),
            "it grows with the data"
        );
    }
}

#[test]
fn a_zoom_in_below_100_ms_keeps_a_length_of_100_ms() {
    let mut state = thirty();
    zoom(&mut state, 1e-9, 25);
    let tenth = std::time::Duration::from_millis(100);
    assert_eq!(state.follow(), Follow::On(tenth));
    assert_eq!(
        visible(&state),
        Timestamp::from_nanos(newest(&state).as_nanos() - 100_000_000)..=newest(&state)
    );
}

#[test]
fn a_zoom_while_paused_stays_paused_and_zooms_as_for_a_file() {
    use crate::state::{Intent, ViewId};
    let mut state = thirty();
    state.apply(Intent::Pan {
        view: ViewId(1),
        shift: -secs(5),
    });
    assert!(state.follow_paused());
    let before = visible(&state);
    zoom(&mut state, 0.5, 20);
    assert!(state.follow_paused(), "stays paused");
    assert_eq!(
        state.follow(),
        Follow::On(ten()),
        "the chosen length is kept"
    );
    assert_ne!(visible(&state), before, "the window did zoom");
    data(&mut state, 40);
    assert_ne!(
        *visible(&state).end(),
        newest(&state),
        "and it does not follow"
    );
}

#[test]
fn with_following_off_zoom_show_all_and_pan_are_a_files() {
    use crate::state::{Intent, ViewId};
    let mut state = thirty();
    state.apply(Intent::SetFollow(None));
    zoom(&mut state, 2.0, 25);
    assert_eq!(state.follow(), Follow::Off);
    assert!(!state.follow_paused());
    assert_eq!(
        visible(&state),
        at(secs(10))..=at(secs(30)),
        "the core's zoom"
    );
    state.apply(Intent::Pan {
        view: ViewId(1),
        shift: -secs(4),
    });
    assert_eq!(visible(&state), at(secs(6))..=at(secs(26)));
    state.apply(Intent::ShowAll { view: None });
    assert_eq!(visible(&state), at(0)..=at(secs(30)));
    assert_eq!(state.follow(), Follow::Off);
    assert!(!state.follow_paused());
}

#[test]
fn an_unlinked_plots_zoom_leaves_the_shared_follow_alone() {
    use crate::state::{Intent, ViewId};
    let mut state = thirty();
    state.apply(Intent::SetPlotTime {
        view: ViewId(1),
        linked: false,
    });
    let shared = visible(&state);
    zoom(&mut state, 2.0, 25);
    state.apply(Intent::ShowAll {
        view: Some(ViewId(1)),
    });
    assert_eq!(state.follow(), Follow::On(ten()));
    assert!(!state.follow_paused());
    assert_eq!(visible(&state), shared, "the shared window did not move");
}

#[test]
fn a_pan_back_to_the_newest_data_resumes_following_with_the_same_length() {
    use crate::state::{Intent, ViewId};
    let mut state = thirty();
    data(&mut state, 60);
    assert_eq!(visible(&state), at(secs(50))..=at(secs(60)));
    let pan = |state: &mut AppState, seconds: i64| {
        state.apply(Intent::Pan {
            view: ViewId(1),
            shift: secs(seconds),
        });
    };
    pan(&mut state, -20);
    assert!(state.follow_paused());
    assert_eq!(visible(&state), at(secs(30))..=at(secs(40)));
    pan(&mut state, 5);
    assert!(state.follow_paused(), "still short of the newest data");
    pan(&mut state, 100);
    assert!(!state.follow_paused(), "the end reached the newest sample");
    assert_eq!(
        state.follow(),
        Follow::On(ten()),
        "the length is what it was"
    );
    assert_eq!(visible(&state), at(secs(50))..=at(secs(60)));
    data(&mut state, 65);
    assert_eq!(
        visible(&state),
        at(secs(55))..=at(secs(65)),
        "and it follows again"
    );
    // A pan toward the newest data while following does not pause it.
    pan(&mut state, 3);
    assert!(!state.follow_paused());
}

#[test]
fn following_all_is_chosen_by_an_intent_and_a_pan_of_the_whole_data_does_not_pause() {
    use crate::state::{Intent, ViewId};
    let mut state = thirty();
    state.apply(Intent::FollowAll);
    assert_eq!(state.follow(), Follow::All);
    assert_eq!(visible(&state), at(0)..=at(secs(30)));
    state.apply(Intent::Pan {
        view: ViewId(1),
        shift: -secs(5),
    });
    assert!(
        !state.follow_paused(),
        "there is nothing to pan: the end is the newest"
    );
    // With no live source the choice shows nothing.
    let mut empty = AppState::default();
    empty.apply(Intent::FollowAll);
    assert!(empty.time().is_none());
}
