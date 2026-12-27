//! # Plot Per Unit Tests
//!
//! Opening a file makes one plot per unit, so a plot has one value axis by
//! default: `bench_run.csv` opens as four plots in a two by two grid, with
//! the on/off and state channels together in lanes; `hop_test.csv` as six;
//! a second file of the same units adds none; more than six groups open as
//! tabs in the last panel; and a channel added by hand goes where it is put.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/by_unit.rs` | Tests | Arturo de los Rios | 2026-11-17 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `a_bench_file_opens_as_four_plots_in_a_two_by_two_grid` | the four plots' channels, their stacking, the grid and its equal shares, and a panel per plot on screen |
//! | `a_hop_test_file_opens_as_six_plots` | pressures, temperatures, flow, acceleration, the counter without a unit, then the state plot; three rows |
//! | `a_second_file_of_the_same_units_adds_no_plot` | the second recording's channels join the first's plots |
//! | `more_than_six_groups_open_the_rest_as_tabs_in_the_last_panel` | six panels, the extra plots as tabs in the sixth |
//! | `a_channel_added_by_hand_goes_to_the_plot_it_is_put_in` | a temperature added to the pressure plot stays there, whatever its unit |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless_choosing`, `fixture`, `drop_files`, `wait_for_loads` from `app/src/tests/mod.rs`; `crate::tests::Folder` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{drop_files, fixture, headless_choosing, wait_for_loads};
use crate::app::OctantApp;
use crate::state::layout::Node;
use crate::state::views::Stacking;
use crate::state::ViewId;
use crate::tests::arrange::show;
use crate::tests::Folder;
use crate::ui::views::plot::PLOT_LABEL;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

fn open(paths: Vec<std::path::PathBuf>) -> Harness<'static, OctantApp> {
    let mut harness = headless_choosing(Vec::new());
    drop_files(&mut harness, paths);
    wait_for_loads(&mut harness);
    harness
}

/// Each plot's channels' names (without the source), in view order.
fn plots(harness: &Harness<'_, OctantApp>) -> Vec<Vec<String>> {
    harness
        .state()
        .state
        .views()
        .iter()
        .map(|view| {
            view.kind
                .channels()
                .unwrap()
                .iter()
                .map(|id| id.as_str().split('/').next_back().unwrap().to_owned())
                .collect()
        })
        .collect()
}

/// The layout's shape as text: `col(row(1 1) row(1 1))`, a number being the
/// tabs in a group.
fn shape(node: &Node) -> String {
    match node {
        Node::Tabs { views, .. } => views.len().to_string(),
        Node::Split { axis, children, .. } => format!(
            "{}({})",
            match axis {
                crate::state::SplitAxis::Row => "row",
                crate::state::SplitAxis::Column => "col",
            },
            children.iter().map(shape).collect::<Vec<_>>().join(" ")
        ),
    }
}

fn layout_shape(harness: &Harness<'_, OctantApp>) -> String {
    let state = &harness.state().state;
    assert_eq!(state.layout().check(state.views()), Ok(()));
    shape(state.layout().page())
}

fn stacking(harness: &Harness<'_, OctantApp>, view: ViewId) -> Stacking {
    let plot = harness
        .state()
        .state
        .views()
        .get(view)
        .unwrap()
        .kind
        .plot()
        .unwrap();
    plot.stacking
}

#[test]
fn a_bench_file_opens_as_four_plots_in_a_two_by_two_grid() {
    let harness = open(vec![fixture("bench_run.csv")]);
    assert_eq!(
        plots(&harness),
        [
            vec!["chamber_pressure"],
            vec!["chamber_temperature"],
            vec!["feed_flow"],
            vec!["valve_open", "mode"],
        ]
    );
    assert_eq!(stacking(&harness, ViewId(1)), Stacking::Overlay);
    assert_eq!(stacking(&harness, ViewId(4)), Stacking::Lanes);
    assert_eq!(layout_shape(&harness), "col(row(1 1) row(1 1))");
    let Node::Split { fractions, .. } = harness.state().state.layout().page() else {
        panic!("rows");
    };
    assert_eq!(fractions, &[0.5, 0.5]);
    assert_eq!(
        harness.query_all_by_label(PLOT_LABEL).count(),
        4,
        "a panel per plot"
    );
    assert_eq!(harness.state().state.views().active().id, ViewId(1));
}

#[test]
fn a_hop_test_file_opens_as_six_plots() {
    let harness = open(vec![fixture("hop_test.csv")]);
    assert_eq!(
        plots(&harness),
        [
            vec!["p1", "p2", "p3"],
            vec!["t1", "t2"],
            vec!["flow"],
            vec!["accel_x", "accel_y"],
            vec!["counter"],
            vec!["mode"],
        ]
    );
    assert_eq!(stacking(&harness, ViewId(6)), Stacking::Lanes);
    assert_eq!(layout_shape(&harness), "col(row(1 1) row(1 1) row(1 1))");
}

#[test]
fn a_second_file_of_the_same_units_adds_no_plot() {
    let folder = Folder::new("by-unit-second");
    let copy = folder.file(
        "bench_two.csv",
        &std::fs::read_to_string(fixture("bench_run.csv")).unwrap(),
    );
    let mut harness = open(vec![fixture("bench_run.csv")]);
    drop_files(&mut harness, vec![copy]);
    wait_for_loads(&mut harness);
    assert_eq!(harness.state().state.sources().len(), 2);
    assert_eq!(
        plots(&harness),
        [
            vec!["chamber_pressure", "chamber_pressure"],
            vec!["chamber_temperature", "chamber_temperature"],
            vec!["feed_flow", "feed_flow"],
            vec!["valve_open", "mode", "valve_open", "mode"],
        ]
    );
    assert_eq!(layout_shape(&harness), "col(row(1 1) row(1 1))");
}

#[test]
fn more_than_six_groups_open_the_rest_as_tabs_in_the_last_panel() {
    let folder = Folder::new("by-unit-eight");
    let header: Vec<String> = (0..8).map(|index| format!("c{index} [u{index}]")).collect();
    let row: Vec<String> = (0..8).map(|index| index.to_string()).collect();
    let text = format!(
        "time_s,{}\n0,{}\n1,{}\n",
        header.join(","),
        row.join(","),
        row.join(",")
    );
    let harness = open(vec![folder.file("eight.csv", &text)]);
    assert_eq!(plots(&harness).len(), 8);
    assert_eq!(layout_shape(&harness), "col(row(1 1) row(1 1) row(1 3))");
}

#[test]
fn a_channel_added_by_hand_goes_to_the_plot_it_is_put_in() {
    let mut harness = open(vec![fixture("bench_run.csv")]);
    let temperature = ["bench_run/chamber_temperature"];
    show(&mut harness, ViewId(1), &temperature);
    harness.run();
    assert_eq!(
        plots(&harness)[0],
        ["chamber_pressure", "chamber_temperature"],
        "two units in one plot, by choice"
    );
}
