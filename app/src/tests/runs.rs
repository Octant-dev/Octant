//! # Run Tests
//!
//! A source is a run: the details of a run (operator and notes) are set
//! through the real app, written to the run file beside the data file, and
//! read back by a new window; the data file is never touched, a run file
//! that cannot be written or used says so, and the menu form does the same
//! as the intent.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/runs.rs` | Tests | Arturo de los Rios | 2026-12-04 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `run_details_survive_a_restart_and_the_recording_is_not_touched` | test | intent, file, new window, same hash |
//! | `a_run_file_that_cannot_be_written_warns_and_keeps_the_edit` | test | the temporary file's place is a folder |
//! | `a_run_file_that_was_refused_or_used_in_part_is_never_written` | test | newer, not JSON, an unknown key, an entry left out: an edit queues nothing and the file is as it was |
//! | `a_whole_run_file_and_none_are_still_written` | test | a file used whole and none: edits are saved |
//! | `the_run_details_form_of_a_kept_file_says_it_is_not_saved` | test | the form shows `Not saved: ... is kept as it is.` |
//! | `a_broken_run_file_is_not_used_and_a_notice_names_it` | test | opens with a Warning |
//! | `the_run_details_form_saves_what_is_typed` | test | right click, the entry, type, Save |
//! | `a_run_edit_made_in_the_frame_the_window_closes_is_written` | test | an edit queued, `on_exit`, the app dropped: the run file holds it |
//! | `the_hover_of_a_source_paints_its_run` | test | the hover names the run and its operator |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless`, `open_in_one_plot`, `step_until` from `app/src/tests/mod.rs`; `write_recording` from `replay` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::events::level;
use super::recorded::{recorded, write_recording};
use super::{headless, open_in_one_plot, step_until};
use crate::state::{Intent, NoticeLevel};
use crate::tests::Folder;
use crate::ui::regions::run_details::{FORM_SAVE, NOTES_FIELD, OPERATOR_FIELD, RUN_DETAILS};
use egui_kittest::kittest::Queryable;
use octant_origin::run::{RunId, RunInfo};
use std::path::{Path, PathBuf};

fn run_file(data: &Path) -> PathBuf {
    crate::state::run::run_file_path(data)
}

fn details(operator: &str, notes: &str) -> Intent {
    Intent::SetRunDetails {
        source: "run".to_owned(),
        operator: operator.to_owned(),
        notes: notes.to_owned(),
    }
}

#[test]
fn run_details_survive_a_restart_and_the_recording_is_not_touched() {
    let folder = Folder::new("runs-restart");
    let data = write_recording(&folder, "run", 200);
    let before = std::fs::read(&data).unwrap();
    {
        let mut harness = headless();
        open_in_one_plot(&mut harness, vec![data.clone()]);
        harness.state_mut().state.apply(details("Ana", "ran hot"));
        step_until(&mut harness, "the run file", |_| run_file(&data).exists());
    }
    assert_eq!(
        std::fs::read(&data).unwrap(),
        before,
        "the recording is the same bytes"
    );
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![data.clone()]);
    let run = harness.state().state.sources()[0].run.as_ref().unwrap();
    assert_eq!(run.operator(), "Ana");
    assert_eq!(run.notes(), "ran hot");
    assert!(harness
        .state()
        .state
        .notices()
        .iter()
        .all(|notice| notice.level != NoticeLevel::Warning));
}

#[test]
fn a_run_file_that_cannot_be_written_warns_and_keeps_the_edit() {
    let folder = Folder::new("runs-readonly");
    let data = write_recording(&folder, "run", 200);
    // No run file, but a folder where its temporary file goes: the write fails.
    std::fs::create_dir_all(crate::disk::part_path(&run_file(&data))).unwrap();
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![data.clone()]);
    harness.state_mut().state.apply(details("Ana", ""));
    step_until(&mut harness, "the warning", |app| {
        app.state
            .notices()
            .iter()
            .any(|notice| notice.level == NoticeLevel::Warning && notice.text.contains("memory"))
    });
    let warnings = harness
        .state()
        .state
        .notices()
        .iter()
        .filter(|notice| notice.level == NoticeLevel::Warning && notice.text.contains("memory"))
        .count();
    assert_eq!(warnings, 1);
    let run = harness.state().state.sources()[0].run.as_ref().unwrap();
    assert_eq!(run.operator(), "Ana", "the edit stays in the state");
}

