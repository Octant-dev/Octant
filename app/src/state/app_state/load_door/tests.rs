//! # Load Door Tests
//!
//! Loads that start, end in any order, fail or are refused, and what a
//! workspace's own loads leave alone.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/load_door/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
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
use crate::state::app_state::testing::{channel_id, document, open, started};
use crate::state::source::tests::{source, with_problems};
use crate::state::Intent;
use crate::workspace_file::WorkspaceDocument;
use octant_origin::csv::CsvError;
use std::path::PathBuf;

#[test]
fn a_started_load_is_opening_until_it_finishes() {
    let mut state = AppState::default();
    started(&mut state, 1, "run");
    assert_eq!(state.opening().len(), 1);
    assert!(state.holds(Path::new("/data/run.csv")));
    state.receive(LoadEvent::Finished {
        id: LoadId(1),
        result: Ok(Box::new(source("run", "time,a,b\n0,1,2\n1,3,4\n"))),
    });
    assert!(state.opening().is_empty());
    assert_eq!(state.sources().len(), 1);
    assert_eq!(state.channel_count(), 2);
    assert_eq!(state.row_count(), 2);
    assert!(state.notices().is_empty(), "a clean file needs no notice");
    assert!(state.holds(Path::new("/data/run.csv")));
}

#[test]
fn a_file_that_opened_meanwhile_is_not_opened_again() {
    let mut state = AppState::default();
    for (id, name) in [(1, "run"), (2, "run_2")] {
        started(&mut state, id, name);
    }
    // Two paths to one file: both loads found the same.
    for (id, name) in [(1, "run"), (2, "run_2")] {
        let mut found = source(name, "time,a\n0,1\n");
        found.origin = source("run", "time,a\n0,1\n").origin;
        state.receive(LoadEvent::Finished {
            id: LoadId(id),
            result: Ok(Box::new(found)),
        });
    }
    assert_eq!(state.sources().len(), 1);
    assert_eq!(
        state.notices()[0].text,
        "run_2.csv did not open: it is already open."
    );
}

#[test]
fn a_failed_load_says_why_and_leaves_nothing_open() {
    let mut state = AppState::default();
    started(&mut state, 7, "empty");
    state.receive(LoadEvent::Finished {
        id: LoadId(7),
        result: Err(LoadError::NotARecording(CsvError::NoRows)),
    });
    assert!(state.opening().is_empty() && state.sources().is_empty());
    let notice = &state.notices()[0];
    assert_eq!(notice.level, NoticeLevel::Error);
    assert_eq!(
        notice.text,
        "empty.csv did not open: no row has a readable time."
    );
}

#[test]
fn a_file_with_unreadable_parts_opens_with_a_warning() {
    let mut state = AppState::default();
    started(&mut state, 1, "run");
    state.receive(LoadEvent::Finished {
        id: LoadId(1),
        result: Ok(Box::new(source("run", &with_problems(40)))),
    });
    assert_eq!(state.sources().len(), 1);
    let notice = &state.notices()[0];
    assert_eq!(notice.level, NoticeLevel::Warning);
    assert_eq!(
        notice.text,
        "Opened run.csv with 1 row skipped (unreadable time) and 1 unreadable cell."
    );
}

#[test]
fn problems_read_naturally() {
    assert_eq!(problems_text(2, 0), "2 rows skipped (unreadable time)");
    assert_eq!(problems_text(0, 5), "5 unreadable cells");
    assert_eq!(
        problems_text(1, 1),
        "1 row skipped (unreadable time) and 1 unreadable cell"
    );
}

#[test]
fn a_refused_file_says_why() {
    let mut state = AppState::default();
    state.receive(LoadEvent::Refused {
        file: "photo.png".to_owned(),
        reason: LoadError::Unsupported,
    });
    assert_eq!(
        state.notices()[0].text,
        "photo.png did not open: Octant opens CSV recordings (.csv, .tsv or .txt) and Octant recordings (.octrec)."
    );
}

