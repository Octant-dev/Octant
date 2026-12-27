//! # Overlay Tests
//!
//! Opens the bench recording into the new default, an overlaid plot, and
//! checks what the user sees and can do: the legend names each number
//! channel with its value and unit, the plot can switch to lanes and back, a
//! manual range fixes the one value axis, a legend item's menu recolors its
//! channel, and a workspace saved before overlays still draws lanes.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/overlay.rs` | Tests | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `a_new_plot_overlays_and_the_legend_shows_a_value_and_a_unit` | `bench_run` opens as an overlay; the legend reads `chamber pressure 3.651 bar` |
//! | `switching_to_lanes_shows_the_gutters_and_back` | `SetStacking` Lanes → each channel's gutter label; Overlay → the legend again |
//! | `a_manual_plot_range_puts_0_and_10_on_the_axis` | `SetPlotRange` 0 to 10 → the overlay axis labels include `0` and `10` |
//! | `a_legend_items_menu_recolors_its_channel` | right-click a legend item → Color 5 → the channel's trace |
//! | `a_workspace_from_before_overlays_still_draws_lanes` | a saved file with no `stacking` opens as lanes |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless_choosing`, `headless_with_files`, `fixture`, `drop_files`, `wait_for_loads` from `app/src/tests/mod.rs`; `crate::tests::Folder` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{drop_files, fixture, headless_choosing, open_in_one_plot, wait_for_loads};
use crate::app::OctantApp;
use crate::state::views::{Stacking, ValueRange};
use crate::state::{Intent, ViewId};
use crate::tests::Folder;
use crate::ui::views::plot::axes::VALUE_AXIS_SUFFIX;
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use octant_origin::ChannelId;

/// The bench recording open in its first plot, an overlay.
fn bench() -> Harness<'static, OctantApp> {
    let mut harness = headless_choosing(Vec::new());
    open_in_one_plot(&mut harness, vec![fixture("bench_run.csv")]);
    harness
}

/// The text of a node, from its label or its value.
fn text_of(node: &egui_kittest::Node<'_>) -> String {
    let accessible = node.accesskit_node();
    accessible
        .label()
        .or_else(|| accessible.value())
        .unwrap_or_default()
}

fn pressure() -> ChannelId {
    ChannelId::parse("bench_run/chamber_pressure").unwrap()
}

fn set_stacking(harness: &mut Harness<'_, OctantApp>, stacking: Stacking) {
    harness.state_mut().state.apply(Intent::SetStacking {
        view: ViewId(1),
        stacking,
    });
    harness.run();
}

#[test]
fn a_new_plot_overlays_and_the_legend_shows_a_value_and_a_unit() {
    let harness = bench();
    let item = harness
        .query_all_by_label_contains("chamber pressure ")
        .map(|node| text_of(&node))
        .find(|text| text.contains("bar"))
        .expect("a legend item for the pressure");
    assert!(
        item.starts_with("chamber pressure ") && item.chars().any(|c| c.is_ascii_digit()),
        "{item}"
    );
    // The last visible sample, since nothing is hovered and no cursor placed.
    assert!(item.contains("3.651 bar"), "{item}");
    let ViewKindPlot { stacking } = plot(&harness);
    assert_eq!(stacking, Stacking::Overlay);
}

/// What the tests read of the first plot.
struct ViewKindPlot {
    stacking: Stacking,
}

fn plot(harness: &Harness<'_, OctantApp>) -> ViewKindPlot {
    let plot = harness
        .state()
        .state
        .views()
        .get(ViewId(1))
        .unwrap()
        .kind
        .plot()
        .unwrap();
    ViewKindPlot {
        stacking: plot.stacking,
    }
}

