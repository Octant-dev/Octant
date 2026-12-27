//! # Events list
//!
//! The collapsible list of a run's events under a source in the Sources
//! panel: newest first, each with its label and time. A click centres the
//! plot's window on the event and places cursor A there; a right-click
//! offers Rename, Note and Delete (Delete asks first, as Remove does).
//! Rename and Note open a small editor under the row with Save and Cancel.
//! The list shows only the rows in view, so ten thousand events cost no more
//! than fifty.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/source_explorer/events.rs` | UI regions | Arturo de los Rios | 2026-12-04 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | the list of one source's events, when it has any |
//! | [`EVENTS_PREFIX`] | const | the list's title starts with it: `Events` |
//! | [`RENAME_EVENT`], [`NOTE_EVENT`], [`DELETE_EVENT`], [`EDITOR_SAVE`], [`EDITOR_CANCEL`], [`EDITOR_FIELD`] | const | the menu entries, the editor's buttons and its field |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`] (`name_menu`, `confirmed_removal`); [`crate::state`] (`AppState`, `Intent`, `Source`); [`crate::ui::views::plot::text`]; [`crate::theme`] |
//! | Used by | [`super`] (draws it under a source's header) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::menu::{confirmed_removal, name_menu};
use crate::requests::Requests;
use crate::state::{AppState, CursorId, Intent, Source};
use crate::theme;
use crate::ui::views::plot::text;
use crate::ui::widgets::field;
use crate::ui::widgets::scroll;
use eframe::egui;
use octant_origin::run::{Event, EventId};
use octant_origin::Timestamp;

/// The list's title starts with this word.
pub(crate) const EVENTS_PREFIX: &str = "Events";
/// The menu entry that renames an event.
pub(crate) const RENAME_EVENT: &str = "Rename";
/// The menu entry that edits an event's note.
pub(crate) const NOTE_EVENT: &str = "Note";
/// The menu entry that deletes an event.
pub(crate) const DELETE_EVENT: &str = "Delete event";
/// The editor's Save.
pub(crate) const EDITOR_SAVE: &str = "Save";
/// The editor's Cancel.
pub(crate) const EDITOR_CANCEL: &str = "Cancel";
/// The editor's field name.
pub(crate) const EDITOR_FIELD: &str = "Event text";

/// How tall a row of the list is.
const ROW_HEIGHT: f32 = 20.0;
/// How many rows the list shows before it scrolls.
const VISIBLE_ROWS: f32 = 8.0;
/// Where the editor's state is kept.
const EDITOR: &str = "event_editor";

/// What the editor is changing.
#[derive(Clone, Debug)]
struct Editing {
    /// The source.
    source: String,
    /// The event.
    id: EventId,
    /// Whether it is the note (else the label).
    note: bool,
    /// The text as typed.
    text: String,
}

/// Shows the events of `source`'s run, newest first, under a title with
/// their count. Nothing for a source with no events.
pub(super) fn show(ui: &mut egui::Ui, source: &Source, state: &AppState, requests: &mut Requests) {
    let Some(run) = &source.run else {
        return;
    };
    let mut events = run.events();
    if events.is_empty() {
        return;
    }
    // The list reads, and a click goes to, the times the views show.
    for event in &mut events {
        event.at = crate::state::align::to_view(event.at, source.offset_ns);
        event.end = event
            .end
            .map(|end| crate::state::align::to_view(end, source.offset_ns));
    }
    events.sort_by_key(|event| std::cmp::Reverse((event.at, event.id)));
    let title = format!("{EVENTS_PREFIX} ({})", events.len());
    egui::CollapsingHeader::new(title)
        .id_salt(("events", &source.name))
        .show(ui, |ui| {
            editor(ui, &source.name, requests);
            let origin = state
                .time_for(state.views().active().id)
                .map_or(events[0].at, |window| *window.extent().start());
            let shown = egui::ScrollArea::vertical()
                .id_salt(("events_scroll", &source.name))
                .max_height(ROW_HEIGHT * VISIBLE_ROWS)
                .auto_shrink([false, true])
                .show_rows(ui, ROW_HEIGHT, events.len(), |ui, rows| {
                    for event in &events[rows] {
                        row(ui, source, event, origin, state, requests);
                    }
                });
            scroll::name(ui.ctx(), &shown, "the events");
        });
}

