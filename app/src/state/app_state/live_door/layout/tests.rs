//! # Live Door: Layouts Tests
//!
//! The channels of a connection: taken, refused, named late, and checked
//! against the source it continues.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/live_door/layout/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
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
use crate::state::app_state::testing::live::{
    at, batch, connected, end, id, layout, layout_with_units, lengths, lengths_of, live_sources,
    named, named_with_units, samples, start, typed_descriptions, typed_layout, values_batch,
    workspace_of_a_named_board, KIND,
};
use crate::state::live::{LiveReply, MAX_LIVE_CHANNELS};
use crate::state::{LiveEvent, LiveKind};
use octant_origin::ingest::{LiveEnd, LiveStats};
use octant_origin::{Channel, ChannelId, ChannelKind};

#[test]
fn a_layout_at_the_channel_limit_is_taken_and_one_past_it_is_refused() {
    let mut state = AppState::default();
    start(&mut state, 1, "sim");
    let names: Vec<String> = (0..MAX_LIVE_CHANNELS).map(|n| format!("c{n}")).collect();
    assert_eq!(layout(&mut state, 1, &names), LiveReply::Continue);
    assert!(state.live_known(id(1)));
    let mut other = AppState::default();
    start(&mut other, 1, "sim");
    let names: Vec<String> = (0..=MAX_LIVE_CHANNELS).map(|n| format!("c{n}")).collect();
    assert_eq!(layout(&mut other, 1, &names), LiveReply::Stop);
}

#[test]
fn a_second_layout_changes_nothing() {
    let mut state = connected();
    layout(&mut state, 1, &["x", "y"]);
    samples(&mut state, 1, vec![batch(0, 0, 2)]);
    let ids: Vec<&str> = state.sources()[0]
        .channels
        .iter()
        .map(|channel| channel.id().as_str())
        .collect();
    assert_eq!(ids, ["sim/a", "sim/b", "sim/c"]);
}

#[test]
fn a_reconnect_with_the_same_layout_continues_the_same_source() {
    let mut state = connected();
    let _ = samples(
        &mut state,
        1,
        vec![batch(0, 0, 5), batch(1, 0, 5), batch(2, 0, 5)],
    );
    let mut counters = LiveStats::default();
    counters.decoder.samples = 15;
    counters.dropped_samples = 2;
    counters.out_of_order = 1;
    let _ = state.receive_live(LiveEvent::Health {
        id: id(1),
        stats: counters,
    });
    end(&mut state, 1);
    let views = state.views().clone();
    let ids: Vec<ChannelId> = live_sources(&state)[0]
        .channels
        .iter()
        .map(|channel| channel.id().clone())
        .collect();

    start(&mut state, 2, "sim");
    assert_eq!(live_sources(&state).len(), 1);
    let info = live_sources(&state)[0].live_info().unwrap().clone();
    assert!(info.connected, "the row is connected again");
    assert_eq!(info.link.state, crate::state::LinkState::Connecting);
    assert_eq!(state.pending_connections().count(), 0, "no second row");
    assert_eq!(layout(&mut state, 2, &["a", "b", "c"]), LiveReply::Continue);
    let _ = samples(
        &mut state,
        2,
        vec![batch(0, 100, 5), batch(1, 100, 5), batch(2, 100, 5)],
    );

    let sources = live_sources(&state);
    assert_eq!(sources.len(), 1, "one source, not sim_2");
    assert_eq!(sources[0].name, "sim");
    let again: Vec<ChannelId> = sources[0]
        .channels
        .iter()
        .map(|channel| channel.id().clone())
        .collect();
    assert_eq!(again, ids, "the same channel ids");
    assert_eq!(
        lengths(&state),
        [10, 10, 10],
        "the new samples follow the old"
    );
    let times = sources[0].channels[0].times();
    assert_eq!(
        (times[4], times[5]),
        (at(4), at(100)),
        "a gap between the two"
    );
    assert_eq!(state.views(), &views, "the plots are as they were");
    assert!(state.notices().is_empty(), "{:?}", state.notices());

    // The counters add up across the connections.
    let mut second = LiveStats::default();
    second.decoder.samples = 6;
    second.dropped_samples = 1;
    let _ = state.receive_live(LiveEvent::Health {
        id: id(2),
        stats: second,
    });
    let info = live_sources(&state)[0].live_info().unwrap();
    assert_eq!(info.stats.decoder.samples, 21);
    assert_eq!(info.stats.dropped_samples, 3);
    assert_eq!(info.out_of_order(), 1);
    assert_eq!(info.connections, 2);
}

