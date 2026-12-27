//! # Remove Source Tests
//!
//! The Sources panel's menu on a name: Remove on a file and on a
//! disconnected live source (the live one asks first), disabled on a
//! connected one, and Remove all disconnected sources.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/remove_source.rs` | Tests | Arturo de los Rios | 2026-11-30 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `a_file_is_removed_at_once_from_its_menu` | test | right click, Remove, no question |
//! | `a_connected_source_cannot_be_removed_and_says_why` | test | the entry is disabled |
//! | `a_live_source_asks_before_it_is_removed` | test | the question, Cancel, then Remove |
//! | `a_question_left_by_closing_the_menu_is_not_there_when_it_opens_again` | test | Remove, click outside, open again: the entry, not the question |
//! | `remove_all_disconnected_appears_with_two_and_removes_both_after_its_question` | test | two disconnected sources and a connected one |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless`, `open_in_one_plot`, `fixture` from `app/src/tests/mod.rs` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::recorded::write_recording;
use super::{headless, open_in_one_plot};
use crate::app::OctantApp;
use crate::state::app_state::testing::live::layout_of;
use crate::state::{LiveEvent, LiveId, LiveKind};
use crate::tests::Folder;
use crate::ui::regions::source_explorer::menu::{
    CONFIRM_REMOVE, REMOVE_DISCONNECTED, REMOVE_NEEDS_DISCONNECT, REMOVE_SOURCE,
};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use octant_origin::ingest::{ChannelSamples, LiveEnd};
use octant_origin::Timestamp;

/// Makes the live source `name` (connection `n`) with some samples.
fn live_source(harness: &mut Harness<'_, OctantApp>, n: u64, name: &str) {
    let state = &mut harness.state_mut().state;
    let id = LiveId(n);
    let names = vec!["a".to_owned(), "b".to_owned()];
    let _ = state.receive_live(LiveEvent::Started {
        id,
        name: name.to_owned(),
        kind: LiveKind::Simulator,
        description: "sim".to_owned(),
    });
    let _ = state.receive_live(LiveEvent::Layout {
        id,
        layout: layout_of(&names),
    });
    let _ = state.receive_live(LiveEvent::Samples {
        id,
        batches: (0..2)
            .map(|channel| ChannelSamples {
                channel,
                times: (0..20).map(Timestamp::from_nanos).collect(),
                values: (0..20).map(f64::from).collect(),
            })
            .collect(),
    });
    harness.run();
}

/// Ends the connection `n`: its source stays, disconnected.
fn disconnect(harness: &mut Harness<'_, OctantApp>, n: u64) {
    let _ = harness.state_mut().state.receive_live(LiveEvent::Ended {
        id: LiveId(n),
        end: LiveEnd::Stopped,
    });
    harness.run();
}

/// Opens the menu of the source row labeled `label`.
fn open_menu(harness: &mut Harness<'_, OctantApp>, label: &str) {
    harness.get_by_label(label).click_secondary();
    harness.run();
}

#[test]
fn a_file_is_removed_at_once_from_its_menu() {
    let folder = Folder::new("remove-file");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![write_recording(&folder, "run", 50)]);
    harness.run();
    open_menu(&mut harness, "run.octrec");
    harness.get_by_label(REMOVE_SOURCE).click();
    harness.run();
    assert!(
        harness.state().state.sources().is_empty(),
        "no question for a file"
    );
    assert!(harness
        .state()
        .state
        .notices()
        .iter()
        .any(|notice| notice.text == "Removed run.octrec"));
}

#[test]
fn a_connected_source_cannot_be_removed_and_says_why() {
    let mut harness = headless();
    live_source(&mut harness, 0, "sim");
    open_menu(&mut harness, "sim");
    let remove = harness.get_by_label(REMOVE_SOURCE);
    assert!(remove.accesskit_node().is_disabled());
    remove.hover();
    harness.run();
    assert!(
        harness.query_by_label(REMOVE_NEEDS_DISCONNECT).is_some(),
        "the hover text says Disconnect first"
    );
    assert!(harness.state().state.has_source_named("sim"));
}

#[test]
fn a_live_source_asks_before_it_is_removed() {
    let mut harness = headless();
    live_source(&mut harness, 0, "sim");
    disconnect(&mut harness, 0);
    open_menu(&mut harness, "sim");
    harness.get_by_label(REMOVE_SOURCE).click();
    harness.run();
    assert!(harness.state().state.has_source_named("sim"), "not yet");
    assert!(harness
        .query_by_label("Remove sim: its samples are not saved")
        .is_some());
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.state().state.has_source_named("sim"), "cancelled");
    assert!(
        harness.query_by_label(REMOVE_SOURCE).is_some(),
        "asks again"
    );
    harness.get_by_label(REMOVE_SOURCE).click();
    harness.run();
    harness.get_by_label(CONFIRM_REMOVE).click();
    harness.run();
    assert!(!harness.state().state.has_source_named("sim"));
}

#[test]
fn remove_all_disconnected_appears_with_two_and_removes_both_after_its_question() {
    let mut harness = headless();
    live_source(&mut harness, 0, "one");
    live_source(&mut harness, 1, "two");
    live_source(&mut harness, 2, "three");
    disconnect(&mut harness, 0);
    open_menu(&mut harness, "one");
    assert!(
        harness.query_by_label(REMOVE_DISCONNECTED).is_none(),
        "one disconnected source: no Remove all"
    );
    harness.key_press(eframe::egui::Key::Escape);
    harness.run();
    disconnect(&mut harness, 1);
    open_menu(&mut harness, "one");
    harness.get_by_label(REMOVE_DISCONNECTED).click();
    harness.run();
    assert!(harness
        .query_by_label("Remove 2 sources: their samples are not saved")
        .is_some());
    assert_eq!(harness.state().state.sources().len(), 3, "not yet");
    let confirm = harness.get_all_by_label(CONFIRM_REMOVE).last().unwrap();
    confirm.click();
    harness.run();
    let names: Vec<&str> = harness
        .state()
        .state
        .sources()
        .iter()
        .map(|source| source.name.as_str())
        .collect();
    assert_eq!(names, ["three"], "the connected source stays");
}

#[test]
fn a_question_left_by_closing_the_menu_is_not_there_when_it_opens_again() {
    let mut harness = headless();
    live_source(&mut harness, 0, "sim");
    disconnect(&mut harness, 0);
    open_menu(&mut harness, "sim");
    harness.get_by_label(REMOVE_SOURCE).click();
    harness.run();
    assert!(harness
        .query_by_label("Remove sim: its samples are not saved")
        .is_some());
    // A click outside closes the menu without answering.
    harness.get_by_label("Sources").click();
    harness.run();
    assert!(harness
        .query_by_label("Remove sim: its samples are not saved")
        .is_none());
    open_menu(&mut harness, "sim");
    assert!(
        harness
            .query_by_label("Remove sim: its samples are not saved")
            .is_none(),
        "the question is not kept"
    );
    assert!(
        harness.query_by_label(REMOVE_SOURCE).is_some(),
        "the entry shows"
    );
    assert!(harness.state().state.has_source_named("sim"));
}
