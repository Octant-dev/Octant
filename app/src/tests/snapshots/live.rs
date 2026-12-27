//! # Snapshots of Live Sources
//!
//! Live sources made of events, with no threads, so that they are the same
//! every run: their rows, their plots, their hover and their menu.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/snapshots/live.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Test | Baseline | What it shows |
//! |---|---|---|
//! | `a_live_source_matches_baseline` | `octant_live_sources.png` | 1920 × 1080 at 100 %, a connected simulator source injected as events: the link's state, Disconnect, the sample count, four channels in one plot, the Live selector, the top bar's live item |
//! | `a_live_source_with_units_matches_baseline` | `octant_live_units.png` | 1920 × 1080 at 100 %, the firmware's thirteen channels with their units from a live header: one plot per unit (the unitless sines, ns, %, C, cycles, count), the five states in a tab, the units in the Sources list |
//! | `a_locked_udp_source_matches_baseline` | `octant_live_udp_locked.png` | 1920 × 1080 at 100 %, a UDP source that has locked to its sender: the second line of its row reads `600 samples · 100 Hz · from 127.0.0.1` |
//! | `a_reconnected_source_matches_baseline` | `octant_live_reconnected.png` | 1920 × 1080 at 100 %, a UDP source disconnected and connected again: one `pressure` trace with 3 s, 4 s with no samples (the line breaks there and the stretch is hatched `no data`) and 3 s more, the row Receiving again, the source named `udp_5000` once |
//! | `a_following_live_plot_matches_baseline` | `octant_live_follow.png` | 1920 × 1080 at 100 %, 30 s of a live source following the newest 10 s: Live 10 s chosen, Receiving 100 Hz in the top bar |
//! | `a_paused_live_plot_matches_baseline` | `octant_live_paused.png` | the same after a pan back: following paused, Resume shown |
//! | `a_followed_plot_after_a_zoom_out_matches_baseline` | `octant_live_follow_zoomed.png` | 1920 × 1080 at 100 %, following after a zoom out: the newest 20 s, the custom length `20 s` selected between `10 min` and `All` |
//! | `a_connection_before_its_first_data_matches_baseline` | `octant_live_connecting.png` | 1920 × 1080 at 100 %, a UDP connection nothing has arrived on, in an empty session: its row (Connecting, `udp_5000`, Disconnect, `UDP port 5000 · waiting for data`), no empty state, `Live: Connecting` in the top bar |
//! | `a_long_live_name_matches_baseline` | `octant_live_long_name.png` | 1920 × 1080 at 100 %, a live source named `udp_5000_bench_rig_controller` with 12 345 678 samples at the default panel width: the name cut with an ellipsis, the link word and Disconnect whole, the count and rate on the line under it |
//! | `a_stale_live_source_matches_baseline` | `octant_live_stale.png` | a source whose samples stopped: Stale in amber in its row and the top bar |
//! | `a_board_that_sent_no_header_says_why_its_channels_are_missing_and_matches_baseline` | `octant_shell_no_header.png` | 1920 × 1080 at 100 %, a workspace of a board opened while the board is connected without a header: a plot and a readouts view whose channels read `missing: bd sent no header`, and the notice that says what to do |
//! | `the_link_health_hover_shows_the_clock_diagnostics_and_matches_baseline` | `octant_live_hover_clock.png` | the hover of a source whose device clock runs 35 ppm fast |
//! | `the_source_menu_offers_to_remember_a_serial_device_and_matches_baseline` | `octant_live_remember_menu.png` | the menu of a serial source's name |
//! | `a_live_source_with_typed_channels_matches_baseline` | `live_typed_channels.png` | a state, an on/off and a number channel of one device file |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`]; baselines in `app/tests/snapshots/` |
//! | Used by | `cargo test`; [`super::replay`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::state::app_state::testing::live::live_source_by_hand;
use crate::state::{LinkHealth, LinkState, LiveEvent, LiveId, LiveKind, LoadEvent};
use crate::tests::recorded::line_at;
use crate::workspace_file::WorkspaceDocument;
use eframe::egui;
use egui_kittest::kittest::Queryable;
use octant_origin::ingest::simulator::{channel_name, simulated_value};
use octant_origin::ingest::{ChannelSamples, ClockReport, LiveEnd, LiveStats};
use octant_origin::{ChannelDescription, ChannelKind, Limits};
use std::net::SocketAddr;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// `value` of `channel` at each of `lines`, 100 a second.
fn samples(channel: usize, lines: Range<i64>, value: impl Fn(i64) -> f64) -> ChannelSamples {
    ChannelSamples {
        channel,
        times: lines.clone().map(line_at).collect(),
        values: lines.map(value).collect(),
    }
}

