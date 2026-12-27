//! # Lane Menu Tests
//!
//! Drives a lane's right-click menu through the real shell: the value range
//! of a lane is set by hand and returned to automatic, and belongs to its
//! plot alone.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/lanes.rs` | Tests | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `a_manual_range_fixes_the_axis_and_automatic_restores_it` | Manual 0 to 10 through the menu → the pressure lane's axis labels include `0` and `10`; Automatic → the fitted axis; a second plot showing the channel stays automatic |
//! | `a_menu_opens_only_where_its_lane_is_visible` | two plots in a small window: a right-click in Plot 2's tab bar band opens nothing; one in Plot 2's lane opens one menu, and Manual lands on Plot 2 only |
//! | `the_axis_column_is_as_wide_as_the_labels_drawn_in_a_tall_lane` | a 3 to 7 bar pressure alone in a tall lane: the axis strip is at least as wide as the widest label it names |
//! | `two_sources_with_the_same_units_share_a_lane_each` | two recordings in one plot in lanes → an axis for each of bar, °C and l/min, each named for both channels; the second valve is a row of the on/off lane |
//! | `a_legend_click_hides_one_channel_of_a_shared_lane` | a click on the first rig's pressure entry → that channel is hidden, the lane stays |
//! | `a_low_plot_says_how_many_channels_it_leaves_out` | ten channels in ever lower windows → every lane's axis always above the time labels, no count while all fit, then one that only grows |
//! | `a_manual_range_on_a_lane_applies_to_every_channel_in_it` | Manual 0 to 10 on the pressure lane → both rigs' pressures hold the range, the other lanes none |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless_choosing`, `fixture`, `drop_files`, `wait_for_loads` from `app/src/tests/mod.rs`; [`PLOT_LABEL`], `VALUE_AXIS_SUFFIX` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{fixture, headless_choosing, open_in_one_plot, to_lanes};
use crate::app::OctantApp;
use crate::state::views::ValueRange;
use crate::state::{Intent, ViewId};
use crate::tests::arrange::add_plot_of;
use crate::ui::views::plot::axes::VALUE_AXIS_SUFFIX;
use crate::ui::views::plot::PLOT_LABEL;
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use octant_origin::ChannelId;

fn pressure() -> ChannelId {
    ChannelId::parse("bench_run/chamber_pressure").unwrap()
}

/// Right-clicks at `pos`.
fn right_click(harness: &mut Harness<'_, OctantApp>, pos: egui::Pos2) {
    harness.hover_at(pos);
    harness.step();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    }
    harness.run_steps(2);
}

/// The labels on the pressure lane's value axis.
fn axis_labels(harness: &Harness<'_, OctantApp>) -> Vec<String> {
    let name = format!("chamber pressure {VALUE_AXIS_SUFFIX}: ");
    // The first plot's lane comes first in the tree.
    let node = harness
        .query_all_by_label_contains(&name)
        .next()
        .expect("the lane has a value axis");
    let accessible = node.accesskit_node();
    let label = accessible
        .label()
        .or_else(|| accessible.value())
        .unwrap_or_default();
    label[name.len()..].split(", ").map(str::to_owned).collect()
}

/// Replaces the text of the `index`th field of the open range menu (0 is
/// Low, 1 is High).
fn type_into(harness: &mut Harness<'_, OctantApp>, index: usize, text: &str) {
    let field = |harness: &Harness<'_, OctantApp>| {
        harness
            .query_all_by_role(egui::accesskit::Role::TextInput)
            .nth(index)
            .expect("the range menu has its fields")
            .rect()
            .center()
    };
    let at = field(harness);
    harness.hover_at(at);
    harness.step();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    }
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.run_steps(2);
    harness.event(egui::Event::Text(text.to_owned()));
    harness.run_steps(2);
}

