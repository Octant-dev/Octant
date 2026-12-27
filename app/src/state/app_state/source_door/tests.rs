//! # Source Door Tests
//!
//! Removing sources in the reducer: what is forgotten, what is refused, the
//! memory given back and the name freed.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/source_door/tests.rs` | Tests | Arturo de los Rios | 2026-11-30 |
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
//! | Uses | [`super`] (the source door), [`AppState`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::app_state::testing::{channel_id as channel, live, open};
use crate::state::live::{LiveEvent, LiveId, LiveKind};
use crate::state::source::tests::source;
use crate::state::views::ReadoutsView;
use crate::state::{AppState, Intent, NoticeLevel, Place, Rgb, ViewKind};
use octant_origin::ingest::ChannelSamples;
use octant_origin::Timestamp;

/// Opens the file source `name` with channels `a` and `b`.
fn open_file(state: &mut AppState, n: u64, name: &str) {
    open(state, n, name, "time,a,b\n0,1,2\n1,3,4\n");
}

/// Connects the live source `name` (connection `n`) with channels `a`, `b`
/// and `c` and ten samples each.
fn connect(state: &mut AppState, n: u64, name: &str) {
    live::connect(state, n, name, &["a", "b", "c"], 10);
}

/// The channels every view holds.
fn shown(state: &AppState) -> Vec<String> {
    state
        .views()
        .iter()
        .filter_map(|view| view.kind.channels())
        .flatten()
        .map(|id| id.as_str().to_owned())
        .collect()
}

#[test]
fn removing_a_disconnected_source_forgets_everything_kept_for_its_channels() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "run");
    connect(&mut state, 1, "sim");
    let first = state.views().active().id;
    state.apply(Intent::AddView {
        kind: ViewKind::Readouts(ReadoutsView::default()),
        place: Place::Tab(first),
    });
    let cards = state.views().active().id;
    for path in ["sim/a", "run/a"] {
        state.apply(Intent::SetChannelInView {
            view: cards,
            channel: channel(path),
            shown: true,
        });
    }
    state.apply(Intent::SetChannelColor {
        channel: channel("sim/a"),
        color: Some(Rgb([1, 2, 3])),
    });
    let kept = state.display(&channel("run/b")).copied();
    live::end(&mut state, 1);
    assert!(state.source_removable("sim"));

    state.apply(Intent::RemoveSource("sim".to_owned()));

    assert!(!state.has_source_named("sim") && state.has_source_named("run"));
    assert!(state.live_source_info("sim").is_none());
    assert!(state.channel(&channel("sim/a")).is_none());
    assert!(state.display(&channel("sim/a")).is_none());
    assert!(shown(&state).iter().all(|id| !id.starts_with("sim/")));
    assert!(
        shown(&state).contains(&"run/a".to_owned()),
        "the file's stay"
    );
    assert_eq!(state.display(&channel("run/b")).copied(), kept);
    assert!(
        state.channel(&channel("run/b")).is_some(),
        "the index is rebuilt"
    );
    assert!(state.views().get(cards).is_some(), "the views remain");
    assert_eq!(state.notices().last().unwrap().level, NoticeLevel::Info);
    assert_eq!(state.notices().last().unwrap().text, "Removed sim");
}

#[test]
fn the_remaining_live_source_gets_the_memory_that_was_freed() {
    let mut state = AppState::default();
    connect(&mut state, 1, "one");
    connect(&mut state, 2, "two");
    // Six live channels share the budget: 2^30 / (6 * 21) samples each, less two chunks.
    assert_eq!(state.live_window(), 8_505_376);
    live::end(&mut state, 1);
    assert_eq!(
        state.live_window(),
        8_505_376,
        "a disconnected source still holds its share"
    );
    state.apply(Intent::RemoveSource("one".to_owned()));
    // Three left: 2^30 / (3 * 21) less two chunks.
    assert_eq!(state.live_window(), (1 << 30) / (3 * 21) - 16_384);
    // The connection of the other kept its source, though the sources moved
    // up one place: more samples land in it.
    state.receive_live(LiveEvent::Samples {
        id: LiveId(2),
        batches: vec![ChannelSamples {
            channel: 0,
            times: (10..20).map(Timestamp::from_nanos).collect(),
            values: (10..20).map(f64::from).collect(),
        }],
    });
    assert_eq!(state.channel(&channel("two/a")).unwrap().len(), 20);
    assert_eq!(state.live_source_name(LiveId(2)).as_deref(), Some("two"));
}

#[test]
fn a_removed_name_is_free_and_the_new_source_inherits_nothing() {
    let mut state = AppState::default();
    connect(&mut state, 1, "sim");
    state.apply(Intent::SetChannelColor {
        channel: channel("sim/a"),
        color: Some(Rgb([9, 9, 9])),
    });
    let old_trace = state.display(&channel("sim/a")).unwrap().trace;
    live::end(&mut state, 1);
    state.apply(Intent::RemoveSource("sim".to_owned()));
    assert!(shown(&state).is_empty());

    connect(&mut state, 2, "sim");

    assert!(state.has_source_named("sim"));
    let display = state.display(&channel("sim/a")).unwrap();
    assert_eq!(display.color, None, "no color carried over");
    assert!(display.trace > old_trace, "a new color, not the old one");
    assert!(
        shown(&state).contains(&"sim/a".to_owned()),
        "placed as a new source"
    );
}