/// Returns one line that names an event: its time from `origin`, then its
/// label, behind the file it belongs to when `file` is given.
pub(crate) fn event_line(
    label: &str,
    at: Timestamp,
    origin: Timestamp,
    file: Option<&str>,
) -> String {
    let time = text::header_seconds(at.duration_since(origin), 3);
    match file {
        Some(file) => format!("{file}  {time}  {label}"),
        None => format!("{time}  {label}"),
    }
}

/// One event's row: label and time; a click goes to it, a right-click edits.
fn row(
    ui: &mut egui::Ui,
    source: &Source,
    event: &Event,
    origin: Timestamp,
    state: &AppState,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    let response = ui
        .horizontal(|ui| {
            ui.set_height(ROW_HEIGHT);
            let time = text::header_seconds(event.at.duration_since(origin), 3);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(theme::small(time, palette.text_muted));
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(theme::body(&event.label, palette.text_primary))
                            .truncate()
                            .sense(egui::Sense::click()),
                    )
                })
                .inner
            })
            .inner
        })
        .inner;
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, event.label.as_str())
    });
    if let Some(note) = &event.note {
        response.clone().on_hover_text(note);
    }
    if response.clicked() {
        go_to(event.at, state, requests);
    }
    name_menu(&response, |ui| {
        if ui.button(RENAME_EVENT).clicked() {
            open_editor(ui, source, event, false);
            ui.close();
        }
        if ui.button(NOTE_EVENT).clicked() {
            open_editor(ui, source, event, true);
            ui.close();
        }
        if confirmed_removal(
            ui,
            "delete_event",
            (DELETE_EVENT, &format!("Delete {}?", event.label)),
        ) {
            requests.intents.push(Intent::DeleteEvent {
                source: source.name.clone(),
                id: event.id,
            });
            ui.close();
        }
    });
}

/// Centres the active plot's window on `at` and puts cursor A there.
pub(crate) fn go_to(at: Timestamp, state: &AppState, requests: &mut Requests) {
    let view = state.views().active().id;
    if let Some(window) = state.time_for(view) {
        let visible = window.visible();
        let (start, end) = (visible.start().as_nanos(), visible.end().as_nanos());
        let middle = start / 2 + end / 2;
        requests.intents.push(Intent::Pan {
            view,
            shift: at.as_nanos().saturating_sub(middle),
        });
    }
    requests.intents.push(Intent::SetCursor {
        view,
        which: CursorId::A,
        at,
    });
}

/// Opens the editor on `event`'s label or note.
fn open_editor(ui: &egui::Ui, source: &Source, event: &Event, note: bool) {
    let text = if note {
        event.note.clone().unwrap_or_default()
    } else {
        event.label.clone()
    };
    let editing = Editing {
        source: source.name.clone(),
        id: event.id,
        note,
        text,
    };
    ui.data_mut(|data| data.insert_temp(egui::Id::new(EDITOR), editing));
}

/// Draws the editor when it is open for `source`: a field with Save and
/// Cancel; Save pushes the intent.
fn editor(ui: &mut egui::Ui, source: &str, requests: &mut Requests) {
    let id = egui::Id::new(EDITOR);
    let Some(mut editing) = ui
        .data(|data| data.get_temp::<Editing>(id))
        .filter(|editing| editing.source == source)
    else {
        return;
    };
    let edit = if editing.note {
        egui::TextEdit::multiline(&mut editing.text)
            .char_limit(octant_origin::run::MAX_NOTE_CHARS)
            .desired_rows(3)
    } else {
        egui::TextEdit::singleline(&mut editing.text)
            .char_limit(octant_origin::run::MAX_LABEL_CHARS)
    };
    field::text(ui, EDITOR_FIELD, edit.desired_width(f32::INFINITY));
    let mut done = false;
    ui.horizontal(|ui| {
        if ui.button(EDITOR_SAVE).clicked() {
            let source = editing.source.clone();
            requests.intents.push(if editing.note {
                Intent::SetEventNote {
                    source,
                    id: editing.id,
                    note: editing.text.clone(),
                }
            } else {
                Intent::RenameEvent {
                    source,
                    id: editing.id,
                    label: editing.text.clone(),
                }
            });
            done = true;
        }
        if ui.button(EDITOR_CANCEL).clicked() {
            done = true;
        }
    });
    if done {
        ui.data_mut(|data| data.remove::<Editing>(id));
    } else {
        ui.data_mut(|data| data.insert_temp(id, editing));
    }
}
