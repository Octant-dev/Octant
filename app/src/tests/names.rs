//! # Tests: Names
//!
//! Everything that can be clicked, typed in or chosen from says what it is
//! called, for who works with a screen reader, and for the tests, which find
//! the widgets the same way.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/names.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `everything_that_can_be_used_has_a_name` | test | the accessibility tree of each view, dialog and form |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | the headless [`OctantApp`]; `accesskit` roles |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{drop_files, fixture, headless, wait_for_loads};
use crate::app::OctantApp;
use crate::state::views::{AlertsView, MapView, PlotView, ReadoutsView, TableView, XyView};
use crate::state::{LiveId, LiveKind, Place, ViewKind};
use crate::tests::arrange::{add, show};
use crate::ui::regions::connect::form::Choice;
use crate::ui::views::{limits_editor, map};
use crate::worker::Listing;
use eframe::egui;
use eframe::egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use octant_origin::ingest::serial::PortInfo;

/// Asserts that everything of the last frame that can be used has a name.
fn assert_named(harness: &Harness<'_, OctantApp>, place: &str) {
    let unnamed: Vec<String> = harness
        .root()
        .children_recursive()
        .filter(|node| {
            let node = node.accesskit_node();
            let used = matches!(
                node.role(),
                Role::Button
                    | Role::CheckBox
                    | Role::ColorWell
                    | Role::ComboBox
                    | Role::Link
                    | Role::MultilineTextInput
                    | Role::RadioButton
                    | Role::ScrollBar
                    | Role::Slider
                    | Role::SpinButton
                    | Role::TextInput
            );
            used && node.label().is_none_or(|label| label.trim().is_empty())
        })
        .map(|node| {
            let value = node.accesskit_node().value().unwrap_or_default();
            format!(
                "{:?} {value:?} at {:?}",
                node.accesskit_node().role(),
                node.rect()
            )
        })
        .collect();
    assert!(unnamed.is_empty(), "{place}: {unnamed:#?}");
}

#[test]
fn everything_that_can_be_used_has_a_name() {
    let mut harness = headless();
    assert_named(&harness, "the welcome page");
    drop_files(&mut harness, vec![fixture("hop_test.csv")]);
    wait_for_loads(&mut harness);
    harness.run_steps(3);
    assert_named(&harness, "a plot");
    let state = &mut harness.state_mut().state;
    let shown = state.views().active();
    let (first, channels) = (shown.id, shown.kind.channels().unwrap().to_vec());
    for (name, kind) in [
        ("lanes", ViewKind::Plot(PlotView::default())),
        ("cards", ViewKind::Readouts(ReadoutsView::default())),
        ("a table", ViewKind::Table(TableView::default())),
        ("an XY view", ViewKind::Xy(XyView::default())),
        ("the map", ViewKind::Map(MapView::default())),
        ("the alerts", ViewKind::Alerts(AlertsView::default())),
    ] {
        let takes_channels = kind.channels().is_some();
        let view = add(&mut harness, Place::Tab(first), kind);
        if takes_channels {
            show(&mut harness, view, &channels);
        }
        harness.run_steps(3);
        assert_named(&harness, name);
        if name == "the map" {
            harness.get_by_label(map::PICTURE_LABEL);
        }
        if let Some(section) = harness.query_by_label(limits_editor::SECTION_TITLE) {
            section.click();
            harness.run_steps(3);
            assert_named(&harness, &format!("{name}, with its limits"));
            harness.get_by_label(limits_editor::SECTION_TITLE).click();
            harness.run_steps(3);
        }
    }
    harness
        .state_mut()
        .state
        .open_terminal("board".to_owned(), LiveId(1), LiveKind::Serial);
    harness.run_steps(3);
    assert_named(&harness, "a terminal");
    for choice in [Choice::Simulator, Choice::Udp, Choice::Serial] {
        let form = &mut harness.state_mut().ui_state.connect;
        form.show();
        form.choice = choice;
        // More ports than fit, as on many Linux computers: their list scrolls.
        let port = |number| PortInfo {
            name: format!("/dev/ttyS{number}"),
            product: None,
            usb: None,
        };
        form.ports.set(Listing::Found((0..40).map(port).collect()));
        harness.run_steps(3);
        assert_named(&harness, &format!("the Connect form, {choice:?}"));
        let bar = harness.query_by_label("Scroll the serial ports");
        assert_eq!(bar.is_some(), choice == Choice::Serial);
    }
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    harness.state_mut().ui_state.settings_dialog.show();
    harness.run_steps(3);
    assert_named(&harness, "the settings");
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    harness.state_mut().ui_state.shortcuts_dialog.show();
    harness.run_steps(3);
    assert_named(&harness, "the list of shortcuts");
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    harness.state_mut().ui_state.finder.toggle();
    harness.run_steps(3);
    assert_named(&harness, "the find box");
}
