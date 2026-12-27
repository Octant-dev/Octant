//! # Time and Cursors Door Tests
//!
//! The shared window over the recordings, its zoom and pan, a plot with its own
//! range, and the cursors.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/window_door/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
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
use crate::state::app_state::testing::{document, open, started};
use crate::state::source::tests::source;
use crate::state::{LoadEvent, LoadId};
use std::path::PathBuf;

#[test]
fn the_time_window_follows_the_sources_and_the_intents() {
    let at = |seconds| Timestamp::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    let mut state = AppState::default();
    assert!(state.time().is_none());
    started(&mut state, 1, "a");
    state.receive(LoadEvent::Finished {
        id: LoadId(1),
        result: Ok(Box::new(source("a", "time_s,x\n0,1\n10,2\n"))),
    });
    assert_eq!(
        *state.time().unwrap().visible(),
        at(0)..=at(10),
        "first shows whole"
    );
    state.apply(Intent::SetVisibleRange(at(2)..=at(4)));
    assert_eq!(*state.time().unwrap().visible(), at(2)..=at(4));

    started(&mut state, 2, "b");
    state.receive(LoadEvent::Finished {
        id: LoadId(2),
        result: Ok(Box::new(source("b", "time_s,y\n5,1\n30,2\n"))),
    });
    assert_eq!(
        *state.time().unwrap().extent(),
        at(0)..=at(30),
        "extent widens"
    );
    assert_eq!(
        *state.time().unwrap().visible(),
        at(2)..=at(4),
        "the view stays"
    );
    state.apply(Intent::ShowAll { view: None });
    assert_eq!(*state.time().unwrap().visible(), at(0)..=at(30));
    state.apply(Intent::SetVisibleRange(at(20)..=at(99)));
    assert_eq!(*state.time().unwrap().visible().end(), at(30), "clamped");
}

#[test]
fn time_intents_without_a_recording_change_nothing() {
    let mut state = AppState::default();
    state.apply(Intent::ShowAll { view: None });
    state.apply(Intent::SetVisibleRange(
        Timestamp::UNIX_EPOCH..=Timestamp::UNIX_EPOCH,
    ));
    assert!(state.time().is_none());
}

#[test]
fn zoom_and_pan_change_the_window_as_the_core_does() {
    let at = |seconds| Timestamp::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    let mut state = AppState::default();
    started(&mut state, 1, "a");
    state.receive(LoadEvent::Finished {
        id: LoadId(1),
        result: Ok(Box::new(source("a", "time_s,x\n0,1\n60,2\n"))),
    });
    state.apply(Intent::Zoom {
        view: ViewId(1),
        factor: 0.5,
        around: at(30),
    });
    assert_eq!(*state.time().unwrap().visible(), at(15)..=at(45));
    state.apply(Intent::Pan {
        view: ViewId(1),
        shift: 10_000_000_000,
    });
    assert_eq!(*state.time().unwrap().visible(), at(25)..=at(55));
    state.apply(Intent::Pan {
        view: ViewId(1),
        shift: i64::MAX,
    });
    assert_eq!(*state.time().unwrap().visible(), at(30)..=at(60), "stops");
}

#[test]
fn zoom_and_pan_without_a_recording_change_nothing() {
    let mut state = AppState::default();
    state.apply(Intent::Zoom {
        view: ViewId(1),
        factor: 0.5,
        around: Timestamp::UNIX_EPOCH,
    });
    state.apply(Intent::Pan {
        view: ViewId(1),
        shift: 1,
    });
    assert!(state.time().is_none());
}

#[test]
fn cursors_need_a_time_window_and_are_cleared_by_intent_or_workspace() {
    use crate::state::CursorId;
    let at = |seconds| Timestamp::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    let mut state = AppState::default();
    state.apply(Intent::SetCursor {
        view: ViewId(1),
        which: CursorId::A,
        at: at(1),
    });
    assert_eq!(
        state.cursors_for(ViewId(1)).get(CursorId::A),
        None,
        "no time window yet"
    );

    open(&mut state, 1, "a", "time_s,x\n0,1\n10,2\n");
    state.apply(Intent::SetCursor {
        view: ViewId(1),
        which: CursorId::A,
        at: at(5),
    });
    state.apply(Intent::SetCursor {
        view: ViewId(1),
        which: CursorId::B,
        at: at(500),
    });
    assert_eq!(state.cursors_for(ViewId(1)).get(CursorId::A), Some(at(5)));
    assert_eq!(
        state.cursors_for(ViewId(1)).get(CursorId::B),
        Some(at(10)),
        "clamped"
    );
    state.apply(Intent::ClearCursors { view: ViewId(1) });
    assert_eq!(state.cursors_for(ViewId(1)).get(CursorId::A), None);
    assert_eq!(state.cursors_for(ViewId(1)).get(CursorId::B), None);

    state.apply(Intent::SetCursor {
        view: ViewId(1),
        which: CursorId::A,
        at: at(5),
    });
    state.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/ws/w.octant"),
        document: Box::new(document()),
    });
    assert_eq!(
        state.cursors_for(ViewId(1)).get(CursorId::A),
        None,
        "a workspace clears"
    );
}

