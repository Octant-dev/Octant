//! # Event Tests
//!
//! Events through the real app: marking a file at cursor A with the button
//! and the `M` key, the key ignored while a text field has the keyboard,
//! the plot's menu, the list in the Sources panel reachable at fifty events,
//! and the rule that a recording is never rewritten by an edit of its events.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/events.rs` | Tests | Arturo de los Rios | 2026-12-04 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `the_mark_button_needs_cursor_a_on_a_file_and_then_marks_there` | test | disabled with the tooltip, then an event at A |
//! | `the_m_key_marks_and_is_ignored_while_a_text_field_has_the_keyboard` | test | the key and the Run details field |
//! | `edits_of_recorded_events_never_touch_the_recording` | test | rename, delete, same bytes, reopen, delete the run file |
//! | `with_fifty_events_the_list_scrolls_and_the_last_can_be_clicked` | test | reachability |
//! | `deleting_an_event_from_the_list_asks_first` | test | the menu's Delete event asks, the confirmation deletes |
//! | `mark_transitions_adds_one_event_for_each_change_into_the_value` | test | a CSV with a state column, the form, the count, the events and their times |
//! | `two_thousand_events_draw_at_most_one_line_for_each_three_points_of_the_plot` | test | the lines a frame draws, counted as they are painted |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless`, `open_in_one_plot`, `step_until` from `app/src/tests/mod.rs`; `RecordingWriter` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::recorded::{line_at, recorded, write_recording, Column};
use super::{headless, open_in_one_plot, step_until};
use crate::app::OctantApp;
use crate::state::{CursorId, Intent, MARK_NEEDS_CURSOR};
use crate::tests::Folder;
use crate::ui::regions::run_details::{OPERATOR_FIELD, RUN_DETAILS};
use crate::ui::regions::source_explorer::events::DELETE_EVENT;
use crate::ui::regions::source_explorer::menu::CONFIRM_REMOVE;
use crate::ui::regions::top_bar::MARK_BUTTON;
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use octant_origin::ingest::recording::read_recording;
use octant_origin::run::Event;
use std::path::PathBuf;

/// Writes `name`.octrec: 600 lines of one channel at 100 Hz, its run and
/// `events` marked on it. Returns its path.
pub(super) fn recording_with_events(folder: &Folder, name: &str, events: &[Event]) -> PathBuf {
    let recorded = recorded(name).run_by("Ana").column(level());
    recorded.events(events).write(folder, name)
}

/// The channel `level`, which counts 600 lines.
pub(super) fn level() -> Column {
    Column::new("level", 0..600, line_at, |line| line as f64)
}

pub(super) fn event(line: i64, label: &str) -> Event {
    Event::new(line_at(line), label).unwrap()
}

fn events_of(harness: &Harness<'_, OctantApp>) -> Vec<Event> {
    harness.state().state.sources()[0]
        .run
        .as_ref()
        .map_or_else(Vec::new, crate::state::Run::events)
}

fn place_cursor_a(harness: &mut Harness<'_, OctantApp>, line: i64) {
    let view = harness.state().state.views().active().id;
    harness.state_mut().state.apply(Intent::SetCursor {
        view,
        which: CursorId::A,
        at: line_at(line),
    });
    harness.run();
}

#[test]
fn the_mark_button_needs_cursor_a_on_a_file_and_then_marks_there() {
    let folder = Folder::new("events-mark");
    let data = write_recording(&folder, "run", 600);
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![data.clone()]);
    harness.run();
    // No cursor A: the button is there, disabled, and says why.
    let button = harness.get_by_label(MARK_BUTTON);
    assert!(button.accesskit_node().is_disabled());
    harness.get_by_label(MARK_BUTTON).hover();
    harness.run();
    assert!(harness.query_by_label_contains(MARK_NEEDS_CURSOR).is_some());
    place_cursor_a(&mut harness, 100);
    harness.get_by_label(MARK_BUTTON).click();
    harness.run();
    let events = events_of(&harness);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].at, line_at(100));
    assert_eq!(events[0].label, "Mark 1");
    step_until(&mut harness, "the run file", |_| {
        crate::state::run::run_file_path(&data).exists()
    });
}

