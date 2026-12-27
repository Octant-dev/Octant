//! # Selection Panel Tests
//!
//! Drives the Selection panel through the real shell, and looks in the panel
//! itself (the nodes right of its title): the header follows the active view,
//! a channel row reorders, removes and adds, the stacking and a manual range
//! change the drawing, and Clear cursors clears them. A drift check drives
//! the lane menu's range section and the panel's through the one function
//! they share.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/selection.rs` | Tests | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `the_header_follows_the_active_view` | a click on the first tab → the panel's header reads `Plot 1`, then `Plot 2` after the second |
//! | `down_reorders_the_legend_and_the_lanes` | ↓ on the first channel → the legend (overlay) and the lanes (lanes) change order |
//! | `remove_and_add_channel_change_the_plot` | × removes a channel; Add channel… brings it back |
//! | `two_channels_of_one_label_are_told_apart_in_the_panel` | one label in two sources → each row and its buttons name the source; alone, not |
//! | `the_stacking_switches_the_drawing` | Stacking: Lanes → the lanes' gutters; Overlay → the legend |
//! | `a_manual_range_from_the_panel_shows_on_the_axis` | Low 0, High 10, Apply → the overlay axis labels |
//! | `the_range_fields_show_the_range_shown_and_follow_a_new_range` | Low and High start at the overlay's shown range, change with a new manual range, and keep text typed into a focused field |
//! | `clear_cursors_clears_them` | cursors set → Measurement shows them → Clear cursors |
//! | `the_menu_and_the_panel_make_the_same_range` | the same range typed into the panel (overlay) and into a lane's menu (lanes) gives the same range |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless_choosing`, `fixture`, `drop_files`, `wait_for_loads`, `add_plot` from `app/src/tests/mod.rs`; the panel's and the dock's accessible names |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{add_plot, fixture, headless_choosing, open_in_one_plot};
use crate::app::OctantApp;
use crate::state::views::{Stacking, ValueRange};
use crate::state::{CursorId, Intent, ViewId};
use crate::tests::arrange::place_cursors;
use crate::tests::Folder;
use crate::ui::regions::inspector::{CLEAR_CURSORS_LABEL, NO_CURSOR_HINT};
use crate::ui::views::plot::axes::VALUE_AXIS_SUFFIX;
use crate::ui::views::plot::selection::{move_down_name, remove_name, ADD_CHANNEL_LABEL, DETAILS};
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use octant_origin::ChannelId;

/// The bench recording open in an overlay plot.
fn bench() -> Harness<'static, OctantApp> {
    let mut harness = headless_choosing(Vec::new());
    open_in_one_plot(&mut harness, vec![fixture("bench_run.csv")]);
    harness
}

/// The left edge of the Selection panel: its title's.
fn panel_left(harness: &Harness<'_, OctantApp>) -> f32 {
    harness.get_by_label("Selection").rect().left() - 1.0
}

/// The text of a node, from its label or its value.
fn text_of(node: &egui_kittest::Node<'_>) -> String {
    let accessible = node.accesskit_node();
    accessible
        .label()
        .or_else(|| accessible.value())
        .unwrap_or_default()
}

/// Returns the nodes inside the Selection panel with `label`.
fn in_panel<'a>(
    harness: &'a Harness<'_, OctantApp>,
    label: &'a str,
) -> Vec<egui_kittest::Node<'a>> {
    let left = panel_left(harness);
    harness
        .query_all_by_label(label)
        .filter(|node| node.rect().left() >= left)
        .collect()
}

/// The channels of the first plot, in order.
fn channels(harness: &Harness<'_, OctantApp>) -> Vec<String> {
    let plot = harness
        .state()
        .state
        .views()
        .get(ViewId(1))
        .unwrap()
        .kind
        .plot()
        .unwrap();
    plot.channels
        .iter()
        .map(|id| id.as_str().to_owned())
        .collect()
}

fn click_in_panel(harness: &mut Harness<'_, OctantApp>, label: &str) {
    in_panel(harness, label)
        .first()
        .unwrap_or_else(|| panic!("no {label:?} in the Selection panel"))
        .click();
    harness.run();
}

/// The selected channel's values: its least, greatest and mean value and its
/// deviation.
fn details(harness: &Harness<'_, OctantApp>) -> Vec<String> {
    let left = panel_left(harness);
    let value = |name: &str| {
        harness
            .query_all_by_label_contains(&format!("{name}  "))
            .find(|node| node.rect().left() >= left)
            .and_then(|node| {
                text_of(&node)
                    .strip_prefix(&format!("{name}  "))
                    .map(str::to_owned)
            })
    };
    DETAILS.into_iter().filter_map(value).collect()
}

