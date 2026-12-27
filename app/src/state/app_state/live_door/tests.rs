//! # Live Door Tests
//!
//! Feeds live events straight to the reducer, with no threads: sources made
//! from the first samples, in-place growth, the window, refused batches,
//! hostile events, and a workspace's round trip.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/live_door/tests.rs` | Tests | Arturo de los Rios | 2026-11-21 |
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
//! | Uses | [`super`] (the live door), [`AppState`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::state::app_state::testing::channel_id;
use crate::state::app_state::testing::live::{
    at, batch, connected, end, id, layout, lengths, samples, start, workspace_of_a_named_board,
};
use crate::state::live::MAX_LIVE_CHANNELS;
use crate::state::AppState;
use octant_origin::ingest::ChannelSamples;

#[test]
fn ending_keeps_the_data_and_marks_it_disconnected() {
    let mut state = connected();
    samples(&mut state, 1, vec![batch(0, 0, 10)]);
    assert!(state.live_known(id(1)));
    state.receive_live(LiveEvent::Ended {
        id: id(1),
        end: LiveEnd::Stopped,
    });
    assert!(!state.live_known(id(1)));
    assert_eq!(lengths(&state)[0], 10);
    assert!(!state.sources()[0].live_info().unwrap().connected);
    assert!(state.notices().is_empty(), "a stop is not an error");
    samples(&mut state, 1, vec![batch(0, 10, 10)]);
    assert_eq!(lengths(&state)[0], 10, "nothing arrives after the end");
}

#[test]
fn two_connections_get_distinct_names_reserved_at_the_start() {
    let mut state = AppState::default();
    start(&mut state, 1, "sim");
    start(&mut state, 2, "sim");
    layout(&mut state, 1, &["a"]);
    layout(&mut state, 2, &["a"]);
    samples(&mut state, 2, vec![batch(0, 0, 3)]);
    samples(&mut state, 1, vec![batch(0, 0, 3)]);
    let mut names: Vec<(&str, u64)> = state
        .sources()
        .iter()
        .map(|source| (source.name.as_str(), source.live_info().unwrap().id.0))
        .collect();
    names.sort_unstable();
    assert_eq!(names, [("sim", 1), ("sim_2", 2)]);
}

#[test]
fn a_name_is_released_when_a_connection_ends_without_a_source() {
    let mut state = AppState::default();
    start(&mut state, 1, "udp_5000");
    state.receive_live(LiveEvent::Ended {
        id: id(1),
        end: LiveEnd::Failed("cannot listen on 0.0.0.0:5000: in use".to_owned()),
    });
    assert!(state.sources().is_empty());
    assert_eq!(state.unique_name("udp_5000"), "udp_5000");
    let notice = &state.notices()[0].text;
    assert!(
        notice.starts_with("Could not start the simulator: cannot listen"),
        "{notice}"
    );
}

#[test]
fn a_udp_failure_says_it_could_not_listen() {
    let mut state = AppState::default();
    state.receive_live(LiveEvent::Started {
        id: id(1),
        name: "udp_5000".to_owned(),
        kind: LiveKind::Udp,
        description: "UDP port 5000".to_owned(),
    });
    state.receive_live(LiveEvent::Ended {
        id: id(1),
        end: LiveEnd::Failed("address in use".to_owned()),
    });
    assert_eq!(
        state.notices()[0].text,
        "Could not listen on UDP port 5000: address in use."
    );
}

#[test]
fn a_failure_after_data_names_the_source() {
    let mut state = connected();
    samples(&mut state, 1, vec![batch(0, 0, 3)]);
    state.receive_live(LiveEvent::Ended {
        id: id(1),
        end: LiveEnd::Failed("read failed: the cable fell out".to_owned()),
    });
    assert_eq!(
        state.notices()[0].text,
        "sim stopped: read failed: the cable fell out."
    );
    assert_eq!(lengths(&state)[0], 3);
}

#[test]
fn a_refused_start_says_why() {
    let mut state = AppState::default();
    state.receive_live(LiveEvent::Refused {
        kind: LiveKind::Udp,
        description: "UDP port 9".to_owned(),
        reason: "16 connections are already open".to_owned(),
    });
    assert_eq!(
        state.notices()[0].text,
        "Could not listen on UDP port 9: 16 connections are already open."
    );
}

#[test]
fn health_keeps_the_counters_and_bad_lines_become_problems() {
    let mut state = connected();
    samples(&mut state, 1, vec![batch(0, 0, 3)]);
    let mut counters = LiveStats::default();
    counters.decoder.bad_lines = 4;
    counters.decoder.samples = 99;
    counters.dropped_samples = 7;
    state.receive_live(LiveEvent::Health {
        id: id(1),
        stats: counters,
    });
    let source = &state.sources()[0];
    assert_eq!(source.live_info().unwrap().stats, counters);
    assert_eq!(source.problems(), 4);
}