#[test]
fn the_m_key_marks_and_is_ignored_while_a_text_field_has_the_keyboard() {
    let folder = Folder::new("events-key");
    let data = write_recording(&folder, "run", 600);
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![data]);
    harness.run();
    place_cursor_a(&mut harness, 50);
    harness.key_press(egui::Key::M);
    harness.run();
    assert_eq!(events_of(&harness).len(), 1, "M marked");
    // Open the Run details form and put the keyboard in its field.
    harness.get_by_label("run.octrec").click_secondary();
    harness.run();
    harness.get_by_label(RUN_DETAILS).click();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, OPERATOR_FIELD)
        .click();
    harness.run();
    harness.key_press(egui::Key::M);
    harness.run();
    assert_eq!(
        events_of(&harness).len(),
        1,
        "M in a text field marks nothing"
    );
}

#[test]
fn edits_of_recorded_events_never_touch_the_recording() {
    let folder = Folder::new("events-edits");
    let first = event(100, "first");
    let second = event(200, "second");
    let (first_id, second_id) = (first.id, second.id);
    let data = recording_with_events(&folder, "run", &[first, second]);
    let before = std::fs::read(&data).unwrap();
    let run_file = crate::state::run::run_file_path(&data);
    {
        let mut harness = headless();
        open_in_one_plot(&mut harness, vec![data.clone()]);
        harness.run();
        assert_eq!(
            events_of(&harness).len(),
            2,
            "both recorded events are read"
        );
        let state = &mut harness.state_mut().state;
        state.apply(Intent::RenameEvent {
            source: "run".to_owned(),
            id: first_id,
            label: "renamed".to_owned(),
        });
        state.apply(Intent::DeleteEvent {
            source: "run".to_owned(),
            id: second_id,
        });
        step_until(&mut harness, "the run file", |_| run_file.exists());
    }
    assert_eq!(
        std::fs::read(&data).unwrap(),
        before,
        "the recording is the same bytes"
    );
    // The recording still holds both events, as recorded.
    let read = read_recording(std::fs::File::open(&data).unwrap()).unwrap();
    assert_eq!(read.events.len(), 2);
    assert_eq!(read.events[0].label, "first");
    // A new window shows the edit.
    {
        let mut harness = headless();
        open_in_one_plot(&mut harness, vec![data.clone()]);
        harness.run();
        let events = events_of(&harness);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].label, "renamed");
    }
    // Without the run file the recorded labels are back.
    std::fs::remove_file(&run_file).unwrap();
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![data.clone()]);
    harness.run();
    let events = events_of(&harness);
    assert_eq!(
        events
            .iter()
            .map(|event| event.label.as_str())
            .collect::<Vec<_>>(),
        ["first", "second"]
    );
    assert_eq!(std::fs::read(&data).unwrap(), before);
}

#[test]
fn with_fifty_events_the_list_scrolls_and_the_last_can_be_clicked() {
    let folder = Folder::new("events-list");
    let events: Vec<Event> = (0..50)
        .map(|index| event(index * 10, &format!("event {index:02}")))
        .collect();
    let data = recording_with_events(&folder, "run", &events);
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![data]);
    harness.run();
    harness.get_by_label_contains("Events (50)").click();
    harness.run();
    // Newest first: the oldest event is at the end of the list.
    assert!(harness.query_by_label("event 49").is_some());
    assert!(
        harness.query_by_label("event 00").is_none(),
        "the oldest is out of view until the list scrolls"
    );
    let newest = harness.get_by_label("event 49").rect();
    harness.hover_at(newest.center());
    for _ in 0..30 {
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -200.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    }
    harness.run();
    let last = harness.get_by_label("event 00");
    let label_rect = last.rect();
    assert!(
        harness.ctx.content_rect().contains_rect(label_rect),
        "the last row is inside the window: {label_rect:?}"
    );
    last.click();
    harness.run();
    let view = harness.state().state.views().active().id;
    assert_eq!(
        harness.state().state.cursors_for(view).get(CursorId::A),
        Some(line_at(0)),
        "a click puts cursor A on the event"
    );
}

