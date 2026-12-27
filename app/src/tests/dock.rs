//! # Dock Tests
//!
//! Drives the dock through the real shell: a split gives two plot panels,
//! each with its own time axis; the divider resizes them; tabs switch the
//! active view; a panel maximizes and restores; the one time window and the
//! hover time are shared by every panel.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/dock.rs` | Tests | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `split_right_gives_two_panels_each_with_its_own_axis` | the panel menu → Split right → two plot panels side by side, two time axes, one in each |
//! | `dragging_the_divider_changes_the_fractions` | a drag on the divider → the root split's fractions in the state |
//! | `many_tabs_stay_inside_the_bar_and_the_list_reaches_every_one` | twenty tabs in one panel → those shown end before the controls, the active one among them; the chevron list shows the first plot |
//! | `dragging_a_tab_into_another_panel_makes_it_a_tab_there` | Plot 2's tab dragged onto the left panel's middle → one panel with both tabs, Plot 2 active |
//! | `dragging_a_tab_to_an_edge_makes_a_new_panel_there` | a second tab dragged to its panel's left edge → a new panel at the left; released outside the panels → nothing moves |
//! | `a_tab_adds_a_view_and_clicking_the_first_tab_activates_it` | `+`, then the first tab → the active view and its swatches follow |
//! | `escape_closes_a_menu_before_it_clears_the_cursors` | a plot's menu opened by a right-click, Escape: the menu closes and cursor A stays; a second Escape over the plot clears it |
//! | `a_panel_maximizes_and_restores_and_escape_restores_first` | Maximize, Restore, and Escape before it clears the cursors |
//! | `the_arrows_turn_the_pages_and_a_hidden_page_is_not_drawn` | New page, the arrows, Ctrl Page Up and Down, and the panel menu's moves between pages |
//! | `scrolling_one_panel_zooms_both_axes` | wheel over the right panel → the shared window zooms and both axes change |
//! | `hovering_one_panel_draws_the_hover_in_the_other` | the pointer over the left panel → the right panel's gutter reads the hover value |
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
use crate::state::layout::Node;
use crate::state::{CursorId, ViewId};
use crate::tests::arrange::{place_cursor, show};
use crate::ui::dock::divider::DIVIDER_LABEL;
use crate::ui::dock::tabs::{
    ADD_TAB_LABEL, MAXIMIZE_LABEL, MENU_LABEL, RESTORE_LABEL, SPLIT_RIGHT_LABEL, TO_NEW_PAGE_LABEL,
    TO_PREVIOUS_PAGE_LABEL,
};
use crate::ui::regions::pages::{NEW_LABEL, NEXT_LABEL, PREVIOUS_LABEL};
use crate::ui::views::plot::axes::TIME_AXIS_LABEL;
use crate::ui::views::plot::PLOT_LABEL;
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

/// The bench recording open in one panel.
fn bench() -> Harness<'static, OctantApp> {
    let mut harness = headless_choosing(Vec::new());
    open_in_one_plot(&mut harness, vec![fixture("bench_run.csv")]);
    harness
}

/// The bench recording, split right: Plot 1 (the recording) on the left, an
/// empty Plot 2 on the right.
fn split() -> Harness<'static, OctantApp> {
    let mut harness = bench();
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

/// The plot panels' gesture areas, in tree order.
fn plots(harness: &Harness<'_, OctantApp>) -> Vec<egui::Rect> {
    harness
        .query_all_by_label(PLOT_LABEL)
        .map(|node| node.rect())
        .collect()
}

/// The time axes, as `(rect, label)`, in tree order.
fn axes(harness: &Harness<'_, OctantApp>) -> Vec<(egui::Rect, String)> {
    harness
        .query_all_by_label_contains(TIME_AXIS_LABEL)
        .map(|node| {
            let accessible = node.accesskit_node();
            let label = accessible
                .label()
                .or_else(|| accessible.value())
                .unwrap_or_default();
            (node.rect(), label)
        })
        .collect()
}