#[test]
fn a_manual_range_fixes_the_axis_and_automatic_restores_it() {
    let mut harness = headless_choosing(Vec::new());
    open_in_one_plot(&mut harness, vec![fixture("bench_run.csv")]);
    // A second plot that shows the pressure too.
    let second = add_plot_of(&mut harness, &[pressure()]);
    harness.run();
    to_lanes(&mut harness);
    let automatic = axis_labels(&harness);
    assert!(!automatic.contains(&"10".to_owned()), "{automatic:?}");

    let plot = harness
        .query_all_by_label(PLOT_LABEL)
        .next()
        .expect("the first plot")
        .rect();
    // The first lane of the first plot.
    let lane = egui::pos2(plot.center().x, plot.top() + 12.0);
    right_click(&mut harness, lane);
    type_into(&mut harness, 0, "0");
    type_into(&mut harness, 1, "10");
    harness.get_by_label("Apply").click();
    harness.run_steps(3);

    let range = |harness: &Harness<'_, OctantApp>, view: ViewId| {
        let plot = harness
            .state()
            .state
            .views()
            .get(view)
            .unwrap()
            .kind
            .plot()
            .unwrap();
        plot.ranges.get(&pressure()).copied()
    };
    assert_eq!(range(&harness, ViewId(1)), ValueRange::new(0.0, 10.0));
    assert_eq!(range(&harness, second), None, "the other plot is automatic");
    let manual = axis_labels(&harness);
    assert!(
        manual.contains(&"0".to_owned()) && manual.contains(&"10".to_owned()),
        "{manual:?}"
    );

    right_click(&mut harness, lane);
    harness.get_by_label("Value range: Automatic").click();
    harness.run_steps(3);
    assert_eq!(range(&harness, ViewId(1)), None);
    assert_eq!(axis_labels(&harness), automatic, "the fit is back");
}

#[test]
fn a_low_plot_says_how_many_channels_it_leaves_out() {
    use super::{headless_with, BlankScreenshots};
    use crate::ui::views::plot::axes::TIME_AXIS_LABEL;
    let mut harness = headless_with(egui::vec2(1400.0, 1100.0), 1.0, BlankScreenshots);
    open_in_one_plot(&mut harness, vec![fixture("hop_test.csv")]);
    to_lanes(&mut harness);
    let mut seen: Vec<(f32, usize)> = Vec::new();
    for height in (300_u16..=1100).rev().step_by(50) {
        harness.set_size(egui::vec2(1400.0, f32::from(height)));
        harness.run_steps(6);
        let time = format!("{TIME_AXIS_LABEL}: ");
        let foot = harness.get_by_label_contains(&time).rect().top();
        let mut lanes = 0;
        for axis in harness.query_all_by_label_contains(VALUE_AXIS_SUFFIX) {
            lanes += 1;
            let bottom = axis.rect().bottom();
            assert!(bottom <= foot, "{height}: {bottom} under {foot}");
        }
        assert!(lanes > 0, "one lane at least is there at {height}");
        // The count beside the time labels, not one inside a lane.
        let counts = harness.query_all_by_label_contains(" more");
        let count = counts.filter(|node| node.rect().center().y > foot);
        let count: Vec<usize> = count
            .filter_map(|node| {
                let node = node.accesskit_node();
                let text = node.label().or_else(|| node.value())?;
                text.strip_prefix('+')?.strip_suffix(" more")?.parse().ok()
            })
            .collect();
        let now = count.first().copied().unwrap_or(0);
        // A low window may give the plot the room of another panel.
        seen.push((harness.get_by_label(PLOT_LABEL).rect().height(), now));
    }
    seen.sort_by(|one, other| one.0.total_cmp(&other.0));
    let falls = seen.windows(2).all(|pair| pair[0].1 >= pair[1].1);
    assert!(falls, "a higher plot never leaves out more: {seen:?}");
    assert!((3..10).contains(&seen[0].1), "{seen:?}");
    assert_eq!(seen.last().map(|last| last.1), Some(0), "{seen:?}");
}

/// A small window with the ten-channel recording split over two plots: the
/// first holds all ten (so its lanes scroll), the second only the first
/// channel. Returns the harness and the second plot's id.
fn two_plots_in_a_small_window() -> (Harness<'static, OctantApp>, ViewId) {
    use super::{headless_with, BlankScreenshots};
    let mut harness = headless_with(egui::vec2(1400.0, 700.0), 1.0, BlankScreenshots);
    open_in_one_plot(&mut harness, vec![fixture("hop_test.csv")]);
    let second = add_plot_of(&mut harness, &["hop_test/p1"]);
    harness.run();
    to_lanes(&mut harness);
    (harness, second)
}

/// How many menus show a value range choice.
fn open_menus(harness: &Harness<'_, OctantApp>) -> usize {
    harness.query_all_by_label("Value range: Automatic").count()
}

