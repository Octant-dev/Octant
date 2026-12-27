//! # Live Door: Samples Tests
//!
//! The source the first samples make, the batches after them, and typed
//! channels.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/live_door/samples/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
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
    at, batch, connected, end, id, layout, layout_with_units, lengths, live_sources, named, plots,
    samples, start, typed_channel_of, typed_descriptions, typed_layout, values_batch,
    workspace_of_a_named_board,
};
use crate::state::live::{LiveReply, MAX_LIVE_CHANNELS};
use crate::state::{LiveEvent, NoticeLevel};
use octant_origin::ingest::{ChannelNames, Layout};
use octant_origin::{Channel, ChannelId, ChannelKind};
use std::sync::Arc;

#[test]
fn the_first_samples_make_one_source_with_colors_and_one_plot() {
    let mut state = connected();
    assert!(state.sources().is_empty(), "no source before samples");
    samples(
        &mut state,
        1,
        vec![batch(0, 10, 5), batch(1, 10, 5), batch(2, 10, 5)],
    );
    assert_eq!(state.sources().len(), 1);
    let source = &state.sources()[0];
    assert_eq!(source.name, "sim");
    assert!(source.is_live() && source.path().is_none() && source.bytes().is_none());
    let ids: Vec<&str> = source.channels.iter().map(|c| c.id().as_str()).collect();
    assert_eq!(ids, ["sim/a", "sim/b", "sim/c"]);
    let traces: Vec<usize> = ids
        .iter()
        .map(|path| state.display(&channel_id(path)).unwrap().trace)
        .collect();
    assert_eq!(traces, [0, 1, 2]);
    let plots: Vec<usize> = state
        .views()
        .iter()
        .filter_map(|view| view.kind.plot())
        .map(|plot| plot.channels.len())
        .filter(|count| *count > 0)
        .collect();
    assert_eq!(plots, [3], "one plot for the empty unit");
    let time = state.time().unwrap();
    assert_eq!(*time.extent(), at(10)..=at(14));
    assert_eq!(
        *time.visible(),
        at(10)..=at(14),
        "the first source shows whole"
    );
    assert_eq!(source.rows, 5);
    assert!(source.live_info().unwrap().connected);
}

#[test]
fn a_channel_with_no_sample_yet_is_allowed() {
    let mut state = connected();
    samples(&mut state, 1, vec![batch(1, 0, 3)]);
    assert_eq!(lengths(&state), [0, 3, 0]);
    assert!(state.display(&channel_id("sim/a")).is_some());
}

#[test]
fn later_batches_append_in_place_and_keep_the_numeric_view_built() {
    let mut state = connected();
    samples(&mut state, 1, vec![batch(0, 0, 100)]);
    let key = channel_id("sim/a");
    assert!(state.channel(&key).unwrap().numeric().is_some());
    assert!(state.channel(&key).unwrap().numeric_built());
    samples(&mut state, 1, vec![batch(0, 100, 50)]);
    let channel = state.channel(&key).unwrap();
    assert_eq!(channel.len(), 150);
    assert!(
        channel.numeric_built(),
        "the view built before is still built"
    );
    assert_eq!(state.sources()[0].rows, 150);
}

#[test]
fn a_batch_before_the_channels_last_time_is_refused_and_counted() {
    let mut state = connected();
    samples(&mut state, 1, vec![batch(0, 100, 10)]);
    let before = lengths(&state);
    samples(&mut state, 1, vec![batch(0, 50, 20)]);
    assert_eq!(lengths(&state), before, "nothing changed");
    let info = state.sources()[0].live_info().unwrap();
    assert_eq!(info.refused, 20);
    assert_eq!(info.out_of_order(), 20);
    samples(&mut state, 1, vec![batch(0, 110, 5)]);
    assert_eq!(lengths(&state)[0], 15, "later ones are still taken");
}

#[test]
fn a_live_channel_is_never_cloned_across_many_batches() {
    let mut state = connected();
    samples(&mut state, 1, vec![batch(0, 0, 100)]);
    let key = channel_id("sim/a");
    let address = |state: &AppState| {
        state
            .channel(&key)
            .unwrap()
            .numeric()
            .map(|numeric| std::ptr::from_ref(numeric) as usize)
    };
    let first = address(&state).unwrap();
    for step in 1..200_i64 {
        samples(&mut state, 1, vec![batch(0, step * 100, 100)]);
        assert_eq!(
            address(&state),
            Some(first),
            "the numeric view was copied at batch {step}"
        );
    }
}

