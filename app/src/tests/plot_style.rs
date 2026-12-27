//! # Plot Style Tests
//!
//! The overlaid plot as the prototype draws it, through the real shell: a
//! legend entry hides and shows its channel, a vertical drag and Shift with
//! the wheel move the value axis into a manual range, a double-click
//! resets both axes, the right-click menu places a cursor where it was
//! opened, and a plot's tab is titled by its channels.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/plot_style.rs` | Tests | Arturo de los Rios | 2026-11-17 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `clicking_a_legend_entry_hides_and_shows_its_channel` | click the legend entry → `SetChannelHidden`; the entry stays, dimmed; again → shown |
//! | `a_vertical_drag_pans_the_value_axis_into_a_manual_range` | drag up/down on the plot → `PlotView::range` is set and moved |
//! | `shift_scroll_zooms_the_value_axis_and_a_double_click_resets_it` | Shift + wheel → a narrower manual range; double-click → automatic and the whole time range |
//! | `the_menu_places_a_cursor_where_it_was_opened` | right-click, `Place cursor B here` → cursor B at the time under the click |
//! | `the_menu_removes_a_channel_and_offers_the_automatic_axis_only_when_manual` | `Remove channel ▸` removes it; `Automatic value axis` is enabled only with a manual range |
//! | `a_plot_is_titled_by_its_channels_with_a_count_after_two` | the tab title is the first two labels, `+n` for the rest; an empty plot keeps `Plot n` |
//! | `the_automatic_axis_entry_is_enabled_once_the_range_is_manual` | `Automatic value axis` returns a manual range to automatic |
//! | `the_selection_panel_and_the_menu_fill_a_plot` | Display ▸ Fill down to zero and the plot menu toggle `fill` |
//! | `the_selection_panel_switches_samples_on_and_the_menu_too` | Display ▸ Show samples and the plot menu toggle `show_samples` |
//! | `two_cursors_show_one_table_with_the_values_at_both` | A and B placed → one table under the plot, with each channel's value at A and at B, and the change of a number |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless_choosing`, `fixture`, `drop_files`, `wait_for_loads`, `tab_title` from `app/src/tests/mod.rs` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{fixture, headless_choosing, headless_choosing_every, open_in_one_plot, tab_title};
use crate::app::OctantApp;
use crate::state::views::PlotView;
use crate::state::{CursorId, Intent, ViewId};
use crate::tests::arrange::{place_cursors, show};
use crate::ui::views::plot::PLOT_LABEL;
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

fn pressure() -> ChannelId {
    ChannelId::parse("bench_run/chamber_pressure").unwrap()
}

/// The first plot.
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

/// The plot's gesture area.
fn area(harness: &Harness<'_, OctantApp>) -> egui::Rect {
    harness.get_by_label(PLOT_LABEL).rect()
}

