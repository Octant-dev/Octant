//! # Workspace Door Tests
//!
//! What an opened workspace replaces and restores, and when its saved time
//! range is applied.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/workspace_door/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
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
//! | Uses | [`super`]; [`super::super::testing`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::state::app_state::testing::{channel_id, document, members, open, started};
use crate::state::source::tests::source;
use crate::state::views::PlotTime;
use crate::state::{Intent, LoadError, LoadEvent, Rgb, ViewId};
use octant_origin::Timestamp;

#[test]
fn a_workspace_that_is_being_read_is_pending_until_it_is_applied_or_refused() {
    let mut state = AppState::default();
    let pending = crate::state::PendingWorkspace {
        file: "day.octant".to_owned(),
        waiting: vec!["run.csv".to_owned()],
    };
    state.receive(LoadEvent::WorkspacePending(Some(pending.clone())));
    assert_eq!(state.pending_workspace(), Some(&pending));
    assert!(
        state.sources().is_empty() && state.opening().is_empty(),
        "it changes nothing else"
    );
    state.receive(LoadEvent::WorkspacePending(None));
    assert_eq!(state.pending_workspace(), None);
    state.receive(LoadEvent::WorkspacePending(Some(pending)));
    let document = WorkspaceDocument::from_json(
        r#"{ "format_version": 1, "sources": [], "channels": [], "views": [], "active_view": 1 }"#,
    )
    .unwrap();
    state.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/data/day.octant"),
        document: Box::new(document),
    });
    assert_eq!(state.pending_workspace(), None, "applying it ends the wait");
}

#[test]
fn opening_a_workspace_resets_the_state_and_waits_for_its_recordings() {
    let at = |seconds| Timestamp::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    let mut state = AppState::default();
    open(&mut state, 1, "old", "time_s,z\n0,1\n10,2\n");
    state.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/ws/w.octant"),
        document: Box::new(document()),
    });
    assert!(state.sources().is_empty(), "the old sources went");
    assert!(state.time().is_none());
    assert_eq!(state.workspace(), Some(Path::new("/ws/w.octant")));
    assert_eq!(state.views().active().id, ViewId(3));
    assert_eq!(members(&state, ViewId(3)).len(), 2, "channels kept by id");
    assert_eq!(
        state.display(&channel_id("a/x")).map(|d| d.trace),
        Some(5),
        "saved colors"
    );
    assert!(
        state.notices()[0]
            .text
            .starts_with("1 view of a kind this Octant does not know was skipped"),
        "{:?}",
        state.notices()
    );

    // The recording loads under its saved name; the range waits for it.
    started(&mut state, 2, "a");
    state.receive(LoadEvent::Finished {
        id: LoadId(2),
        result: Ok(Box::new(source("a", "time_s,x\n0,1\n10,2\n"))),
    });
    assert_eq!(*state.time().unwrap().visible(), at(2)..=at(4));
    assert_eq!(
        state.display(&channel_id("a/x")).map(|d| d.trace),
        Some(5),
        "a loaded channel keeps its saved color"
    );
    assert_eq!(members(&state, ViewId(3)).len(), 2, "no duplicate joined");
    assert!(state.unresolved_sources().is_empty());
}

#[test]
fn opening_a_workspace_clears_the_playhead_and_the_follow_of_a_replay() {
    let mut state = AppState::default();
    started(&mut state, 1, "old");
    let mut recorded = source(
        "old",
        "time_s,z
0,1
10,2
",
    );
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
    state.receive(LoadEvent::Finished {
        id: LoadId(1),
        result: Ok(Box::new(recorded)),
    });
    state.apply(Intent::TogglePlay);
    assert!(state.playhead().is_some() && state.replaying());
    state.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/ws/w.octant"),
        document: Box::new(document()),
    });
    assert!(state.playhead().is_none(), "no playhead is left");
    assert!(!state.replaying(), "the window does not follow one");
    assert!(!matches!(state.follow(), Follow::Playhead(_)));
}