/// `line` of the simulator's `channel`.
pub(super) fn simulated(channel: usize, line: i64) -> f64 {
    simulated_value(1, channel, u64::try_from(line).unwrap())
}

/// The counters of a source that has sent `samples`.
fn counted(samples: u64) -> LiveStats {
    let mut stats = LiveStats::default();
    stats.decoder.samples = samples;
    stats
}

/// Says that the connection `id` has counted `stats`, and that its link is
/// `link` at 100 lines a second.
fn report(harness: &mut Harness<'_, OctantApp>, id: LiveId, stats: &LiveStats, link: LinkState) {
    let app = &mut harness.state_mut().state;
    let _ = app.receive_live(LiveEvent::Health { id, stats: *stats });
    let health = LinkHealth {
        state: link,
        rate: 100.0,
    };
    let _ = app.receive_live(LiveEvent::Link { id, health });
}

/// A desktop harness with one live simulator source of four channels and
/// `lines` lines at 100 Hz injected as events (no threads, so the same every
/// run), its link in `link`.
pub(super) fn live_desktop(lines: i64, link: LinkState) -> Harness<'static, OctantApp> {
    live_desktop_named("sim", lines, link)
}

/// [`live_desktop`] with the source named `name`.
fn live_desktop_named(name: &str, lines: i64, link: LinkState) -> Harness<'static, OctantApp> {
    let mut harness = desktop();
    let id = LiveId(0);
    live_source_by_hand(
        &mut harness.state_mut().state,
        id,
        name,
        (LiveKind::Simulator, "the simulator, 100 Hz, 4 channels"),
        layout_of(&[0, 1, 2, 3].map(channel_name)),
        (0..4)
            .map(|channel| samples(channel, 0..lines, |line| simulated(channel, line)))
            .collect(),
    );
    let count = u64::try_from(lines * 4).unwrap();
    report(&mut harness, id, &counted(count), link);
    harness.run();
    harness
}

/// A connected simulator source: four channels of one live source in a plot,
/// its row with the link's state and the Disconnect button, the Live selector
/// in the timeline and the live item in the top bar.
#[test]
fn a_live_source_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = live_desktop(600, LinkState::Receiving);
    assert_matches(&mut harness, "octant_live_sources");
}

