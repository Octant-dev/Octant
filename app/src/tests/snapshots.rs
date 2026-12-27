//! # Snapshot Tests
//!
//! Pixel baselines of the real window. A failure means the rendering changed;
//! review the `*.diff.png`, then either fix the code or, if the change is
//! intended, regenerate with `UPDATE_SNAPSHOTS=true`.
//!
//! No pixel may differ by more than the rounding of a graphics device
//! (`THRESHOLD`).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/snapshots.rs` | Tests | Arturo de los Rios | 2026-10-30 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `assert_matches` | fn | compares the frame with a baseline |
//! | `bench` | fn | a desktop with the bench run in one plot |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | the harness of [`crate::tests`]; baselines in `app/tests/snapshots/`; `egui_kittest` snapshots |
//! | Used by | the test files beside this one; skipped on Linux CI (`--skip tests::snapshots`), where rasterization differs |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod compare;
mod connect;
mod live;
mod plots;
mod replay;
mod shell;
mod state_rows;
mod views;

use super::arrange::place_cursors;
use super::{
    desktop, drop_files, fixture, harness, open_in_one_plot, renderer_guard, to_lanes,
    wait_for_loads, LAPTOP_VIEWPORT,
};
use crate::app::OctantApp;
use crate::state::app_state::testing::live::{layout_of, named_with_units};
use crate::state::{ColorScheme, Intent, ViewId};
use crate::tests::Folder;
use crate::worker::Listing;
use egui_kittest::{Harness, SnapshotOptions};
use octant_origin::ingest::Layout;

/// How far the color of each pixel may be from the baseline's, where black and
/// white are 1 apart: the rounding of a graphics device.
const THRESHOLD: f32 = 0.01;

/// Compares the current frame with the baseline `name`.
fn assert_matches(harness: &mut Harness<'_, OctantApp>, name: &str) {
    harness.snapshot_options(name, &SnapshotOptions::new().threshold(THRESHOLD));
}

/// A desktop with the bench run open, all of it in one plot.
fn bench() -> Harness<'static, OctantApp> {
    let mut harness = desktop();
    open_in_one_plot(&mut harness, vec![fixture("bench_run.csv")]);
    harness
}