#[test]
fn a_reconnect_with_another_layout_opens_a_source_of_its_own_with_a_notice() {
    let mut state = connected();
    let _ = samples(&mut state, 1, vec![batch(0, 0, 5)]);
    end(&mut state, 1);
    start(&mut state, 2, "sim");
    assert_eq!(layout(&mut state, 2, &["a", "b"]), LiveReply::Continue);
    let _ = samples(&mut state, 2, vec![batch(0, 100, 5)]);
    let names: Vec<&str> = live_sources(&state)
        .iter()
        .map(|source| source.name.as_str())
        .collect();
    assert_eq!(names, ["sim", "sim_2"]);
    let first = live_sources(&state)[0].live_info().unwrap().clone();
    assert!(!first.connected, "the old source stays disconnected");
    assert_eq!(first.link.state, crate::state::LinkState::Ended);
    assert_eq!(first.connections, 1);
    assert_eq!(
        state.notices().last().map(|notice| notice.text.as_str()),
        Some("sim sent different channels, so it opened as sim_2.")
    );
    assert_eq!(live_sources(&state)[1].channels.len(), 2);
}

#[test]
fn a_reconnect_with_another_layout_gives_the_source_back_its_id_transport_and_device() {
    let mut state = connected();
    let _ = state.receive_live(LiveEvent::Device {
        id: id(1),
        name: "board".to_owned(),
        file: "board.toml".to_owned(),
    });
    let _ = samples(&mut state, 1, vec![batch(0, 0, 5)]);
    end(&mut state, 1);
    let _ = state.receive_live(LiveEvent::Started {
        id: id(2),
        name: "sim".to_owned(),
        kind: KIND,
        description: "the simulator, again".to_owned(),
    });
    let _ = state.receive_live(LiveEvent::Device {
        id: id(2),
        name: "other".to_owned(),
        file: "other.toml".to_owned(),
    });
    let _ = layout(&mut state, 2, &["a", "b"]);
    let _ = samples(&mut state, 2, vec![batch(0, 100, 5)]);
    let first = state.live_source_info("sim").unwrap();
    assert_eq!(first.id, id(1), "the old source keeps its own connection");
    assert_eq!(first.description, "the simulator");
    assert_eq!(
        first.device,
        Some(("board".to_owned(), "board.toml".to_owned()))
    );
    assert_eq!(first.connections, 1);
    assert_eq!(state.live_source_info("sim_2").unwrap().id, id(2));
    assert_eq!(state.live_source_name(id(1)).as_deref(), Some("sim"));
    assert_eq!(state.live_source_name(id(2)).as_deref(), Some("sim_2"));
}

#[test]
fn a_reconnect_that_fails_before_its_layout_gives_the_source_back_and_says_it_could_not_start() {
    let mut state = connected();
    let _ = samples(&mut state, 1, vec![batch(0, 0, 5)]);
    end(&mut state, 1);
    let before = state.live_source_info("sim").unwrap().clone();
    start(&mut state, 2, "sim");
    let _ = state.receive_live(LiveEvent::Ended {
        id: id(2),
        end: LiveEnd::Failed("the port is gone".to_owned()),
    });
    let after = state.live_source_info("sim").unwrap();
    assert_eq!(after.id, before.id);
    assert_eq!(after.connections, 1, "no connection was added");
    assert_eq!(after.link, before.link, "the old link is not marked failed");
    assert!(!after.connected);
    assert_eq!(
        state.notices().last().map(|notice| notice.text.clone()),
        Some(KIND.could_not_start("the simulator", "the port is gone"))
    );
    assert!(!state.live_known(id(2)));
}

