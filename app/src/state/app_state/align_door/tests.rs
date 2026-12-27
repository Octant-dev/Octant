//! # Align Door Tests
//!
//! The intent `SetOffset` in the reducer: an offset set and reset, a live
//! source and an offset past the limits of time refused, the extent that
//! follows the offsets, and the offset a workspace keeps.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/align_door/tests.rs` | Tests | Arturo de los Rios | 2026-12-06 |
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
//! | Uses | [`super`] (the align door), [`AppState`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::app_state::testing::{live, open};
use crate::state::{AppState, Intent, NoticeLevel};
use octant_origin::ChannelId;

/// Opens the file source `name`: times 0 and 1 ms.
fn open_file(state: &mut AppState, n: u64, name: &str) {
    open(state, n, name, "time_ms,a\n0,1\n1,2\n");
}

fn offset(name: &str, offset_ns: i64) -> Intent {
    Intent::SetOffset {
        source: name.to_owned(),
        offset_ns,
    }
}

#[test]
fn an_offset_is_set_and_reset() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    assert_eq!(state.sources()[0].offset_ns, 0);
    state.apply(offset("one", 250_000_000));
    assert_eq!(state.sources()[0].offset_ns, 250_000_000);
    assert_eq!(state.source_offset("one"), 250_000_000);
    state.apply(offset("one", 0));
    assert_eq!(state.sources()[0].offset_ns, 0);
}

#[test]
fn the_offset_of_a_channel_is_that_of_its_source() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    open_file(&mut state, 2, "two");
    state.apply(offset("two", -5));
    let id = |name: &str| ChannelId::parse(&format!("{name}/a")).unwrap();
    assert_eq!(state.offset_of(&id("one")), 0);
    assert_eq!(state.offset_of(&id("two")), -5);
    assert_eq!(state.offset_of(&id("nobody")), 0);
}

#[test]
fn a_live_source_is_the_reference_and_refuses_an_offset() {
    let mut state = AppState::default();
    live::connect(&mut state, 1, "sim", &["a"], 1);
    state.apply(offset("sim", 1_000));
    assert_eq!(state.sources()[0].offset_ns, 0);
    let notice = state.notices().last().unwrap();
    assert_eq!(notice.level, NoticeLevel::Warning);
    assert!(notice.text.contains("reference"), "{}", notice.text);
}

#[test]
fn an_offset_that_would_pass_the_limits_of_time_is_refused() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    state.apply(offset("one", i64::MAX));
    assert_eq!(state.sources()[0].offset_ns, 0);
    let notice = state.notices().last().unwrap();
    assert_eq!(notice.level, NoticeLevel::Warning);
    assert!(notice.text.contains("limits of time"), "{}", notice.text);
}

#[test]
fn an_unknown_source_changes_nothing() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    state.apply(offset("two", 5));
    assert_eq!(state.sources()[0].offset_ns, 0);
    assert!(state.notices().is_empty());
}

#[test]
fn the_extent_follows_the_offsets() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    let extent = |state: &AppState| {
        let extent = state.time().unwrap().extent();
        (extent.start().as_nanos(), extent.end().as_nanos())
    };
    assert_eq!(extent(&state), (0, 1_000_000));
    open_file(&mut state, 2, "two");
    state.apply(offset("two", 3_000_000));
    assert_eq!(extent(&state), (0, 4_000_000));
    state.apply(offset("two", -2_000_000));
    assert_eq!(extent(&state), (-2_000_000, 1_000_000));
}

#[test]
fn the_events_of_a_source_move_with_it() {
    let mut state = AppState::default();
    open_file(&mut state, 1, "one");
    let spike =
        octant_origin::run::Event::new(octant_origin::Timestamp::from_nanos(5), "spike").unwrap();
    state.apply(Intent::AddEvent {
        source: "one".to_owned(),
        event: spike,
    });
    let channels: Vec<ChannelId> = state.sources()[0]
        .channels
        .iter()
        .map(|channel| channel.id().clone())
        .collect();
    let at = |state: &AppState| state.events_among(&channels)[0].at.as_nanos();
    assert_eq!(at(&state), 5);
    state.apply(offset("one", 250_000_000));
    assert_eq!(at(&state), 250_000_005, "250 ms later");
    state.apply(offset("one", 0));
    assert_eq!(at(&state), 5);
}
