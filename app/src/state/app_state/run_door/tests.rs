//! # Run Door Tests
//!
//! The intent `SetRunDetails` in the reducer: what it keeps, what it queues
//! for the app to write, what it refuses, and the notices of a run file that
//! was not used or not written.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/run_door/tests.rs` | Tests | Arturo de los Rios | 2026-12-04 |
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
//! | Uses | [`super`] (the run door), [`AppState`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::app_state::testing::{live, open_source};
use crate::state::live::{LiveEvent, LiveId};
use crate::state::source::tests::source;
use crate::state::{AppState, Intent, LoadEvent, LoadId, NoticeLevel};
use octant_origin::run::{RunId, RunInfo};
use std::path::PathBuf;

/// Opens the file source `name`, with no run.
fn open_file(state: &mut AppState, n: u64, name: &str) {
    open_with(state, n, name, |_| {});
}

/// Opens the file source `name`, after `adjust` changed it.
fn open_with(
    state: &mut AppState,
    n: u64,
    name: &str,
    adjust: impl FnOnce(&mut crate::state::Source),
) {
    let mut opened = source(name, "time,a\n0,1\n1,2\n");
    adjust(&mut opened);
    open_source(state, n, opened);
}

fn details(name: &str, operator: &str, notes: &str) -> Intent {
    Intent::SetRunDetails {
        source: name.to_owned(),
        operator: operator.to_owned(),
        notes: notes.to_owned(),
    }
}

#[test]
fn details_set_on_a_file_are_kept_and_its_run_file_is_queued() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    state.apply(details("one", "Ana", "ran hot"));
    let run = state.sources()[0].run.as_ref().unwrap();
    assert_eq!(run.operator(), "Ana");
    assert_eq!(run.notes(), "ran hot");
    let run_id = run.id;
    let saves = state.take_run_saves();
    assert_eq!(saves.len(), 1);
    assert_eq!(saves[0].path, PathBuf::from("/data/one.csv.octrun"));
    assert_eq!(saves[0].id, run_id);
    assert_eq!(saves[0].changes.operator.as_deref(), Some("Ana"));
    assert!(state.take_run_saves().is_empty(), "taken once");
}

#[test]
fn a_burst_of_edits_queues_one_save_with_the_last() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    state.apply(details("one", "Ana", ""));
    state.apply(details("one", "Ben", "second"));
    let saves = state.take_run_saves();
    assert_eq!(saves.len(), 1);
    assert_eq!(saves[0].changes.operator.as_deref(), Some("Ben"));
    assert_eq!(saves[0].changes.notes, "second");
}

#[test]
fn details_for_a_source_that_is_not_there_do_nothing() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    state.apply(details("missing", "Ana", "x"));
    assert!(state.take_run_saves().is_empty());
    assert!(state.sources()[0].run.is_none());
}

#[test]
fn an_edit_that_changes_nothing_queues_nothing_and_leaves_no_run() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    state.apply(details("one", "", ""));
    assert!(state.take_run_saves().is_empty());
    assert!(state.sources()[0].run.is_none());
}

#[test]
fn the_built_in_sample_has_no_run_file_to_keep_details_in() {
    let mut state = AppState::default();
    state.receive(LoadEvent::Started {
        id: LoadId(1),
        name: "sample".to_owned(),
        file: "sample.csv".to_owned(),
        path: PathBuf::from(crate::state::source::SAMPLE_PATH),
    });
    let mut sample = source("sample", "time,a\n0,1\n");
    sample.origin = crate::state::source::Origin::File {
        path: PathBuf::from(crate::state::source::SAMPLE_PATH),
        bytes: 1,
    };
    state.receive(LoadEvent::Finished {
        id: LoadId(1),
        result: Ok(Box::new(sample)),
    });
    state.apply(details("sample", "Ana", "x"));
    assert!(state.take_run_saves().is_empty());
}

#[test]
fn a_live_source_that_is_not_recording_is_left_as_it_is() {
    let mut state = AppState::default();
    live_source(&mut state);
    state.apply(details("sim", "Ana", "x"));
    assert!(state.take_run_saves().is_empty());
    assert!(state.sources()[0].run.is_none());
}

#[test]
fn a_live_run_event_gives_the_source_its_recorded_run() {
    let mut state = AppState::default();
    live_source(&mut state);
    let id = RunId::new();
    state.receive_live(LiveEvent::Run {
        id: LiveId(1),
        info: Box::new(RunInfo {
            run_id: id,
            operator: "Ana".to_owned(),
            device: None,
            before_record: 7,
        }),
    });
    let run = state.sources()[0].run.as_ref().unwrap();
    assert_eq!(run.id, id);
    assert_eq!(run.operator(), "Ana");
    assert_eq!(run.before_record(), 7);
}