#[test]
fn a_source_that_is_connected_is_never_continued() {
    let mut state = connected();
    let _ = samples(&mut state, 1, vec![batch(0, 0, 5)]);
    start(&mut state, 2, "sim");
    let _ = layout(&mut state, 2, &["a", "b", "c"]);
    let _ = samples(&mut state, 2, vec![batch(0, 100, 5)]);
    let names: Vec<&str> = live_sources(&state)
        .iter()
        .map(|source| source.name.as_str())
        .collect();
    assert_eq!(names, ["sim", "sim_2"]);
    assert_eq!(lengths(&state)[0], 5, "the connected source took nothing");
}

#[test]
fn a_layout_of_300_channels_is_refused_with_the_reason_and_256_is_taken() {
    let mut state = AppState::default();
    start(&mut state, 1, "sim");
    let names: Vec<String> = (0..300).map(|n| format!("c{n}")).collect();
    assert_eq!(layout(&mut state, 1, &names), LiveReply::Stop);
    assert_eq!(
        state.notices().last().map(|notice| notice.text.as_str()),
        Some("Could not start the simulator: it sends 300 channels; a live source holds at most 256.")
    );
    assert!(live_sources(&state).is_empty(), "no source");
    start(&mut state, 2, "other");
    let names: Vec<String> = (0..256).map(|n| format!("c{n}")).collect();
    assert_eq!(layout(&mut state, 2, &names), LiveReply::Continue);
}

#[test]
fn a_reconnect_starts_unlocked_and_adds_up_the_foreign_datagrams() {
    use std::net::SocketAddr;
    let mut state = connected();
    let _ = samples(&mut state, 1, vec![batch(0, 0, 3)]);
    let device = SocketAddr::from(([10, 0, 0, 1], 4000));
    let counters = LiveStats {
        sender: Some(device),
        foreign_datagrams: 4,
        ..LiveStats::default()
    };
    let _ = state.receive_live(LiveEvent::Health {
        id: id(1),
        stats: counters,
    });
    end(&mut state, 1);
    start(&mut state, 2, "sim");
    assert_eq!(
        live_sources(&state)[0].live_info().unwrap().stats.sender,
        None,
        "the new connection has no sender yet"
    );
    let second = LiveStats {
        foreign_datagrams: 1,
        sender: Some(SocketAddr::from(([10, 0, 0, 7], 1))),
        ..LiveStats::default()
    };
    let _ = layout(&mut state, 2, &["a", "b", "c"]);
    let _ = state.receive_live(LiveEvent::Health {
        id: id(2),
        stats: second,
    });
    let shown = live_sources(&state)[0].live_info().unwrap().stats;
    assert_eq!(shown.foreign_datagrams, 5);
    assert_eq!(shown.sender, second.sender);
}

