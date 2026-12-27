//! # Views Door Tests
//!
//! Views added, moved and removed with the layout in step, and the channels
//! that join and leave them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/views_door/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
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
use crate::state::app_state::testing::{channel_id, members, open};
use crate::state::LoadEvent;
use crate::workspace_file::WorkspaceDocument;
use octant_origin::Timestamp;
use std::path::PathBuf;

#[test]
fn views_are_added_activated_and_removed() {
    let mut state = AppState::default();
    state.apply(Intent::add_plot());
    let second = state.views().active().id;
    assert_eq!(state.views().iter().count(), 2);
    assert_eq!(state.views().get(second).unwrap().title, "Plot 2");

    state.apply(Intent::SetActiveView(ViewId(1)));
    assert_eq!(state.views().active().id, ViewId(1));
    state.apply(Intent::SetActiveView(ViewId(99)));
    assert_eq!(state.views().active().id, ViewId(1), "unknown: no change");

    state.apply(Intent::RemoveView(ViewId(1)));
    assert_eq!(state.views().iter().count(), 1);
    assert_eq!(state.views().active().id, second, "the active view went");
    state.apply(Intent::RemoveView(second));
    assert_eq!(state.views().iter().count(), 1, "the last view stays");
    state.apply(Intent::RemoveView(ViewId(99)));
    assert_eq!(state.views().iter().count(), 1);
}

#[test]
fn adding_a_view_at_the_most_views_changes_nothing() {
    let mut state = AppState::default();
    for _ in 1..crate::state::views::MAX_VIEWS {
        state.apply(Intent::add_plot());
    }
    assert_eq!(state.views().iter().count(), crate::state::views::MAX_VIEWS);
    assert_eq!(state.layout().check(state.views()), Ok(()));
    let (views, layout) = (state.views().clone(), state.layout().clone());
    state.apply(Intent::add_plot());
    assert_eq!(state.views(), &views);
    assert_eq!(state.layout(), &layout);
}

#[test]
fn a_view_added_after_a_restore_at_the_largest_id_gets_a_new_one() {
    let text = r#"{ "format_version": 1, "sources": [], "channels": [],
        "views": [{ "id": 1000000, "title": "Plot", "kind": "plot", "channels": [] }],
        "active_view": 1000000 }"#;
    let mut state = AppState::default();
    state.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/ws/w.octant"),
        document: Box::new(WorkspaceDocument::from_json(text).unwrap()),
    });
    state.apply(Intent::add_plot());
    let ids: Vec<u64> = state.views().iter().map(|view| view.id.0).collect();
    assert_eq!(ids, [1_000_000, 1_000_001]);
    assert_eq!(state.layout().check(state.views()), Ok(()));
}

#[test]
fn views_are_placed_in_the_layout_and_stay_in_step_with_it() {
    use crate::state::layout::Node;
    use crate::state::{Place, SplitAxis};
    let plot = || ViewKind::Plot(crate::state::views::PlotView::default());
    let mut state = AppState::default();
    // A split along the stack's axis, and one that is a tab.
    state.apply(Intent::AddView {
        kind: plot(),
        place: Place::Split(ViewId(1), SplitAxis::Column),
    });
    state.apply(Intent::AddView {
        kind: plot(),
        place: Place::Tab(ViewId(1)),
    });
    // An unknown target falls back to the active view (3).
    state.apply(Intent::AddView {
        kind: plot(),
        place: Place::Split(ViewId(99), SplitAxis::Row),
    });
    assert_eq!(state.layout().check(state.views()), Ok(()));
    assert_eq!(state.views().active().id, ViewId(4));
    assert!(state.layout().contains(ViewId(4)));

    // Removing the active view moves the active one, and its tab shows.
    state.apply(Intent::RemoveView(ViewId(4)));
    assert_eq!(state.layout().check(state.views()), Ok(()));
    assert!(!state.layout().contains(ViewId(4)));
    state.apply(Intent::SetActiveView(ViewId(1)));
    let Node::Split { children, .. } = state.layout().page() else {
        panic!("a stack");
    };
    let shown = |node: &Node| match node {
        Node::Tabs { active, .. } => Some(*active),
        Node::Split { .. } => None,
    };
    assert_eq!(shown(&children[0]), Some(ViewId(1)), "selected its tab");

    // Resizing goes through the layout; the last view cannot be removed.
    state.apply(Intent::ResizeSplit {
        path: Vec::new(),
        fractions: vec![0.9, 0.1],
    });
    assert_eq!(state.layout().check(state.views()), Ok(()));
    for id in [2, 3, 1] {
        state.apply(Intent::RemoveView(ViewId(id)));
        assert_eq!(state.layout().check(state.views()), Ok(()));
    }
    assert_eq!(state.views().iter().count(), 1);
}

