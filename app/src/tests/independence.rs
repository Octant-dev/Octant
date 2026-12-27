//! # Independent Plot Tests
//!
//! Two plots side by side, driven as a user would: unlink the right one with
//! its tab bar's toggle and zoom it, and the left plot's axis stays; link it
//! again and it takes the shared range back; a cursor placed in one plot is
//! not drawn in the other.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/independence.rs` | Tests | Arturo de los Rios | 2026-11-17 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `an_unlinked_plot_zooms_alone_and_linking_takes_the_shared_range_back` | Unlink time on the right plot, scroll over it → the left axis is unchanged and the right changed; Link time → the right shows the shared range |
//! | `a_cursor_placed_in_one_plot_is_not_in_the_other` | a click in the left plot → A in its cursors only |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless_choosing`, `fixture`, `drop_files`, `wait_for_loads` from `app/src/tests/mod.rs`; the dock's and the plot panel's accessible names |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{fixture, headless_choosing, open_in_one_plot};
use crate::app::OctantApp;
use crate::state::{CursorId, ViewId};
use crate::ui::dock::tabs::{LINK_LABEL, MENU_LABEL, SPLIT_RIGHT_LABEL, UNLINK_LABEL};
use crate::ui::views::plot::axes::TIME_AXIS_LABEL;
use crate::ui::views::plot::PLOT_LABEL;
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

/// The bench recording split right: Plot 1 on the left, Plot 2 on the right.
fn split() -> Harness<'static, OctantApp> {
    let mut harness = headless_choosing(Vec::new());
    open_in_one_plot(&mut harness, vec![fixture("bench_run.csv")]);
    harness
        .query_all_by_label(MENU_LABEL)
        .next()
        .expect("a panel menu")
        .click();
    harness.run();
    harness.get_by_label(SPLIT_RIGHT_LABEL).click();
    harness.run();
    harness
}

/// The time axes' labels, in tree order.
fn axes(harness: &Harness<'_, OctantApp>) -> Vec<String> {
    harness
        .query_all_by_label_contains(TIME_AXIS_LABEL)
        .map(|node| {
            let accessible = node.accesskit_node();
            accessible
                .label()
                .or_else(|| accessible.value())
                .unwrap_or_default()
        })
        .collect()
}

#[test]
fn an_unlinked_plot_zooms_alone_and_linking_takes_the_shared_range_back() {
    let mut harness = split();
    harness
        .query_all_by_label(UNLINK_LABEL)
        .nth(1)
        .expect("the right plot's link toggle")
        .click();
    harness.run();
    let before = axes(&harness);

    let right = harness
        .query_all_by_label(PLOT_LABEL)
        .nth(1)
        .expect("the right plot")
        .rect();
    harness.hover_at(right.center());
    harness.step();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 300.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(12);
    let after = axes(&harness);
    assert_eq!(after[0], before[0], "the left axis did not change");
    assert_ne!(after[1], before[1], "the right axis zoomed");

    let state = &harness.state().state;
    let shared = state.time().unwrap().visible().clone();
    assert_ne!(state.time_for(ViewId(2)).unwrap().visible().clone(), shared);

    harness.get_by_label(LINK_LABEL).click();
    harness.run();
    let state = &harness.state().state;
    assert_eq!(
        state.time_for(ViewId(2)).unwrap().visible().clone(),
        *state.time().unwrap().visible(),
        "linked again: the shared range"
    );
}

#[test]
fn a_cursor_placed_in_one_plot_is_not_in_the_other() {
    let mut harness = split();
    let left = harness
        .query_all_by_label(PLOT_LABEL)
        .next()
        .expect("the left plot")
        .rect();
    let at = left.center();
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
    let state = &harness.state().state;
    assert!(state.cursors_for(ViewId(1)).get(CursorId::A).is_some());
    assert!(state.cursors_for(ViewId(2)).get(CursorId::A).is_none());
}