#[test]
fn hostile_events_are_ignored_or_capped() {
    // A layout of 100 000 names is refused, with a notice, and the runtime is
    // told to stop the connection.
    let mut huge = AppState::default();
    start(&mut huge, 1, "sim");
    let names: Vec<String> = (0..100_000).map(|n| format!("c{n}")).collect();
    let reply = layout(&mut huge, 1, &names);
    assert_eq!(reply, LiveReply::Stop);
    assert!(!huge.live_known(id(1)));
    assert!(huge.notices()[0]
        .text
        .contains("sends 100000 channels; a live source holds at most 256"));

    // Samples for an unknown connection, before Started, and before Layout.
    let mut state = connected();
    assert_eq!(
        samples(&mut state, 9, vec![batch(0, 0, 5)]),
        LiveReply::Continue
    );
    let mut fresh = AppState::default();
    samples(&mut fresh, 1, vec![batch(0, 0, 5)]);
    start(&mut fresh, 1, "sim");
    samples(&mut fresh, 1, vec![batch(0, 0, 5)]);
    assert!(fresh.sources().is_empty());

    // A channel index out of range, and columns of different lengths.
    samples(&mut state, 1, vec![batch(7, 0, 5), batch(usize::MAX, 0, 1)]);
    let ragged = ChannelSamples {
        channel: 0,
        times: vec![at(1), at(2)],
        values: vec![1.0],
    };
    samples(&mut state, 1, vec![ragged]);
    assert!(state.time().is_none(), "no sample landed, so no time yet");
    samples(&mut state, 1, vec![batch(0, 0, 4)]);
    assert_eq!(lengths(&state)[0], 4);
    assert_eq!(*state.time().unwrap().extent(), at(0)..=at(3));

    // The same end twice, and counters after it.
    for _ in 0..2 {
        state.receive_live(LiveEvent::Ended {
            id: id(1),
            end: LiveEnd::Finished,
        });
    }
    state.receive_live(LiveEvent::Health {
        id: id(1),
        stats: LiveStats::default(),
    });
    assert!(!state.sources()[0].live_info().unwrap().connected);
    assert!(state.notices().is_empty());
}

#[test]
fn opening_a_workspace_forgets_the_connections() {
    let mut state = connected();
    samples(&mut state, 1, vec![batch(0, 0, 2)]);
    let document = crate::workspace_file::WorkspaceDocument::capture(&state);
    state.receive(crate::state::LoadEvent::WorkspaceOpened {
        path: std::path::PathBuf::from("/w/a.octant"),
        document: Box::new(document),
    });
    assert!(!state.live_known(id(1)), "the runtime will stop it");
    assert!(state.sources().is_empty());
}

#[test]
fn a_workspace_has_no_entry_for_a_live_source_and_reconnecting_restores_the_arrangement() {
    use crate::state::{Intent, LoadEvent};
    use crate::workspace_file::WorkspaceDocument;
    let mut state = connected();
    samples(
        &mut state,
        1,
        vec![batch(0, 0, 10), batch(1, 0, 10), batch(2, 0, 10)],
    );
    // The user recolors one channel, and hides another from the plot.
    state.apply(Intent::SetChannelColor {
        channel: channel_id("sim/b"),
        color: Some(crate::state::Rgb([10, 200, 30])),
    });
    state.apply(Intent::SetChannelInView {
        view: state.views().active().id,
        channel: channel_id("sim/c"),
        shown: false,
    });
    let before: Vec<_> = state
        .displays()
        .map(|(key, display)| (key.clone(), *display))
        .collect();
    let members = |state: &AppState| {
        state
            .views()
            .iter()
            .filter_map(|view| view.kind.plot())
            .flat_map(|plot| plot.channels.iter().map(|c| c.as_str().to_owned()))
            .collect::<Vec<_>>()
    };
    let shown = members(&state);
    assert_eq!(shown, ["sim/a", "sim/b"]);

    // Saved: no recording entry, and it reads back without a complaint.
    let document = WorkspaceDocument::capture(&state);
    assert!(document.sources.is_empty(), "a live source is not a file");
    let text = document.to_json();
    let reloaded = WorkspaceDocument::from_json(&text).unwrap();
    assert!(reloaded.sources.is_empty());
    assert_eq!(reloaded.channels.len(), 3, "its channels' colors are saved");

    // Opened: nothing to load, no notice, the colors and plots wait.
    let mut again = AppState::default();
    again.receive(LoadEvent::WorkspaceOpened {
        path: std::path::PathBuf::from("/w/live.octant"),
        document: Box::new(reloaded),
    });
    assert!(again.sources().is_empty() && again.notices().is_empty());

    // Reconnecting a source of the same name takes them back.
    start(&mut again, 1, "sim");
    layout(&mut again, 1, &["a", "b", "c"]);
    samples(
        &mut again,
        1,
        vec![batch(0, 0, 10), batch(1, 0, 10), batch(2, 0, 10)],
    );
    let after: Vec<_> = again
        .displays()
        .map(|(key, display)| (key.clone(), *display))
        .collect();
    assert_eq!(after, before, "the same colors and widths");
    assert_eq!(members(&again), shown, "the same plot membership");
    assert!(again.notices().is_empty());
}