/// Clicks the name of a channel in the panel's list, which is under the
/// selected one's own.
fn click_name(harness: &mut Harness<'_, OctantApp>, label: &str) {
    in_panel(harness, label)
        .into_iter()
        .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .unwrap_or_else(|| panic!("no {label:?} in the Selection panel"))
        .click();
    harness.run();
}

#[test]
fn the_selected_channel_shows_its_least_greatest_and_mean_value_in_view() {
    use crate::ui::views::plot::text::number_with_unit;
    let mut harness = bench();
    let expected = |harness: &Harness<'_, OctantApp>, id: &str| -> Vec<String> {
        let state = &harness.state().state;
        let channel = state.channel(&ChannelId::parse(id).unwrap()).unwrap();
        let range = state.time_for(ViewId(1)).unwrap().visible().clone();
        let whole = octant_origin::compute::statistics(channel, &range).unwrap();
        {
            let moments = whole.by_time.unwrap();
            [whole.min, whole.max, moments.mean, moments.std_dev]
        }
        .map(|value| number_with_unit(value, channel.unit()))
        .to_vec()
    };
    let shown = channels(&harness);
    let label = |harness: &Harness<'_, OctantApp>, id: &str| {
        let state = &harness.state().state;
        let channel = state.channel(&ChannelId::parse(id).unwrap()).unwrap();
        channel.label().to_owned()
    };
    // The first until another is clicked.
    assert_eq!(details(&harness), expected(&harness, &shown[0]));

    let second = label(&harness, &shown[1]);
    click_name(&mut harness, &second);
    let whole = details(&harness);
    assert_eq!(whole, expected(&harness, &shown[1]));

    // Over the visible range, not the recording.
    let extent = harness.state().state.time().unwrap().extent().clone();
    let quarter = extent.end().duration_since(*extent.start()) / 4;
    let end = octant_origin::Timestamp::from_nanos(
        extent.start().as_nanos() + i64::try_from(quarter.as_nanos()).unwrap(),
    );
    harness
        .state_mut()
        .state
        .apply(Intent::SetVisibleRange(*extent.start()..=end));
    harness.run();
    assert_eq!(details(&harness), expected(&harness, &shown[1]));
    assert_ne!(details(&harness), whole);

    // A channel that leaves the plot leaves the first selected.
    click_in_panel(&mut harness, &remove_name(&second));
    assert_eq!(details(&harness), expected(&harness, &shown[0]));

    // The selected one's name closes its values.
    let first = label(&harness, &shown[0]);
    click_name(&mut harness, &first);
    assert!(details(&harness).is_empty());
    click_name(&mut harness, &first);
    assert_eq!(details(&harness).len(), 4, "and opens them again");
}

#[test]
fn the_header_follows_the_active_view() {
    let mut harness = bench();
    add_plot(&mut harness);
    assert_eq!(in_panel(&harness, "Plot 2").len(), 1, "Plot 2 is active");
    assert_eq!(in_panel(&harness, "time series").len(), 1);
    assert!(in_panel(&harness, "Plot 1").is_empty());
    let left = panel_left(&harness);
    let first = super::tab_title(&harness, ViewId(1));
    harness
        .query_all_by_label(&first)
        .find(|node| node.rect().left() < left)
        .expect("the first tab")
        .click();
    harness.run();
    assert_eq!(in_panel(&harness, "Plot 1").len(), 1, "now Plot 1");
    assert!(in_panel(&harness, "Plot 2").is_empty());
}

#[test]
fn down_reorders_the_legend_and_the_lanes() {
    let mut harness = bench();
    let left = panel_left(&harness);
    let x_of = |harness: &Harness<'_, OctantApp>, prefix: &str| {
        harness
            .query_all_by_label_contains(prefix)
            .find(|node| node.rect().left() < left && text_of(node).starts_with(prefix))
            .expect("a legend item")
            .rect()
    };
    let before = (
        x_of(&harness, "chamber pressure "),
        x_of(&harness, "chamber temperature "),
    );
    assert!(
        (before.0.top(), before.0.left()) < (before.1.top(), before.1.left()),
        "pressure first (entries flow left to right, then down)"
    );
    click_in_panel(&mut harness, &move_down_name("chamber pressure"));
    assert_eq!(channels(&harness)[1], "bench_run/chamber_pressure");
    let after = (
        x_of(&harness, "chamber pressure "),
        x_of(&harness, "chamber temperature "),
    );
    assert!(
        (after.1.top(), after.1.left()) < (after.0.top(), after.0.left()),
        "the legend follows the order"
    );

    harness.state_mut().state.apply(Intent::SetStacking {
        view: ViewId(1),
        stacking: Stacking::Lanes,
    });
    harness.run();
    let top = |harness: &Harness<'_, OctantApp>, label: &str| {
        harness
            .query_all_by_label_contains(label)
            .find(|node| {
                let text = text_of(node);
                text.starts_with(label)
                    && !text.contains(VALUE_AXIS_SUFFIX)
                    && node.rect().left() < left
                    && node.rect().left() > 295.0
            })
            .expect("a lane's legend entry")
            .rect()
            .top()
    };
    assert!(
        top(&harness, "chamber temperature ") < top(&harness, "chamber pressure "),
        "the lanes follow the order"
    );
}