/// The firmware's thirteen channels with their units, as a live header would
/// give them: one plot per unit (ns, %, C, cycles, count, state, and the
/// unitless sines), the Sources row, the legend of each plot.
#[test]
fn a_live_source_with_units_matches_baseline() {
    // name, unit, centre, swing
    let channels: [(&str, Option<&str>, f64, f64); 13] = [
        ("sine", None, 0.0, 1.0),
        ("cosine", None, 0.0, 1.0),
        ("latency", Some("ns"), 1_200.0, 90.0),
        ("jitter", Some("ns"), 150.0, 40.0),
        ("load", Some("%"), 42.0, 18.0),
        ("temp", Some("C"), 51.0, 4.0),
        ("cycles", Some("cycles"), 3_000_000.0, 1_500.0),
        ("seq", Some("count"), 5_000.0, 400.0),
        ("led_a", Some("state"), 0.5, 0.5),
        ("led_b", Some("state"), 0.5, 0.5),
        ("led_c", Some("state"), 0.5, 0.5),
        ("led_d", Some("state"), 0.5, 0.5),
        ("fault", Some("state"), 0.0, 0.0),
    ];
    let columns = channels.iter().enumerate();
    let columns = columns.map(|(channel, (_, unit, centre, swing))| {
        samples(channel, 0..600, |line| {
            let wave = (line as f64 / 40.0 + channel as f64).sin();
            if *unit == Some("state") {
                // A state is 0 or 1; the last never changes.
                f64::from(wave > 0.0 && *swing > 0.0)
            } else {
                centre + swing * wave
            }
        })
    });
    let _guard = renderer_guard();
    let mut harness = desktop();
    let id = LiveId(0);
    live_source_by_hand(
        &mut harness.state_mut().state,
        id,
        "serial_COM5",
        (LiveKind::Serial, "COM5, 115200 8N1"),
        Layout {
            channels: named_with_units(&channels.map(|c| c.0), &channels.map(|c| c.1)),
            descriptions: None,
        },
        columns.collect(),
    );
    report(&mut harness, id, &counted(600 * 13), LinkState::Receiving);
    harness.run();
    assert_matches(&mut harness, "octant_live_units");
}

/// Connection `id` on UDP port 5000 gives the simulator's `pressure` for
/// `lines`.
fn pressure_over_udp(harness: &mut Harness<'_, OctantApp>, id: LiveId, lines: Range<i64>) {
    live_source_by_hand(
        &mut harness.state_mut().state,
        id,
        "udp_5000",
        (LiveKind::Udp, "UDP port 5000"),
        layout_of(&["pressure"]),
        vec![samples(0, lines, |line| simulated(1, line))],
    );
}

/// A UDP source that has locked to its sender: the second line of its row
/// ends with `from 127.0.0.1`.
#[test]
fn a_locked_udp_source_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    let id = LiveId(0);
    pressure_over_udp(&mut harness, id, 0..600);
    let stats = LiveStats {
        sender: Some(SocketAddr::from(([127, 0, 0, 1], 49_152))),
        ..counted(600)
    };
    report(&mut harness, id, &stats, LinkState::Receiving);
    harness.run();
    assert_matches(&mut harness, "octant_live_udp_locked");
}

/// A UDP source that was disconnected and connected again: one trace of
/// `pressure` with the 4 s the link was down (the line breaks there and the
/// stretch is hatched `no data`), the source's row connected again.
#[test]
fn a_reconnected_source_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    let (first, second) = (LiveId(0), LiveId(1));
    pressure_over_udp(&mut harness, first, 0..300);
    report(&mut harness, first, &counted(300), LinkState::Receiving);
    let _ = harness.state_mut().state.receive_live(LiveEvent::Ended {
        id: first,
        end: LiveEnd::Stopped,
    });
    // 4 s of nothing, then 3 s more.
    pressure_over_udp(&mut harness, second, 700..1_000);
    report(&mut harness, second, &counted(300), LinkState::Receiving);
    harness.run();
    assert_matches(&mut harness, "octant_live_reconnected");
}

/// A live plot following the newest 10 seconds of 30: the Live selector with
/// 10 s chosen, the top bar saying Receiving and the rate.
#[test]
fn a_following_live_plot_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = live_desktop(3_000, LinkState::Receiving);
    harness
        .state_mut()
        .state
        .apply(Intent::SetFollow(Some(Duration::from_secs(10))));
    harness.run();
    assert_matches(&mut harness, "octant_live_follow");
}

/// The same after the user panned back: following paused, Resume shown.
#[test]
fn a_paused_live_plot_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = live_desktop(3_000, LinkState::Receiving);
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetFollow(Some(Duration::from_secs(10))));
    state.apply(Intent::Pan {
        view: ViewId(1),
        shift: -8_000_000_000,
    });
    harness.run();
    assert_matches(&mut harness, "octant_live_paused");
}