/// The root split's fractions.
fn fractions(harness: &Harness<'_, OctantApp>) -> Vec<f32> {
    match harness.state().state.layout().page() {
        Node::Split { fractions, .. } => fractions.clone(),
        Node::Tabs { .. } => Vec::new(),
    }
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

#[test]
fn split_right_gives_two_panels_each_with_its_own_axis() {
    let harness = split();
    let plots = plots(&harness);
    assert_eq!(plots.len(), 2, "two plot panels");
    assert!(plots[0].right() <= plots[1].left(), "side by side");
    assert!(
        (plots[0].bottom() - plots[1].bottom()).abs() < 1.0,
        "on one row, not stacked"
    );
    let axes = axes(&harness);
    assert_eq!(axes.len(), 2, "one time axis each");
    assert!(
        axes[0].0.right() <= axes[1].0.left(),
        "the first axis is under the first plot"
    );
    for ((axis, _), plot) in axes.iter().zip(&plots) {
        assert!(
            axis.left() >= plot.left() - 1.0 && axis.right() <= plot.right() + 1.0,
            "the axis {axis:?} lies under its plot {plot:?}"
        );
    }
    assert!(
        harness
            .query_by_label(crate::ui::views::plot::EMPTY_HINT)
            .is_some(),
        "the new plot is empty and says so"
    );
}

#[test]
fn dragging_the_divider_changes_the_fractions() {
    let mut harness = split();
    assert_eq!(fractions(&harness), vec![0.5, 0.5]);
    let divider = harness.get_by_label(DIVIDER_LABEL).rect().center();
    drag(&mut harness, divider, divider + egui::vec2(120.0, 0.0));
    let after = fractions(&harness);
    assert!(after[0] > 0.55, "the first panel grew: {after:?}");
    assert!((after.iter().sum::<f32>() - 1.0).abs() < 1e-3);
    assert_eq!(
        harness
            .state()
            .state
            .layout()
            .check(harness.state().state.views()),
        Ok(())
    );
}

/// The centre of the tab of `view`: the node with its title that is a tab bar
/// high (the Selection header repeats the title).
fn tab_of(harness: &Harness<'_, OctantApp>, view: ViewId) -> egui::Pos2 {
    let title = super::tab_title(harness, view);
    let tab = harness
        .query_all_by_label(&title)
        .map(|node| node.rect())
        .find(|rect| (rect.height() - crate::ui::dock::TAB_BAR_HEIGHT).abs() < 1.0)
        .expect("the view's tab");
    tab.center()
}

/// The views of each panel, in reading order.
fn groups(harness: &Harness<'_, OctantApp>) -> Vec<Vec<u64>> {
    fn walk(node: &crate::state::layout::Node, out: &mut Vec<Vec<u64>>) {
        match node {
            crate::state::layout::Node::Tabs { views, .. } => {
                out.push(views.iter().map(|view| view.0).collect());
            }
            crate::state::layout::Node::Split { children, .. } => {
                for child in children {
                    walk(child, out);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(harness.state().state.layout().page(), &mut out);
    out
}

#[test]
fn many_tabs_stay_inside_the_bar_and_the_list_reaches_every_one() {
    use crate::ui::dock::tabs::{LINK_LABEL, OVERFLOW_ITEM_PREFIX, OVERFLOW_LABEL, UNLINK_LABEL};
    let mut harness = bench();
    for _ in 0..19 {
        harness.get_by_label(ADD_TAB_LABEL).click();
        harness.run();
    }
    assert_eq!(groups(&harness), vec![(1..=20).collect::<Vec<u64>>()]);
    // The controls at the right start where the link toggle is.
    let controls = harness
        .query_all_by_label(UNLINK_LABEL)
        .chain(harness.query_all_by_label(LINK_LABEL))
        .map(|node| node.rect().left())
        .fold(f32::INFINITY, f32::min);
    let tabs: Vec<egui::Rect> = (1..=20)
        .filter_map(|id| {
            let title = super::tab_title(&harness, ViewId(id));
            let tab = harness
                .query_all_by_label(&title)
                .map(|node| node.rect())
                .find(|rect| (rect.height() - crate::ui::dock::TAB_BAR_HEIGHT).abs() < 1.0);
            tab
        })
        .collect();
    assert!(
        tabs.len() < 20,
        "not every tab fits, the list holds the rest: {tabs:?}"
    );
    for tab in &tabs {
        assert!(
            tab.right() <= controls,
            "a tab reaches the controls: {tab:?}"
        );
    }
    // The active tab (the last added) is in the bar.
    tab_of(&harness, ViewId(20));
    // The list reaches the first plot, which then shows in the bar.
    harness.get_by_label(OVERFLOW_LABEL).click();
    harness.run();
    let first = super::tab_title(&harness, ViewId(1));
    harness
        .get_by_label(&format!("{OVERFLOW_ITEM_PREFIX}{first}"))
        .click();
    harness.run();
    assert_eq!(harness.state().state.views().active().id, ViewId(1));
    tab_of(&harness, ViewId(1));
}

#[test]
fn dragging_a_tab_into_another_panel_makes_it_a_tab_there() {
    let mut harness = split();
    assert_eq!(groups(&harness), vec![vec![1], vec![2]]);
    let tab = tab_of(&harness, ViewId(2));
    let left = plots(&harness)[0];
    drag(&mut harness, tab, left.center());
    assert_eq!(groups(&harness), vec![vec![1, 2]], "one panel, two tabs");
    assert_eq!(harness.state().state.views().active().id, ViewId(2));
    let state = &harness.state().state;
    assert_eq!(state.layout().check(state.views()), Ok(()));
}

#[test]
fn the_terminal_tab_can_be_dragged_onto_another_panel_and_is_drawn_there() {
    use crate::state::{LiveId, LiveKind};
    use crate::ui::views::terminal::PAUSE_BUTTON;
    use octant_origin::Timestamp;
    let mut harness = split();
    harness
        .state_mut()
        .state
        .open_terminal("board".to_owned(), LiveId(1), LiveKind::Serial);
    harness.state_mut().state.terminal_push(vec![(
        Timestamp::from_nanos(1),
        b"hello board".to_vec(),
        false,
    )]);
    harness.run();
    let terminal = harness.state().state.views().terminal().unwrap();
    assert_eq!(terminal, ViewId(3));
    harness.get_by_label(PAUSE_BUTTON);
    harness.get_by_label("hello board");
    let tab = tab_of(&harness, terminal);
    let left = plots(&harness)[0];
    drag(&mut harness, tab, left.center());
    assert!(
        groups(&harness).contains(&vec![1, 3]),
        "the terminal is a tab beside Plot 1: {:?}",
        groups(&harness)
    );
    assert_eq!(harness.state().state.views().active().id, terminal);
    let state = &harness.state().state;
    assert_eq!(state.layout().check(state.views()), Ok(()));
    assert!(state.terminal().is_some(), "moving does not close it");
    harness.get_by_label(PAUSE_BUTTON);
    harness.get_by_label("hello board");
}

#[test]
fn escape_cancelling_a_tab_drag_keeps_the_cursors() {
    let mut harness = split();
    place_cursor(&mut harness, ViewId(1), CursorId::A, 2_000);
    harness.run();
    // Press Plot 2's tab and carry it over Plot 1, without releasing.
    let from = tab_of(&harness, ViewId(2));
    let to = plots(&harness)[0].center();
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
    assert!(
        crate::ui::dock::drag::dragged(&harness.ctx).is_some(),
        "a drag is in progress"
    );
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    assert!(
        crate::ui::dock::drag::dragged(&harness.ctx).is_none(),
        "Escape ended the drag"
    );
    harness.event(egui::Event::PointerButton {
        pos: to,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(2);
    assert_eq!(groups(&harness), vec![vec![1], vec![2]], "no move happened");
    assert!(
        harness
            .state()
            .state
            .cursors_for(ViewId(1))
            .get(CursorId::A)
            .is_some(),
        "cursor A stays"
    );
}

#[test]
fn escape_clears_the_cursors_of_the_plot_under_the_pointer_only() {
    let mut harness = split();
    for view in [ViewId(1), ViewId(2)] {
        place_cursor(&mut harness, view, CursorId::A, 2_000);
    }
    harness.run();
    let held = |harness: &Harness<'_, OctantApp>, view| {
        harness
            .state()
            .state
            .cursors_for(view)
            .get(CursorId::A)
            .is_some()
    };
    // Over the Sources panel: nothing is cleared.
    harness.hover_at(egui::pos2(150.0, 300.0));
    harness.step();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(held(&harness, ViewId(1)) && held(&harness, ViewId(2)));
    // Over Plot 2: Plot 2's cleared, Plot 1's kept.
    let second = plots(&harness)[1].center();
    harness.hover_at(second);
    harness.step();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(!held(&harness, ViewId(2)), "Plot 2's cursors went");
    assert!(held(&harness, ViewId(1)), "Plot 1's stay");
}

#[test]
fn escape_closes_a_menu_before_it_clears_the_cursors() {
    let mut harness = split();
    place_cursor(&mut harness, ViewId(1), CursorId::A, 2_000);
    harness.run();
    let held = |harness: &Harness<'_, OctantApp>| {
        harness
            .state()
            .state
            .cursors_for(ViewId(1))
            .get(CursorId::A)
            .is_some()
    };
    // Right-click Plot 1 away from the cursor: its menu opens.
    let area = plots(&harness)[0];
    let at = egui::pos2(area.right() - 40.0, area.center().y);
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
    assert!(
        harness.query_by_label("Clear cursors").is_some(),
        "the plot's menu is open"
    );
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    assert!(
        harness.query_by_label("Clear cursors").is_none(),
        "Escape closed the menu"
    );
    assert!(held(&harness), "and cursor A stays");
    // The pointer is still over Plot 1: a second Escape clears it.
    harness.hover_at(at);
    harness.step();
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    assert!(!held(&harness), "the second Escape clears the cursor");
}

#[test]
fn dragging_a_tab_to_an_edge_makes_a_new_panel_there() {
    let mut harness = bench();
    harness.get_by_label(ADD_TAB_LABEL).click();
    harness.run();
    assert_eq!(groups(&harness), vec![vec![1, 2]]);
    let tab = tab_of(&harness, ViewId(2));
    let panel = plots(&harness)[0];
    // The left edge of its own panel: the other tab stays and anchors it.
    drag(
        &mut harness,
        tab,
        egui::pos2(panel.left() + 10.0, panel.center().y),
    );
    assert_eq!(
        groups(&harness),
        vec![vec![2], vec![1]],
        "a new panel at the left"
    );
    let state = &harness.state().state;
    assert_eq!(state.layout().check(state.views()), Ok(()));
    // Released outside any panel: nothing moves.
    let tab = tab_of(&harness, ViewId(2));
    drag(&mut harness, tab, egui::pos2(5.0, 5.0));
    assert_eq!(groups(&harness), vec![vec![2], vec![1]]);
}

#[test]
fn a_tab_adds_a_view_and_clicking_the_first_tab_activates_it() {
    let mut harness = bench();
    harness.get_by_label(ADD_TAB_LABEL).click();
    harness.run();
    assert_eq!(harness.state().state.views().active().title, "Plot 2");
    assert_eq!(plots(&harness).len(), 1, "one group: one panel");
    let first = super::tab_title(&harness, ViewId(1));
    harness.get_by_label(&first).click();
    harness.run();
    let active = harness.state().state.views().active();
    assert_eq!(active.title, "Plot 1");
    assert_eq!(
        active.kind.channels().map_or(0, <[_]>::len),
        5,
        "the swatches follow the first plot"
    );
}

#[test]
fn a_panel_maximizes_and_restores_and_escape_restores_first() {
    let mut harness = split();
    place_cursor(&mut harness, ViewId(1), CursorId::A, 0);
    harness.run();
    assert_eq!(plots(&harness).len(), 2);

    harness
        .query_all_by_label(MAXIMIZE_LABEL)
        .next()
        .unwrap()
        .click();
    harness.run();
    assert_eq!(plots(&harness).len(), 1, "only the maximized panel");
    harness.get_by_label(RESTORE_LABEL).click();
    harness.run();
    assert_eq!(plots(&harness).len(), 2, "restored");

    harness
        .query_all_by_label(MAXIMIZE_LABEL)
        .next()
        .unwrap()
        .click();
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(plots(&harness).len(), 2, "Escape restored the panel");
    assert!(
        harness
            .state()
            .state
            .cursors_for(ViewId(1))
            .get(CursorId::A)
            .is_some(),
        "and did not clear the cursors"
    );
    // Escape clears the plot under the pointer: put the pointer over Plot 1.
    let over_plot_1 = plots(&harness)[0].center();
    harness.hover_at(over_plot_1);
    harness.step();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(
        harness
            .state()
            .state
            .cursors_for(ViewId(1))
            .get(CursorId::A)
            .is_none(),
        "a second Escape clears them"
    );
}

#[test]
fn escape_closes_a_menu_and_then_a_dialog_before_it_restores_a_panel() {
    use crate::ui::regions::settings_dialog::SETTINGS_BUTTON;
    let mut harness = split();
    place_cursor(&mut harness, ViewId(1), CursorId::A, 0);
    harness.run();
    let maximize = harness.query_all_by_label(MAXIMIZE_LABEL).next();
    maximize.unwrap().click();
    harness.run();
    assert_eq!(plots(&harness).len(), 1, "one panel is maximized");
    harness.get_by_label(SETTINGS_BUTTON).click();
    harness.run();
    assert!(harness.state().ui_state.settings_dialog.is_open());
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(!harness.state().ui_state.settings_dialog.is_open());
    assert_eq!(plots(&harness).len(), 1, "only the dialog closed");

    harness.get_by_label(MENU_LABEL).click();
    harness.run();
    assert!(egui::Popup::is_any_open(&harness.ctx));
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(!egui::Popup::is_any_open(&harness.ctx));
    assert_eq!(plots(&harness).len(), 1, "only the menu closed");

    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(
        plots(&harness).len(),
        2,
        "the next press restores the panel"
    );
}

#[test]
fn escape_over_a_plot_closes_a_dialog_and_keeps_the_cursors() {
    use crate::ui::regions::settings_dialog::SETTINGS_BUTTON;
    let mut harness = split();
    place_cursor(&mut harness, ViewId(1), CursorId::A, 0);
    harness.run();
    harness.get_by_label(SETTINGS_BUTTON).click();
    harness.run();
    // A corner of the plot that the dialog, in the middle, leaves free.
    let corner = plots(&harness)[0].left_top() + egui::vec2(12.0, 12.0);
    harness.hover_at(corner);
    harness.step();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(!harness.state().ui_state.settings_dialog.is_open());
    let cursors = harness.state().state.cursors_for(ViewId(1));
    assert!(
        cursors.get(CursorId::A).is_some(),
        "the cursor is still there"
    );
}

#[test]
fn scrolling_one_panel_zooms_both_axes() {
    let mut harness = split();
    let before = axes(&harness);
    let right = plots(&harness)[1];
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
    let span = |harness: &Harness<'_, OctantApp>| {
        let visible = harness.state().state.time().unwrap().visible().clone();
        visible.end().as_nanos() - visible.start().as_nanos()
    };
    let extent = harness.state().state.time().unwrap().extent().clone();
    assert!(span(&harness) < extent.end().as_nanos() - extent.start().as_nanos());
    assert_eq!(after.len(), 2);
    assert_ne!(after[0].1, before[0].1, "the left axis shows the new range");
    assert_ne!(after[1].1, before[1].1, "and so does the right one");
}

#[test]
fn hovering_one_panel_draws_the_hover_in_the_other() {
    let mut harness = split();
    // Plot 2 (active after the split) shows the valve; Plot 1 keeps the rest.
    show(&mut harness, ViewId(2), &["bench_run/valve_open"]);
    harness.run();
    let plots = plots(&harness);
    // The right panel's legend entry for the valve reads `valve open · true …`
    // only at the hovered time.
    let in_right_gutter = |harness: &Harness<'_, OctantApp>| {
        harness
            .query_all_by_label_contains("valve open true")
            .filter(|node| node.rect().left() > plots[0].right())
            .count()
    };
    assert_eq!(in_right_gutter(&harness), 0, "no hover, no value");
    // The middle of the left plot: the valve is open there.
    harness.hover_at(plots[0].center());
    harness.run();
    assert!(
        in_right_gutter(&harness) >= 1,
        "the right panel's legend reads the value at the time hovered on the left"
    );
}

#[test]
fn the_arrows_turn_the_pages_and_a_hidden_page_is_not_drawn() {
    /// Which page is shown, of how many, and how many plots are drawn.
    fn at(harness: &Harness<'_, OctantApp>) -> (usize, usize, usize) {
        let layout = harness.state().state.layout();
        (layout.shown(), layout.pages(), plots(harness).len())
    }
    let click = |harness: &mut Harness<'_, OctantApp>, label: &str| {
        harness.get_by_label(label).click();
        harness.run();
    };
    let mut harness = split();
    assert_eq!(at(&harness), (0, 1, 2));
    // There is no other page to turn to.
    click(&mut harness, NEXT_LABEL);
    click(&mut harness, PREVIOUS_LABEL);
    assert_eq!(at(&harness), (0, 1, 2));
    click(&mut harness, NEW_LABEL);
    assert_eq!(at(&harness), (1, 2, 1));
    assert!(harness.query_by_label("2 / 2").is_some());
    click(&mut harness, PREVIOUS_LABEL);
    assert_eq!(at(&harness), (0, 2, 2));
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::PageDown);
    harness.run();
    assert_eq!(at(&harness), (1, 2, 1));
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::PageUp);
    harness.run();
    assert_eq!(at(&harness), (0, 2, 2));
    // The second panel's view goes to a page of its own, and back.
    let menu = harness.query_all_by_label(MENU_LABEL).last();
    menu.expect("a panel menu").click();
    harness.run();
    click(&mut harness, TO_NEW_PAGE_LABEL);
    assert_eq!(at(&harness), (2, 3, 1));
    click(&mut harness, PREVIOUS_LABEL);
    click(&mut harness, NEXT_LABEL);
    click(&mut harness, MENU_LABEL);
    assert!(harness.query_by_label(TO_NEW_PAGE_LABEL).is_none(), "alone");
    click(&mut harness, TO_PREVIOUS_PAGE_LABEL);
    assert_eq!(at(&harness), (1, 2, 1));
    let views = harness.state().state.views();
    assert_eq!(harness.state().state.layout().check(views), Ok(()));
}