#[test]
fn a_late_header_relabels_the_channels_and_keeps_their_ids_and_plots() {
    let mut state = connected();
    let _ = samples(
        &mut state,
        1,
        vec![batch(0, 0, 3), batch(1, 0, 3), batch(2, 0, 3)],
    );
    // The board sent data first: the channels are `a`, `b`, `c` here, which
    // are generic only when named ch1...: use the real generic names.
    let mut generic = AppState::default();
    start(&mut generic, 1, "bd");
    layout(&mut generic, 1, &["ch1", "ch2"]);
    let _ = samples(&mut generic, 1, vec![batch(0, 0, 3), batch(1, 0, 3)]);
    let views = generic.views().clone();
    let ids: Vec<String> = live_sources(&generic)[0]
        .channels
        .iter()
        .map(|c| c.id().as_str().to_owned())
        .collect();
    let _ = generic.receive_live(LiveEvent::Relabel {
        id: id(1),
        channels: named_with_units(&["lat", "load"], &[Some("ns"), Some("%")]),
    });
    let source = live_sources(&generic)[0];
    let labels: Vec<&str> = source.channels.iter().map(Channel::label).collect();
    assert_eq!(labels, ["lat", "load"]);
    assert_eq!(source.channels[0].unit(), Some("ns"));
    let again: Vec<String> = source
        .channels
        .iter()
        .map(|c| c.id().as_str().to_owned())
        .collect();
    assert_eq!(again, ids, "ids do not change");
    assert_eq!(generic.views(), &views, "no channel moves between plots");
    // A source with real labels already is left alone by a header of other names.
    let mut state = connected();
    let _ = samples(
        &mut state,
        1,
        vec![batch(0, 0, 3), batch(1, 0, 3), batch(2, 0, 3)],
    );
    let _ = state.receive_live(LiveEvent::Relabel {
        id: id(1),
        channels: named(&["x", "y", "z"]),
    });
    let labels: Vec<&str> = live_sources(&state)[0]
        .channels
        .iter()
        .map(Channel::label)
        .collect();
    assert_eq!(labels, ["a", "b", "c"]);
}

#[test]
fn a_reconnect_with_real_names_names_a_source_that_has_only_generic_ones() {
    let mut state = AppState::default();
    start(&mut state, 1, "bd");
    layout(&mut state, 1, &["ch1", "ch2"]);
    let _ = samples(&mut state, 1, vec![batch(0, 0, 3), batch(1, 0, 3)]);
    end(&mut state, 1);
    start(&mut state, 2, "bd");
    layout_with_units(&mut state, 2, &["lat", "load"], &[Some("ns"), Some("%")]);
    let _ = samples(&mut state, 2, vec![batch(0, 10, 3), batch(1, 10, 3)]);
    assert_eq!(live_sources(&state).len(), 1, "one source, relabelled");
    let labels: Vec<&str> = live_sources(&state)[0]
        .channels
        .iter()
        .map(Channel::label)
        .collect();
    assert_eq!(labels, ["lat", "load"]);
    assert_eq!(live_sources(&state)[0].channels[1].unit(), Some("%"));
    assert_eq!(lengths_of(&state, 0), 6);
    assert!(state.notices().is_empty(), "{:?}", state.notices());
}

#[test]
fn a_reconnect_that_sees_data_first_continues_a_source_that_has_real_names() {
    let mut state = AppState::default();
    start(&mut state, 1, "bd");
    layout_with_units(&mut state, 1, &["lat", "load"], &[Some("ns"), Some("%")]);
    let _ = samples(&mut state, 1, vec![batch(0, 0, 3), batch(1, 0, 3)]);
    end(&mut state, 1);
    start(&mut state, 2, "bd");
    layout(&mut state, 2, &["ch1", "ch2"]);
    let _ = samples(&mut state, 2, vec![batch(0, 10, 3), batch(1, 10, 3)]);
    assert_eq!(live_sources(&state).len(), 1);
    let labels: Vec<&str> = live_sources(&state)[0]
        .channels
        .iter()
        .map(Channel::label)
        .collect();
    assert_eq!(labels, ["lat", "load"], "the real names stay");
    assert_eq!(lengths_of(&state, 0), 6);
}

#[test]
fn real_names_that_differ_still_open_a_source_of_their_own() {
    let mut state = AppState::default();
    start(&mut state, 1, "bd");
    layout(&mut state, 1, &["lat", "load"]);
    let _ = samples(&mut state, 1, vec![batch(0, 0, 3), batch(1, 0, 3)]);
    end(&mut state, 1);
    start(&mut state, 2, "bd");
    layout(&mut state, 2, &["x", "y"]);
    let _ = samples(&mut state, 2, vec![batch(0, 10, 3), batch(1, 10, 3)]);
    assert_eq!(live_sources(&state).len(), 2);
}