#[test]
fn moving_a_view_into_another_panel_makes_it_active_and_a_refused_move_changes_nothing() {
    use crate::state::layout::Dock;
    let mut state = AppState::default();
    state.apply(Intent::add_plot());
    state.apply(Intent::SetActiveView(ViewId(1)));
    let separate = state.layout().clone();
    // Into the tabs of the other panel: one panel, the moved view active.
    state.apply(Intent::MoveView {
        view: ViewId(2),
        target: ViewId(1),
        dock: Dock::Center,
    });
    assert_ne!(state.layout(), &separate);
    assert_eq!(state.layout().order(), [ViewId(1), ViewId(2)]);
    assert_eq!(state.views().active().id, ViewId(2));
    assert_eq!(state.layout().check(state.views()), Ok(()));
    // Out again to the edge, then a move onto its own single-view panel.
    state.apply(Intent::MoveView {
        view: ViewId(2),
        target: ViewId(1),
        dock: Dock::Right,
    });
    state.apply(Intent::SetActiveView(ViewId(1)));
    let (layout, active) = (state.layout().clone(), state.views().active().id);
    state.apply(Intent::MoveView {
        view: ViewId(2),
        target: ViewId(2),
        dock: Dock::Center,
    });
    assert_eq!(state.layout(), &layout, "refused: the layout is unchanged");
    assert_eq!(
        state.views().active().id,
        active,
        "and so is the active view"
    );
}

#[test]
fn channels_join_and_leave_a_view_and_unknown_ones_change_nothing() {
    let mut state = AppState::default();
    open(&mut state, 1, "a", "time_s,x,y\n0,1,2\n1,2,3\n");
    state.apply(Intent::add_plot());
    let second = state.views().active().id;
    let set = |state: &mut AppState, view, path: &str, shown| {
        state.apply(Intent::SetChannelInView {
            view,
            channel: channel_id(path),
            shown,
        });
    };

    set(&mut state, second, "a/x", true);
    set(&mut state, second, "a/x", true);
    assert_eq!(members(&state, second), [channel_id("a/x")], "held once");
    set(&mut state, second, "a/missing", true);
    set(&mut state, ViewId(99), "a/y", true);
    assert_eq!(members(&state, second), [channel_id("a/x")]);
    assert_eq!(
        members(&state, ViewId(1)).len(),
        2,
        "the first is untouched"
    );

    set(&mut state, second, "a/x", false);
    assert!(members(&state, second).is_empty());
    set(&mut state, ViewId(1), "a/gone", false);
    assert_eq!(members(&state, ViewId(1)).len(), 2);
}

#[test]
fn a_channel_beyond_the_views_cap_is_not_added() {
    use crate::workspace_file::MAX_VIEW_CHANNELS;
    let header: Vec<String> = (0..MAX_VIEW_CHANNELS + 2)
        .map(|n| format!("c{n} [bar]"))
        .collect();
    let row: Vec<String> = (0..MAX_VIEW_CHANNELS + 2)
        .map(|n| (n % 5).to_string())
        .collect();
    let text = format!(
        "time_s,{}\n0,{}\n1,{}\n",
        header.join(","),
        row.join(","),
        row.join(",")
    );
    let mut state = AppState::default();
    open(&mut state, 1, "w", &text);
    state.gather_in_first_plot();
    assert_eq!(members(&state, ViewId(1)).len(), MAX_VIEW_CHANNELS + 2);
    let set = |state: &mut AppState, n: usize, shown| {
        state.apply(Intent::SetChannelInView {
            view: ViewId(1),
            channel: channel_id(&format!("w/c{n}")),
            shown,
        });
    };
    for n in 0..3 {
        set(&mut state, n, false);
    }
    assert_eq!(members(&state, ViewId(1)).len(), MAX_VIEW_CHANNELS - 1);
    set(&mut state, 0, true);
    assert_eq!(
        members(&state, ViewId(1)).len(),
        MAX_VIEW_CHANNELS,
        "up to the cap"
    );
    set(&mut state, 1, true);
    assert_eq!(
        members(&state, ViewId(1)).len(),
        MAX_VIEW_CHANNELS,
        "no further"
    );
}

