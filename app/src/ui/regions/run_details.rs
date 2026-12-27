//! # Run details form
//!
//! The small popup of the Sources panel where the user sets who ran a source
//! and what to remember about it: an operator and notes. It opens from
//! **Run details…** in a source's name menu, floats below the panel's title
//! row, and keeps what is typed until Save or Cancel. Save pushes
//! [`Intent::SetRunDetails`]; the state keeps the details in the source's run
//! file. The form lives in egui's temporary memory (it is widget state, like
//! a menu's question), so the menu that opens it only leaves a request there.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/run_details.rs` | UI | Arturo de los Rios | 2026-12-04 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`RUN_DETAILS`] | const | the menu entry's name, `Run details…` |
//! | [`ask_to_open`] | fn | what the menu entry does: leaves a request to open the form for a source |
//! | [`render`] | fn | opens the form for a request left, and draws it while it is open |
//! | [`FORM_SAVE`], [`FORM_CANCEL`], [`OPERATOR_FIELD`], [`NOTES_FIELD`] | const | the buttons' and fields' names, also their accessible names |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::state`] (`AppState`, `Intent`, the run limits); [`crate::theme`]; `eframe::egui` |
//! | Used by | [`super::source_explorer`] (its menu opens the form, the panel draws it) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::requests::Requests;
use crate::state::run::{MAX_NOTES_CHARS, MAX_OPERATOR_CHARS};
use crate::state::{AppState, Intent, Source};
use crate::theme;
use crate::ui::widgets::field;
use crate::ui::widgets::popup::{self, Popup};
use eframe::egui;

/// The menu entry that opens the form.
pub(crate) const RUN_DETAILS: &str = "Run details\u{2026}";
/// The Save button.
pub(crate) const FORM_SAVE: &str = "Save";
/// The Cancel button.
pub(crate) const FORM_CANCEL: &str = "Cancel";
/// The operator field's name.
pub(crate) const OPERATOR_FIELD: &str = "Operator";
/// The notes field's name.
pub(crate) const NOTES_FIELD: &str = "Notes";
/// The notes field's height, in rows of text.
const NOTES_ROWS: usize = 5;

/// The form's popup.
const POPUP: Popup = Popup {
    name: "run_details_form",
    width: 280.0,
};

/// What is typed in the form, and which source it is for.
#[derive(Clone, Debug)]
struct RunForm {
    /// The source the form is for.
    source: String,
    /// The operator as typed.
    operator: String,
    /// The notes as typed.
    notes: String,
}

impl RunForm {
    /// Returns the form for the source called `source`, filled from its run;
    /// `None` when there is no such source.
    fn new(state: &AppState, source: String) -> Option<Self> {
        let open = state.sources().iter().find(|open| open.name == source)?;
        let run = open.run.as_ref();
        Some(Self {
            source,
            operator: run.map_or_else(String::new, |run| run.operator().to_owned()),
            notes: run.map_or_else(String::new, |run| run.notes().to_owned()),
        })
    }
}

/// Leaves a request to open the form for the source called `source`; the
/// Sources panel opens it on its next draw.
pub(crate) fn ask_to_open(ui: &egui::Ui, source: &str) {
    POPUP.ask(ui.ctx(), source.to_owned());
}

/// Opens the form for a request left, filled from the source's run, and draws
/// it at `at` while it is open. Escape and Cancel close it; Save pushes the
/// intent and closes it. A source that is gone closes it.
pub(crate) fn render(
    context: &egui::Context,
    at: egui::Pos2,
    state: &AppState,
    requests: &mut Requests,
) {
    let Some(form) = POPUP.form(context, |name| RunForm::new(state, name)) else {
        return;
    };
    let mut sources = state.sources().iter();
    match sources.find(|source| source.name == form.source) {
        Some(source) => POPUP.show(context, at, form, |ui, form| {
            fields(ui, form, source, requests)
        }),
        None => POPUP.close::<RunForm>(context),
    }
}

/// The popup's contents; returns whether the form is finished.
fn fields(ui: &mut egui::Ui, form: &mut RunForm, source: &Source, requests: &mut Requests) -> bool {
    let palette = theme::active_palette(ui.ctx());
    popup::title(ui, format!("Run details of {}", source.file));
    ui.label(theme::small(OPERATOR_FIELD, palette.text_secondary));
    let operator = egui::TextEdit::singleline(&mut form.operator)
        .char_limit(MAX_OPERATOR_CHARS)
        .desired_width(f32::INFINITY);
    field::text(ui, OPERATOR_FIELD, operator);
    ui.label(theme::small(NOTES_FIELD, palette.text_secondary));
    let notes = egui::TextEdit::multiline(&mut form.notes)
        .char_limit(MAX_NOTES_CHARS)
        .desired_rows(NOTES_ROWS)
        .desired_width(f32::INFINITY);
    field::text(ui, NOTES_FIELD, notes);
    if let Some(kept) = source.run_file_kept() {
        ui.label(theme::small(kept, palette.text_muted));
    }
    let mut done = false;
    ui.horizontal(|ui| {
        if ui.button(FORM_SAVE).clicked() {
            requests.intents.push(Intent::SetRunDetails {
                source: form.source.clone(),
                operator: form.operator.clone(),
                notes: form.notes.clone(),
            });
            done = true;
        }
        if ui.button(FORM_CANCEL).clicked() {
            done = true;
        }
    });
    done
}