#[test]
fn a_finish_for_an_unknown_load_is_still_reported() {
    let mut state = AppState::default();
    state.receive(LoadEvent::Finished {
        id: LoadId(99),
        result: Err(LoadError::Unreadable("gone".to_owned())),
    });
    assert_eq!(
        state.notices()[0].text,
        "A file did not open: it could not be read (gone)."
    );
}

#[test]
fn source_names_stay_unique_across_open_and_opening() {
    let mut state = AppState::default();
    assert_eq!(state.unique_name("run"), "run");
    started(&mut state, 1, "run");
    assert_eq!(state.unique_name("run"), "run_2");
    state.receive(LoadEvent::Finished {
        id: LoadId(1),
        result: Ok(Box::new(source("run", "time,a\n0,1\n"))),
    });
    started(&mut state, 2, "run_2");
    assert_eq!(state.unique_name("run"), "run_3");
}

/// Starts `names` as loads 1.., then finishes them in `finish_order`
/// (indices into `names`); the ones in `refused` finish with an error.
fn open_in_order(names: &[&str], finish_order: &[usize], refused: &[usize]) -> AppState {
    let mut state = AppState::default();
    for (at, name) in names.iter().enumerate() {
        started(&mut state, at as u64 + 1, name);
    }
    for &at in finish_order {
        let result = if refused.contains(&at) {
            Err(LoadError::Unreadable("gone".to_owned()))
        } else {
            Ok(Box::new(source(
                names[at],
                &format!("time,{}_v\n0,1\n1,2\n", names[at]),
            )))
        };
        state.receive(LoadEvent::Finished {
            id: LoadId(at as u64 + 1),
            result,
        });
    }
    state
}

fn names_and_traces(state: &AppState) -> Vec<(String, usize)> {
    let mut shown: Vec<(String, usize)> = state
        .displays()
        .map(|(id, display)| (id.to_string(), display.trace))
        .collect();
    shown.sort();
    shown
}

fn listed(state: &AppState) -> Vec<&str> {
    state.sources().iter().map(|s| s.name.as_str()).collect()
}

#[test]
fn sources_take_the_order_their_loads_started_in() {
    let names = ["a", "b", "c"];
    let in_order = open_in_order(&names, &[0, 1, 2], &[]);
    let shuffled = open_in_order(&names, &[2, 0, 1], &[]);
    assert_eq!(listed(&shuffled), ["a", "b", "c"]);
    assert_eq!(names_and_traces(&shuffled), names_and_traces(&in_order));
    assert!(shuffled.opening().is_empty());
}

#[test]
fn a_refused_load_leaves_no_hole_in_the_order() {
    let state = open_in_order(&["a", "b", "c"], &[2, 1, 0], &[1]);
    assert_eq!(listed(&state), ["a", "c"]);
    let traces: Vec<usize> = names_and_traces(&state).iter().map(|t| t.1).collect();
    assert_eq!(traces, [0, 1]);
}

#[test]
fn a_source_finished_ahead_waits_only_for_the_loads_started_before_it() {
    let mut state = open_in_order(&["a", "b", "c"], &[1], &[]);
    assert!(state.sources().is_empty(), "b waits for a");
    state.receive(LoadEvent::Finished {
        id: LoadId(1),
        result: Ok(Box::new(source("a", "time,a_v\n0,1\n"))),
    });
    assert_eq!(
        listed(&state),
        ["a", "b"],
        "nothing waits on c, which is later"
    );
    assert_eq!(state.opening().len(), 1);
}