#[test]
fn a_broken_run_file_is_not_used_and_a_notice_names_it() {
    let folder = Folder::new("runs-other");
    let data = write_recording(&folder, "run", 200);
    std::fs::write(run_file(&data), "{ not json").unwrap();
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![data.clone()]);
    let notices = harness.state().state.notices();
    assert!(
        notices
            .iter()
            .any(|notice| notice.level == NoticeLevel::Warning
                && notice.text.contains("run.octrec.octrun was not used")),
        "{notices:?}"
    );
}

#[test]
fn the_run_details_form_saves_what_is_typed() {
    let folder = Folder::new("runs-form");
    let data = write_recording(&folder, "run", 200);
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![data.clone()]);
    harness.run();
    harness.get_by_label("run.octrec").click_secondary();
    harness.run();
    harness.get_by_label(RUN_DETAILS).click();
    harness.run();
    harness
        .get_by_role_and_label(eframe::egui::accesskit::Role::TextInput, OPERATOR_FIELD)
        .click();
    harness
        .get_by_role_and_label(eframe::egui::accesskit::Role::TextInput, OPERATOR_FIELD)
        .type_text("Ben");
    harness.run();
    harness
        .get_by_role_and_label(eframe::egui::accesskit::Role::TextInput, NOTES_FIELD)
        .click();
    harness
        .get_by_role_and_label(eframe::egui::accesskit::Role::TextInput, NOTES_FIELD)
        .type_text("by hand");
    harness.run();
    harness.get_by_label(FORM_SAVE).click();
    step_until(&mut harness, "the run file", |_| run_file(&data).exists());
    let text = std::fs::read_to_string(run_file(&data)).unwrap();
    assert!(text.contains("\"operator\": \"Ben\""), "{text}");
    assert!(text.contains("by hand"), "{text}");
}

#[test]
fn the_hover_of_a_source_paints_its_run() {
    let folder = Folder::new("runs-hover");
    let run = RunInfo {
        run_id: RunId::new(),
        operator: "Ana".to_owned(),
        device: Some(("test_board.toml".to_owned(), "text".to_owned())),
        before_record: 42,
    };
    let short = run.run_id.short();
    let data = recorded("run")
        .run(run)
        .column(level())
        .write(&folder, "run");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![data]);
    harness.run();
    // Over the empty part of the row, between the name and the row count.
    let name = harness.get_by_label("run.octrec").rect();
    let rows = harness.get_by_label("600 rows").rect();
    harness.hover_at(eframe::egui::pos2(
        f32::midpoint(name.right(), rows.left()),
        name.center().y,
    ));
    for _ in 0..12 {
        harness.step();
    }
    assert!(harness
        .query_by_label_contains(&format!("Run {short}"))
        .is_some());
    assert!(harness.query_by_label_contains("Operator Ana").is_some());
    assert!(harness
        .query_by_label_contains("Device file test_board.toml")
        .is_some());
    assert!(harness
        .query_by_label_contains("Recorded after 42 samples")
        .is_some());
}

#[test]
fn a_run_edit_made_in_the_frame_the_window_closes_is_written() {
    let folder = Folder::new("runs-on-exit");
    let data = write_recording(&folder, "run", 200);
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![data.clone()]);
    harness.run();
    // The edit is in the state's queue: no frame follows to hand it on.
    harness
        .state_mut()
        .state
        .apply(details("Ana", "closed fast"));
    assert!(!run_file(&data).exists());
    eframe::App::on_exit(harness.state_mut(), None);
    // The runner is dropped with the app, and waits for the write.
    drop(harness);
    let text = std::fs::read_to_string(run_file(&data)).unwrap();
    assert!(text.contains("closed fast"), "{text}");
}

