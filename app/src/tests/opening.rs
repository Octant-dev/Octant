//! # Opening Tests
//!
//! Opens recordings through every way the user can: the welcome page's
//! card, the Sources panel's button, Ctrl O and dropping files on the
//! window. Each drives the real shell, waits for the worker threads, and
//! checks what the user sees: the Sources panel, the top bar, notices.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/opening.rs` | Tests | Arturo de los Rios | 2026-11-14 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `an_empty_workbench_offers_every_way_to_open` | the welcome page's buttons, sample link and drop hint |
//! | `the_welcome_card_opens_the_chosen_recording` | card → Open dialog → load → Sources and top bar |
//! | `ctrl_o_opens_the_dialog` | the shortcut → Open dialog → load |
//! | `the_welcome_card_works_from_the_keyboard` | focus the card, press Enter |
//! | `the_sample_card_opens_the_built_in_recording` | sample card → load on a worker → source `hop_test` with its channels; the plot replaces the welcome page |
//! | `a_cancelled_dialog_changes_nothing` | the dialog returns nothing: no notice, nothing open |
//! | `dropped_files_open` | two files dropped at once open as two sources |
//! | `a_dropped_file_of_another_type_says_why_and_can_be_dismissed` | notice on the welcome page, then its close button |
//! | `the_same_file_twice_is_refused` | the second drop says it is already open |
//! | `the_window_keeps_drawing_while_a_large_file_opens` | frames run and "Opening …" shows during a load |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless_choosing`, `fixture`, `wait_for_loads`, `drop_files` from `app/src/tests/mod.rs`; the fixtures `app/tests/fixtures/bench_run.csv` and `hop_test.csv`; `crate::tests::Folder` for files made on the fly |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{drop_files, fixture, headless_choosing, wait_for_loads};
use crate::tests::Folder;
use crate::ui::regions::connect::CONNECT_BUTTON;
use crate::ui::regions::workspace::welcome::{DROP_HINT, OPEN_CARD, SAMPLE_CARD, TITLE};
use eframe::egui;
use egui_kittest::kittest::Queryable;
use std::fmt::Write;

/// The fixture recording's file name.
const BENCH: &str = "bench_run.csv";

/// Asserts that the bench recording is open and shown.
fn assert_bench_open(harness: &egui_kittest::Harness<'_, crate::app::OctantApp>) {
    let state = &harness.state().state;
    assert_eq!(state.sources().len(), 1);
    let source = &state.sources()[0];
    assert_eq!(source.file, BENCH);
    assert_eq!(source.rows, 60);
    assert_eq!(source.channels.len(), 5);
    for label in [
        BENCH,
        "60 rows",
        "chamber pressure",
        "chamber temperature",
        "°C",
        "valve open",
        "mode",
    ] {
        // A channel shows in Sources and in its plot lane.
        assert!(
            harness.query_all_by_label(label).next().is_some(),
            "{label} missing"
        );
    }
    assert!(harness.query_by_label(TITLE).is_none());
}

#[test]
fn an_empty_workbench_offers_every_way_to_open() {
    let harness = headless_choosing(Vec::new());
    for label in [OPEN_CARD, SAMPLE_CARD, CONNECT_BUTTON, DROP_HINT] {
        assert!(harness.query_by_label(label).is_some(), "{label} missing");
    }
}

#[test]
fn the_welcome_card_opens_the_chosen_recording() {
    let mut harness = headless_choosing(vec![fixture(BENCH)]);
    harness.get_by_label(OPEN_CARD).click();
    wait_for_loads(&mut harness);
    assert_bench_open(&harness);
    // The totals are in the hover of the top bar's logo.
    harness.get_by_label("Octant logo").hover();
    harness.run_steps(6);
    for label in ["Channels:", "5", "Rows:", "60"] {
        assert!(harness.query_by_label(label).is_some(), "status {label}");
    }
}

#[test]
fn ctrl_o_opens_the_dialog() {
    let mut harness = headless_choosing(vec![fixture(BENCH)]);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::O);
    wait_for_loads(&mut harness);
    assert_bench_open(&harness);
}

#[test]
fn the_welcome_card_works_from_the_keyboard() {
    let mut harness = headless_choosing(vec![fixture(BENCH)]);
    harness.get_by_label(OPEN_CARD).focus();
    harness.run();
    harness.key_press(egui::Key::Enter);
    wait_for_loads(&mut harness);
    assert_bench_open(&harness);
}

