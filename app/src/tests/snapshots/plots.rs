//! # Snapshots of Plots
//!
//! Plots overlaid, in lanes and side by side: cursors, ranges, limits, gaps,
//! samples and the hover.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/snapshots/plots.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Test | Baseline | What it shows |
//! |---|---|---|
//! | `two_plots_match_baseline` | `octant_shell_two_plots.png` | 1920 × 1080 at 100 %, `bench_run.csv` split over two plots |
//! | `a_missing_channel_matches_baseline` | `octant_shell_missing_channel.png` | 1920 × 1080 at 100 %, a workspace whose second recording is gone: muted missing rows |
//! | `cursors_match_baseline` | `octant_shell_cursors.png` | 1920 × 1080 at 100 %, `bench_run.csv` with A at 1 s and B at 4 s |
//! | `lane_styles_match_baseline` | `octant_shell_lane_style.png` | 1920 × 1080 at 100 %, `bench_run.csv` with the pressure thick and the temperature recolored |
//! | `a_manual_range_matches_baseline` | `octant_shell_manual_range.png` | 1920 × 1080 at 100 %, `bench_run.csv` with the pressure lane fixed to 1.5 to 2.5: the trace is clipped to its lane |
//! | `a_row_split_matches_baseline` | `octant_shell_dock_split.png` | 1920 × 1080 at 100 %, `bench_run.csv` in a row split: analog channels left, valve and mode right, cursors at 1 s and 4 s |
//! | `an_overlay_matches_baseline` | `octant_shell_overlay.png` | 1920 × 1080 at 100 %, `bench_run.csv` overlaid on one axis with cursors at 1 s and 4 s |
//! | `independent_plots_match_baseline` | `octant_shell_independent.png` | 1920 × 1080 at 100 %, two plots side by side, the right one unlinked and zoomed, each with its own cursors |
//! | `the_plot_samples_match_baseline` | `octant_shell_plot_samples.png` | 1920 × 1080 at 100 %, the bench run with a dot on each sample |
//! | `gaps_break_lines_and_are_shaded_in_overlay_and_lanes` | `octant_shell_gaps.png` | 1920 × 1080 at 100 %, a recording with gaps in an overlaid plot (each line breaks at its own gap, only where all three channels are silent, 4 s to 5 s, is hatched) and in lanes in Plot 2 (the bar lane hatched 3 s to 6 s, the K lane 4 s to 5 s) |
//! | `the_plot_hover_matches_baseline` | `octant_shell_plot_hover.png` | 1920 × 1080 at 100 %, both cursors placed and the pointer over the plot: crosshair, tooltip, measurement box |
//! | `a_file_opens_as_a_plot_per_unit_and_matches_baseline` | `octant_shell_by_unit.png` | 1920 × 1080 at 100 %, `bench_run.csv` as opened: four plots in a grid, valve and mode in lanes, cursors at 1 s and 4 s in the first |
//! | `grouped_lanes_match_baseline` | `octant_shell_grouped_lanes.png` | 1920 × 1080 at 100 %, two recordings of the bench run in one plot in lanes: a lane per unit with both sources, the on/off and state rows together, the legend column, cursors at 1 s and 1.15 s |
//! | `limit_lines_match_baseline` | `octant_shell_limit_lines.png` | 1920 × 1080 at 100 %, one recording that says its limits: an overlay of two channels with the dashed amber line at 50 and the red one at 80, and lanes of the same two under it |
//! | `a_hover_inside_a_gap_says_no_data_for_the_channel_that_has_none` | `octant_shell_hover_gap.png` | the hover box with a value and `no data` |
//! | `wide_value_axis_labels_are_whole` | `octant_shell_wide_labels.png` | the gutter as wide as a label of seven characters |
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
use crate::state::views::{PlotView, Stacking, ValueRange};
use crate::state::{LineWidth, SplitAxis, ViewKind};
use crate::tests::arrange::{add_beside, add_plot_of, hide, place_cursors, show};
use crate::tests::limits::limited;
use crate::ui::views::plot::overlay::{left_gutter, LABEL_GAP, LEFT_GUTTER};
use crate::ui::views::plot::PLOT_LABEL;
use crate::ui::widgets::axis::Ticks;
use egui_kittest::kittest::Queryable;
use octant_origin::ChannelId;
use std::fmt::Write;
use std::time::Duration;

/// The bench run split over two plots: the pressures, temperature and flow
/// in Plot 1, the valve and the mode in Plot 2, which is active.
#[test]
fn two_plots_match_baseline() {
    let _guard = renderer_guard();
    let mut harness = bench();
    let state = &mut harness.state_mut().state;
    state.apply(Intent::add_plot());
    let second = state.views().active().id;
    let digital = ["bench_run/valve_open", "bench_run/mode"];
    hide(&mut harness, ViewId(1), &digital);
    show(&mut harness, second, &digital);
    to_lanes(&mut harness);
    harness.run();
    assert_matches(&mut harness, "octant_shell_two_plots");
}