#[test]
fn an_opened_workspace_brings_its_layout() {
    let mut state = AppState::default();
    let mut document = document();
    document.layout_reset = true;
    state.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/ws/w.octant"),
        document: Box::new(document),
    });
    assert_eq!(state.layout().check(state.views()), Ok(()));
    assert!(
        state
            .notices()
            .iter()
            .any(|notice| notice.text.contains("arranged again")),
        "{:?}",
        state.notices()
    );
}

#[test]
fn a_restored_workspace_keeps_each_channels_width_and_color() {
    use crate::state::LineWidth;
    let document = WorkspaceDocument::from_json(
        r##"{ "format_version": 1,
             "sources": [{ "name": "a", "path": "/data/a.csv" }],
             "channels": [{ "id": "a/x", "trace": 2, "width": "thick", "color": "#9fc89a" },
                          { "id": "a/y", "trace": 3 }],
             "views": [{ "id": 1, "title": "Plot 1", "kind": "plot", "channels": ["a/x", "a/y"] }],
             "active_view": 1 }"##,
    )
    .unwrap();
    let mut state = AppState::default();
    state.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/ws/w.octant"),
        document: Box::new(document),
    });
    let x = *state.display(&channel_id("a/x")).unwrap();
    assert_eq!(x.trace, 2);
    assert_eq!(x.width, LineWidth::Thick, "the saved width comes back");
    assert_eq!(x.color, Some(Rgb([0x9f, 0xc8, 0x9a])));
    let y = *state.display(&channel_id("a/y")).unwrap();
    assert_eq!((y.width, y.color), (LineWidth::Normal, None));
}

#[test]
fn a_saved_trace_at_the_limit_does_not_overflow() {
    let mut huge = document();
    huge.channels[0].trace = usize::MAX;
    let mut state = AppState::default();
    state.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/ws/w.octant"),
        document: Box::new(huge),
    });
    started(&mut state, 2, "a");
    state.receive(LoadEvent::Finished {
        id: LoadId(2),
        result: Ok(Box::new(source("b", "time_s,z\n0,1\n10,2\n"))),
    });
    assert_eq!(state.sources().len(), 1, "it opened without panicking");
}

/// A workspace of recordings `a` and `b` with a plot saved with its own
/// time range from `start` to `end` seconds.
fn own_range_document(start: u64, end: u64) -> WorkspaceDocument {
    let nanos = |seconds: u64| seconds * 1_000_000_000;
    WorkspaceDocument::from_json(&format!(
        r#"{{ "format_version": 1,
             "sources": [{{ "name": "a", "path": "/data/a.csv" }},
                         {{ "name": "b", "path": "/data/b.csv" }}],
             "channels": [{{ "id": "a/x", "trace": 0 }}, {{ "id": "b/y", "trace": 1 }}],
             "views": [{{ "id": 1, "title": "Plot 1", "kind": "plot",
                          "channels": ["a/x", "b/y"],
                          "time": {{ "own": [{}, {}] }} }}],
             "active_view": 1 }}"#,
        nanos(start),
        nanos(end)
    ))
    .unwrap()
}

/// Restores `own_range_document`, finishing the recordings in `order`
/// (a is 0 to 10 s, b is 0 to 100 s); returns the state.
fn restore_own(start: u64, end: u64, order: [&str; 2]) -> AppState {
    let mut state = AppState::default();
    state.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/ws/w.octant"),
        document: Box::new(own_range_document(start, end)),
    });
    for (id, name) in (2..).zip(order) {
        started(&mut state, id, name);
    }
    for (id, name) in (2..).zip(order) {
        let text = match name {
            "a" => "time_s,x\n0,1\n10,2\n",
            _ => "time_s,y\n0,1\n100,2\n",
        };
        state.receive(LoadEvent::Finished {
            id: LoadId(id),
            result: Ok(Box::new(source(name, text))),
        });
    }
    state
}

fn own_of(state: &AppState) -> Option<PlotTime> {
    state.views().get(ViewId(1)).unwrap().kind.plot_time()
}

