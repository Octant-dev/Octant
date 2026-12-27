//! # Snapshots of the Other Views
//!
//! Readout cards, the table, the XY view, the alerts and the measurements under
//! a plot.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/snapshots/views.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Test | Baseline | What it shows |
//! |---|---|---|
//! | `a_measurement_table_matches_baseline` | `octant_shell_measurements.png` | 1920 × 1080 at 100 %, one plot of a number, an on/off and a state channel with both cursors set: the table under it, a section for each kind, by time |
//! | `readout_cards_match_baseline` | `octant_shell_readouts.png` | 1920 × 1080 at 100 %, `bench_run.csv` and the first pressure of `hop_test.csv`: the bench's plot above, a readouts view of six cards below (the valve, the mode, two numbers, a flow and a pressure), pointer not over a plot |
//! | `limit_cards_match_baseline` | `octant_shell_limit_cards.png` | 1920 × 1080 at 100 %, three recordings that say their limits (a warning above 50, an alarm above 80, a range of 0 to 100), a channel of each at 30, 60 and 90: nine cards, the first recording's as numbers, the second's as gauges and the third's as bars, each normal, amber and red |
//! | `large_cards_match_baseline` | `octant_shell_large_cards.png` | 1920 × 1080 at 100 %, a readouts view that fills the dock, three tall cards in a row (a number, a gauge, a bar): the number inside the arc, the bar under its number |
//! | `table_matches_baseline` | `octant_shell_table.png` | 1920 × 1080 at 100 %, a table under a plot: a row for each distinct time, an empty cell, the row at cursor A highlighted and a pressure past its warning limit in amber |
//! | `alerts_match_baseline` | `octant_shell_alerts.png` | 1920 × 1080 at 100 %, a list of alerts under a plot of the channels they are of: some acknowledged, the others counted in the top bar, and all of them marked on the plot and the timeline |
//! | `xy_points_match_baseline` | `octant_shell_xy_points.png` | 1920 × 1080 at 100 %, a Lissajous figure of 600 pairs under a plot: a dot for each pair in the channel's colour, ticks and labels on both axes, equal aspect |
//! | `xy_lines_match_baseline` | `octant_shell_xy_lines.png` | the same pairs as a line |
//! | `xy_density_matches_baseline` | `octant_shell_xy_density.png` | 150 000 pairs of the same kind: a density, each pixel's count in the channel's colour |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`]; baselines in `app/tests/snapshots/` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::state::limits::LimitSet;
use crate::state::views::{
    AlertsView, CardStyle, ReadoutsLook, ReadoutsView, TableView, XyStyle, XyView,
};
use crate::state::{CursorId, SplitAxis, ViewKind};
use crate::tests::alerts::{limit, rig};
use crate::tests::arrange::{add_beside, add_cards, hide, place_cursor, show};
use crate::tests::limits::limited;
use crate::tests::measure::{place, recording};
use octant_origin::{ChannelId, Limits};
use std::fmt::Write as _;

/// The readout cards: the bench recording's plot above and a readouts view of
/// six channels below, each card at its channel's last sample.
#[test]
fn readout_cards_match_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    open_in_one_plot(
        &mut harness,
        vec![fixture("bench_run.csv"), fixture("hop_test.csv")],
    );
    let state = &harness.state().state;
    let plot = state
        .views()
        .get(ViewId(1))
        .and_then(|view| view.kind.plot());
    let in_plot = plot.unwrap().channels.clone();
    let ids = in_plot.iter().map(ChannelId::as_str);
    let hop: Vec<&str> = ids.filter(|id| id.starts_with("hop_test/")).collect();
    hide(&mut harness, ViewId(1), &hop);
    add_cards(
        &mut harness,
        &[
            "bench_run/chamber_pressure",
            "bench_run/chamber_temperature",
            "bench_run/feed_flow",
            "bench_run/valve_open",
            "bench_run/mode",
            "hop_test/p1",
        ],
    );
    harness.run();
    assert_matches(&mut harness, "octant_shell_readouts");
}

