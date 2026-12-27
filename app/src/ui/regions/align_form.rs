//! # Align form
//!
//! The small popup of the Sources panel where the user moves a source in
//! time so that it lines up with another: on an event of each, or by a typed
//! offset. It opens from **Align…** in a file source's name menu, floats below
//! the panel's title row, and keeps what is chosen until it is applied or
//! cancelled. Applying pushes [`Intent::SetOffset`]. Like the run details
//! form it lives in egui's temporary memory, so the menu that opens it only
//! leaves a request there.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/align_form.rs` | UI | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ALIGN`] | const | the menu entry's name, `Align…` |
//! | [`ask_to_open`] | fn | what the menu entry does: leaves a request to open the form for a source |
//! | [`render`] | fn | opens the form for a request left, and draws it while it is open |
//! | [`ALIGN_ON_EVENTS`], [`ALIGN_BY_TIME`], [`ALIGN_RESET`], [`ALIGN_CANCEL`], [`OFFSET_FIELD`], [`NO_EVENTS_NOTE`], [`BAD_OFFSET`] | const | the buttons', field's and lines' texts, also their accessible names |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::state`] (`AppState`, `Intent`, [`crate::state::align`]); [`crate::theme`]; `eframe::egui` |
//! | Used by | [`super::source_explorer`] (its menu opens the form, the panel draws it) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::requests::Requests;
use crate::state::{align, AppState, Intent, Source};
use crate::theme;
use crate::ui::regions::source_explorer::events::event_line;
use crate::ui::widgets::button;
use crate::ui::widgets::field;
use crate::ui::widgets::popup::{self, Popup};
use crate::ui::widgets::scroll;
use eframe::egui;
use octant_origin::run::EventId;
use octant_origin::Timestamp;

/// The menu entry that opens the form.
pub(crate) const ALIGN: &str = "Align\u{2026}";
/// The button that aligns on the two chosen events.
pub(crate) const ALIGN_ON_EVENTS: &str = "Align on these events";
/// The button that sets the typed offset.
pub(crate) const ALIGN_BY_TIME: &str = "Set offset";
/// The button that puts the source back at its own times.
pub(crate) const ALIGN_RESET: &str = "Reset offset";
/// The Cancel button.
pub(crate) const ALIGN_CANCEL: &str = "Cancel";
/// The offset field's name.
pub(crate) const OFFSET_FIELD: &str = "Offset";
/// What a source with no events (or with nothing to align on) says.
pub(crate) const NO_EVENTS_NOTE: &str =
    "Mark an event in this run and in another source to align on them.";
/// What a typed offset that cannot be read says.
pub(crate) const BAD_OFFSET: &str = "Type an offset such as 250 ms, -1.5 s or 0.";
/// Rows of an event list shown before it scrolls.
const LIST_ROWS: f32 = 5.0;

/// The form's popup.
const POPUP: Popup = Popup {
    name: "align_form",
    width: 300.0,
};

/// What is chosen in the form, and which source it is for.
#[derive(Clone, Debug)]
struct AlignForm {
    /// The source the form is for.
    source: String,
    /// The offset as typed.
    text: String,
    /// The event of the source chosen to move.
    own: Option<EventId>,
    /// The event of another source chosen to line up with: its source and id.
    reference: Option<(String, EventId)>,
    /// Whether the typed offset could not be read.
    bad: bool,
}

impl AlignForm {
    /// Returns the form for the source called `source`, with the offset it has;
    /// `None` when there is no such source.
    fn new(state: &AppState, source: String) -> Option<Self> {
        state.sources().iter().find(|open| open.name == source)?;
        let offset = state.source_offset(&source);
        let text = if offset == 0 {
            String::new()
        } else {
            align::label(offset).trim_start_matches('+').to_owned()
        };
        Some(Self {
            source,
            text,
            own: None,
            reference: None,
            bad: false,
        })
    }
}

/// Leaves a request to open the form for the source called `source`; the
/// Sources panel opens it on its next draw.
pub(crate) fn ask_to_open(ui: &egui::Ui, source: &str) {
    POPUP.ask(ui.ctx(), source.to_owned());
}

/// Opens the form for a request left and draws it at `at` while it is open.
/// Escape and Cancel close it; each action pushes its intent and closes it. A
/// source that is gone closes it.
pub(crate) fn render(
    context: &egui::Context,
    at: egui::Pos2,
    state: &AppState,
    requests: &mut Requests,
) {
    let Some(form) = POPUP.form(context, |name| AlignForm::new(state, name)) else {
        return;
    };
    // A live source and a derived one have no offset.
    let source = state
        .sources()
        .iter()
        .find(|source| source.name == form.source && !source.is_live() && !source.is_derived());
    match source {
        Some(source) => POPUP.show(context, at, form, |ui, form| {
            fields(ui, form, source, state, requests)
        }),
        None => POPUP.close::<AlignForm>(context),
    }
}

/// One event of a list: what to show of it and its id.
struct Choice {
    /// The source it belongs to.
    source: String,
    /// Its id.
    id: EventId,
    /// What the row says.
    text: String,
    /// Its time as the views show it for another source, as the source holds
    /// it for the one being moved.
    at: Timestamp,
}