#[test]
fn a_restored_own_range_survives_recordings_loading_in_either_order() {
    let at = |seconds| Timestamp::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    for order in [["a", "b"], ["b", "a"]] {
        let state = restore_own(50, 80, order);
        assert_eq!(
            own_of(&state),
            Some(PlotTime::Own(at(50), at(80))),
            "{order:?}"
        );
        // Saved straight after the restore, the range is written back as it was.
        let saved = WorkspaceDocument::capture(&state);
        assert_eq!(
            saved.views[0].kind.plot_time(),
            Some(PlotTime::Own(at(50), at(80)))
        );
    }
}

#[test]
fn an_own_range_beyond_the_data_is_clamped_once_when_the_restore_settles() {
    let at = |seconds| Timestamp::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    let mut state = AppState::default();
    state.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/ws/w.octant"),
        document: Box::new(own_range_document(50, 500)),
    });
    started(&mut state, 2, "a");
    started(&mut state, 3, "b");
    state.receive(LoadEvent::Finished {
        id: LoadId(2),
        result: Ok(Box::new(source("a", "time_s,x\n0,1\n10,2\n"))),
    });
    assert_eq!(
        own_of(&state),
        Some(PlotTime::Own(at(50), at(500))),
        "not before the last recording has loaded"
    );
    state.receive(LoadEvent::Finished {
        id: LoadId(3),
        result: Ok(Box::new(source("b", "time_s,y\n0,1\n100,2\n"))),
    });
    assert_eq!(own_of(&state), Some(PlotTime::Own(at(50), at(100))));
}

#[test]
fn when_every_recording_fails_the_own_range_stays_as_saved() {
    let at = |seconds| Timestamp::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    let mut state = AppState::default();
    state.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/ws/w.octant"),
        document: Box::new(own_range_document(50, 80)),
    });
    for file in ["a.csv", "b.csv"] {
        state.receive(LoadEvent::Refused {
            file: file.to_owned(),
            reason: LoadError::Unreadable("gone".to_owned()),
        });
    }
    assert_eq!(own_of(&state), Some(PlotTime::Own(at(50), at(80))));
}

#[test]
fn a_file_dropped_while_restoring_does_not_settle_the_workspace() {
    let at = |seconds| Timestamp::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    let mut state = AppState::default();
    state.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/ws/w.octant"),
        document: Box::new(document()),
    });
    // Another file, not the workspace's, starts first, so it is added
    // first.
    started(&mut state, 3, "z");
    started(&mut state, 2, "a");
    state.receive(LoadEvent::Finished {
        id: LoadId(3),
        result: Ok(Box::new(source("z", "time_s,q\n0,1\n10,2\n"))),
    });
    assert_ne!(
        *state.time().unwrap().visible(),
        at(2)..=at(4),
        "the workspace's own recording is still to come"
    );
    state.receive(LoadEvent::Finished {
        id: LoadId(2),
        result: Ok(Box::new(source("a", "time_s,x\n0,1\n10,2\n"))),
    });
    assert_eq!(
        *state.time().unwrap().visible(),
        at(2)..=at(4),
        "its own recording settled it"
    );
}

#[test]
fn a_workspace_whose_recording_fails_keeps_it_unresolved_and_still_settles() {
    let mut state = AppState::default();
    state.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/ws/w.octant"),
        document: Box::new(document()),
    });
    state.receive(LoadEvent::Refused {
        file: "a.csv".to_owned(),
        reason: LoadError::Unreadable("gone".to_owned()),
    });
    assert_eq!(state.unresolved_sources().len(), 1);
    assert_eq!(
        members(&state, ViewId(3)).len(),
        2,
        "the plot keeps its channels"
    );
    assert!(state.channel(&channel_id("a/x")).is_none());
}

#[test]
fn saving_and_failing_to_save_are_remembered_and_said() {
    let mut state = AppState::default();
    state.receive(LoadEvent::WorkspaceSaved {
        path: PathBuf::from("/ws/w.octant"),
    });
    assert_eq!(state.workspace(), Some(Path::new("/ws/w.octant")));
    state.receive(LoadEvent::WorkspaceNotSaved {
        file: "w.octant".to_owned(),
        reason: "access is denied".to_owned(),
    });
    assert_eq!(
        state.notices()[0].text,
        "w.octant was not saved: access is denied."
    );
}