#[test]
fn a_reconnect_of_the_same_device_continues_the_source_and_other_kinds_open_a_new_one() {
    let mut state = AppState::default();
    typed_layout(&mut state, 1, typed_descriptions());
    samples(&mut state, 1, vec![values_batch(0, 0, &[0.0, 1.0])]);
    end(&mut state, 1);
    // The same device: the same source.
    typed_layout(&mut state, 2, typed_descriptions());
    samples(&mut state, 2, vec![values_batch(0, 100, &[2.0])]);
    let names: Vec<&str> = live_sources(&state)
        .iter()
        .map(|source| source.name.as_str())
        .collect();
    assert_eq!(names, ["dev"]);
    assert_eq!(live_sources(&state)[0].live_info().unwrap().connections, 2);
    end(&mut state, 2);
    // Kinds that differ: a source of its own, with the usual notice.
    let mut other = typed_descriptions();
    other[1].kind = ChannelKind::Number;
    typed_layout(&mut state, 3, other);
    samples(&mut state, 3, vec![values_batch(0, 200, &[0.0])]);
    let names: Vec<&str> = live_sources(&state)
        .iter()
        .map(|source| source.name.as_str())
        .collect();
    assert_eq!(names, ["dev", "dev_2"]);
    assert_eq!(
        state.notices().last().map(|notice| notice.text.as_str()),
        Some("dev sent different channels, so it opened as dev_2.")
    );
}

#[test]
fn a_late_header_resolves_the_channels_a_workspace_holds_for_a_board_that_sent_data_first() {
    let mut state = workspace_of_a_named_board();
    // The board is connected while it runs: data first, no header, so its
    // channels are named from the data.
    start(&mut state, 1, "bd");
    layout(&mut state, 1, &["ch1", "ch2"]);
    let _ = samples(&mut state, 1, vec![batch(0, 0, 3), batch(1, 0, 3)]);
    assert!(state.channel(&channel_id("bd/lat")).is_none());
    assert!(
        state.missing_reason(&channel_id("bd/lat")).is_some(),
        "the reason is given while the board has sent no header"
    );
    // Its header comes late.
    let _ = state.receive_live(LiveEvent::Relabel {
        id: id(1),
        channels: named(&["lat", "load"]),
    });
    let found = state.channel(&channel_id("bd/lat"));
    assert!(found.is_some(), "the view's channel resolves by itself");
    assert_eq!(found.unwrap().label(), "lat");
    assert!(
        state.missing_reason(&channel_id("bd/lat")).is_none(),
        "the reason goes with it"
    );
}

#[test]
fn a_late_headers_names_survive_other_sources_coming_and_going_and_a_rebuild() {
    let mut state = workspace_of_a_named_board();
    start(&mut state, 1, "bd");
    layout(&mut state, 1, &["ch1", "ch2"]);
    let _ = samples(&mut state, 1, vec![batch(0, 0, 3), batch(1, 0, 3)]);
    let _ = state.receive_live(LiveEvent::Relabel {
        id: id(1),
        channels: named(&["lat", "load"]),
    });
    let resolves = |state: &AppState| {
        state
            .channel(&channel_id("bd/lat"))
            .map(|c| c.id().as_str().to_owned())
            == Some("bd/ch1".to_owned())
            && state.missing_text(&channel_id("bd/lat")) == "missing"
    };
    assert!(resolves(&state));
    // The index equals a scan, aliases included.
    let scan = |state: &AppState| {
        for source in state.sources() {
            for (at, alias) in source.aliases.iter().enumerate() {
                assert_eq!(state.channel(alias), source.channels.get(at), "{alias:?}");
            }
        }
    };
    scan(&state);
    assert_eq!(state.sources()[0].aliases.len(), 2);
    // Another source comes and is closed: the index is rebuilt.
    start(&mut state, 2, "other");
    layout(&mut state, 2, &["x"]);
    let _ = samples(&mut state, 2, vec![batch(0, 0, 3)]);
    assert!(resolves(&state), "another source is open");
    end(&mut state, 2);
    state.apply(crate::state::Intent::RemoveSource("other".to_owned()));
    assert!(state.channel(&channel_id("other/x")).is_none(), "it went");
    assert!(resolves(&state), "another source was closed");
    // Channels leaving the derived source rebuild it the same way.
    state.rebuild_channel_index();
    assert!(resolves(&state), "a rebuild keeps the late names");
    scan(&state);
    // The source goes, its names go with it.
    end(&mut state, 1);
    state.apply(crate::state::Intent::RemoveSource("bd".to_owned()));
    assert!(state.channel(&channel_id("bd/lat")).is_none());
}