/// A workspace whose second recording is gone: its channels stay in the plot
/// as muted "missing" rows under the bench run's.
#[test]
fn a_missing_channel_matches_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-missing");
    let bench = folder.0.join("bench_run.csv");
    std::fs::copy(fixture("bench_run.csv"), &bench).unwrap();
    let channels = [
        "bench_run/chamber_pressure",
        "bench_run/chamber_temperature",
        "bench_run/feed_flow",
        "bench_run/valve_open",
        "bench_run/mode",
        "hop_test/p1",
        "hop_test/p2",
    ];
    let document = serde_json::json!({
        "format_version": 1,
        "sources": [
            { "name": "bench_run", "path": bench.to_string_lossy() },
            { "name": "hop_test", "path": folder.0.join("hop_test.csv").to_string_lossy() },
        ],
        "channels": channels
            .iter()
            .enumerate()
            .map(|(trace, id)| serde_json::json!({ "id": id, "trace": trace }))
            .collect::<Vec<_>>(),
        "views": [{ "id": 1, "title": "Plot 1", "kind": "plot", "channels": channels }],
        "active_view": 1,
    });
    let path = folder.file("missing.octant", &document.to_string());
    let mut harness = desktop();
    drop_files(&mut harness, vec![path]);
    wait_for_loads(&mut harness);
    harness.run();
    // The notice names the temporary folder, which differs on every run.
    let state = &mut harness.state_mut().state;
    let ids: Vec<u64> = state.notices().iter().map(|notice| notice.id).collect();
    for id in ids {
        state.apply(Intent::DismissNotice(id));
    }
    harness.run();
    assert_matches(&mut harness, "octant_shell_missing_channel");
}

/// The bench run with cursor A at 1 s and B at 4 s: both lines through the
/// lanes with their tags, and the header's time between them.
#[test]
fn cursors_match_baseline() {
    let _guard = renderer_guard();
    let mut harness = bench();
    place_cursors(&mut harness, ViewId(1), 1_000, 4_000);
    to_lanes(&mut harness);
    harness.run();
    assert_matches(&mut harness, "octant_shell_cursors");
}

/// The bench run with the pressure drawn thick and the temperature
/// recolored: the styles a lane's menu sets.
#[test]
fn lane_styles_match_baseline() {
    let _guard = renderer_guard();
    let mut harness = bench();
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetChannelStyle {
        channel: ChannelId::parse("bench_run/chamber_pressure").unwrap(),
        trace: None,
        width: Some(LineWidth::Thick),
    });
    state.apply(Intent::SetChannelStyle {
        channel: ChannelId::parse("bench_run/chamber_temperature").unwrap(),
        trace: Some(5),
        width: None,
    });
    to_lanes(&mut harness);
    harness.run();
    assert_matches(&mut harness, "octant_shell_lane_style");
}

/// The bench run with the pressure lane fixed to 1.5 to 2.5, narrower than
/// its data: the trace is clipped to the lane, and the axis follows.
#[test]
fn a_manual_range_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = bench();
    harness.state_mut().state.apply(Intent::SetValueRange {
        view: ViewId(1),
        channel: ChannelId::parse("bench_run/chamber_pressure").unwrap(),
        range: ValueRange::new(1.5, 2.5),
    });
    to_lanes(&mut harness);
    harness.run();
    assert_matches(&mut harness, "octant_shell_manual_range");
}

/// The bench run in a row split: the analog channels in Plot 1, the valve
/// and the mode in Plot 2, each panel with its own axis, and cursors set.
#[test]
fn a_row_split_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = bench();
    add_beside(
        &mut harness,
        SplitAxis::Row,
        ViewKind::Plot(PlotView::overlay()),
    );
    let digital = ["bench_run/valve_open", "bench_run/mode"];
    hide(&mut harness, ViewId(1), &digital);
    show(&mut harness, ViewId(2), &digital);
    place_cursors(&mut harness, ViewId(1), 1_000, 4_000);
    harness.run();
    assert_matches(&mut harness, "octant_shell_dock_split");
}

/// The bench run in an overlaid plot (a new plot's default) with cursors at
/// 1 s and 4 s: one value axis, the legend with its values, the
/// measurement box, and the valve and mode as steps.
#[test]
fn an_overlay_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = bench();
    place_cursors(&mut harness, ViewId(1), 1_000, 4_000);
    harness.run();
    assert_matches(&mut harness, "octant_shell_overlay");
}