#[test]
fn switching_to_lanes_shows_the_gutters_and_back() {
    let mut harness = bench();
    // In Sources and twice in the Selection panel (it is the channel selected,
    // and in the list) only: the overlay names its channels
    // in the legend.
    assert_eq!(harness.query_all_by_label("chamber pressure").count(), 3);
    let lane_axes = |harness: &Harness<'_, OctantApp>| {
        harness
            .query_all_by_label_contains(&format!("chamber pressure {VALUE_AXIS_SUFFIX}"))
            .count()
    };
    assert_eq!(lane_axes(&harness), 0, "an overlay has one axis for all");
    set_stacking(&mut harness, Stacking::Lanes);
    assert_eq!(lane_axes(&harness), 1, "the pressure lane's own axis");
    set_stacking(&mut harness, Stacking::Overlay);
    assert_eq!(lane_axes(&harness), 0);
}

#[test]
fn a_manual_plot_range_puts_0_and_10_on_the_axis() {
    let mut harness = bench();
    let axis = |harness: &Harness<'_, OctantApp>| -> Vec<String> {
        let name = format!("plot {VALUE_AXIS_SUFFIX}: ");
        let node = harness
            .query_all_by_label_contains(&name)
            .next()
            .expect("the overlay's value axis");
        text_of(&node)[name.len()..]
            .split(", ")
            .map(str::to_owned)
            .collect()
    };
    let automatic = axis(&harness);
    harness.state_mut().state.apply(Intent::SetPlotRange {
        view: ViewId(1),
        range: ValueRange::new(0.0, 10.0),
    });
    harness.run();
    let manual = axis(&harness);
    assert!(
        manual.contains(&"0".to_owned()) && manual.contains(&"10".to_owned()),
        "{manual:?}"
    );
    harness.state_mut().state.apply(Intent::SetPlotRange {
        view: ViewId(1),
        range: None,
    });
    harness.run();
    assert_eq!(axis(&harness), automatic, "automatic fits again");
}

#[test]
fn a_legend_items_menu_recolors_its_channel() {
    let mut harness = bench();
    let item = harness
        .query_all_by_label_contains("chamber pressure ")
        .find(|node| text_of(node).contains("bar"))
        .expect("the pressure's legend item")
        .rect();
    let at = item.center();
    harness.hover_at(at);
    harness.step();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    }
    harness.run_steps(2);
    // The color square opens the picker; a pale set's color is a choice.
    harness
        .get_by_label(crate::ui::views::plot::settings::COLOR_LABEL)
        .click();
    harness.run_steps(2);
    harness.get_by_label("Pastel 6").click();
    harness.run_steps(2);
    let display = *harness.state().state.display(&pressure()).unwrap();
    assert_eq!(
        display.color,
        Some(crate::theme::palette::PALE_SETS[0].1[5])
    );
}

#[test]
fn a_workspace_from_before_overlays_still_draws_lanes() {
    let folder = Folder::new("overlay-old-workspace");
    let data = folder.0.join("bench_run.csv");
    std::fs::copy(fixture("bench_run.csv"), &data).unwrap();
    let channels: Vec<String> = [
        "chamber_pressure",
        "chamber_temperature",
        "feed_flow",
        "valve_open",
        "mode",
    ]
    .iter()
    .map(|name| format!("\"bench_run/{name}\""))
    .collect();
    let workspace = folder.file(
        "old.octant",
        &format!(
            r#"{{ "format_version": 1,
                 "sources": [{{ "name": "bench_run", "path": "{}" }}],
                 "channels": [],
                 "views": [{{ "id": 1, "title": "Plot 1", "kind": "plot", "channels": [{}] }}],
                 "active_view": 1 }}"#,
            data.to_string_lossy().replace('\\', "/"),
            channels.join(", ")
        ),
    );
    let mut harness = headless_choosing(Vec::new());
    drop_files(&mut harness, vec![workspace]);
    wait_for_loads(&mut harness);
    harness.run();
    assert_eq!(plot(&harness).stacking, Stacking::Lanes);
    let views = harness.state().state.views();
    assert_eq!(views.iter().count(), 1, "the one it was saved with");
    assert_eq!(
        harness.query_all_by_label("chamber pressure").count(),
        3,
        "Sources and the Selection panel (twice)"
    );
}