fn followed() -> AppState {
    let mut state = connected();
    samples(&mut state, 1, vec![batch(0, 0, 100)]);
    state
}

#[test]
fn the_link_is_kept_on_the_source_until_the_end_and_a_bad_rate_reads_zero() {
    use crate::state::{LinkHealth, LinkState};
    let mut state = followed();
    let health = |rate| LinkHealth {
        state: LinkState::Receiving,
        rate,
    };
    state.receive_live(LiveEvent::Link {
        id: id(1),
        health: health(250.0),
    });
    assert_eq!(state.sources()[0].live_info().unwrap().link, health(250.0));
    for bad in [f64::NAN, f64::NEG_INFINITY, -5.0, f64::INFINITY] {
        state.receive_live(LiveEvent::Link {
            id: id(1),
            health: health(bad),
        });
        let rate = state.sources()[0].live_info().unwrap().link.rate;
        assert_eq!(rate.to_bits(), 0.0_f64.to_bits(), "{bad} reads {rate}");
    }
    state.receive_live(LiveEvent::Ended {
        id: id(1),
        end: LiveEnd::Failed("gone".to_owned()),
    });
    let info = state.sources()[0].live_info().unwrap();
    assert_eq!(info.link.state, LinkState::Failed("gone".to_owned()));
    // A late measurement, and counters for an ended source, change nothing.
    state.receive_live(LiveEvent::Link {
        id: id(1),
        health: health(9.0),
    });
    state.receive_live(LiveEvent::Health {
        id: id(1),
        stats: LiveStats::default(),
    });
    let info = state.sources()[0].live_info().unwrap();
    assert_eq!(info.link.state, LinkState::Failed("gone".to_owned()));
    assert_eq!(info.link.rate.to_bits(), 0.0_f64.to_bits());
}

#[test]
fn a_connection_is_pending_from_its_start_until_its_first_samples_or_its_end() {
    let mut state = AppState::default();
    assert_eq!(state.pending_connections().count(), 0);
    state.receive_live(LiveEvent::Started {
        id: id(1),
        name: "udp_5000".to_owned(),
        kind: LiveKind::Udp,
        description: "UDP port 5000".to_owned(),
    });
    start(&mut state, 2, "sim");
    let pending: Vec<_> = state.pending_connections().collect();
    assert_eq!(pending.len(), 2, "both, in the order they started");
    assert_eq!(
        (
            pending[0].id,
            pending[0].name,
            pending[0].description,
            pending[0].layout_known
        ),
        (id(1), "udp_5000", "UDP port 5000", false)
    );
    assert_eq!(pending[1].name, "sim");
    // The layout is learned: still pending, and it says so.
    layout(&mut state, 1, &["a"]);
    assert!(state.pending_connections().next().unwrap().layout_known);
    // The first samples make the source: no longer pending.
    samples(&mut state, 1, vec![batch(0, 0, 3)]);
    let names: Vec<_> = state.pending_connections().map(|p| p.name).collect();
    assert_eq!(names, ["sim"]);
    // The end of the other one, with no source, removes it too.
    state.receive_live(LiveEvent::Ended {
        id: id(2),
        end: LiveEnd::Stopped,
    });
    assert_eq!(state.pending_connections().count(), 0);
    // A refused connection (too many channels) is not left pending.
    start(&mut state, 3, "other");
    let names: Vec<String> = (0..=MAX_LIVE_CHANNELS).map(|n| format!("c{n}")).collect();
    layout(&mut state, 3, &names);
    assert_eq!(state.pending_connections().count(), 0);
}

/// A state with a file's notice, and a source `sim_2` that opened with the
/// "opened as" warning after a reconnect with another layout.
fn opened_as_another() -> AppState {
    let mut state = connected();
    state.notify(
        NoticeLevel::Error,
        "pressure.csv could not be read.".to_owned(),
    );
    let _ = samples(&mut state, 1, vec![batch(0, 0, 5)]);
    end(&mut state, 1);
    start(&mut state, 2, "sim");
    layout(&mut state, 2, &["a", "b"]);
    let _ = samples(&mut state, 2, vec![batch(0, 100, 5)]);
    state
}