#[test]
fn unique_names_follow_the_order_given_not_the_finish_order() {
    let mut state = AppState::default();
    for id in 1..=2 {
        let name = state.unique_name("board");
        state.receive(LoadEvent::Started {
            id: LoadId(id),
            name,
            file: "board.csv".to_owned(),
            path: PathBuf::from(format!("/folder{id}/board.csv")),
        });
    }
    for (id, name) in [(2, "board_2"), (1, "board")] {
        state.receive(LoadEvent::Finished {
            id: LoadId(id),
            result: Ok(Box::new(source(name, "time,v\n0,1\n"))),
        });
    }
    assert_eq!(listed(&state), ["board", "board_2"]);
}

#[test]
fn the_channel_index_equals_a_scan_after_loads_and_a_workspace_reopen() {
    let mut state = AppState::default();
    open(&mut state, 1, "a", "time_s,x,y\n0,1,2\n1,2,3\n");
    open(&mut state, 2, "b", "time_s,z,note\n0,1,hello\n1,2,world\n");
    let check = |state: &AppState| {
        for source in state.sources() {
            for channel in &source.channels {
                let scanned = state
                    .sources()
                    .iter()
                    .flat_map(|source| &source.channels)
                    .find(|candidate| candidate.id() == channel.id());
                assert_eq!(state.channel(channel.id()), scanned);
                assert!(state.channel(channel.id()).is_some());
            }
        }
        assert_eq!(state.channel(&channel_id("a/ghost")), None);
    };
    check(&state);
    state.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/ws/w.octant"),
        document: Box::new(document()),
    });
    assert_eq!(
        state.channel(&channel_id("a/x")),
        None,
        "the old sources went"
    );
    started(&mut state, 3, "a");
    state.receive(LoadEvent::Finished {
        id: LoadId(3),
        result: Ok(Box::new(source("a", "time_s,x\n0,1\n10,2\n"))),
    });
    check(&state);
    assert!(state.channel(&channel_id("a/x")).is_some());
    assert_eq!(state.channel(&channel_id("b/z")), None);
}

#[test]
fn a_load_over_the_channel_cap_is_refused_and_the_state_is_unchanged() {
    let mut state = AppState::default();
    open(&mut state, 1, "a", "time_s,x\n0,1\n1,2\n");
    // As if a workspace listed a million channel entries already.
    for n in 0..crate::workspace_file::MAX_CHANNELS {
        state
            .display
            .entry(channel_id(&format!("big/c{n}")))
            .or_insert(ChannelDisplay::new(0));
    }
    let before = (
        state.sources().len(),
        state.display.len(),
        state.views().clone(),
    );
    open(&mut state, 2, "b", "time_s,y\n0,1\n1,2\n");
    assert_eq!(
        (
            state.sources().len(),
            state.display.len(),
            state.views().clone()
        ),
        before
    );
    assert_eq!(
        state.notices().last().unwrap().text,
        "b.csv did not open: Octant holds at most 1\u{202F}000\u{202F}000 channels at once."
    );
}

#[test]
fn only_files_opened_by_themselves_are_recent() {
    let mut state = AppState::default();
    let finish = |state: &mut AppState, id: u64, name: &str| {
        started(state, id, name);
        state.receive(LoadEvent::Finished {
            id: LoadId(id),
            result: Ok(Box::new(source(name, "time,a\n0,1\n"))),
        });
    };
    finish(&mut state, 1, "run");
    let recent = |state: &AppState| state.recent().paths().to_vec();
    assert_eq!(recent(&state), [PathBuf::from("/data/run.csv")]);

    // The workspace is recent; the recording it opens is not.
    let document = WorkspaceDocument::from_json(
        r#"{ "format_version": 1, "sources": [{ "name": "other", "path": "other.csv" }], "channels": [], "views": [], "active_view": 1 }"#,
    )
    .unwrap();
    state.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/data/day.octant"),
        document: Box::new(document),
    });
    finish(&mut state, 2, "other");
    let after = ["/data/day.octant", "/data/run.csv"].map(PathBuf::from);
    assert_eq!(recent(&state), after);
    state.apply(Intent::ForgetRecent(after[0].clone()));
    assert_eq!(recent(&state), after[1..]);
}