#[test]
fn a_source_the_views_were_arranged_for_opens_no_plot_of_its_own() {
    use crate::state::views::View;
    let members = |state: &AppState| -> Vec<(String, usize)> {
        let of = |view: &View| Some((view.title.clone(), view.kind.channels()?.len()));
        state.views().iter().filter_map(of).collect()
    };
    let connect = |state: &mut AppState, n: u64, name: &str| {
        start(state, n, name);
        layout(state, n, &["a", "b", "c"]);
        let batches = (0..3).map(|channel| batch(channel, 0, 10)).collect();
        samples(state, n, batches);
    };
    // A workspace whose one plot, with a name of its own, holds one channel.
    let mut state = AppState::default();
    let view = state.views().active().id;
    state.views.set_title(view, "Ascent".to_owned());
    state.views.set_member(view, &channel_id("sim/b"), true);
    connect(&mut state, 1, "sim");
    assert_eq!(members(&state), [("Ascent".to_owned(), 1)]);
    assert_eq!(state.displays().count(), 3, "each has its color in Sources");
    // Another source is new to it: its channels get a plot, and leave the one
    // that was made for something else alone.
    connect(&mut state, 2, "other");
    let two = [("Ascent".to_owned(), 1), ("Plot 2".to_owned(), 3)];
    assert_eq!(members(&state), two);
}

#[test]
fn a_source_that_would_pass_the_channel_cap_after_its_layout_is_refused_at_its_first_samples() {
    use crate::state::display::ChannelDisplay;
    use crate::workspace_file::MAX_CHANNELS;
    let mut state = AppState::default();
    start(&mut state, 1, "sim");
    assert_eq!(layout(&mut state, 1, &["a", "b", "c"]), LiveReply::Continue);
    // Between the layout and the first samples another source fills the
    // room, so the layout check no longer holds.
    for n in 0..MAX_CHANNELS - 2 {
        state
            .display
            .insert(channel_id(&format!("fill/c{n}")), ChannelDisplay::new(0));
    }
    assert_eq!(
        samples(&mut state, 1, vec![batch(0, 0, 1)]),
        LiveReply::Stop
    );
    assert!(state.sources().is_empty(), "no source was made");
    assert!(state.notices()[0].text.contains("more channels"));
}

/// Starts connection `n` as `base` with `count` channels named `c0`, `c1`, …
/// and gives it one sample, so its source exists.
fn wide_source(state: &mut AppState, n: u64, base: &str, count: usize) {
    start(state, n, base);
    let names: Vec<String> = (0..count).map(|i| format!("c{i}")).collect();
    let _ = layout(state, n, &names);
    let _ = samples(state, n, vec![batch(0, 0, 1)]);
}

#[test]
fn a_live_source_past_the_last_plots_cap_stays_out_and_the_workspace_reopens() {
    use crate::state::views::{MAX_VIEWS, MAX_VIEW_CHANNELS};
    use crate::state::Intent;
    use crate::workspace_file::WorkspaceDocument;
    let mut state = AppState::default();
    for _ in 1..MAX_VIEWS {
        state.apply(Intent::add_plot());
    }
    // At the most views every channel joins the last plot: sixteen sources
    // of 256 fill it, and 32 more of the next one stay out.
    for n in 0..16 {
        wide_source(&mut state, n + 1, &format!("s{n}"), MAX_LIVE_CHANNELS);
    }
    assert!(state.notices().is_empty(), "{:?}", state.notices());
    wide_source(&mut state, 99, "two", 32);
    let widest = state
        .views()
        .iter()
        .filter_map(|view| view.kind.channels())
        .map(<[ChannelId]>::len)
        .max();
    assert_eq!(widest, Some(MAX_VIEW_CHANNELS));
    assert_eq!(
        state.notices().last().map(|notice| notice.text.as_str()),
        Some("32 channels of two are not in any plot: the last plot is full.")
    );
    let saved = WorkspaceDocument::capture(&state).to_json();
    assert!(
        WorkspaceDocument::from_json(&saved).is_ok(),
        "the saved workspace opens again"
    );
}

#[test]
fn a_live_source_does_not_use_up_the_room_for_recordings() {
    let mut state = connected();
    let _ = samples(&mut state, 1, vec![batch(0, 0, 5)]);
    assert_eq!(live_sources(&state).len(), 1);
    assert_eq!(
        state.recordings_held(),
        0,
        "a live source is not a recording"
    );
}