#[test]
fn a_cancelled_dialog_changes_nothing() {
    let mut harness = headless_choosing(Vec::new());
    harness.get_by_label(OPEN_CARD).click();
    wait_for_loads(&mut harness);
    let state = &harness.state().state;
    assert!(state.sources().is_empty() && state.notices().is_empty());
    assert!(harness.query_by_label(TITLE).is_some());
}

#[test]
fn dropped_files_open() {
    let folder = Folder::new("dropped");
    let first = folder.file("first.csv", "time_s,a\n0,1\n1,2\n");
    let second = folder.file("second.tsv", "time_s\tb\tc\n0\t1\t2\n");
    let mut harness = headless_choosing(Vec::new());
    drop_files(&mut harness, vec![first, second]);
    wait_for_loads(&mut harness);
    let files: Vec<_> = harness
        .state()
        .state
        .sources()
        .iter()
        .map(|source| source.file.clone())
        .collect();
    assert_eq!(files.len(), 2);
    assert!(files.contains(&"first.csv".to_owned()) && files.contains(&"second.tsv".to_owned()));
    assert_eq!(harness.state().state.channel_count(), 3);
}

#[test]
fn a_dropped_file_of_another_type_says_why_and_can_be_dismissed() {
    let folder = Folder::new("other-type");
    let image = folder.file("photo.png", "not a recording");
    let mut harness = headless_choosing(Vec::new());
    drop_files(&mut harness, vec![image]);
    wait_for_loads(&mut harness);
    let text = "photo.png did not open: Octant opens CSV recordings (.csv, .tsv or .txt) and Octant recordings (.octrec).";
    assert!(harness.query_by_label(text).is_some(), "the notice shows");
    harness.get_by_label(&format!("Dismiss: {text}")).click();
    harness.run();
    assert!(harness.query_by_label(text).is_none(), "the notice is gone");
    assert!(harness.state().state.notices().is_empty());
}

#[test]
fn the_same_file_twice_is_refused() {
    let mut harness = headless_choosing(Vec::new());
    drop_files(&mut harness, vec![fixture(BENCH)]);
    wait_for_loads(&mut harness);
    drop_files(&mut harness, vec![fixture(BENCH)]);
    wait_for_loads(&mut harness);
    assert_eq!(harness.state().state.sources().len(), 1);
    assert!(harness
        .query_by_label("bench_run.csv did not open: it is already open.")
        .is_some());
}

#[test]
fn the_window_keeps_drawing_while_a_large_file_opens() {
    let folder = Folder::new("large");
    let mut text = String::from("time_us,a,b,c,d\n");
    for row in 0..400_000_u32 {
        let _ = writeln!(
            text,
            "{row},{}.25,{},{},x{}",
            row % 1000,
            row % 7,
            row % 2,
            row % 5
        );
    }
    let path = folder.file("large.csv", &text);
    let mut harness = headless_choosing(vec![path]);
    harness.get_by_label(OPEN_CARD).click();
    harness.step();
    let mut frames_while_opening = 0;
    let mut saw_label = false;
    while !harness.state().state.opening().is_empty() {
        harness.step();
        frames_while_opening += 1;
        saw_label |= harness.query_by_label("Opening large.csv…").is_some();
        assert!(frames_while_opening < 20_000, "the load did not finish");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    harness.run();
    assert!(frames_while_opening > 0, "frames ran during the load");
    assert!(saw_label, "the page showed the load");
    assert_eq!(harness.state().state.sources()[0].rows, 400_000);
}

#[test]
fn the_sample_card_opens_the_built_in_recording() {
    let mut harness = headless_choosing(Vec::new());
    assert!(harness.query_by_label(TITLE).is_some());
    harness.get_by_label(SAMPLE_CARD).click();
    wait_for_loads(&mut harness);

    let state = &harness.state().state;
    assert_eq!(state.sources().len(), 1);
    let source = &state.sources()[0];
    assert_eq!(source.name, "hop_test");
    assert_eq!(source.file, "hop_test.csv");
    assert_eq!(source.channels.len(), 10);
    assert!(
        harness.query_by_label(TITLE).is_none(),
        "the plot replaced the welcome page"
    );
    assert!(
        harness
            .query_all_by_label(crate::ui::views::plot::PLOT_LABEL)
            .next()
            .is_some(),
        "plots, one per unit"
    );
}