#[test]
fn remove_and_add_channel_change_the_plot() {
    let mut harness = bench();
    assert_eq!(channels(&harness).len(), 5);
    click_in_panel(&mut harness, &remove_name("chamber pressure"));
    assert_eq!(channels(&harness).len(), 4);
    assert!(!channels(&harness).contains(&"bench_run/chamber_pressure".to_owned()));

    click_in_panel(&mut harness, ADD_CHANNEL_LABEL);
    harness
        .query_all_by_label("chamber pressure")
        .last()
        .expect("the channel in the menu")
        .click();
    harness.run();
    assert_eq!(channels(&harness).len(), 5);
    assert_eq!(
        channels(&harness)[4],
        "bench_run/chamber_pressure",
        "added last"
    );
}

#[test]
fn two_channels_of_one_label_are_told_apart_in_the_panel() {
    let folder = Folder::new("selection-twins");
    let runs = ["one", "two"].map(|name| {
        let text = "time_s,speed,height\n0,1,2\n1,3,4\n";
        folder.file(&format!("{name}.csv"), text)
    });
    let mut harness = super::headless();
    open_in_one_plot(&mut harness, runs.to_vec());
    harness.run();
    for name in ["speed \u{b7} one", "speed \u{b7} two"] {
        assert_eq!(in_panel(&harness, &remove_name(name)).len(), 1, "{name}");
    }
    // The tab says each label once.
    let title = super::tab_title(&harness, ViewId(1));
    assert_eq!(title, "speed, height");
    // The legend calls them the same.
    let left = panel_left(&harness);
    for name in ["speed \u{b7} one", "speed \u{b7} two"] {
        let mut named = harness.query_all_by_label_contains(name);
        assert!(named.any(|node| node.rect().right() < left), "{name}");
    }
    // With one of them left the source says nothing.
    click_in_panel(&mut harness, &remove_name("speed \u{b7} two"));
    assert_eq!(in_panel(&harness, &remove_name("speed")).len(), 1);
}

#[test]
fn the_stacking_switches_the_drawing() {
    let mut harness = bench();
    // A lane has an axis of its own, named for its channels.
    let lane_gutters = |harness: &Harness<'_, OctantApp>| {
        harness
            .query_all_by_label_contains(&format!("chamber pressure {VALUE_AXIS_SUFFIX}"))
            .count()
    };
    assert_eq!(lane_gutters(&harness), 0, "an overlay has no lane gutters");
    click_in_panel(&mut harness, "Stacking: Lanes");
    assert_eq!(lane_gutters(&harness), 1);
    click_in_panel(&mut harness, "Stacking: Overlay");
    assert_eq!(lane_gutters(&harness), 0);
}