#[test]
fn a_channel_moves_to_a_place_clamped_and_its_order_is_saved() {
    let mut state = AppState::default();
    open(&mut state, 1, "a", "time_s,x,y,z\n0,1,2,3\n1,2,3,4\n");
    let order = |state: &AppState| -> Vec<String> {
        let plot = state.views().get(ViewId(1)).unwrap().kind.plot().unwrap();
        plot.channels
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect()
    };
    let to = |state: &mut AppState, channel: &str, to: usize| {
        state.apply(Intent::MoveChannelInView {
            view: ViewId(1),
            channel: channel_id(channel),
            to,
        });
    };
    assert_eq!(order(&state), ["a/x", "a/y", "a/z"]);
    to(&mut state, "a/z", 0);
    assert_eq!(order(&state), ["a/z", "a/x", "a/y"], "to first");
    to(&mut state, "a/z", 2);
    assert_eq!(order(&state), ["a/x", "a/y", "a/z"], "to last");
    to(&mut state, "a/x", 99);
    assert_eq!(
        order(&state),
        ["a/y", "a/z", "a/x"],
        "beyond the end: clamped"
    );
    to(&mut state, "a/ghost", 0);
    assert_eq!(
        order(&state),
        ["a/y", "a/z", "a/x"],
        "an unknown channel: nothing"
    );
    state.apply(Intent::MoveChannelInView {
        view: ViewId(99),
        channel: channel_id("a/x"),
        to: 0,
    });
    assert_eq!(
        order(&state),
        ["a/y", "a/z", "a/x"],
        "an unknown view: nothing"
    );

    // The order is what the workspace file saves.
    let saved = WorkspaceDocument::capture(&state).to_json();
    let reread = WorkspaceDocument::from_json(&saved).unwrap();
    let plot = reread.views[0].kind.plot().unwrap();
    let reread: Vec<&str> = plot.channels.iter().map(ChannelId::as_str).collect();
    assert_eq!(reread, ["a/y", "a/z", "a/x"]);
}

/// A state with recording `a` (channels `a/x` and `a/y`) open and an
/// empty readouts view, `Readouts 2`, added as a tab of the plot.
fn with_readouts() -> (AppState, ViewId) {
    use crate::state::views::ReadoutsView;
    let mut state = AppState::default();
    open(
        &mut state,
        1,
        "a",
        "time_s,x,y
0,1,2
1,2,3
",
    );
    state.apply(Intent::AddView {
        kind: ViewKind::Readouts(ReadoutsView::default()),
        place: crate::state::Place::Tab(ViewId(1)),
    });
    let cards = state.views().active().id;
    assert_eq!(state.views().get(cards).unwrap().title, "Readouts 2");
    (state, cards)
}

#[test]
fn a_readouts_view_takes_and_drops_channels_once_and_only_loaded_ones() {
    let (mut state, cards) = with_readouts();
    let id = channel_id;
    let held = |state: &AppState| {
        state
            .views()
            .get(cards)
            .unwrap()
            .kind
            .channels()
            .unwrap()
            .to_vec()
    };
    for (path, shown) in [
        ("a/x", true),
        ("a/y", true),
        ("a/x", true),
        ("a/never", true),
    ] {
        state.apply(Intent::SetChannelInView {
            view: cards,
            channel: id(path),
            shown,
        });
    }
    assert_eq!(held(&state), [id("a/x"), id("a/y")]);
    state.apply(Intent::SetChannelInView {
        view: cards,
        channel: id("a/x"),
        shown: false,
    });
    assert_eq!(held(&state), [id("a/y")]);
}

#[test]
fn plot_only_intents_leave_a_readouts_view_unchanged() {
    use crate::state::views::{HoverInfo, LegendOptions, RowStyle, Stacking, ValueRange};
    use crate::state::{CursorId, Rgb};
    let (mut state, cards) = with_readouts();
    let x = channel_id("a/x");
    state.apply(Intent::SetChannelInView {
        view: cards,
        channel: x.clone(),
        shown: true,
    });
    let before = state.views().clone();
    let range = ValueRange::new(0.0, 1.0);
    let intents = [
        Intent::SetStacking {
            view: cards,
            stacking: Stacking::Lanes,
        },
        Intent::SetPlotRange { view: cards, range },
        Intent::SetShowSamples {
            view: cards,
            shown: true,
        },
        Intent::SetChannelHidden {
            view: cards,
            channel: x.clone(),
            hidden: true,
        },
        Intent::SetRows {
            view: cards,
            rows: RowStyle::Steps,
        },
        Intent::SetHighlight {
            view: cards,
            channel: x.clone(),
            states: vec!["IDLE".to_owned()],
            only: true,
        },
        Intent::SetStateColor {
            view: cards,
            channel: x.clone(),
            state: "IDLE".to_owned(),
            color: Some(Rgb([1, 2, 3])),
        },
        Intent::SetLegend {
            view: cards,
            legend: LegendOptions::default(),
        },
        Intent::SetHoverInfo {
            view: cards,
            hover: HoverInfo::Off,
        },
        Intent::SetValueRange {
            view: cards,
            channel: x.clone(),
            range,
        },
        Intent::MoveChannelInView {
            view: cards,
            channel: x,
            to: 0,
        },
        Intent::SetPlotTime {
            view: cards,
            linked: false,
        },
        Intent::SetCursor {
            view: cards,
            which: CursorId::A,
            at: Timestamp::UNIX_EPOCH,
        },
        Intent::ClearCursors { view: cards },
    ];
    for intent in intents {
        state.apply(intent);
        assert_eq!(state.views(), &before);
    }
}