#[test]
fn a_run_file_that_was_refused_or_used_in_part_is_never_written() {
    let folder = Folder::new("runs-kept");
    let run = RunId::new();
    let head = format!("\"format_version\": 1, \"run_id\": \"{run}\"");
    let files = [
        (
            "newer",
            format!("{{\"format_version\": 2, \"run_id\": \"{run}\", \"events\": []}}"),
        ),
        ("json", "{ not json".to_owned()),
        ("unknown", format!("{{{head}, \"later\": {{\"a\": 1}}}}")),
        ("left", format!("{{{head}, \"deleted\": [3]}}")),
        (
            "eventkey",
            format!(
                "{{{head}, \"events\": [{{\"id\": \"00000000000000a1\", \"at\": 5, \"label\": \"go\", \"color\": \"red\"}}]}}"
            ),
        ),
    ];
    for (name, text) in files {
        let data = folder.file(&format!("{name}.csv"), "time_s,x\n0,1\n1,2\n");
        std::fs::write(run_file(&data), &text).unwrap();
        let mut harness = headless();
        open_in_one_plot(&mut harness, vec![data.clone()]);
        let notices = harness.state().state.notices();
        assert!(
            notices
                .iter()
                .any(|notice| notice.level == NoticeLevel::Warning
                    && notice.text.contains(
                        "It will not be changed; edits to this run stay in this session."
                    )),
            "{name}: {notices:?}"
        );
        let source = harness.state().state.sources()[0].name.clone();
        let state = &mut harness.state_mut().state;
        state.apply(Intent::SetRunDetails {
            source: source.clone(),
            operator: "Ana".to_owned(),
            notes: "ran hot".to_owned(),
        });
        state.apply(Intent::AddEvent {
            source,
            event: octant_origin::run::Event::new(octant_origin::Timestamp::from_nanos(1), "mark")
                .unwrap(),
        });
        assert!(
            state.take_run_saves().is_empty(),
            "{name}: nothing is queued"
        );
        harness.run_steps(5);
        assert_eq!(
            std::fs::read_to_string(run_file(&data)).unwrap(),
            text,
            "{name}: the file is as it was"
        );
        let run = harness.state().state.sources()[0].run.as_ref();
        assert!(
            run.is_some_and(|run| run.operator() == "Ana" || run.operator().is_empty()),
            "{name}: the edit is still in the session"
        );
    }
}

#[test]
fn a_whole_run_file_and_none_are_still_written() {
    let folder = Folder::new("runs-whole");
    let data = folder.file("one.csv", "time_s,x\n0,1\n1,2\n");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![data.clone()]);
    harness.state_mut().state.apply(named("Ana", "ran hot"));
    step_until(&mut harness, "the run file", |_| run_file(&data).exists());
    let mut again = headless();
    open_in_one_plot(&mut again, vec![data.clone()]);
    assert!(again.state().state.sources()[0].run_file_kept().is_none());
    again.state_mut().state.apply(named("Bo", "second"));
    step_until(&mut again, "the second save", |_| {
        std::fs::read_to_string(run_file(&data)).is_ok_and(|text| text.contains("Bo"))
    });
}

fn named(operator: &str, notes: &str) -> Intent {
    Intent::SetRunDetails {
        source: "one".to_owned(),
        operator: operator.to_owned(),
        notes: notes.to_owned(),
    }
}

#[test]
fn the_run_details_form_of_a_kept_file_says_it_is_not_saved() {
    let folder = Folder::new("runs-form-kept");
    let data = write_recording(&folder, "run", 200);
    std::fs::write(run_file(&data), "{ not json").unwrap();
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![data.clone()]);
    harness.run();
    harness.get_by_label("run.octrec").click_secondary();
    harness.run();
    harness.get_by_label(RUN_DETAILS).click();
    harness.run();
    harness.get_by_label("Not saved: run.octrec.octrun is kept as it is.");
}