/// Returns the events of the run of `source`, with the times the list shows:
/// the source's own times when `own`, else the views'.
fn choices(state: &AppState, source: &Source, own: bool) -> Vec<Choice> {
    let Some(run) = &source.run else {
        return Vec::new();
    };
    let mut events = run.events();
    events.sort_by_key(|event| (event.at, event.id));
    events
        .into_iter()
        .map(|event| {
            let at = if own {
                event.at
            } else {
                align::to_view(event.at, source.offset_ns)
            };
            let origin = state
                .time_for(state.views().active().id)
                .map_or(at, |window| *window.extent().start());
            Choice {
                source: source.name.clone(),
                id: event.id,
                text: event_line(&event.label, at, origin, (!own).then_some(&source.file)),
                at,
            }
        })
        .collect()
}

/// The lists of events and the button that aligns on the two chosen; returns
/// whether the form is finished.
fn on_events(
    ui: &mut egui::Ui,
    form: &mut AlignForm,
    name: &str,
    (mine, others): (&[Choice], &[Choice]),
    requests: &mut Requests,
) -> bool {
    let palette = theme::active_palette(ui.ctx());
    let mut done = false;
    if mine.is_empty() || others.is_empty() {
        ui.label(theme::small(NO_EVENTS_NOTE, palette.text_muted));
    } else {
        ui.label(egui::RichText::new("An event of this source").size(theme::TEXT_LABEL));
        let shown = egui::ScrollArea::vertical()
            .id_salt("align_own")
            .max_height(LIST_ROWS * 20.0)
            .show(ui, |ui| {
                for choice in mine {
                    let chosen = form.own == Some(choice.id);
                    if button::row(ui, chosen, &choice.text).clicked() {
                        form.own = Some(choice.id);
                    }
                }
            });
        scroll::name(ui.ctx(), &shown, "its events");
        ui.label(egui::RichText::new("An event to line it up with").size(theme::TEXT_LABEL));
        let shown = egui::ScrollArea::vertical()
            .id_salt("align_reference")
            .max_height(LIST_ROWS * 20.0)
            .show(ui, |ui| {
                for choice in others {
                    let chosen =
                        form.reference.as_ref() == Some(&(choice.source.clone(), choice.id));
                    if button::row(ui, chosen, &choice.text).clicked() {
                        form.reference = Some((choice.source.clone(), choice.id));
                    }
                }
            });
        scroll::name(ui.ctx(), &shown, "the other events");
        let picked = form
            .own
            .zip(form.reference.as_ref())
            .and_then(|(own, reference)| {
                let mine = mine.iter().find(|choice| choice.id == own)?;
                let other = others
                    .iter()
                    .find(|choice| choice.source == reference.0 && choice.id == reference.1)?;
                other.at.as_nanos().checked_sub(mine.at.as_nanos())
            });
        if ui
            .add_enabled(picked.is_some(), egui::Button::new(ALIGN_ON_EVENTS))
            .clicked()
        {
            if let Some(offset_ns) = picked {
                requests.intents.push(Intent::SetOffset {
                    source: name.to_owned(),
                    offset_ns,
                });
                done = true;
            }
        }
    }
    done
}

/// The popup's contents; returns whether the form is finished.
fn fields(
    ui: &mut egui::Ui,
    form: &mut AlignForm,
    source: &Source,
    state: &AppState,
    requests: &mut Requests,
) -> bool {
    let palette = theme::active_palette(ui.ctx());
    let name = source.name.as_str();
    popup::title(ui, format!("Align {}", source.file));
    let mine = choices(state, source, true);
    let others: Vec<Choice> = state
        .sources()
        .iter()
        .filter(|other| other.name != name)
        .flat_map(|other| choices(state, other, false))
        .collect();
    let mut done = false;
    ui.label(theme::small("On an event", palette.text_secondary));
    done |= on_events(ui, form, name, (&mine, &others), requests);
    ui.separator();
    ui.label(theme::small("By a time", palette.text_secondary));
    let edit = egui::TextEdit::singleline(&mut form.text)
        .hint_text("250 ms")
        .desired_width(f32::INFINITY);
    field::text(ui, OFFSET_FIELD, edit);
    if form.bad {
        ui.label(theme::small(BAD_OFFSET, palette.warning));
    }
    ui.horizontal(|ui| {
        if ui.button(ALIGN_BY_TIME).clicked() {
            match align::parse(&form.text) {
                Some(offset_ns) => {
                    requests.intents.push(Intent::SetOffset {
                        source: name.to_owned(),
                        offset_ns,
                    });
                    done = true;
                }
                None => form.bad = true,
            }
        }
        if ui.button(ALIGN_RESET).clicked() {
            requests.intents.push(Intent::SetOffset {
                source: name.to_owned(),
                offset_ns: 0,
            });
            done = true;
        }
        if ui.button(ALIGN_CANCEL).clicked() {
            done = true;
        }
    });
    done
}