/// Presses at `from`, drags to `to` in steps and releases.
fn drag(harness: &mut Harness<'_, OctantApp>, from: egui::Pos2, to: egui::Pos2) {
    harness.hover_at(from);
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
    for step in 1..=4 {
        harness.hover_at(from + (to - from) * (step as f32 / 4.0));
        harness.step();
    }
    harness.event(egui::Event::PointerButton {
        pos: to,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(2);
}

/// Clicks at `at`: hovers there first, then presses and releases.
fn click(harness: &mut Harness<'_, OctantApp>, at: egui::Pos2) {
    // Arrive from beside it, so the pointer is surely moved onto the target.
    harness.hover_at(at + egui::vec2(3.0, 0.0));
    harness.step();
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
    harness.run_steps(2);
}

/// Right-clicks at `at`.
fn right_click(harness: &mut Harness<'_, OctantApp>, at: egui::Pos2) {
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
}

#[test]
fn clicking_a_legend_entry_hides_and_shows_its_channel() {
    let mut harness = bench();
    let entry = |harness: &Harness<'_, OctantApp>| {
        harness
            .query_all_by_label_contains("chamber pressure ")
            .find(|node| text_of(node).starts_with("chamber pressure "))
            .expect("the pressure's legend entry")
            .rect()
    };
    assert!(plot(&harness).hidden.is_empty());
    let at = entry(&harness).center();
    click(&mut harness, at);
    assert!(plot(&harness).hidden.contains(&pressure()), "hidden");
    assert!(
        plot(&harness).channels.contains(&pressure()),
        "still in the plot"
    );
    assert!(
        harness
            .query_all_by_label_contains("chamber pressure ")
            .any(|node| text_of(&node).starts_with("chamber pressure ")),
        "its entry stays, dimmed, so it can be shown again"
    );
    assert!(
        harness
            .state()
            .state
            .cursors_for(ViewId(1))
            .get(CursorId::A)
            .is_none(),
        "the click was the legend's, not a cursor"
    );
    // Not a double-click: let it pass.
    harness.run_steps(40);
    click(&mut harness, at);
    assert!(plot(&harness).hidden.is_empty(), "shown again");
}

#[test]
fn a_vertical_drag_pans_the_value_axis_into_a_manual_range() {
    let mut harness = bench();
    assert_eq!(plot(&harness).range, None, "automatic to begin with");
    let rect = area(&harness);
    let from = rect.center();
    drag(&mut harness, from, from + egui::vec2(0.0, 60.0));
    let moved = plot(&harness).range.expect("the drag made the axis manual");
    // Dragging down shows higher values: the range moves up.
    drag(&mut harness, from, from + egui::vec2(0.0, 60.0));
    let again = plot(&harness).range.expect("still manual");
    assert!(
        again.low > moved.low && again.high > moved.high,
        "{moved:?} {again:?}"
    );
    assert!(
        (again.high - again.low - (moved.high - moved.low)).abs() < 1e-6,
        "panning keeps the span"
    );
}

#[test]
fn shift_scroll_zooms_the_value_axis_and_a_double_click_resets_it() {
    // Frames 1/30 s apart, so two clicks in two frames are a double-click.
    let mut harness = headless_choosing_every(Vec::new(), 1.0 / 30.0);
    open_in_one_plot(&mut harness, vec![fixture("bench_run.csv")]);
    let center = area(&harness).center();
    let extent = harness.state().state.time().unwrap().extent().clone();
    harness.hover_at(center);
    harness.step();
    // Shift is held while the wheel scrolls (the scroll eases over frames).
    harness.event(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT));
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 300.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::SHIFT,
    });
    harness.run_steps(12);
    harness.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    harness.run_steps(2);
    let range = plot(&harness)
        .range
        .expect("Shift + wheel made the axis manual");
    assert!(range.low < range.high);
    assert_eq!(
        *harness.state().state.time().unwrap().visible(),
        extent,
        "Shift + wheel leaves time alone"
    );
    // Zoom time too, so the double-click has two things to reset.
    harness.state_mut().state.apply(Intent::Zoom {
        view: ViewId(1),
        factor: 0.5,
        around: *extent.start(),
    });
    harness.run_steps(12);
    assert_ne!(*harness.state().state.time().unwrap().visible(), extent);
    harness.get_by_label(PLOT_LABEL).hover();
    harness.step();
    for _ in 0..2 {
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        harness.step();
    }
    harness.run_steps(4);
    assert_eq!(plot(&harness).range, None, "the value axis is automatic");
    assert_eq!(
        *harness.state().state.time().unwrap().visible(),
        extent,
        "and time shows everything"
    );
}

#[test]
fn the_menu_places_a_cursor_where_it_was_opened() {
    let mut harness = bench();
    let rect = area(&harness);
    let at = egui::pos2(rect.left() + rect.width() * 0.75, rect.bottom() - 40.0);
    right_click(&mut harness, at);
    harness.get_by_label("Place cursor B here").click();
    harness.run_steps(2);
    let b = harness
        .state()
        .state
        .cursors_for(ViewId(1))
        .get(CursorId::B)
        .expect("cursor B is placed");
    let window = harness.state().state.time().unwrap();
    let (start, end) = (
        window.visible().start().as_nanos(),
        window.visible().end().as_nanos(),
    );
    let share = (b.as_nanos() - start) as f64 / (end - start) as f64;
    assert!(
        (share - 0.75).abs() < 0.03,
        "B is about three quarters along: {share}"
    );
    assert!(harness
        .state()
        .state
        .cursors_for(ViewId(1))
        .get(CursorId::A)
        .is_none());
}