#[test]
fn a_view_reads_its_time_through_the_seam() {
    let mut state = AppState::default();
    assert!(state.time_for(ViewId(1)).is_none());
    open(&mut state, 1, "a", "time_s,x\n0,1\n10,2\n");
    assert_eq!(
        state.time_for(ViewId(1)).map(|time| time.visible().clone()),
        state.time().map(|time| time.visible().clone())
    );
}

#[test]
fn an_unlinked_plot_zooms_alone_and_linking_again_takes_the_shared_range() {
    use crate::state::views::PlotTime;
    let at = |seconds| Timestamp::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    let mut state = AppState::default();
    open(&mut state, 1, "a", "time_s,x\n0,1\n100,2\n");
    state.apply(Intent::add_plot());
    let time_of = |state: &AppState, view| {
        state
            .views()
            .get(view)
            .and_then(|view| view.kind.plot_time())
    };
    let shown = |state: &AppState, view| state.time_for(view).unwrap().visible().clone();
    let all = at(0)..=at(100);
    assert_eq!(shown(&state, ViewId(2)), all);

    // Unlinking copies the shared range, so nothing jumps.
    state.apply(Intent::SetPlotTime {
        view: ViewId(2),
        linked: false,
    });
    assert_eq!(
        time_of(&state, ViewId(2)),
        Some(PlotTime::Own(at(0), at(100)))
    );
    assert_eq!(shown(&state, ViewId(2)), all);

    // Zooming the own plot moves it alone.
    state.apply(Intent::Zoom {
        view: ViewId(2),
        factor: 0.5,
        around: at(50),
    });
    assert_eq!(
        *state.time().unwrap().visible(),
        all,
        "the shared range stayed"
    );
    assert_eq!(shown(&state, ViewId(2)), at(25)..=at(75));
    assert_eq!(shown(&state, ViewId(1)), all, "the linked plot stayed");

    // Zooming the linked plot moves the shared range, not the own one.
    state.apply(Intent::Zoom {
        view: ViewId(1),
        factor: 0.5,
        around: at(50),
    });
    assert_eq!(shown(&state, ViewId(1)), at(25)..=at(75));
    assert_eq!(
        shown(&state, ViewId(2)),
        at(25)..=at(75),
        "own, and unchanged"
    );
    state.apply(Intent::Pan {
        view: ViewId(1),
        shift: 10_000_000_000,
    });
    assert_eq!(
        shown(&state, ViewId(2)),
        at(25)..=at(75),
        "the own plot did not pan"
    );
    // Show all on the own plot resets only it.
    state.apply(Intent::ShowAll {
        view: Some(ViewId(2)),
    });
    assert_eq!(shown(&state, ViewId(2)), all);
    assert_eq!(shown(&state, ViewId(1)), at(35)..=at(85));

    // Linking again drops the own range.
    state.apply(Intent::SetPlotTime {
        view: ViewId(2),
        linked: true,
    });
    assert_eq!(time_of(&state, ViewId(2)), Some(PlotTime::Linked));
    assert_eq!(shown(&state, ViewId(2)), at(35)..=at(85));
}

#[test]
fn cursors_belong_to_the_plot_they_were_placed_in() {
    use crate::state::CursorId;
    let at = |seconds| Timestamp::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    let mut state = AppState::default();
    open(&mut state, 1, "a", "time_s,x\n0,1\n10,2\n");
    state.apply(Intent::add_plot());
    state.apply(Intent::SetCursor {
        view: ViewId(1),
        which: CursorId::A,
        at: at(3),
    });
    assert_eq!(state.cursors_for(ViewId(1)).get(CursorId::A), Some(at(3)));
    assert_eq!(state.cursors_for(ViewId(2)).get(CursorId::A), None);
    state.apply(Intent::ClearCursors { view: ViewId(2) });
    assert!(state.cursors_for(ViewId(1)).get(CursorId::A).is_some());
}