/// Replaces the text of the `index`th text field inside the Selection panel.
fn type_into(harness: &mut Harness<'_, OctantApp>, index: usize, text: &str) {
    let left = panel_left(harness);
    let at = harness
        .query_all_by_role(egui::accesskit::Role::TextInput)
        .filter(|node| node.rect().left() >= left)
        .nth(index)
        .expect("a range field")
        .rect()
        .center();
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
fn a_manual_range_from_the_panel_shows_on_the_axis() {
    let mut harness = bench();
    type_into(&mut harness, 0, "0");
    type_into(&mut harness, 1, "10");
    click_in_panel(&mut harness, "Apply");
    let plot = harness
        .state()
        .state
        .views()
        .get(ViewId(1))
        .unwrap()
        .kind
        .plot()
        .unwrap();
    assert_eq!(plot.range, ValueRange::new(0.0, 10.0));
    let name = format!("plot {VALUE_AXIS_SUFFIX}: ");
    let axis = harness
        .query_all_by_label_contains(&name)
        .next()
        .map(|node| text_of(&node))
        .expect("the overlay's axis");
    let labels: Vec<&str> = axis[name.len()..].split(", ").collect();
    assert!(
        labels.contains(&"0") && labels.contains(&"10"),
        "{labels:?}"
    );
}

/// The text of the range fields inside the Selection panel.
fn range_fields(harness: &Harness<'_, OctantApp>) -> Vec<String> {
    let left = panel_left(harness);
    harness
        .query_all_by_role(egui::accesskit::Role::TextInput)
        .filter(|node| node.rect().left() >= left)
        .map(|node| node.accesskit_node().value().unwrap_or_default())
        .collect()
}

#[test]
fn the_range_fields_show_the_range_shown_and_follow_a_new_range() {
    let mut harness = bench();
    harness.run();
    let shown = crate::ui::views::plot::overlay::shown_range(&harness.ctx, ViewId(1))
        .expect("the overlay was drawn");
    let (low, high) = crate::ui::views::plot::settings::prefill(None, shown);
    assert_ne!((low.as_str(), high.as_str()), ("0", "1"), "{shown:?}");
    assert_eq!(range_fields(&harness), [low, high], "the range shown");

    harness.state_mut().state.apply(Intent::SetPlotRange {
        view: ViewId(1),
        range: ValueRange::new(2.0, 8.5),
    });
    harness.run();
    assert_eq!(range_fields(&harness), ["2", "8.5"], "the new manual range");

    // Text typed into a focused field stays when the range changes.
    type_into(&mut harness, 0, "5");
    harness.state_mut().state.apply(Intent::SetPlotRange {
        view: ViewId(1),
        range: ValueRange::new(1.0, 3.0),
    });
    harness.run();
    assert_eq!(range_fields(&harness)[0], "5", "the field being edited");
}

#[test]
fn clear_cursors_clears_them() {
    let mut harness = bench();
    assert_eq!(in_panel(&harness, NO_CURSOR_HINT).len(), 1, "no cursor yet");
    place_cursors(&mut harness, ViewId(1), 1_000, 4_000);
    harness.run();
    assert!(in_panel(&harness, NO_CURSOR_HINT).is_empty());
    assert!(
        in_panel(&harness, "B \u{2212} A  3.000 s").len() == 1,
        "the difference is shown"
    );
    click_in_panel(&mut harness, CLEAR_CURSORS_LABEL);
    assert!(harness
        .state()
        .state
        .cursors_for(ViewId(1))
        .get(CursorId::A)
        .is_none());
    assert_eq!(in_panel(&harness, NO_CURSOR_HINT).len(), 1);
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

/// The drift check: the right-click menu and the panel call the one range
/// section, so typing the same range into either makes the same range.
#[test]
fn the_menu_and_the_panel_make_the_same_range() {
    // Through the panel, in an overlay: the plot's one range.
    let mut harness = bench();
    type_into(&mut harness, 0, "0");
    type_into(&mut harness, 1, "10");
    click_in_panel(&mut harness, "Apply");
    let plot = harness
        .state()
        .state
        .views()
        .get(ViewId(1))
        .unwrap()
        .kind
        .plot()
        .unwrap();
    let from_panel = plot.range;

    // Through a lane's menu, in lanes: that lane's range.
    let mut harness = bench();
    harness.state_mut().state.apply(Intent::SetStacking {
        view: ViewId(1),
        stacking: Stacking::Lanes,
    });
    harness.run();
    let lane = harness
        .query_all_by_label(crate::ui::views::plot::PLOT_LABEL)
        .next()
        .expect("the plot")
        .rect();
    right_click(&mut harness, egui::pos2(lane.center().x, lane.top() + 12.0));
    let left = panel_left(&harness);
    for (index, text) in [(0, "0"), (1, "10")] {
        let at = harness
            .query_all_by_role(egui::accesskit::Role::TextInput)
            .filter(|node| node.rect().left() < left)
            .nth(index)
            .expect("a range field in the lane menu")
            .rect()
            .center();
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
    harness.get_by_label("Apply").click();
    harness.run_steps(3);
    let plot = harness
        .state()
        .state
        .views()
        .get(ViewId(1))
        .unwrap()
        .kind
        .plot()
        .unwrap();
    let from_menu = plot
        .ranges
        .get(&ChannelId::parse("bench_run/chamber_pressure").unwrap())
        .copied();

    assert_eq!(from_panel, ValueRange::new(0.0, 10.0));
    assert_eq!(
        from_menu, from_panel,
        "the same typed range, the same range"
    );
}