#[test]
fn samples_older_than_the_sources_last_are_left_out_and_counted_after_a_reconnect() {
    let mut state = connected();
    let _ = samples(
        &mut state,
        1,
        vec![batch(0, 100, 5), batch(1, 100, 5), batch(2, 100, 5)],
    );
    end(&mut state, 1);
    start(&mut state, 2, "sim");
    let _ = layout(&mut state, 2, &["a", "b", "c"]);
    let _ = samples(&mut state, 2, vec![batch(0, 0, 5)]);
    assert_eq!(lengths(&state)[0], 5, "nothing older was added");
    let info = live_sources(&state)[0].live_info().unwrap();
    assert_eq!(info.out_of_order(), 5);
    let _ = samples(&mut state, 2, vec![batch(0, 200, 3)]);
    assert_eq!(lengths(&state)[0], 8, "newer samples are appended");
}

#[test]
fn a_live_source_with_units_opens_one_plot_per_unit() {
    let mut state = AppState::default();
    start(&mut state, 1, "bd");
    layout_with_units(
        &mut state,
        1,
        &["lat", "jit", "load", "plain"],
        &[Some("ns"), Some("ns"), Some("%"), None],
    );
    let _ = samples(
        &mut state,
        1,
        (0..4).map(|channel| batch(channel, 0, 3)).collect(),
    );
    let source = live_sources(&state)[0];
    let units: Vec<Option<&str>> = source.channels.iter().map(Channel::unit).collect();
    assert_eq!(units, [Some("ns"), Some("ns"), Some("%"), None]);
    let mut grouped = plots(&state);
    grouped.sort();
    assert_eq!(
        grouped,
        [
            vec!["bd/lat".to_owned(), "bd/jit".to_owned()],
            vec!["bd/load".to_owned()],
            vec!["bd/plain".to_owned()],
        ],
        "one plot per unit, the unitless channel alone"
    );
}

#[test]
fn a_source_without_units_still_opens_one_plot() {
    let mut state = connected();
    let _ = samples(&mut state, 1, (0..3).map(|c| batch(c, 0, 3)).collect());
    assert_eq!(plots(&state).len(), 1);
    assert_eq!(plots(&state)[0].len(), 3);
}

#[test]
fn a_live_channel_has_the_header_text_as_its_label_and_the_segment_as_its_id() {
    let mut state = AppState::default();
    start(&mut state, 1, "bd");
    let _ = state.receive_live(LiveEvent::Layout {
        id: id(1),
        layout: Layout {
            channels: ChannelNames {
                names: vec!["temp_sensor".to_owned(), "ch2".to_owned()],
                labels: vec!["Temp Sensor".to_owned(), "ch2".to_owned()],
                units: vec![None; 2],
            },
            descriptions: None,
        },
    });
    let _ = samples(&mut state, 1, vec![batch(0, 0, 3), batch(1, 0, 3)]);
    let source = live_sources(&state)[0];
    let ids: Vec<&str> = source.channels.iter().map(|c| c.id().as_str()).collect();
    let labels: Vec<&str> = source.channels.iter().map(Channel::label).collect();
    assert_eq!(ids, ["bd/temp_sensor", "bd/ch2"]);
    assert_eq!(labels, ["Temp Sensor", "ch2"]);
}

#[test]
fn a_device_files_kinds_make_state_on_off_and_number_channels_with_their_limits() {
    let mut state = AppState::default();
    typed_layout(&mut state, 1, typed_descriptions());
    samples(
        &mut state,
        1,
        vec![
            values_batch(0, 0, &[0.0, 1.0, 2.0, 0.0, 7.0]),
            values_batch(1, 0, &[0.0, 1.0, 3.0, 1.0, 0.0]),
            values_batch(2, 0, &[100.0, 200.0, 6_000.0, 300.0, 400.0]),
        ],
    );
    let mode = typed_channel_of(&state, "mode");
    assert_eq!(
        mode.kind(),
        ChannelKind::State(Arc::from(mode.state_labels().unwrap()))
    );
    assert_eq!(
        mode.state_labels().unwrap(),
        ["IDLE", "MASKED", "BUSY", "#3", "#4", "#5", "#6", "#7"]
    );
    assert_eq!(mode.len(), 5);
    let button = typed_channel_of(&state, "btn");
    assert_eq!(button.kind(), ChannelKind::Boolean);
    assert_eq!(button.len(), 4, "the 3 is left out with its time");
    let latency = typed_channel_of(&state, "lat");
    assert_eq!(latency.kind(), ChannelKind::Number);
    assert_eq!(latency.unit(), Some("ns"));
    assert_eq!(
        latency.meta().warning,
        Some(octant_origin::Limits::new(None, Some(5_000.0)).unwrap())
    );
    assert_eq!(
        latency.meta().range,
        Some(octant_origin::Limits::range(0.0, 30_000.0).unwrap())
    );
    let info = state.sources()[0].live_info().unwrap();
    assert_eq!(info.rejected, 1, "one value the kind does not allow");
}

