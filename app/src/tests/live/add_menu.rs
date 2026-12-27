//! # Tests of the Add Menu
//!
//! The + of the Sources panel: its two items, and the shortcut when the panel
//! is hidden.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/live/add_menu.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `ctrl_l_opens_the_form_with_a_source_open_and_the_panel_hidden` | `#[test]` | the shortcut, with a source open and the panel hidden |
//! | `the_plus_menu_is_reachable_with_a_file_open_and_connects`, `the_plus_menu_is_reachable_with_a_live_source_open`, `the_plus_menu_opens_a_file` | `#[test]` | the Sources title row's + menu: its two items under 240 pt, Connect… opening the form, Open file… opening the picker |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`] (its helpers); the real shell |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

/// The menu item named `label`: with an empty panel the same words are also
/// on its buttons, which lie lower, so the topmost node is the item.
fn menu_node<'a>(harness: &'a Harness<'_, OctantApp>, label: &'a str) -> Node<'a> {
    harness
        .get_all_by_label(label)
        .min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .unwrap()
}

/// Opens the title row's menu and returns the rectangles of the button and
/// of the menu's two items.
fn open_menu(harness: &mut Harness<'_, OctantApp>) -> (egui::Rect, [egui::Rect; 2]) {
    let plus = harness.get_by_label(ADD_BUTTON).rect();
    harness.get_by_label(ADD_BUTTON).click();
    harness.run_steps(3);
    let items = [
        menu_node(harness, MENU_OPEN).rect(),
        menu_node(harness, MENU_CONNECT).rect(),
    ];
    (plus, items)
}

/// Checks the menu is narrow and the Connect item opens the form.
fn menu_connects(harness: &mut Harness<'_, OctantApp>) {
    let (_, items) = open_menu(harness);
    for item in items {
        assert!(item.width() < 240.0, "an item is {} pt wide", item.width());
        assert!(item.width() <= MENU_WIDTH + 1.0);
    }
    menu_node(harness, MENU_CONNECT).click();
    harness.run_steps(3);
    harness.get_by_label("Connect a live source");
    harness.get_by_label(FORM_CANCEL).click();
    harness.run_steps(2);
}

#[test]
fn the_plus_menu_is_reachable_with_a_file_open_and_connects() {
    let mut harness = headless();
    drop_files(&mut harness, vec![fixture("bench_run.csv")]);
    wait_for_loads(&mut harness);
    assert!(
        harness.query_by_label(CONNECT_BUTTON).is_none(),
        "the empty panel's buttons are gone: only the + remains"
    );
    menu_connects(&mut harness);
}

#[test]
fn the_plus_menu_is_reachable_with_a_live_source_open() {
    let mut harness = headless();
    inject(
        &mut harness,
        0,
        "sim",
        50,
        health(LinkState::Receiving, 100.0),
    );
    harness.run_steps(3);
    menu_connects(&mut harness);
}

#[test]
fn the_plus_menu_opens_a_file() {
    let mut harness = headless_choosing(vec![fixture("bench_run.csv")]);
    drop_files(&mut harness, vec![fixture("hop_test.csv")]);
    wait_for_loads(&mut harness);
    open_menu(&mut harness);
    menu_node(&harness, MENU_OPEN).click();
    wait_for_loads(&mut harness);
    assert_eq!(harness.state().state.sources().len(), 2);
}

#[test]
fn ctrl_l_opens_the_form_with_a_source_open_and_the_panel_hidden() {
    let mut harness = headless();
    inject(
        &mut harness,
        0,
        "sim",
        50,
        health(LinkState::Receiving, 100.0),
    );
    harness.run_steps(3);
    harness.state_mut().ui_state.panels.sources = false;
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
    harness.run_steps(3);
    harness.get_by_label("Connect a live source");
}