/// A source whose samples stopped: Stale in amber in its row and in the
/// top bar.
#[test]
fn a_stale_live_source_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = live_desktop(600, LinkState::Stale);
    assert_matches(&mut harness, "octant_live_stale");
}

/// A source whose name does not fit the panel, with twelve million samples:
/// the name is cut with an ellipsis, and the link word, Disconnect and the
/// count line (under the name) all stay whole and apart.
#[test]
fn a_long_live_name_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness =
        live_desktop_named("udp_5000_bench_rig_controller", 600, LinkState::Receiving);
    harness.state_mut().state.set_source_rows(0, 12_345_678);
    harness.run();
    assert_matches(&mut harness, "octant_live_long_name");
}

/// A UDP connection that nothing has arrived on, in an empty session: its row
/// at the top of the Sources panel (Connecting, the name, Disconnect, and
/// `UDP port 5000 · waiting for data`), no welcome page, and `Live: Connecting`
/// in the top bar.
#[test]
fn a_connection_before_its_first_data_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    let _ = harness.state_mut().state.receive_live(LiveEvent::Started {
        id: LiveId(0),
        name: "udp_5000".to_owned(),
        kind: LiveKind::Udp,
        description: "UDP port 5000".to_owned(),
    });
    harness.run();
    assert_matches(&mut harness, "octant_live_connecting");
}

/// Following after a zoom out of the 10 s: the window is the newest 20 s of
/// 30, still following (no Resume), and the Live selector shows the length the
/// zoom made, `20 s`, selected, between `10 min` and `All`.
#[test]
fn a_followed_plot_after_a_zoom_out_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = live_desktop(3_000, LinkState::Receiving);
    let around = *harness.state().state.time().unwrap().extent().end();
    harness.state_mut().state.apply(Intent::Zoom {
        view: ViewId(1),
        factor: 2.0,
        around,
    });
    harness.run();
    assert_matches(&mut harness, "octant_live_follow_zoomed");
}

/// A desktop with a serial source of two channels that has counted `stats`.
fn serial_desktop(stats: &LiveStats) -> Harness<'static, OctantApp> {
    let mut harness = desktop();
    let id = LiveId(0);
    let count = |line: i64| line as f64;
    live_source_by_hand(
        &mut harness.state_mut().state,
        id,
        "serial_com5",
        (LiveKind::Serial, "COM5, 115200 8N1"),
        Layout {
            channels: named_with_units(&["seq", "lat"], &[None, Some("ns")]),
            descriptions: None,
        },
        vec![samples(0, 0..50, count), samples(1, 0..50, count)],
    );
    report(&mut harness, id, stats, LinkState::Receiving);
    harness.run();
    harness
}

/// The hover of a live serial source whose device clock runs 35 ppm fast and
/// 3.2 ms behind the arrivals, with the jitter of the arrivals: the line the
/// clock diagnostics add.
#[test]
fn the_link_health_hover_shows_the_clock_diagnostics_and_matches_baseline() {
    let _guard = renderer_guard();
    let clock = ClockReport {
        drift_ppb: Some(35_000),
        offset_ns: Some(3_200_000),
        jitter_p99_ns: Some(4_100_000),
        windows: 30,
        device_clock: true,
        forward_restarts: 0,
    };
    let mut harness = serial_desktop(&LiveStats {
        clock,
        ..counted(100)
    });
    let row = harness.get_by_label("serial_com5").rect();
    for x in (20_i16..=300).step_by(20) {
        harness.hover_at(egui::pos2(f32::from(x), row.center().y));
        harness.run_steps(6);
        if harness.query_by_label_contains("Device clock").is_some() {
            break;
        }
    }
    harness.get_by_label_contains("Device clock 35 ppm fast");
    assert_matches(&mut harness, "octant_live_hover_clock");
}