#[test]
fn a_failed_write_leaves_one_warning_and_the_edit() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    state.apply(details("one", "Ana", ""));
    state.run_save_failed("the folder is read-only");
    let notices = state.notices();
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].level, NoticeLevel::Warning);
    assert!(notices[0].text.contains("read-only"), "{}", notices[0].text);
    assert_eq!(
        state.sources()[0].run.as_ref().unwrap().operator(),
        "Ana",
        "the edit stays"
    );
}

#[test]
fn a_run_file_that_was_not_used_leaves_a_warning_when_its_source_is_added() {
    let mut state = AppState::default();
    open_with(&mut state, 1, "one", |opened| {
        opened.run_problem = Some("one.csv.octrun was not used: broken.".to_owned());
    });
    let notices = state.notices();
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].level, NoticeLevel::Warning);
    assert!(notices[0].text.contains("one.csv.octrun"));
    assert!(state.sources()[0].run_problem.is_none(), "told once");
}

fn event(at: i64, label: &str) -> octant_origin::run::Event {
    octant_origin::run::Event::new(octant_origin::Timestamp::from_nanos(at), label).unwrap()
}

fn events_of(state: &AppState) -> Vec<octant_origin::run::Event> {
    state.sources()[0]
        .run
        .as_ref()
        .map_or_else(Vec::new, crate::state::Run::events)
}

#[test]
fn an_added_event_is_kept_and_its_run_file_is_queued() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    let added = event(5, "spike");
    state.apply(Intent::AddEvent {
        source: "one".to_owned(),
        event: added.clone(),
    });
    assert_eq!(events_of(&state), vec![added.clone()]);
    let saves = state.take_run_saves();
    assert_eq!(saves.len(), 1);
    assert_eq!(saves[0].changes.added, vec![added]);
}

#[test]
fn an_event_that_breaks_the_rules_or_repeats_an_id_is_not_added() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    let good = event(5, "spike");
    let mut blank = event(6, "x");
    blank.label = "  ".to_owned();
    let mut twice = event(7, "again");
    twice.id = good.id;
    for event in [good, blank, twice] {
        state.apply(Intent::AddEvent {
            source: "one".to_owned(),
            event,
        });
    }
    assert_eq!(events_of(&state).len(), 1);
}

#[test]
fn rename_note_and_delete_change_an_event_and_each_asks_for_a_save() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    let added = event(5, "spike");
    let id = added.id;
    state.apply(Intent::AddEvent {
        source: "one".to_owned(),
        event: added,
    });
    let _ = state.take_run_saves();
    state.apply(Intent::RenameEvent {
        source: "one".to_owned(),
        id,
        label: "peak".to_owned(),
    });
    assert_eq!(events_of(&state)[0].label, "peak");
    assert_eq!(state.take_run_saves().len(), 1, "rename asks for a save");
    state.apply(Intent::SetEventNote {
        source: "one".to_owned(),
        id,
        note: "ringing".to_owned(),
    });
    assert_eq!(events_of(&state)[0].note.as_deref(), Some("ringing"));
    assert_eq!(state.take_run_saves().len(), 1, "a note asks for a save");
    state.apply(Intent::DeleteEvent {
        source: "one".to_owned(),
        id,
    });
    assert!(events_of(&state).is_empty());
    assert_eq!(state.take_run_saves().len(), 1, "delete asks for a save");
}

#[test]
fn an_edit_of_an_event_that_is_not_there_or_with_a_bad_label_changes_nothing() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    let added = event(5, "spike");
    let id = added.id;
    state.apply(Intent::AddEvent {
        source: "one".to_owned(),
        event: added,
    });
    let _ = state.take_run_saves();
    let unknown = octant_origin::run::EventId::from_u64(1);
    for intent in [
        Intent::RenameEvent {
            source: "one".to_owned(),
            id: unknown,
            label: "x".to_owned(),
        },
        Intent::RenameEvent {
            source: "one".to_owned(),
            id,
            label: " ".to_owned(),
        },
        Intent::RenameEvent {
            source: "one".to_owned(),
            id,
            label: "x".repeat(129),
        },
        Intent::DeleteEvent {
            source: "one".to_owned(),
            id: unknown,
        },
        Intent::SetEventNote {
            source: "missing".to_owned(),
            id,
            note: "n".to_owned(),
        },
    ] {
        state.apply(intent);
    }
    assert_eq!(events_of(&state)[0].label, "spike");
    assert!(state.take_run_saves().is_empty());
}

