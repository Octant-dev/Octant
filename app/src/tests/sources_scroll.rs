//! # Sources Scrolling Tests
//!
//! A file with many channels in the Sources panel: rows outside the view are
//! not laid out, but scrolling to the end shows the last one and its swatch
//! still works, and so does the first after scrolling back.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/sources_scroll.rs` | Tests | Arturo de los Rios | 2026-11-18 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `the_last_channel_of_a_wide_file_is_reachable_and_its_swatch_toggles` | 300 channels: scroll the Sources panel to the end → the last label shows and its swatch removes it from the plot; scroll back → the first swatch works |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless_choosing`, `drop_files`, `wait_for_loads` from `app/src/tests/mod.rs`; `crate::tests::Folder` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

#![allow(clippy::format_push_string)]

use super::{drop_files, headless_choosing, wait_for_loads};
use crate::state::ViewId;
use crate::tests::Folder;
use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

fn shown(harness: &Harness<'_, crate::app::OctantApp>) -> usize {
    let plot = harness
        .state()
        .state
        .views()
        .get(ViewId(1))
        .unwrap()
        .kind
        .plot()
        .unwrap();
    plot.channels.len()
}

fn scroll(harness: &mut Harness<'_, crate::app::OctantApp>, delta: f32) {
    harness.hover_at(egui::pos2(150.0, 300.0));
    harness.step();
    for _ in 0..30 {
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, delta),
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
        });
        harness.step();
    }
    harness.run();
}

#[test]
fn the_last_channel_of_a_wide_file_is_reachable_and_its_swatch_toggles() {
    let folder = Folder::new("sources-scroll");
    let header: Vec<String> = (0..300).map(|c| format!("c{c:03} [bar]")).collect();
    let mut text = format!("time_s,{}\n", header.join(","));
    for row in 0..20 {
        let cells: Vec<String> = (0..300).map(|c| ((row + c) % 7).to_string()).collect();
        text.push_str(&format!("{row},{}\n", cells.join(",")));
    }
    let mut harness = headless_choosing(Vec::new());
    drop_files(&mut harness, vec![folder.file("wide.csv", &text)]);
    wait_for_loads(&mut harness);
    // 300 channels of one unit open as ten plots; this test is about one.
    super::gather_in_one_plot(&mut harness);
    harness.run();
    assert_eq!(shown(&harness), 300);
    assert!(harness.query_by_label("Show c299").is_none(), "off screen");

    scroll(&mut harness, -400.0);
    harness.get_by_label("Show c299").click();
    harness.run();
    assert_eq!(shown(&harness), 299, "the last swatch removed it");

    scroll(&mut harness, 400.0);
    harness.get_by_label("Show c000").click();
    harness.run();
    assert_eq!(
        shown(&harness),
        298,
        "the first swatch works after scrolling back"
    );
}
