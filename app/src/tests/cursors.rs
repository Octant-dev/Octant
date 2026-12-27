//! # Cursor Tests
//!
//! Places and moves the measurement cursors through the real shell, as a user
//! would: a click places A, Shift and click places B and the header shows the
//! time between them, dragging a cursor's line moves it without panning,
//! dragging anywhere else still pans, and Escape clears both.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/cursors.rs` | Tests | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `a_click_places_a_and_shift_click_places_b` | click → A; Shift and click → B; the header reads `Δt` |
//! | `dragging_a_cursors_line_moves_it_without_panning` | a press within 4 pt of A, then a drag → A moves, the visible range stays |
//! | `dragging_elsewhere_still_pans` | a press far from every cursor → the range moves, A stays |
//! | `escape_clears_both_cursors` | Escape → no cursors, no `Δt` |
//! | `a_lanes_menu_sets_its_channels_color_and_width` | right-click a legend entry, Color 5, then Line width: Thick → the channel's display holds both |
//! | `a_lanes_legend_reads_its_values_at_cursor_a` | A at 1 s and B at 4 s → the legend reads `chamber pressure 2.173 bar`, `valve open true` and `mode BURN` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless_choosing`, `fixture`, `drop_files`, `wait_for_loads` from `app/src/tests/mod.rs`; [`PLOT_LABEL`], [`DELTA_LABEL`] |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{fixture, headless_choosing, open_in_one_plot, to_lanes};
use crate::app::OctantApp;
use crate::state::{CursorId, Intent, ViewId};
use crate::tests::arrange::place_cursors;
use crate::ui::regions::timeline::DELTA_LABEL;
use crate::ui::views::plot::PLOT_LABEL;
use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use octant_origin::TimeRange;

/// A harness with the bench recording open, zoomed to its middle half so
/// that panning has room.
fn bench() -> Harness<'static, OctantApp> {
    let mut harness = headless_choosing(Vec::new());
    open_in_one_plot(&mut harness, vec![fixture("bench_run.csv")]);
    to_lanes(&mut harness);
    let extent = harness.state().state.time().unwrap().extent().clone();
    let span = extent.end().as_nanos() - extent.start().as_nanos();
    let start = octant_origin::Timestamp::from_nanos(extent.start().as_nanos() + span / 4);
    let end = octant_origin::Timestamp::from_nanos(extent.start().as_nanos() + span / 4 * 3);
    harness
        .state_mut()
        .state
        .apply(Intent::SetVisibleRange(start..=end));
    harness.run();
    harness
}

fn visible(harness: &Harness<'_, OctantApp>) -> TimeRange {
    harness.state().state.time().unwrap().visible().clone()
}

/// The plot columns' rectangle.
fn plot(harness: &Harness<'_, OctantApp>) -> egui::Rect {
    harness.get_by_label(PLOT_LABEL).rect()
}

/// A press, a release and a frame at `pos`, with `modifiers` held.
fn click(harness: &mut Harness<'_, OctantApp>, pos: egui::Pos2, modifiers: egui::Modifiers) {
    harness.hover_at(pos);
    harness.step();
    for pressed in [true, false] {
        harness.event_modifiers(
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers,
            },
            modifiers,
        );
        harness.step();
    }
    harness.run_steps(2);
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

fn cursor(harness: &Harness<'_, OctantApp>, which: CursorId) -> Option<i64> {
    harness
        .state()
        .state
        .cursors_for(ViewId(1))
        .get(which)
        .map(octant_origin::Timestamp::as_nanos)
}

/// Places A in the left of the plot and B in the right, by clicking.
fn place_both(harness: &mut Harness<'_, OctantApp>) {
    let rect = plot(harness);
    click(
        harness,
        egui::pos2(rect.left() + rect.width() * 0.3, rect.center().y),
        egui::Modifiers::NONE,
    );
    click(
        harness,
        egui::pos2(rect.left() + rect.width() * 0.7, rect.center().y),
        egui::Modifiers::SHIFT,
    );
}

#[test]
fn a_click_places_a_and_shift_click_places_b() {
    let mut harness = bench();
    let rect = plot(&harness);
    click(
        &mut harness,
        egui::pos2(rect.left() + rect.width() * 0.3, rect.center().y),
        egui::Modifiers::NONE,
    );
    assert!(cursor(&harness, CursorId::A).is_some(), "a click places A");
    assert!(cursor(&harness, CursorId::B).is_none());
    assert!(harness.query_by_label_contains(DELTA_LABEL).is_none());

    click(
        &mut harness,
        egui::pos2(rect.left() + rect.width() * 0.7, rect.center().y),
        egui::Modifiers::SHIFT,
    );
    let (a, b) = (
        cursor(&harness, CursorId::A).unwrap(),
        cursor(&harness, CursorId::B).unwrap(),
    );
    assert!(b > a, "B is to the right of A");
    assert!(
        harness.query_by_label_contains(DELTA_LABEL).is_some(),
        "the header shows the time between them"
    );
}

