//! # On/Off And State Row Tests
//!
//! The rows of grouped lanes driven as a user would: a highlight chosen from
//! a legend entry's menu shows a chip (with ` only` when the others are
//! hidden), the row style is chosen in Selection, and the defaults stay the
//! defaults.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/state_rows.rs` | Tests | Arturo de los Rios | 2026-11-17 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `a_highlight_chosen_from_the_menu_is_set_and_shown_as_a_chip` | right-click the health entry, tick WARN → the plot holds it and the entry's name says `(WARN)` |
//! | `others_only_adds_only_to_the_chip` | Others: Only → `(WARN only)`; unticking WARN removes the highlight and the chip |
//! | `steps_are_chosen_in_selection` | Rows: Steps in Selection → the plot's row style; bars are the default |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless_choosing`, `fixture`, `drop_files`, `wait_for_loads` from `app/src/tests/mod.rs`; the fixture `hot_fire.csv` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{drop_files, fixture, headless_choosing, wait_for_loads};
use crate::app::OctantApp;
use crate::state::views::{RowStyle, Stacking};
use crate::state::{Intent, ViewId};
use crate::ui::views::plot::PLOT_LABEL;
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use octant_origin::ChannelId;

/// The hot fire recording in one plot in lanes.
pub(super) fn hot_fire() -> Harness<'static, OctantApp> {
    let mut harness = headless_choosing(Vec::new());
    open_hot_fire(&mut harness);
    harness
}

/// Opens the hot fire recording in `harness`, in one plot in lanes.
pub(super) fn open_hot_fire(harness: &mut Harness<'_, OctantApp>) {
    drop_files(harness, vec![fixture("hot_fire.csv")]);
    wait_for_loads(harness);
    let state = &mut harness.state_mut().state;
    state.gather_in_first_plot();
    state.apply(Intent::SetStacking {
        view: ViewId(1),
        stacking: Stacking::Lanes,
    });
    harness.run();
}

fn health() -> ChannelId {
    ChannelId::parse("hot_fire/health").unwrap()
}

fn plot(harness: &Harness<'_, OctantApp>) -> crate::state::views::PlotView {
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

/// The legend entry whose name starts with `prefix`, left of the plot area.
fn entry(harness: &Harness<'_, OctantApp>, prefix: &str) -> (egui::Rect, String) {
    let left = harness.get_by_label(PLOT_LABEL).rect().left();
    harness
        .query_all_by_label_contains(prefix)
        .find_map(|node| {
            let accessible = node.accesskit_node();
            let text = accessible
                .label()
                .or_else(|| accessible.value())
                .unwrap_or_default();
            (text.starts_with(prefix)
                && !text.contains("value axis")
                && node.rect().right() <= left
                && node.rect().left() > 295.0)
                .then(|| (node.rect(), text.clone()))
        })
        .unwrap_or_else(|| panic!("no legend entry {prefix:?}"))
}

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
fn a_highlight_chosen_from_the_menu_is_set_and_shown_as_a_chip() {
    let mut harness = hot_fire();
    assert!(plot(&harness).highlight.is_empty());
    assert!(
        !entry(&harness, "health ").1.contains('('),
        "no chip by default"
    );
    let at = entry(&harness, "health ").0.center();
    right_click(&mut harness, at);
    harness.get_by_label("Highlight: WARN").click();
    harness.run_steps(2);
    let held = plot(&harness).highlight;
    assert_eq!(held.len(), 1);
    assert!(held[&health()].states.contains("WARN"));
    assert!(entry(&harness, "health ").1.ends_with("(WARN)"));
}

#[test]
fn others_only_adds_only_to_the_chip() {
    let mut harness = hot_fire();
    let at = entry(&harness, "health ").0.center();
    right_click(&mut harness, at);
    harness.get_by_label("Highlight: WARN").click();
    harness.run_steps(2);
    let at = entry(&harness, "health ").0.center();
    right_click(&mut harness, at);
    harness.get_by_label("Others: Only").click();
    harness.run_steps(2);
    assert!(entry(&harness, "health ").1.ends_with("(WARN only)"));
    assert!(plot(&harness).highlight[&health()].only);
    // Unticking the state clears the highlight, and with it the chip.
    let at = entry(&harness, "health ").0.center();
    right_click(&mut harness, at);
    harness.get_by_label("Highlight: WARN").click();
    harness.run_steps(2);
    assert!(plot(&harness).highlight.is_empty());
    assert!(!entry(&harness, "health ").1.contains('('));
}

#[test]
fn steps_are_chosen_in_selection() {
    let mut harness = hot_fire();
    assert_eq!(plot(&harness).rows, RowStyle::Bars);
    harness.get_by_label("Rows: Steps").click();
    harness.run_steps(2);
    assert_eq!(plot(&harness).rows, RowStyle::Steps);
    harness.get_by_label("Rows: Bars").click();
    harness.run_steps(2);
    assert_eq!(plot(&harness).rows, RowStyle::Bars);
}