/// Two plots side by side: the right one unlinked and zoomed in, each with
/// its own cursors.
#[test]
fn independent_plots_match_baseline() {
    let _guard = renderer_guard();
    let mut harness = bench();
    add_beside(
        &mut harness,
        SplitAxis::Row,
        ViewKind::Plot(PlotView::overlay()),
    );
    show(
        &mut harness,
        ViewId(2),
        &["bench_run/chamber_pressure", "bench_run/feed_flow"],
    );
    let state = &mut harness.state_mut().state;
    let start = *state.time().unwrap().extent().start();
    state.apply(Intent::SetPlotTime {
        view: ViewId(2),
        linked: false,
    });
    state.apply(Intent::Zoom {
        view: ViewId(2),
        factor: 0.4,
        around: start + Duration::from_secs(3),
    });
    place_cursors(&mut harness, ViewId(1), 1_000, 4_000);
    place_cursors(&mut harness, ViewId(2), 2_000, 3_000);
    harness.run();
    assert_matches(&mut harness, "octant_shell_independent");
}

/// The bench run with both cursors placed and the pointer over the plot: the
/// crosshair, the tooltip beside it and the measurement box.
#[test]
fn the_plot_hover_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = bench();
    place_cursors(&mut harness, ViewId(1), 2_000, 5_000);
    harness.run();
    let plot = harness.get_by_label(PLOT_LABEL).rect();
    harness.hover_at(plot.center());
    harness.run();
    assert_matches(&mut harness, "octant_shell_plot_hover");
}

/// The bench run with Show samples on: a dot on each sample.
#[test]
fn the_plot_samples_match_baseline() {
    let _guard = renderer_guard();
    let mut harness = bench();
    harness.state_mut().state.apply(Intent::SetShowSamples {
        view: ViewId(1),
        shown: true,
    });
    harness.run();
    assert_matches(&mut harness, "octant_shell_plot_samples");
}

/// The bench run filled down to zero, which its value axis then shows.
#[test]
fn a_filled_plot_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = bench();
    harness.state_mut().state.apply(Intent::SetPlotFill {
        view: ViewId(1),
        filled: true,
    });
    harness.run();
    assert_matches(&mut harness, "octant_shell_plot_filled");
}

/// The bench run as opened: a plot per unit in a two by two grid, the valve
/// and the mode together in lanes, cursors at 1 s and 4 s in the first plot.
#[test]
fn a_file_opens_as_a_plot_per_unit_and_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    drop_files(&mut harness, vec![fixture("bench_run.csv")]);
    wait_for_loads(&mut harness);
    place_cursors(&mut harness, ViewId(1), 1_000, 4_000);
    harness.run();
    assert_matches(&mut harness, "octant_shell_by_unit");
}

/// Two recordings of the same channels in one plot in lanes: a lane per unit
/// with both sources overlaid, the igniter-like on/off rows together and the
/// mode bands together, a legend column with the sources and the values at A,
/// and cursors at 1 s and 1.15 s.
#[test]
fn grouped_lanes_match_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("grouped-lanes");
    let copy = folder.file(
        "bench_two.csv",
        &std::fs::read_to_string(fixture("bench_run.csv")).unwrap(),
    );
    let mut harness = desktop();
    drop_files(&mut harness, vec![fixture("bench_run.csv")]);
    wait_for_loads(&mut harness);
    drop_files(&mut harness, vec![copy]);
    wait_for_loads(&mut harness);
    let state = &mut harness.state_mut().state;
    state.gather_in_first_plot();
    state.apply(Intent::SetStacking {
        view: ViewId(1),
        stacking: Stacking::Lanes,
    });
    place_cursors(&mut harness, ViewId(1), 1_000, 1_150);
    harness.run();
    assert_matches(&mut harness, "octant_shell_grouped_lanes");
}

/// The pointer where `b` has no data (3 s to 6 s) and `c` has (it is silent
/// only from 4 s to 5 s): the hover box shows `c` with its value and `b` as
/// `no data`.
#[test]
fn a_hover_inside_a_gap_says_no_data_for_the_channel_that_has_none() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-hover-gap");
    let mut text = String::from("time_ms,b [bar],c [K]\n");
    for step in 0..=100_u32 {
        let seconds = f64::from(step) / 10.0;
        let b = if (3.0..6.0).contains(&seconds) {
            String::new()
        } else {
            format!("{:.3}", 2.0 + (seconds * 0.9).cos())
        };
        let c = if (4.0..5.0).contains(&seconds) {
            String::new()
        } else {
            format!("{:.2}", 290.0 + seconds * 2.0)
        };
        writeln!(text, "{},{b},{c}", step * 100).unwrap();
    }
    let path = folder.file("hover_gap.csv", &text);
    let mut harness = desktop();
    open_in_one_plot(&mut harness, vec![path]);
    harness.run();
    let plot = harness.get_by_label(PLOT_LABEL).rect();
    // 5.5 s of the 10 s the plot shows.
    let x = plot.left() + plot.width() * 0.55;
    harness.hover_at(eframe::egui::pos2(x, plot.center().y));
    harness.run();
    harness.get_by_label_contains("b  no data");
    assert!(
        harness.query_by_label_contains("c  no data").is_none(),
        "c has data at 5.5 s"
    );
    assert_matches(&mut harness, "octant_shell_hover_gap");
}

