//! # Frame-Time Readout Tests
//!
//! The top bar's `UI` readout appears only when the app was asked for it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/frame_time.rs` | Tests | Arturo de los Rios | 2026-11-19 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `the_readout_shows_only_when_asked_for` | no `UI` pair by default; with `with_frame_time(true)` the pair shows a time in milliseconds |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless_choosing` from `app/src/tests/mod.rs`; [`crate::app::OctantApp::with_frame_time`] |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::headless_choosing;
use egui_kittest::kittest::Queryable;

#[test]
fn the_readout_shows_only_when_asked_for() {
    let mut harness = headless_choosing(Vec::new());
    harness.run();
    assert!(harness.query_by_label("UI:").is_none());

    let mut harness = headless_choosing(Vec::new());
    harness.state_mut().set_frame_time(true);
    harness.run();
    // The first frame has no earlier frame to average.
    harness.step();
    assert!(harness.query_by_label("UI:").is_some());
    assert!(harness.query_by_label_contains("ms (max").is_some());
}