#[test]
fn a_recorded_event_is_renamed_and_deleted_through_the_run_not_the_recording() {
    let mut state = AppState::default();
    let recorded = event(5, "from the recording");
    let id = recorded.id;
    let held = recorded.clone();
    open_with(&mut state, 1, "one", move |opened| {
        let info = RunInfo {
            run_id: RunId::new(),
            operator: String::new(),
            device: None,
            before_record: 0,
        };
        opened.run = Some(crate::state::Run::recorded(&info, vec![held]));
    });
    state.apply(Intent::RenameEvent {
        source: "one".to_owned(),
        id,
        label: "renamed".to_owned(),
    });
    let save = state.take_run_saves().remove(0);
    assert_eq!(
        save.changes.labels.get(&id).map(String::as_str),
        Some("renamed")
    );
    assert!(
        save.changes.added.is_empty(),
        "the recorded event is not copied"
    );
    state.apply(Intent::DeleteEvent {
        source: "one".to_owned(),
        id,
    });
    assert!(events_of(&state).is_empty());
    let save = state.take_run_saves().remove(0);
    assert!(save.changes.deleted.contains(&id));
}

#[test]
fn a_run_holds_at_most_ten_thousand_events_and_the_next_one_is_refused_with_a_warning() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    for index in 0..crate::state::run::MAX_EVENTS {
        state.apply(Intent::AddEvent {
            source: "one".to_owned(),
            event: event(i64::try_from(index).unwrap(), "e"),
        });
    }
    assert_eq!(events_of(&state).len(), crate::state::run::MAX_EVENTS);
    assert!(state.notices().is_empty());
    state.apply(Intent::AddEvent {
        source: "one".to_owned(),
        event: event(-1, "one too many"),
    });
    assert_eq!(events_of(&state).len(), crate::state::run::MAX_EVENTS);
    assert_eq!(state.notices().len(), 1);
    assert_eq!(state.notices()[0].level, NoticeLevel::Warning);
}

#[test]
fn a_mark_on_a_live_source_that_is_not_recording_is_held_and_says_so() {
    let mut state = AppState::default();
    live_source(&mut state);
    state.apply(Intent::AddEvent {
        source: "sim".to_owned(),
        event: event(0, "held"),
    });
    assert_eq!(events_of(&state).len(), 1);
    assert!(state.take_run_saves().is_empty(), "no file to keep it in");
    let notices = state.notices();
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].level, NoticeLevel::Info);
    assert!(notices[0].text.contains("only while recording"));
}

#[test]
fn a_recorded_mark_becomes_an_event_of_the_run() {
    let mut state = AppState::default();
    live_source(&mut state);
    state.receive_live(LiveEvent::Run {
        id: LiveId(1),
        info: Box::new(RunInfo {
            run_id: RunId::new(),
            operator: String::new(),
            device: None,
            before_record: 0,
        }),
    });
    let mark = event(0, "Mark 1");
    state.receive_live(LiveEvent::EventMarked {
        id: LiveId(1),
        event: mark.clone(),
    });
    assert_eq!(events_of(&state), vec![mark]);
}

/// Connects the live source `sim` with one channel and one sample.
fn live_source(state: &mut AppState) {
    live::connect(state, 1, "sim", &["a"], 1);
}

#[test]
fn a_batch_of_events_is_one_change_and_one_save() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    let events: Vec<_> = (0..5).map(|index| event(index, "RUN")).collect();
    state.apply(Intent::AddEvents {
        source: "one".to_owned(),
        events: events.clone(),
    });
    assert_eq!(events_of(&state).len(), 5);
    let saves = state.take_run_saves();
    assert_eq!(saves.len(), 1, "one SaveRun for the batch");
    assert_eq!(saves[0].changes.added, events);
}

#[test]
fn a_batch_that_would_pass_the_limit_adds_none_and_says_so() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    let max = crate::state::run::MAX_EVENTS;
    let first: Vec<_> = (0..max - 1)
        .map(|index| event(i64::try_from(index).unwrap(), "e"))
        .collect();
    state.apply(Intent::AddEvents {
        source: "one".to_owned(),
        events: first,
    });
    let _ = state.take_run_saves();
    state.apply(Intent::AddEvents {
        source: "one".to_owned(),
        events: vec![event(-1, "a"), event(-2, "b")],
    });
    assert_eq!(
        events_of(&state).len(),
        max - 1,
        "none of the batch was added"
    );
    assert!(state.take_run_saves().is_empty());
    let notices = state.notices();
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].level, NoticeLevel::Warning);
    assert!(notices[0].text.contains("10000"), "{}", notices[0].text);
}

#[test]
fn a_batch_on_a_live_source_is_held_in_the_session_and_says_so() {
    let mut state = AppState::default();
    live_source(&mut state);
    state.apply(Intent::AddEvents {
        source: "sim".to_owned(),
        events: vec![event(0, "RUN 1"), event(1, "RUN 2")],
    });
    assert_eq!(events_of(&state).len(), 2);
    assert!(state.take_run_saves().is_empty());
    let notices = state.notices();
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].level, NoticeLevel::Info);
    assert!(notices[0].text.contains("session"), "{}", notices[0].text);
    assert!(notices[0].text.contains("not in the recording"));
}