/// Two channels whose values are seven characters wide (near 1 234 567 and
/// near -250 000.5): the value-axis labels are whole, the gutter having grown
/// to the widest of them, and a plot with short labels keeps its width.
#[test]
fn wide_value_axis_labels_are_whole() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-wide-labels");
    let mut text = String::from("time_ms,big,low\n");
    for step in 0..=50_u32 {
        writeln!(
            text,
            "{},{:.1},{:.1}",
            step * 100,
            1_234_567.0 - f64::from(step) * 100.0,
            -250_000.5 + f64::from(step) * 40.0
        )
        .unwrap();
    }
    let path = folder.file("wide.csv", &text);
    let mut harness = desktop();
    open_in_one_plot(&mut harness, vec![path]);
    harness.run();
    // The widest label as the plot draws it (the font is monospace).
    let widest = {
        let ticks = Ticks::of((-250_000.5, 1_234_567.0), 8);
        let painter = harness
            .ctx
            .layer_painter(eframe::egui::LayerId::background());
        ticks
            .labelled()
            .map(|(_, label)| {
                painter
                    .layout_no_wrap(
                        label,
                        eframe::egui::FontId::monospace(10.5),
                        eframe::egui::Color32::WHITE,
                    )
                    .size()
                    .x
            })
            .fold(0.0_f32, f32::max)
    };
    let gutter = left_gutter(&harness.ctx, ViewId(1));
    assert!(
        gutter >= widest + LABEL_GAP,
        "the gutter {gutter} leaves no room for a label {widest} wide"
    );
    assert!(gutter > LEFT_GUTTER, "it grew past the minimum");
    assert_matches(&mut harness, "octant_shell_wide_labels");
}

/// A recording with gaps, in an overlaid plot and in lanes (Plot 2): `a` and
/// `b` (bar) have no data from 3 s to 6 s, `c` (K) from 4 s to 5 s. Overlaid,
/// every line breaks at its own gap and only 4 s to 5 s, where all three are
/// silent, is hatched; in lanes the bar lane is hatched from 3 s to 6 s and
/// the K lane from 4 s to 5 s.
#[test]
fn gaps_break_lines_and_are_shaded_in_overlay_and_lanes() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-gaps");
    let mut text = String::from("time_ms,a [bar],b [bar],c [K]\n");
    for step in 0..=100_u32 {
        let seconds = f64::from(step) / 10.0;
        let a = if (3.0..6.0).contains(&seconds) {
            String::new()
        } else {
            format!("{:.3}", 2.0 + (seconds * 1.3).sin())
        };
        let b = if (3.0..6.0).contains(&seconds) {
            String::new()
        } else {
            format!("{:.3}", 2.0 + (seconds * 0.9).cos())
        };
        let c = if (4.0..5.0).contains(&seconds) {
            String::new()
        } else {
            format!("{:.2}", 290.0 + seconds * 2.0)
        };
        writeln!(text, "{},{a},{b},{c}", step * 100).unwrap();
    }
    let path = folder.file("gap_run.csv", &text);
    let mut harness = desktop();
    open_in_one_plot(&mut harness, vec![path]);
    let channels = ["gap_run/a", "gap_run/b", "gap_run/c"];
    let second = add_plot_of(&mut harness, &channels);
    harness.state_mut().state.apply(Intent::SetStacking {
        view: second,
        stacking: Stacking::Lanes,
    });
    harness.run();
    assert_matches(&mut harness, "octant_shell_gaps");
}

/// Limit lines: one recording that says its limits in an overlay (the dashed
/// amber line at 50 and the red one at 80) and its channels in lanes under it.
#[test]
fn limit_lines_match_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-limit-lines");
    let mut harness = desktop();
    open_in_one_plot(&mut harness, vec![limited(&folder, "lim")]);
    let lanes = add_beside(
        &mut harness,
        SplitAxis::Column,
        ViewKind::Plot(PlotView::overlay()),
    );
    show(&mut harness, lanes, &["lim/warm", "lim/hot"]);
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetStacking {
        view: lanes,
        stacking: Stacking::Lanes,
    });
    hide(&mut harness, ViewId(1), &["lim/calm", "lim/flat"]);
    harness.run();
    assert_matches(&mut harness, "octant_shell_limit_lines");
}