#[test]
fn a_menu_opens_only_where_its_lane_is_visible() {
    let (mut harness, second) = two_plots_in_a_small_window();
    let plots: Vec<egui::Rect> = harness
        .query_all_by_label(PLOT_LABEL)
        .map(|node| node.rect())
        .collect();
    let x = plots[1].center().x;
    let tab_bar_top = plots[1].top() - crate::ui::dock::TAB_BAR_HEIGHT;

    // The band where Plot 1's half-visible last lane reaches into the second
    // panel (its tab bar): no lane is visible there, so no menu opens.
    right_click(&mut harness, egui::pos2(x, tab_bar_top + 4.0));
    assert_eq!(open_menus(&harness), 0, "a hidden lane opened its menu");

    // Plot 2's first lane: exactly one menu, and a range set from it lands
    // on Plot 2 alone.
    right_click(&mut harness, egui::pos2(x, plots[1].top() + 12.0));
    assert_eq!(open_menus(&harness), 1);
    type_into(&mut harness, 0, "0");
    type_into(&mut harness, 1, "10");
    harness.get_by_label("Apply").click();
    harness.run_steps(3);
    let channel = ChannelId::parse("hop_test/p1").unwrap();
    let held = |view: ViewId| {
        let plot = harness
            .state()
            .state
            .views()
            .get(view)
            .unwrap()
            .kind
            .plot()
            .unwrap();
        plot.ranges.get(&channel).copied()
    };
    assert_eq!(held(second), ValueRange::new(0.0, 10.0));
    assert_eq!(held(ViewId(1)), None, "Plot 1 stayed automatic");
}