/// The header of another length is stopped by the check in `live_relabel`
/// (the connection's names against the header's) before `alias_late_names`
/// is reached; that function's own length guard is defence for a source whose
/// channels and connection names could part, which no path makes today.
#[test]
fn a_late_header_of_another_length_adds_no_alias_and_the_views_stay_missing() {
    let mut state = workspace_of_a_named_board();
    start(&mut state, 1, "bd");
    layout(&mut state, 1, &["ch1", "ch2"]);
    let _ = samples(&mut state, 1, vec![batch(0, 0, 3), batch(1, 0, 3)]);
    // A header of three names for a connection of two channels.
    let _ = state.receive_live(LiveEvent::Relabel {
        id: id(1),
        channels: named(&["lat", "load", "extra"]),
    });
    let source = live_sources(&state)[0];
    assert!(source.aliases.is_empty(), "{:?}", source.aliases);
    let ids: Vec<&str> = source.channels.iter().map(|c| c.id().as_str()).collect();
    assert_eq!(ids, ["bd/ch1", "bd/ch2"]);
    assert!(state.channel(&channel_id("bd/lat")).is_none());
    assert_eq!(
        state.missing_text(&channel_id("bd/lat")),
        "missing: bd sent no header"
    );
}

#[test]
fn a_connection_of_another_kind_under_the_same_name_does_not_continue_the_source() {
    let started = |state: &mut AppState, n: u64, kind: LiveKind| {
        let reply = state.receive_live(LiveEvent::Started {
            id: id(n),
            name: "bd".to_owned(),
            kind,
            description: "a port".to_owned(),
        });
        assert_eq!(reply, LiveReply::Continue);
    };
    let mut state = AppState::default();
    started(&mut state, 1, LiveKind::Udp);
    layout(&mut state, 1, &["a", "b"]);
    let _ = samples(&mut state, 1, vec![batch(0, 0, 3), batch(1, 0, 3)]);
    end(&mut state, 1);
    // A serial connection of the same base name is another source.
    started(&mut state, 2, LiveKind::Serial);
    layout(&mut state, 2, &["a", "b"]);
    let _ = samples(&mut state, 2, vec![batch(0, 10, 3), batch(1, 10, 3)]);
    let names: Vec<&str> = live_sources(&state)
        .iter()
        .map(|source| source.name.as_str())
        .collect();
    assert_eq!(names, ["bd", "bd_2"]);
    let first = live_sources(&state)[0].live_info().unwrap().clone();
    assert!(!first.connected, "the old source stays disconnected");
    assert_eq!(first.kind, LiveKind::Udp);
    assert_eq!(first.connections, 1);
    assert_eq!(lengths_of(&state, 0), 3, "its channels are as they were");
    // The same kind under the same name does continue it (see also
    // a_reconnect_with_the_same_layout_continues_the_same_source).
    end(&mut state, 2);
    started(&mut state, 3, LiveKind::Udp);
    layout(&mut state, 3, &["a", "b"]);
    let _ = samples(&mut state, 3, vec![batch(0, 20, 3), batch(1, 20, 3)]);
    assert_eq!(live_sources(&state).len(), 2, "no third source");
    assert_eq!(live_sources(&state)[0].live_info().unwrap().connections, 2);
}