/// A bar chart of two recordings: a scale for each unit, a bar past its alarm
/// limit in red, a value below zero, and an on/off channel as its word.
#[test]
fn a_bar_chart_matches_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-bar-chart");
    let mut harness = desktop();
    let motors = "time_s,front left [rpm],front right [rpm],rear left [rpm],rear right [rpm],pitch [deg],roll [deg],armed\n\
                  0,0,0,0,0,0,0,false\n1,5120,5044,4710,6120,-3.5,1.25,true\n";
    drop_files(&mut harness, vec![folder.file("motors.csv", motors)]);
    wait_for_loads(&mut harness);
    let kind = ViewKind::Readouts(ReadoutsView {
        look: ReadoutsLook::Chart,
        ..ReadoutsView::default()
    });
    let chart = add_beside(&mut harness, SplitAxis::Column, kind);
    let state = &harness.state().state;
    let channels = state.sources()[0].channels.iter();
    let ids: Vec<ChannelId> = channels.map(|channel| channel.id().clone()).collect();
    let ids: Vec<&str> = ids.iter().map(ChannelId::as_str).collect();
    show(&mut harness, chart, &ids);
    let limits = LimitSet {
        warning: Limits::new(None, Some(5_500.0)).ok(),
        alarm: Limits::new(None, Some(6_000.0)).ok(),
        ..LimitSet::default()
    };
    for id in &ids[..4] {
        harness.state_mut().state.apply(Intent::SetChannelLimits {
            channel: ChannelId::parse(id).unwrap(),
            limits: Some(limits),
        });
    }
    harness.run();
    assert_matches(&mut harness, "octant_shell_bar_chart");
}

/// Shows the channel `id` as a card of `style` in `view`.
fn show_card(harness: &mut Harness<'_, OctantApp>, view: ViewId, id: &str, style: CardStyle) {
    show(harness, view, &[id]);
    harness.state_mut().state.apply(Intent::SetCardStyle {
        view,
        channel: ChannelId::parse(id).unwrap(),
        style,
    });
}

/// Cards at each level and in each style: three recordings that say limits (a
/// channel at 30, 60 and 90 against a warning above 50 and an alarm above 80,
/// over a range of 0 to 100), a readouts view of nine cards under their plot,
/// the first source's as numbers, the second's as gauges, the third's as bars.
#[test]
fn limit_cards_match_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-limit-cards");
    let mut harness = desktop();
    drop_files(
        &mut harness,
        vec![
            limited(&folder, "one"),
            limited(&folder, "two"),
            limited(&folder, "three"),
        ],
    );
    wait_for_loads(&mut harness);
    let kind = ViewKind::Readouts(ReadoutsView::default());
    let cards = add_beside(&mut harness, SplitAxis::Column, kind);
    for (source, style) in [
        ("one", CardStyle::Number),
        ("two", CardStyle::Gauge),
        ("three", CardStyle::Bar),
    ] {
        for channel in ["calm", "warm", "hot"] {
            show_card(&mut harness, cards, &format!("{source}/{channel}"), style);
        }
    }
    harness.run();
    assert_matches(&mut harness, "octant_shell_limit_cards");
}

/// Large cards, a size at which their parts once came apart: a readouts
/// view that fills the dock under no plot, three cards in one row (a number,
/// a gauge and a bar), each about 600 points wide and 900 tall: the arc and
/// the bar are in proportion with their numbers, the number is inside the arc,
/// and the bar is under its number.
#[test]
fn large_cards_match_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-large-cards");
    let mut harness = desktop();
    drop_files(&mut harness, vec![limited(&folder, "lim")]);
    wait_for_loads(&mut harness);
    let kind = ViewKind::Readouts(ReadoutsView::default());
    let cards = add_beside(&mut harness, SplitAxis::Column, kind);
    harness
        .state_mut()
        .state
        .apply(Intent::RemoveView(ViewId(1)));
    for (channel, style) in [
        ("calm", CardStyle::Number),
        ("warm", CardStyle::Gauge),
        ("hot", CardStyle::Bar),
    ] {
        show_card(&mut harness, cards, &format!("lim/{channel}"), style);
    }
    harness.run();
    assert_matches(&mut harness, "octant_shell_large_cards");
}

/// A plot with its measurement table: a number, an on/off and a state
/// channel between the two cursors.
#[test]
fn a_measurement_table_matches_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-measure");
    let mut harness = desktop();
    open_in_one_plot(&mut harness, vec![recording(&folder, "m", 0, 0)]);
    place(&mut harness, 10, 640);
    harness.run();
    assert_matches(&mut harness, "octant_shell_measurements");
}