#[test]
fn a_source_with_no_device_file_stays_all_floats() {
    let mut state = connected();
    samples(&mut state, 1, vec![batch(0, 0, 5)]);
    for path in ["sim/a", "sim/b", "sim/c"] {
        assert_eq!(
            state.channel(&channel_id(path)).unwrap().kind(),
            ChannelKind::Number
        );
    }
    assert_eq!(state.sources()[0].live_info().unwrap().rejected, 0);
}

#[test]
fn a_state_whose_labels_grew_takes_later_batches_with_the_grown_labels() {
    let mut state = AppState::default();
    typed_layout(&mut state, 1, typed_descriptions());
    samples(&mut state, 1, vec![values_batch(0, 0, &[0.0, 5.0])]);
    samples(&mut state, 1, vec![values_batch(0, 10, &[2.0, 3.0, 9.0])]);
    let mode = typed_channel_of(&state, "mode");
    assert_eq!(mode.len(), 5);
    assert_eq!(mode.state_labels().unwrap().len(), 10);
    assert_eq!(mode.state_labels().unwrap()[9], "#9");
    assert_eq!(state.sources()[0].live_info().unwrap().rejected, 0);
}

#[test]
fn typed_live_channels_group_into_the_discrete_plot_and_export_with_their_labels() {
    let mut state = AppState::default();
    typed_layout(&mut state, 1, typed_descriptions());
    samples(
        &mut state,
        1,
        vec![
            values_batch(0, 0, &[0.0, 2.0, 7.0]),
            values_batch(1, 0, &[0.0, 1.0, 1.0]),
            values_batch(2, 0, &[1.0, 2.0, 3.0]),
        ],
    );
    let mut grouped = plots(&state);
    grouped.sort();
    assert_eq!(
        grouped,
        [
            vec!["dev/lat".to_owned()],
            vec!["dev/mode".to_owned(), "dev/btn".to_owned()],
        ],
        "the number in a plot of its own, the state and the on/off in the discrete one"
    );
    let channels: Vec<Channel> = ["mode", "btn", "lat"]
        .iter()
        .map(|name| typed_channel_of(&state, name))
        .collect();
    let mut text = Vec::new();
    let refs: Vec<&Channel> = channels.iter().collect();
    octant_origin::csv::export(&refs, None, &mut text, &mut |_, _| true).unwrap();
    let text = String::from_utf8(text).unwrap();
    assert!(text.contains("BUSY"), "{text}");
    assert!(text.contains("#7"), "{text}");
}

#[test]
fn a_board_that_sent_no_header_is_said_once_when_a_view_holds_its_channels() {
    let mut state = workspace_of_a_named_board();
    start(&mut state, 1, "bd");
    layout(&mut state, 1, &["ch1", "ch2"]);
    assert!(state.notices().is_empty(), "no source before samples");
    let _ = samples(&mut state, 1, vec![batch(0, 0, 3), batch(1, 0, 3)]);
    let told: Vec<_> = state.notices().iter().map(|n| n.text.clone()).collect();
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        told[0],
        "bd sent no header, so its channels are named ch1 to ch2 and this workspace's bd channels are missing. Connect it with its device file, or have the device send its header."
    );
    assert_eq!(state.notices()[0].level, NoticeLevel::Info);
    assert_eq!(
        state.missing_text(&channel_id("bd/lat")),
        "missing: bd sent no header"
    );
    // More samples and the late header do not say it again.
    let _ = samples(&mut state, 1, vec![batch(0, 3, 3), batch(1, 3, 3)]);
    let _ = state.receive_live(LiveEvent::Relabel {
        id: id(1),
        channels: named(&["lat", "load"]),
    });
    assert_eq!(state.notices().len(), 1);
    assert_eq!(state.missing_text(&channel_id("bd/lat")), "missing");
    assert_eq!(state.missing_text(&channel_id("other/x")), "missing");
}

#[test]
fn no_notice_is_shown_when_no_view_holds_a_channel_of_a_board_that_sent_no_header() {
    let mut state = AppState::default();
    start(&mut state, 1, "bd");
    layout(&mut state, 1, &["ch1", "ch2"]);
    let _ = samples(&mut state, 1, vec![batch(0, 0, 3), batch(1, 0, 3)]);
    assert!(state.notices().is_empty(), "{:?}", state.notices());
}
