//! # Mark transitions form
//!
//! The small popup of the Sources panel that marks every change of an on/off
//! or state channel into one value as an event: the user picks the value
//! (On or Off, or one of the state's labels), a label prefix (the value's name
//! by default) and presses Mark. The popup says how many changes there are
//! before it marks (`23 changes to RUN`). Mark pushes one
//! [`Intent::AddEvents`], so the batch is one change and one run file write.
//! It is a one-off: nothing runs again when data grows. The form lives in
//! egui's temporary memory; the channel's menu leaves a request there.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/source_explorer/transitions.rs` | UI regions | Arturo de los Rios | 2026-12-04 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`MARK_TRANSITIONS`] | const | the menu entry's name, `Mark transitions…` |
//! | [`ask_to_open`] | fn | what the menu entry does: leaves a request to open the form for a channel |
//! | [`render`] | fn | opens the form for a request left, and draws it while it is open |
//! | [`events_for`] | fn | the events a choice would add: one for each change into the value, `<prefix> 1`, `<prefix> 2`, … |
//! | [`FORM_MARK`], [`FORM_CANCEL`], [`PREFIX_FIELD`] | const | the buttons' and the field's names |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::state`] (`AppState`, `Intent`); [`octant_origin::Channel::transitions_to`]; [`crate::theme`]; `eframe::egui` |
//! | Used by | [`super`] (a channel's menu opens the form, the panel draws it) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::requests::Requests;
use crate::state::{AppState, Intent};
use crate::theme;
use crate::ui::widgets::button;
use crate::ui::widgets::field;
use crate::ui::widgets::popup::{self, Popup};
use eframe::egui;
use octant_origin::run::Event;
use octant_origin::{Channel, ChannelId, ValueType};

/// The menu entry that opens the form.
pub(crate) const MARK_TRANSITIONS: &str = "Mark transitions\u{2026}";
/// The Mark button.
pub(crate) const FORM_MARK: &str = "Mark";
/// The Cancel button.
pub(crate) const FORM_CANCEL: &str = "Cancel";
/// The prefix field's name.
pub(crate) const PREFIX_FIELD: &str = "Label prefix";
/// The longest prefix: a label is at most 128 characters, a number follows.
const MAX_PREFIX_CHARS: usize = 100;

/// The form's popup.
const POPUP: Popup = Popup {
    name: "mark_transitions_form",
    width: 280.0,
};

/// What is chosen in the form, and which channel it is for.
#[derive(Clone, Debug)]
struct TransitionForm {
    /// The source's name.
    source: String,
    /// The channel.
    channel: ChannelId,
    /// The value chosen, as its code.
    code: u32,
    /// The prefix as typed.
    prefix: String,
    /// Whether the user has typed the prefix (else it follows the value).
    prefix_edited: bool,
}

impl TransitionForm {
    /// Returns the form for `channel` of the source `source`, on the first value
    /// it can take; `None` when there is no such channel.
    fn new(state: &AppState, (source, channel): (String, ChannelId)) -> Option<Self> {
        let first = values(state.channel(&channel)?).into_iter().next();
        let (code, prefix) = first.unwrap_or_default();
        Some(Self {
            source,
            channel,
            code,
            prefix,
            prefix_edited: false,
        })
    }
}

/// Returns the values a channel can change into, as code and name: On and
/// Off for an on/off channel, the labels of a state channel; none for the
/// others.
fn values(channel: &Channel) -> Vec<(u32, String)> {
    match channel.value_type() {
        ValueType::Boolean => vec![(1, "On".to_owned()), (0, "Off".to_owned())],
        ValueType::State => channel
            .state_labels()
            .unwrap_or_default()
            .iter()
            .enumerate()
            .filter_map(|(code, label)| Some((u32::try_from(code).ok()?, label.clone())))
            .collect(),
        _ => Vec::new(),
    }
}

/// Returns the events a choice adds: one for each change of `channel` into
/// `code`, labelled `<prefix> 1`, `<prefix> 2`, … Events whose label would
/// not be one (a blank prefix) are not made.
pub(crate) fn events_for(channel: &Channel, code: u32, prefix: &str) -> Vec<Event> {
    let prefix = prefix.trim();
    channel
        .transitions_to(code)
        .into_iter()
        .enumerate()
        .filter_map(|(index, at)| Event::new(at, format!("{prefix} {}", index + 1)).ok())
        .collect()
}

/// Leaves a request to open the form for `channel` of the source `source`.
pub(crate) fn ask_to_open(ui: &egui::Ui, source: &str, channel: &ChannelId) {
    POPUP.ask(ui.ctx(), (source.to_owned(), channel.clone()));
}

/// Opens the form for a request left and draws it at `at` while it is open.
/// Escape and Cancel close it; Mark pushes the batch and closes it. A channel
/// that is gone closes it.
pub(crate) fn render(
    context: &egui::Context,
    at: egui::Pos2,
    state: &AppState,
    requests: &mut Requests,
) {
    let Some(form) = POPUP.form(context, |target| TransitionForm::new(state, target)) else {
        return;
    };
    match state.channel(&form.channel) {
        Some(channel) => POPUP.show(context, at, form, |ui, form| {
            fields(ui, form, channel, requests)
        }),
        None => POPUP.close::<TransitionForm>(context),
    }
}

/// The popup's contents; returns whether the form is finished.
fn fields(
    ui: &mut egui::Ui,
    form: &mut TransitionForm,
    channel: &Channel,
    requests: &mut Requests,
) -> bool {
    let palette = theme::active_palette(ui.ctx());
    popup::title(ui, format!("Mark transitions of {}", channel.label()));
    ui.horizontal_wrapped(|ui| {
        for (code, name) in values(channel) {
            if button::row(ui, form.code == code, &name).clicked() && form.code != code {
                form.code = code;
                if !form.prefix_edited {
                    form.prefix = name;
                }
            }
        }
    });
    ui.label(theme::small(PREFIX_FIELD, palette.text_secondary));
    let prefix = egui::TextEdit::singleline(&mut form.prefix)
        .char_limit(MAX_PREFIX_CHARS)
        .desired_width(f32::INFINITY);
    if field::text(ui, PREFIX_FIELD, prefix).changed() {
        form.prefix_edited = true;
    }
    let changes = events_for(channel, form.code, &form.prefix).len();
    let name = values(channel)
        .into_iter()
        .find(|(code, _)| *code == form.code)
        .map_or_else(String::new, |(_, name)| name);
    ui.label(theme::small(
        format!(
            "{} to {name}",
            crate::numbers::counted(changes, "change", "changes")
        ),
        palette.text_secondary,
    ));
    let mut done = false;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(changes > 0, egui::Button::new(FORM_MARK))
            .clicked()
        {
            requests.intents.push(Intent::AddEvents {
                source: form.source.clone(),
                events: events_for(channel, form.code, &form.prefix),
            });
            done = true;
        }
        if ui.button(FORM_CANCEL).clicked() {
            done = true;
        }
    });
    done
}