#[test]
fn the_menu_removes_a_channel_and_offers_the_automatic_axis_only_when_manual() {
    let mut harness = bench();
    let rect = area(&harness);
    let at = egui::pos2(rect.center().x, rect.bottom() - 40.0);
    right_click(&mut harness, at);
    assert!(
        harness
            .get_by_label("Automatic value axis")
            .accesskit_node()
            .is_disabled(),
        "the axis is automatic: nothing to reset"
    );
    harness.get_by_label_contains("Remove channel").click();
    harness.run_steps(4);
    // The submenu lists the plot's channels; its entries come last.
    harness
        .query_all_by_label("chamber pressure")
        .last()
        .expect("the channel in the submenu")
        .click();
    harness.run_steps(4);
    assert!(!plot(&harness).channels.contains(&pressure()));
}

#[test]
fn a_plot_is_titled_by_its_channels_with_a_count_after_two() {
    let mut harness = bench();
    assert_eq!(
        tab_title(&harness, ViewId(1)),
        "chamber pressure, chamber temperature +3"
    );
    assert!(
        harness
            .query_by_label("chamber pressure, chamber temperature +3")
            .is_some(),
        "the tab says it"
    );
    super::add_plot(&mut harness);
    assert_eq!(tab_title(&harness, ViewId(2)), "Plot 2", "no channel yet");
    show(&mut harness, ViewId(2), &[pressure()]);
    harness.run();
    assert_eq!(tab_title(&harness, ViewId(2)), "chamber pressure");
}

#[test]
fn the_automatic_axis_entry_is_enabled_once_the_range_is_manual() {
    let mut harness = bench();
    harness.state_mut().state.apply(Intent::SetPlotRange {
        view: ViewId(1),
        range: crate::state::views::ValueRange::new(0.0, 10.0),
    });
    harness.run();
    let rect = area(&harness);
    right_click(
        &mut harness,
        egui::pos2(rect.center().x, rect.bottom() - 40.0),
    );
    let entry = harness.get_by_label("Automatic value axis");
    assert!(!entry.accesskit_node().is_disabled());
    entry.click();
    harness.run_steps(2);
    assert_eq!(plot(&harness).range, None);
}

/// The text of a node, from its label or its value.
fn text_of(node: &egui_kittest::Node<'_>) -> String {
    let accessible = node.accesskit_node();
    accessible
        .label()
        .or_else(|| accessible.value())
        .unwrap_or_default()
}

#[test]
fn the_selection_panel_switches_samples_on_and_the_menu_too() {
    use crate::ui::views::plot::selection::SHOW_SAMPLES_LABEL;
    let mut harness = bench();
    assert!(!plot(&harness).show_samples);
    harness.get_by_label(SHOW_SAMPLES_LABEL).click();
    harness.run_steps(2);
    assert!(plot(&harness).show_samples, "the Display checkbox");
    let rect = area(&harness);
    right_click(
        &mut harness,
        egui::pos2(rect.center().x, rect.bottom() - 40.0),
    );
    harness
        .query_all_by_label(SHOW_SAMPLES_LABEL)
        .last()
        .expect("the menu's entry")
        .click();
    harness.run_steps(2);
    assert!(!plot(&harness).show_samples, "the menu's entry");
}

#[test]
fn the_selection_panel_and_the_menu_fill_a_plot() {
    use crate::ui::views::plot::area::FILL_LABEL;
    let mut harness = bench();
    harness.get_by_label(FILL_LABEL).click();
    harness.run_steps(2);
    assert!(plot(&harness).fill, "the Display checkbox");
    let rect = area(&harness);
    right_click(
        &mut harness,
        egui::pos2(rect.center().x, rect.bottom() - 40.0),
    );
    let entries: Vec<_> = harness.query_all_by_label(FILL_LABEL).collect();
    entries.last().expect("the menu's entry").click();
    harness.run_steps(2);
    assert!(!plot(&harness).fill, "the menu's entry");
}

#[test]
fn two_cursors_show_one_table_with_the_values_at_both() {
    let mut harness = bench();
    place_cursors(&mut harness, ViewId(1), 2_000, 5_000);
    harness.run();
    let places = |text: &str| -> Vec<f32> {
        let nodes = harness.query_all_by_label(text);
        nodes.map(|node| node.rect().center().y).collect()
    };
    let change = places("+0.006 bar");
    assert_eq!(change.len(), 1, "the change of the pressure, once");
    for value in ["2.727 bar", "2.733 bar"] {
        let mut rows = places(value).into_iter();
        assert!(rows.any(|y| (y - change[0]).abs() < 2.0), "{value}");
    }
    // The section of the on/off channels has both too.
    assert_eq!(places("At B").len(), 2);
    assert_eq!(places("Rising edges").len(), 1);
}