/// The bench run and a second recording of the same channels, all in one
/// plot drawn in lanes: a lane per unit with both sources, the two valves in
/// the on/off lane, the two modes in the state lane.
fn two_rigs() -> Harness<'static, OctantApp> {
    use super::{drop_files, wait_for_loads};
    use crate::state::views::Stacking;
    use crate::tests::Folder;

    // Tests run side by side: each gets a folder of its own.
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let folder = Folder::new(&format!(
        "two-rigs-{}",
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let copy = folder.file(
        "bench_two.csv",
        &std::fs::read_to_string(fixture("bench_run.csv")).unwrap(),
    );
    let mut harness = headless_choosing(Vec::new());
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
    harness.run();
    harness
}

/// The first plot's state.
fn first_plot(harness: &Harness<'_, OctantApp>) -> crate::state::views::PlotView {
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

#[test]
fn two_sources_with_the_same_units_share_a_lane_each() {
    let harness = two_rigs();
    // One axis per number lane: bar, °C and l/min, each named for both
    // channels; the on/off and state channels have no axis.
    let axes: Vec<String> = harness
        .query_all_by_label_contains(VALUE_AXIS_SUFFIX)
        .filter(|node| node.rect().left() > 295.0)
        .map(|node| {
            let accessible = node.accesskit_node();
            accessible
                .label()
                .or_else(|| accessible.value())
                .unwrap_or_default()
        })
        .collect();
    assert_eq!(axes.len(), 3, "{axes:?}");
    assert!(axes[0].starts_with("chamber pressure, chamber pressure value axis"));
    assert!(axes[1].starts_with("chamber temperature, chamber temperature value axis"));
    assert!(axes[2].starts_with("feed flow, feed flow value axis"));
    // The second valve is one more row in the on/off lane, not a lane.
    let valves = harness
        .query_all_by_label_contains("valve open ")
        .filter(|node| node.rect().left() > 295.0 && node.rect().right() < 700.0)
        .count();
    assert_eq!(valves, 2, "a row each");
    // Each legend entry names its recording after the channel's name.
    for source in ["bench_run", "bench_two"] {
        let entry = format!("chamber pressure \u{b7} {source} 3.651 bar");
        assert!(
            harness.query_all_by_label_contains(&entry).count() == 1,
            "{entry}"
        );
    }
}

#[test]
fn a_legend_click_hides_one_channel_of_a_shared_lane() {
    let mut harness = two_rigs();
    let entry = harness
        .query_all_by_label_contains("chamber pressure \u{b7} bench_run 3.651 bar")
        .find(|node| node.rect().left() > 295.0 && node.rect().right() < 700.0)
        .expect("a pressure legend entry")
        .rect();
    harness.hover_at(entry.center());
    harness.step();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: entry.center(),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    }
    harness.run_steps(2);
    let plot = first_plot(&harness);
    assert_eq!(plot.hidden.len(), 1, "one channel, not the lane");
    assert!(plot.hidden.contains(&pressure()), "the first rig's");
    assert!(
        harness
            .query_all_by_label_contains(&format!(
                "chamber pressure, chamber pressure {VALUE_AXIS_SUFFIX}"
            ))
            .next()
            .is_some(),
        "the lane stays for the other channel"
    );
}

#[test]
fn a_manual_range_on_a_lane_applies_to_every_channel_in_it() {
    let mut harness = two_rigs();
    let plot_rect = harness.get_by_label(PLOT_LABEL).rect();
    // The first lane: pressure from both rigs.
    right_click(
        &mut harness,
        egui::pos2(plot_rect.center().x, plot_rect.top() + 20.0),
    );
    type_into(&mut harness, 0, "0");
    type_into(&mut harness, 1, "10");
    harness.get_by_label("Apply").click();
    harness.run_steps(3);

    let plot = first_plot(&harness);
    let second = ChannelId::parse("bench_two/chamber_pressure").unwrap();
    assert_eq!(
        plot.ranges.get(&pressure()),
        ValueRange::new(0.0, 10.0).as_ref()
    );
    assert_eq!(
        plot.ranges.get(&second),
        ValueRange::new(0.0, 10.0).as_ref()
    );
    assert_eq!(plot.ranges.len(), 2, "the other lanes stay automatic");
}

#[allow(clippy::format_push_string)]
/// A pressure channel between 3 and 7 bar alone in a tall lane: the finer
/// ticks of a tall lane need decimals, and the axis column must be wide
/// enough for the labels that are drawn, not for fewer, coarser ones.
fn tall_pressure() -> Harness<'static, OctantApp> {
    use super::{drop_files, wait_for_loads};
    use crate::state::views::Stacking;
    use crate::tests::Folder;
    let folder = Folder::new("tall-pressure");
    let mut text = String::from("time_s,pressure [bar]\n");
    for row in 0..100 {
        text.push_str(&format!(
            "{row},{:.3}\n",
            5.0 + 2.0 * (f64::from(row) / 15.0).sin()
        ));
    }
    let mut harness = headless_choosing(Vec::new());
    drop_files(&mut harness, vec![folder.file("p.csv", &text)]);
    wait_for_loads(&mut harness);
    let state = &mut harness.state_mut().state;
    state.gather_in_first_plot();
    state.apply(Intent::SetStacking {
        view: ViewId(1),
        stacking: Stacking::Lanes,
    });
    harness.run();
    harness
}

/// The axis strip's width and its labels, from its accessible name.
fn axis_strip(harness: &Harness<'_, OctantApp>) -> (f32, Vec<String>) {
    let wanted = format!("pressure {VALUE_AXIS_SUFFIX}: ");
    let node = harness
        .query_all_by_label_contains(&wanted)
        .next()
        .expect("the lane's value axis");
    let accessible = node.accesskit_node();
    let name = accessible
        .label()
        .or_else(|| accessible.value())
        .unwrap_or_default();
    let labels = name
        .split_once(": ")
        .map(|(_, labels)| labels.split(", ").map(str::to_owned).collect())
        .unwrap_or_default();
    (node.rect().width(), labels)
}

#[test]
fn the_axis_column_is_as_wide_as_the_labels_drawn_in_a_tall_lane() {
    let harness = tall_pressure();
    let (width, labels) = axis_strip(&harness);
    assert!(
        labels.len() >= 5,
        "a tall lane draws fine ticks: {labels:?}"
    );
    assert!(
        labels.iter().any(|label| label.contains('.')),
        "with decimals: {labels:?}"
    );
    let painter = harness.ctx.layer_painter(egui::LayerId::background());
    let font = egui::FontId::monospace(10.5);
    let widest = labels
        .iter()
        .map(|label| {
            painter
                .layout_no_wrap(label.clone(), font.clone(), egui::Color32::WHITE)
                .size()
                .x
        })
        .fold(0.0_f32, f32::max);
    assert!(
        width + 0.5 >= widest,
        "the axis column is {width} wide, the widest label {widest}: {labels:?}"
    );
}