/// The menu of a serial source's name: Remember this device, the devices
/// folder, and the rest of the name menu.
#[test]
fn the_source_menu_offers_to_remember_a_serial_device_and_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = serial_desktop(&LiveStats::default());
    harness.get_by_label("serial_com5").click_secondary();
    harness.run();
    assert_matches(&mut harness, "octant_live_remember_menu");
}

/// What the typed board's device file says of its three channels: `mode` is a
/// state, `btn` is on or off, `lat` is a number with a warning limit.
pub(super) fn typed_descriptions() -> Vec<ChannelDescription> {
    let states = ["IDLE", "MASKED", "BUSY"].map(str::to_owned);
    vec![
        ChannelDescription {
            kind: ChannelKind::State(Arc::from(states)),
            ..ChannelDescription::default()
        },
        ChannelDescription {
            kind: ChannelKind::Boolean,
            ..ChannelDescription::default()
        },
        ChannelDescription {
            warning: Some(Limits::new(None, Some(5_000.0)).unwrap()),
            ..ChannelDescription::default()
        },
    ]
}

/// The channels of the typed board, with their units.
pub(super) const TYPED: [(&str, Option<&str>); 3] =
    [("mode", None), ("btn", None), ("lat", Some("ns"))];

/// `line` of the typed board's `channel`: the mode steps every 75 lines, the
/// button every 40, the latency is a sine.
pub(super) fn typed_value(channel: usize, line: i64) -> f64 {
    match channel {
        0 => ((line / 75) % 3) as f64,
        1 => ((line / 40) % 2) as f64,
        _ => 2_000.0 + 1_500.0 * (line as f64 / 40.0).sin(),
    }
}

/// A desktop with the typed live source `name` and 600 lines of it.
pub(super) fn typed_live_desktop(name: &str) -> Harness<'static, OctantApp> {
    let mut harness = desktop();
    let id = LiveId(0);
    live_source_by_hand(
        &mut harness.state_mut().state,
        id,
        name,
        (LiveKind::Simulator, "a board, 100 Hz, 3 channels"),
        Layout {
            channels: named_with_units(&TYPED.map(|c| c.0), &TYPED.map(|c| c.1)),
            descriptions: Some(typed_descriptions()),
        },
        (0..3)
            .map(|channel| samples(channel, 0..600, |line| typed_value(channel, line)))
            .collect(),
    );
    report(&mut harness, id, &counted(600 * 3), LinkState::Receiving);
    harness.run();
    harness
}

/// A live source whose device file typed its channels: the state and on/off
/// channels are labelled rows.
#[test]
fn a_live_source_with_typed_channels_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = typed_live_desktop("board");
    assert_matches(&mut harness, "live_typed_channels");
}

/// A workspace of a board whose header named its channels, opened while the
/// board is connected without one: its channels are `ch1` and `ch2`, the
/// views' are missing and say why, and one notice says what to do.
#[test]
fn a_board_that_sent_no_header_says_why_its_channels_are_missing_and_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    let channels = ["bd/lat", "bd/mode"];
    let document = serde_json::json!({
        "format_version": 1,
        "sources": [],
        "channels": channels
            .iter()
            .enumerate()
            .map(|(trace, id)| serde_json::json!({ "id": id, "trace": trace }))
            .collect::<Vec<_>>(),
        "views": [
            { "id": 1, "title": "Plot 1", "kind": "plot", "channels": channels },
            { "id": 2, "title": "Readouts 2", "kind": "readouts", "channels": channels },
        ],
        "active_view": 1,
    });
    let state = &mut harness.state_mut().state;
    state.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/w/board.octant"),
        document: Box::new(WorkspaceDocument::from_json(&document.to_string()).unwrap()),
    });
    let count = |line: i64| line as f64;
    live_source_by_hand(
        state,
        LiveId(0),
        "bd",
        (LiveKind::Serial, "COM5, 115200 8N1"),
        layout_of(&["ch1", "ch2"]),
        vec![samples(0, 0..20, count), samples(1, 0..20, count)],
    );
    harness.run();
    assert_matches(&mut harness, "octant_shell_no_header");
}