#[test]
fn a_connected_source_and_one_being_exported_are_not_removed() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "run");
    connect(&mut state, 1, "sim");
    state.apply(Intent::RemoveSource("sim".to_owned()));
    assert!(state.has_source_named("sim"), "connected: nothing happens");
    assert!(!state.source_removable("sim"));
    state.set_exports(vec![crate::state::ExportStatus {
        source: "run".to_owned(),
        file: "run.csv".to_owned(),
        done: 1,
        total: 2,
    }]);
    assert!(!state.source_removable("run"));
    state.apply(Intent::RemoveSource("run".to_owned()));
    assert!(state.has_source_named("run"), "exporting: nothing happens");
    state.set_exports(Vec::new());
    state.apply(Intent::RemoveSource("run".to_owned()));
    assert!(!state.has_source_named("run"), "a file goes at once");
}

#[test]
fn remove_all_disconnected_leaves_the_connected_source_and_the_file() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "run");
    connect(&mut state, 1, "one");
    connect(&mut state, 2, "two");
    connect(&mut state, 3, "three");
    live::end(&mut state, 1);
    live::end(&mut state, 2);
    assert_eq!(state.disconnected_live_count(), 2);

    state.apply(Intent::RemoveDisconnectedSources);

    let names: Vec<&str> = state.sources().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["run", "three"]);
    assert_eq!(state.notices().last().unwrap().text, "Removed 2 sources");
    assert!(state.channel(&channel("three/a")).is_some());
    // The survivor still takes its samples.
    state.receive_live(LiveEvent::Samples {
        id: LiveId(3),
        batches: vec![ChannelSamples {
            channel: 0,
            times: (10..12).map(Timestamp::from_nanos).collect(),
            values: vec![1.0, 2.0],
        }],
    });
    assert_eq!(state.channel(&channel("three/a")).unwrap().len(), 12);
}

#[test]
fn removing_the_last_source_leaves_no_time_window_and_closes_a_terminal_on_it() {
    let mut state = AppState::default();
    connect(&mut state, 1, "sim");
    state.open_terminal("sim".to_owned(), LiveId(1), LiveKind::Simulator);
    assert!(state.views().terminal().is_some());
    live::end(&mut state, 1);
    state.apply(Intent::RemoveSource("sim".to_owned()));
    assert!(state.time().is_none());
    assert!(state.terminal().is_none() && state.views().terminal().is_none());
}

#[test]
fn removing_a_file_source_leaves_the_saved_workspace_without_it() {
    use crate::workspace_file::WorkspaceDocument;
    let mut state = AppState::default();
    open_file(&mut state, 1, "run");
    open_file(&mut state, 2, "other");
    let before = WorkspaceDocument::capture(&state).to_json();
    assert!(before.contains("run.csv"));
    state.apply(Intent::RemoveSource("run".to_owned()));
    let after = WorkspaceDocument::capture(&state).to_json();
    assert!(!after.contains("run.csv") && after.contains("other.csv"));
}

/// Opens an Octant recording `name` covering `from`..`to` seconds.
fn open_recording(state: &mut AppState, name: &str, from: u32, to: u32) {
    let mut recorded = source(name, &format!("time,a\n{from},1\n{to},2\n"));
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
}

#[test]
fn removing_the_playing_recording_beside_a_csv_ends_the_replay() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "run");
    open_recording(&mut state, "rec", 0, 100);
    state.apply(Intent::TogglePlay);
    assert!(state.playing() && state.playhead().is_some());

    state.apply(Intent::RemoveSource("rec".to_owned()));

    assert!(!state.has_recording());
    assert!(!state.playing() && !state.replaying());
    assert!(state.playhead().is_none(), "no playhead");
    assert!(
        !matches!(state.follow(), crate::state::Follow::Playhead(_)),
        "the follow is the default again: {:?}",
        state.follow()
    );
    assert!(state.time().is_some(), "the csv's time remains");
}

#[test]
fn removing_one_of_two_recordings_leaves_the_replay_over_the_other() {
    let mut state = AppState::default();
    open_recording(&mut state, "one", 0, 100);
    open_recording(&mut state, "two", 0, 40);
    state.apply(Intent::TogglePlay);
    state.apply(Intent::Scrub(Timestamp::from_nanos(
        state.replay_extent().unwrap().end().as_nanos() - 1,
    )));
    state.apply(Intent::EndScrub);
    state.apply(Intent::RemoveSource("one".to_owned()));
    assert!(state.has_recording() && state.replaying());
    let extent = state.replay_extent().unwrap();
    let head = state.playhead().unwrap().time;
    assert!(
        head >= *extent.start() && head <= *extent.end(),
        "the playhead is inside what remains"
    );
}