/// A list of alerts, some of them acknowledged, under the plot of their
/// channels, which marks them as the timeline does.
#[test]
fn alerts_match_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-alerts");
    let mut harness = desktop();
    open_in_one_plot(&mut harness, vec![rig(&folder, 200)]);
    limit(&mut harness);
    add_beside(
        &mut harness,
        SplitAxis::Column,
        ViewKind::Alerts(AlertsView::default()),
    );
    let state = &mut harness.state_mut().state;
    let ids: Vec<_> = state.alerts().iter().map(|alert| alert.id()).collect();
    for id in ids.into_iter().take(9) {
        state.apply(Intent::AcknowledgeAlert(id));
    }
    harness.run();
    assert_matches(&mut harness, "octant_shell_alerts");
}

/// The table view: rows at distinct times, an empty cell where a channel has
/// no sample, the row at cursor A highlighted and a pressure past its warning
/// limit in amber, under a plot of the same channels.
#[test]
fn table_matches_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-table");
    let mut harness = desktop();
    let text = "time_ms,pressure [bar],temperature [°C],flow [l/min]
0,1.00,21.4,0.0
100,1.13,21.5,
250,,21.7,0.4
400,12.80,21.8,1.2
550,31.20,,2.9
700,62.50,22.4,5.1
850,44.10,22.6,
1000,18.90,22.9,6.3
1150,,23.1,6.8
1300,7.60,23.2,7.0
";
    open_in_one_plot(&mut harness, vec![folder.file("bench.csv", text)]);
    let table = add_beside(
        &mut harness,
        SplitAxis::Column,
        ViewKind::Table(TableView::default()),
    );
    show(
        &mut harness,
        table,
        &["bench/pressure", "bench/temperature", "bench/flow"],
    );
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetChannelLimits {
        channel: ChannelId::parse("bench/pressure").unwrap(),
        limits: Some(LimitSet {
            warning: Some(Limits::new(None, Some(50.0)).unwrap()),
            alarm: None,
            range: None,
            ..LimitSet::default()
        }),
    });
    place_cursor(&mut harness, ViewId(1), CursorId::A, 560);
    harness.run();
    assert_matches(&mut harness, "octant_shell_table");
}

/// A Lissajous figure of `rows` pairs in an XY view under a plot.
fn xy_snapshot(folder: &str, rows: usize, style: XyStyle, name: &str) {
    let _guard = renderer_guard();
    let folder = Folder::new(folder);
    let mut harness = desktop();
    let mut text = String::from("time_ms,x,y\n");
    for row in 0..rows {
        let turn = row as f64 / rows as f64 * std::f64::consts::TAU;
        writeln!(
            text,
            "{},{:.6},{:.6}",
            row * 10,
            (turn * 3.0).cos() * 8.0,
            (turn * 4.0).sin() * 5.0 + turn.cos()
        )
        .unwrap();
    }
    open_in_one_plot(&mut harness, vec![folder.file("figure.csv", &text)]);
    let view = add_beside(
        &mut harness,
        SplitAxis::Column,
        ViewKind::Xy(XyView::default()),
    );
    show(&mut harness, view, &["figure/x", "figure/y"]);
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetXyStyle { view, style });
    state.apply(Intent::SetXyEqualAspect { view, equal: true });
    harness.run_steps(60);
    harness.run();
    assert_matches(&mut harness, name);
}

/// Points: a dot for each pair.
#[test]
fn xy_points_match_baseline() {
    xy_snapshot(
        "snapshot-xy-points",
        600,
        XyStyle::Points,
        "octant_shell_xy_points",
    );
}

/// Lines: the same pairs along a line.
#[test]
fn xy_lines_match_baseline() {
    xy_snapshot(
        "snapshot-xy-lines",
        600,
        XyStyle::Lines,
        "octant_shell_xy_lines",
    );
}

/// Density: past 100 000 pairs, a count for each pixel.
#[test]
fn xy_density_matches_baseline() {
    xy_snapshot(
        "snapshot-xy-density",
        150_000,
        XyStyle::Points,
        "octant_shell_xy_density",
    );
}
