//! # Guide Tests
//!
//! What the user guide (`docs/GUIDE.md`) says to do, done on the sample
//! recordings it names, through the real app with no GPU; and that the names
//! of buttons and menu entries it quotes are the app's.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/guide.rs` | Tests | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `the_guides_comparison_works_on_the_sample_runs` | test | the guide's comparison, step by step: mark, align, compare |
//! | `the_guide_quotes_the_names_the_app_shows` | test | every name the guide relies on is in its text as the app has it |
//! | `sample_runs` | fn | the two sample runs, copied into a folder |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | the steps of `app/src/tests/compare.rs`; `headless`, `drop_files`, `step_until` from `app/src/tests/mod.rs`; `app/assets/samples/`; `docs/GUIDE.md` |
//! | Used by | `cargo test` (all platforms; no GPU needed); `app/src/tests/snapshots.rs` (`sample_runs`) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::compare::{align_on, choose_and_compare, mark_transitions};
use super::{drop_files, headless, step_until};
use crate::tests::Folder;
use crate::ui::dock::tabs::EXPORT_PICTURE_LABEL;
use crate::ui::regions::align_form::{ALIGN, ALIGN_ON_EVENTS};
use crate::ui::regions::connect::settings::FIRST_COLUMN_CHOICE;
use crate::ui::regions::connect::{CONNECT_BUTTON, RECORD_CHOICE};
use crate::ui::regions::record::{RECORD_BUTTON, STOP_RECORDING_BUTTON};
use crate::ui::regions::source_explorer::menu::{
    COMPARE, EXPORT_VISIBLE, EXPORT_WHOLE, REMEMBER_DEVICE,
};
use crate::ui::regions::source_explorer::transitions::{FORM_MARK, MARK_TRANSITIONS};
use crate::ui::regions::workspace::welcome::OPEN_CARD;
use crate::ui::regions::workspace::WAITING;
use octant_origin::{compute, ChannelId, Timestamp};
use std::path::{Path, PathBuf};

/// The file names of the two sample runs.
const RUNS: [&str; 2] = ["motor_run_a.csv", "motor_run_b.csv"];

/// Copies the sample runs into `folder`, for marks are written beside a file,
/// and returns their paths.
pub(super) fn sample_runs(folder: &Folder) -> Vec<PathBuf> {
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/samples");
    let copy = |name: &&str| {
        let path = folder.0.join(name);
        std::fs::copy(samples.join(name), &path).unwrap();
        path
    };
    RUNS.iter().map(copy).collect()
}

#[test]
fn the_guides_comparison_works_on_the_sample_runs() {
    let folder = Folder::new("guide-compare");
    let mut harness = headless();
    drop_files(&mut harness, sample_runs(&folder));
    step_until(&mut harness, "the runs", |app| {
        app.state.sources().len() == 2
    });
    harness.run();
    mark_transitions(&mut harness, 0, "SPIN_UP");
    mark_transitions(&mut harness, 1, "SPIN_UP");
    align_on(&mut harness, (RUNS[1], RUNS[0]), "SPIN_UP 1");
    let state = &harness.state().state;
    assert_eq!(state.source_offset("motor_run_b"), -1_200_000_000);
    choose_and_compare(&mut harness, RUNS);
    step_until(&mut harness, "the differences", |app| {
        !app.state.differences().is_empty() && app.state.differences_running() == 0
    });
    // The guide says run B turns about 180 rpm slower once both hold.
    let state = &harness.state().state;
    let speed = state
        .sources()
        .iter()
        .filter(|source| source.is_derived())
        .flat_map(|source| &source.channels)
        .find(|channel| channel.id().as_str().ends_with("speed_diff"))
        .unwrap();
    let seconds = |s: i64| Timestamp::from_nanos(s * 1_000_000_000);
    let held = compute::statistics(speed, &(seconds(14)..=seconds(20))).unwrap();
    assert!(
        (175.0..185.0).contains(&held.by_sample.mean),
        "{}",
        held.by_sample.mean
    );
    assert!(state
        .channel(&ChannelId::parse("motor_run_a/speed").unwrap())
        .is_some());
}

#[test]
fn the_guide_quotes_the_names_the_app_shows() {
    let guide = include_str!("../../../docs/GUIDE.md").replace("\r\n", "\n");
    // A name may be broken over two lines.
    let guide = guide.replace('\n', " ");
    for name in [
        OPEN_CARD,
        MARK_TRANSITIONS,
        FORM_MARK,
        ALIGN,
        ALIGN_ON_EVENTS,
        COMPARE,
        EXPORT_PICTURE_LABEL,
        EXPORT_WHOLE,
        EXPORT_VISIBLE,
        CONNECT_BUTTON,
        FIRST_COLUMN_CHOICE,
        REMEMBER_DEVICE,
        RECORD_BUTTON,
        STOP_RECORDING_BUTTON,
        RECORD_CHOICE,
        WAITING,
    ] {
        assert!(guide.contains(&format!("**{name}**")), "{name}");
    }
    let flights = ["Kestrel flight.octant", "Petrel flight.octant"];
    for name in RUNS.into_iter().chain(flights) {
        assert!(guide.contains(name), "{name}");
    }
}