#[test]
fn two_thousand_events_draw_at_most_one_line_for_each_three_points_of_the_plot() {
    let folder = Folder::new("events-many");
    let events: Vec<Event> = (0..2_000)
        .map(|index| event(index * 3 / 10, &format!("e{index}")))
        .collect();
    let data = recording_with_events(&folder, "run", &events);
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![data]);
    harness.run();
    assert_eq!(events_of(&harness).len(), 2_000);
    let _ = crate::ui::views::plot::events::drawn::take();
    harness.step();
    let (lines, width) = crate::ui::views::plot::events::drawn::take();
    assert!(width > 0.0, "the frame drew the events");
    let limit = (width / 3.0).floor() + 1.0;
    let lines = f32::from(u16::try_from(lines).unwrap());
    assert!(
        lines > 0.0 && lines <= limit,
        "{lines} lines in a plot {width} points wide (at most {limit})"
    );
}

#[test]
fn deleting_an_event_from_the_list_asks_first() {
    let folder = Folder::new("events-delete-asks");
    let data = recording_with_events(&folder, "run", &[event(100, "spike")]);
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![data]);
    harness.run();
    harness.get_by_label_contains("Events (1)").click();
    harness.run();
    harness.get_by_label("spike").click_secondary();
    harness.run();
    harness.get_by_label(DELETE_EVENT).click();
    harness.run();
    assert!(
        harness.query_by_label_contains("Delete spike?").is_some(),
        "the question names the event"
    );
    assert_eq!(
        events_of(&harness).len(),
        1,
        "nothing is deleted by the first click"
    );
    harness.get_by_label(CONFIRM_REMOVE).click();
    harness.run();
    assert!(events_of(&harness).is_empty(), "the confirmation deletes");
}

#[test]
fn mark_transitions_adds_one_event_for_each_change_into_the_value() {
    use crate::ui::regions::source_explorer::transitions::{FORM_MARK, MARK_TRANSITIONS};
    let folder = Folder::new("events-transitions");
    // RUN is the first sample's value, so the first RUN is not a change.
    let data = folder.file(
        "states.csv",
        "time_ms,mode\n0,RUN\n100,IDLE\n200,RUN\n300,RUN\n400,IDLE\n500,RUN\n",
    );
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![data.clone()]);
    harness.run();
    // The channel's row in the Sources panel is the leftmost "mode".
    harness
        .get_all_by_label("mode")
        .min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
        .unwrap()
        .click_secondary();
    harness.run();
    harness.get_by_label(MARK_TRANSITIONS).click();
    harness.run();
    // The value to mark (the prefix field holds the same word).
    harness
        .get_all_by_label("RUN")
        .find(|node| node.accesskit_node().role() != egui::accesskit::Role::TextInput)
        .unwrap()
        .click();
    harness.run();
    assert!(
        harness
            .query_by_label_contains("2 changes to RUN")
            .is_some(),
        "the form counts the changes before it marks"
    );
    // The form's Mark, not the top bar's (which is at the right).
    harness
        .get_all_by_label(FORM_MARK)
        .min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
        .unwrap()
        .click();
    harness.run();
    let source = &harness.state().state.sources()[0];
    let times = source.channels[0].times().to_vec();
    let events = events_of(&harness);
    assert_eq!(
        events
            .iter()
            .map(|event| event.label.as_str())
            .collect::<Vec<_>>(),
        ["RUN 1", "RUN 2"]
    );
    assert_eq!(
        events.iter().map(|event| event.at).collect::<Vec<_>>(),
        [times[2], times[5]]
    );
    step_until(&mut harness, "the run file", |_| {
        crate::state::run::run_file_path(&data).exists()
    });
    harness.get_by_label_contains("Events (2)").click();
    harness.run();
    assert!(harness.query_by_label("RUN 2").is_some());
}
