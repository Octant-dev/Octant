//! # Display Option Tests
//!
//! What a user controls about how much a plot says, driven as a user would,
//! and the guarantee that a plot in lanes never lets its legend reach its
//! lanes, however narrow the window: names give way, values and axis labels
//! stay whole, and switching parts off gives their room to the lanes.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/display_options.rs` | Tests | Arturo de los Rios | 2026-11-18 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `a_narrow_window_keeps_every_legend_entry_out_of_the_lanes` | the hot fire recording in steps at 1100 pt wide (a plot panel of about 500 pt): every entry and axis label ends left of the lanes |
//! | `switching_the_names_and_values_off_gives_the_lanes_their_room` | Legend: Names and Legend: Values in Selection → the plot is set and the lanes widen; with both off no entry or marker is left |
//! | `the_hover_box_follows_its_setting` | Hover: Tooltip beside the pointer, Pinned at the plot's top-right, Off none |
//! | `the_marker_is_chosen_in_selection` | Marker: Dot in Selection → the plot's legend marker |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless_with`, `BlankScreenshots`, `open_hot_fire` (from `state_rows`) in `app/src/tests/mod.rs`; the fixture `hot_fire.csv` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::state_rows::{hot_fire, open_hot_fire};
use super::{headless_with, BlankScreenshots};
use crate::app::OctantApp;
use crate::state::views::{HoverInfo, Marker, PlotView, RowStyle};
use crate::state::{Intent, ViewId};
use crate::ui::views::plot::axes::VALUE_AXIS_SUFFIX;
use crate::ui::views::plot::PLOT_LABEL;
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

/// The channels of the hot fire recording, as their legend entries start.
const CHANNELS: [&str; 6] = [
    "chamber pressure",
    "purge valve",
    "main ox valve",
    "igniter",
    "sequence",
    "health",
];

/// The plot of view 1.
fn plot(harness: &Harness<'_, OctantApp>) -> PlotView {
    let plot = harness
        .state()
        .state
        .views()
        .get(ViewId(1))
        .unwrap()
        .kind
        .plot()
        .unwrap();
    plot.clone()
}

/// The rectangle of the lanes' area (the plot's gesture area).
fn lanes(harness: &Harness<'_, OctantApp>) -> egui::Rect {
    harness.get_by_label(PLOT_LABEL).rect()
}

/// Every legend entry's rectangle: the buttons named after a channel beside
/// the lanes (not the tab titles above them, nor the Sources and Selection
/// panels' rows).
fn entries(harness: &Harness<'_, OctantApp>) -> Vec<(String, egui::Rect)> {
    let lanes = lanes(harness);
    let mut found = Vec::new();
    for name in CHANNELS {
        for node in harness.query_all_by_label_contains(name) {
            let accessible = node.accesskit_node();
            let label = accessible.label().unwrap_or_default();
            let rect = node.rect();
            let beside = rect.top() >= lanes.top() - 1.0 && rect.bottom() <= lanes.bottom() + 1.0;
            let in_panel = rect.left() > 295.0 && rect.left() < lanes.left();
            if label.starts_with(name) && !label.contains(VALUE_AXIS_SUFFIX) && beside && in_panel {
                found.push((label.clone(), rect));
            }
        }
    }
    found
}

/// Clicks the Selection item named `name` and lets the app apply it.
fn choose(harness: &mut Harness<'_, OctantApp>, name: &str) {
    harness.get_by_label(name).click();
    harness.run();
}

#[test]
fn a_narrow_window_keeps_every_legend_entry_out_of_the_lanes() {
    let mut harness = headless_with(egui::vec2(1100.0, 700.0), 1.0, BlankScreenshots);
    open_hot_fire(&mut harness);
    harness.state_mut().state.apply(Intent::SetRows {
        view: ViewId(1),
        rows: RowStyle::Steps,
    });
    harness.run();
    let lanes = lanes(&harness);
    let found = entries(&harness);
    assert!(found.len() >= CHANNELS.len(), "{found:?}");
    for (label, rect) in &found {
        assert!(
            rect.right() <= lanes.left() + 0.5,
            "{label} reaches the lanes: {rect:?} vs {lanes:?}"
        );
    }
    for node in harness.query_all_by_label_contains(VALUE_AXIS_SUFFIX) {
        let rect = node.rect();
        assert!(
            rect.right() <= lanes.left() + 0.5,
            "an axis label column reaches the lanes"
        );
    }
}

#[test]
fn switching_the_names_and_values_off_gives_the_lanes_their_room() {
    let mut harness = hot_fire();
    let before = lanes(&harness);
    choose(&mut harness, "Legend: Names");
    assert!(!plot(&harness).legend.names);
    let without_names = lanes(&harness);
    assert!(without_names.left() < before.left(), "the lanes widen");
    choose(&mut harness, "Legend: Values");
    assert!(!plot(&harness).legend.values);
    assert!(
        lanes(&harness).left() < without_names.left(),
        "and widen again"
    );
    assert!(
        entries(&harness).is_empty(),
        "with neither names nor values there are no entries, not even markers"
    );
    choose(&mut harness, "Legend: Names");
    choose(&mut harness, "Legend: Values");
    assert!(plot(&harness).legend.is_default(), "back to the defaults");
}

/// Hovers the middle of the lanes and returns the hover box's rectangle, if
/// one is drawn.
fn hover_box(harness: &mut Harness<'_, OctantApp>) -> Option<egui::Rect> {
    let lanes = lanes(harness);
    harness.hover_at(lanes.center());
    harness.run_steps(2);
    harness
        .query_all_by_label_contains("Hover: t = ")
        .next()
        .map(|node| node.rect())
}

#[test]
fn the_hover_box_follows_its_setting() {
    let mut harness = hot_fire();
    let lanes = lanes(&harness);
    let tooltip = hover_box(&mut harness).expect("a tooltip by default");
    assert!(tooltip.left() > lanes.center().x, "beside the pointer");
    choose(&mut harness, "Hover: Pinned");
    assert_eq!(plot(&harness).hover, HoverInfo::Pinned);
    let pinned = hover_box(&mut harness).expect("a pinned box");
    assert!(pinned.top() < lanes.top() + 20.0, "at the top");
    assert!(pinned.right() > lanes.right() - 20.0, "at the right");
    choose(&mut harness, "Hover: Off");
    assert!(hover_box(&mut harness).is_none(), "no box");
}

#[test]
fn the_marker_is_chosen_in_selection() {
    let mut harness = hot_fire();
    assert_eq!(plot(&harness).legend.marker, Marker::Dash);
    choose(&mut harness, "Marker: Dot");
    assert_eq!(plot(&harness).legend.marker, Marker::Dot);
}