#[test]
fn dragging_a_cursors_line_moves_it_without_panning() {
    let mut harness = bench();
    place_both(&mut harness);
    let range = visible(&harness);
    let a_before = cursor(&harness, CursorId::A).unwrap();
    let rect = plot(&harness);
    // A was placed by a click at 30 % of the column's width; press 2 pt
    // beside its line.
    let x = rect.left() + rect.width() * 0.3 + 2.0;
    let y = rect.center().y;
    drag(&mut harness, egui::pos2(x, y), egui::pos2(x + 60.0, y));
    let a_after = cursor(&harness, CursorId::A).unwrap();
    assert!(a_after > a_before, "A moved to the right");
    assert_eq!(visible(&harness), range, "the view did not pan");
}

#[test]
fn dragging_elsewhere_still_pans() {
    let mut harness = bench();
    place_both(&mut harness);
    let range = visible(&harness);
    let a_before = cursor(&harness, CursorId::A).unwrap();
    let rect = plot(&harness);
    // The middle of the plot is far from both cursors.
    let from = egui::pos2(rect.center().x, rect.center().y);
    drag(&mut harness, from, from + egui::vec2(-60.0, 0.0));
    assert!(visible(&harness).start() > range.start(), "the view panned");
    assert_eq!(cursor(&harness, CursorId::A), Some(a_before), "A stayed");
}

#[test]
fn escape_clears_both_cursors() {
    let mut harness = bench();
    place_both(&mut harness);
    assert!(harness.query_by_label_contains(DELTA_LABEL).is_some());
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(cursor(&harness, CursorId::A).is_none());
    assert!(cursor(&harness, CursorId::B).is_none());
    assert!(harness.query_by_label_contains(DELTA_LABEL).is_none());
}

/// Returns the rectangle of the legend entry (left of the plot area, right of
/// Sources) whose accessible name starts with `label`: the name, then the
/// value at the hover, else at A, else the last sample.
fn legend_entry(harness: &Harness<'_, OctantApp>, label: &str) -> Option<egui::Rect> {
    use egui_kittest::kittest::NodeT;
    let left = plot(harness).left();
    harness
        .query_all_by_label_contains(label)
        .find(|node| {
            let accessible = node.accesskit_node();
            let text = accessible
                .label()
                .or_else(|| accessible.value())
                .unwrap_or_default();
            text.starts_with(label)
                && !text.contains("value axis")
                && node.rect().right() <= left
                && node.rect().left() > 295.0
        })
        .map(|node| node.rect())
}

#[test]
fn a_lanes_legend_reads_its_values_at_cursor_a() {
    let mut harness = bench();
    place_cursors(&mut harness, ViewId(1), 1_000, 4_000);
    harness.run();
    // bench_run's valve opens at 1 s and closes at 5 s; the mode is IDLE
    // before 1 s and BURN from there to 5 s.
    for label in ["chamber pressure 2.173 bar", "valve open true", "mode BURN"] {
        assert!(legend_entry(&harness, label).is_some(), "{label}");
    }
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

#[test]
fn a_lanes_menu_sets_its_channels_color_and_width() {
    use crate::state::LineWidth;
    use octant_origin::ChannelId;

    let mut harness = bench();
    let id = ChannelId::parse("bench_run/chamber_pressure").unwrap();
    // The channel's legend entry carries its menu.
    let lane = legend_entry(&harness, "chamber pressure ")
        .expect("the pressure's legend entry")
        .center();
    right_click(&mut harness, lane);
    // The color square opens the picker; a pale set's color is a choice.
    harness
        .get_by_label(crate::ui::views::plot::settings::COLOR_LABEL)
        .click();
    harness.run_steps(2);
    harness.get_by_label("Pastel 6").click();
    harness.run_steps(2);
    right_click(&mut harness, lane);
    // The menu is as wide as its content, not the window.
    let item = harness.get_by_label("Line width: Thick").rect();
    assert!(item.width() < 240.0, "the menu is {} wide", item.width());
    harness.get_by_label("Line width: Thick").click();
    harness.run_steps(2);
    let display = *harness.state().state.display(&id).unwrap();
    assert_eq!(
        display.color,
        Some(crate::theme::palette::PALE_SETS[0].1[5])
    );
    assert_eq!(display.width, LineWidth::Thick);
    assert!(
        harness.query_by_label("Pastel 6").is_none(),
        "the menu closed after a choice"
    );
}