fn texts(state: &AppState) -> Vec<String> {
    state.notices().iter().map(|n| n.text.clone()).collect()
}

#[test]
fn opening_a_workspace_clears_the_notices_about_connections_and_keeps_the_rest() {
    use crate::state::LoadEvent;
    use crate::workspace_file::WorkspaceDocument;
    let mut state = opened_as_another();
    assert_eq!(texts(&state).len(), 2, "{:?}", texts(&state));
    let document = WorkspaceDocument::capture(&state);
    state.receive(LoadEvent::WorkspaceOpened {
        path: std::path::PathBuf::from("/w/x.octant"),
        document: Box::new(document),
    });
    assert_eq!(texts(&state), ["pressure.csv could not be read."]);
}

#[test]
fn removing_a_live_source_removes_its_connections_notices_and_not_another_connections() {
    let mut state = opened_as_another();
    // A second connection with its own notice.
    start(&mut state, 3, "other");
    layout(&mut state, 3, &["x"]);
    let _ = samples(&mut state, 3, vec![batch(0, 0, 3)]);
    let _ = state.receive_live(LiveEvent::HeaderMismatch {
        id: id(3),
        device: "Other board".to_owned(),
    });
    assert_eq!(texts(&state).len(), 3);
    end(&mut state, 2);
    state.apply(crate::state::Intent::RemoveSource("sim_2".to_owned()));
    let left = texts(&state);
    assert!(
        left.iter().all(|text| !text.contains("opened as")),
        "{left:?}"
    );
    assert!(
        left.iter().any(|text| text.contains("Other board")),
        "{left:?}"
    );
    assert!(
        left.iter().any(|text| text.contains("pressure.csv")),
        "{left:?}"
    );
}

#[test]
fn disconnecting_keeps_the_notices_about_the_connection() {
    let mut state = opened_as_another();
    let before = texts(&state);
    let _ = state.receive_live(LiveEvent::Ended {
        id: id(2),
        end: LiveEnd::Failed("the cable came out".to_owned()),
    });
    let after = texts(&state);
    for text in &before {
        assert!(after.contains(text), "{text} stays: {after:?}");
    }
    assert!(after.iter().any(|text| text.contains("sim_2")), "{after:?}");
}

/// A state with a workspace of a named board and the board connected without
/// a header: one Info notice about `bd`, which `expire_notices` has seen.
fn with_a_seen_notice_about_a_board() -> (AppState, std::time::Instant) {
    let mut state = workspace_of_a_named_board();
    start(&mut state, 1, "bd");
    layout(&mut state, 1, &["ch1", "ch2"]);
    let _ = samples(&mut state, 1, vec![batch(0, 0, 3), batch(1, 0, 3)]);
    assert!(state
        .notices()
        .iter()
        .any(|notice| notice.about.as_deref() == Some("bd")));
    let now = std::time::Instant::now();
    let _ = state.expire_notices(now);
    assert!(!state.notice_seen.is_empty(), "the notice was seen");
    (state, now)
}

fn seen_ids_are_notices(state: &AppState) -> bool {
    state
        .notice_seen
        .iter()
        .all(|(id, _)| state.notices().iter().any(|notice| notice.id == *id))
}

#[test]
fn the_seen_notices_hold_no_id_of_a_notice_that_went_with_its_source_or_a_workspace() {
    use crate::state::LoadEvent;
    use crate::workspace_file::WorkspaceDocument;
    // Removing the source.
    let (mut state, _) = with_a_seen_notice_about_a_board();
    end(&mut state, 1);
    state.apply(crate::state::Intent::RemoveSource("bd".to_owned()));
    assert!(state.notice_seen.is_empty(), "{:?}", state.notice_seen);
    assert!(seen_ids_are_notices(&state));
    // Opening a workspace.
    let (mut state, _) = with_a_seen_notice_about_a_board();
    let document = WorkspaceDocument::capture(&state);
    state.receive(LoadEvent::WorkspaceOpened {
        path: std::path::PathBuf::from("/w/x.octant"),
        document: Box::new(document),
    });
    assert!(state.notice_seen.is_empty(), "{:?}", state.notice_seen);
    assert!(seen_ids_are_notices(&state));
}

#[test]
fn the_seen_notices_hold_no_id_of_an_info_notice_that_expired() {
    let (mut state, now) = with_a_seen_notice_about_a_board();
    let later = now + crate::state::INFO_NOTICE_TIME + std::time::Duration::from_secs(1);
    let _ = state.expire_notices(later);
    assert!(state.notices().is_empty(), "{:?}", state.notices());
    assert!(state.notice_seen.is_empty(), "{:?}", state.notice_seen);
}
