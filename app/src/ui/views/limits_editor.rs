//! # Limits editor
//!
//! The Limits section of the Selection panel, for a plot or a readouts view: pick
//! a channel of the view. Of a number, set the warning limits, the alarm limits,
//! the range and how long a value has to be outside for an alert, in the
//! workspace, in place of the source's; of an on/off or state channel, which
//! states are a warning or an alarm, each at once. An empty field is no bound;
//! Apply checks the seven fields ([`LimitSet::from_text`]) and, when they are
//! refused, says why under the field; Reset brings back the source's.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/limits_editor.rs` | UI views | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`section`] | fn | draws the section for some channels; pushes [`Intent::SetChannelLimits`] and [`Intent::SetStateLevel`] |
//! | [`SECTION_TITLE`], [`APPLY_LABEL`], [`RESET_LABEL`] | const | the section's and its buttons' names |
//! | [`field_name`] | fn | a field's accessible name: `Warning low`, `Alarm high`, `Range min` |
//!
//! ```text
//! ▾ Limits
//!   Channel  [ chamber pressure ▾ ]
//!   Warning  low [ 10 ]  high [ 20 ]
//!   Alarm    low [ 0  ]  high [ 30 ]
//!   Range    min [ -5 ]  max [ 40 ]
//!   Hold     [ 0.5 ] s
//!   The alarm high must not be below the warning high
//!   [Apply]  [Reset to source's]
//! ```
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`LimitSet`], [`AppState`] (`limits_of`, `display`); [`crate::theme`] |
//! | Used by | [`super::plot::selection`], [`super::selection`] |
//!
//! ## What is kept
//!
//! The seven texts, the channel picked and the reason shown live in egui memory,
//! not in the state. They are filled again from the channel's effective limits
//! whenever the channel picked or those limits change, so Reset and an Apply
//! that went through show what is now there.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::requests::Requests;
use crate::state::limits::{LimitError, LimitField, LimitSet};
use crate::state::{state_levels, AppState, Intent, ViewId};
use crate::theme;
use crate::ui::views::plot::settings::pair_width;
use crate::ui::widgets::chrome;
use crate::ui::widgets::field;
use crate::ui::widgets::line;
use eframe::egui;
use octant_origin::{Channel, ChannelId, LimitLevel, ValueType};

/// The section's title.
pub(crate) const SECTION_TITLE: &str = "Limits";
/// The name of the choice of the channel whose limits are shown.
pub(crate) const CHANNEL_LABEL: &str = "Channel";
/// The button that applies the typed limits.
pub(crate) const APPLY_LABEL: &str = "Apply limits";
/// The button that brings back the source's limits.
pub(crate) const RESET_LABEL: &str = "Reset to source's";
/// What the section says when the view has only text.
pub(crate) const NO_CHANNELS: &str = "No channel that can have limits";

/// Returns the accessible name of `field`.
pub(crate) fn field_name(field: LimitField) -> &'static str {
    match field {
        LimitField::WarningLow => "Warning low",
        LimitField::WarningHigh => "Warning high",
        LimitField::AlarmLow => "Alarm low",
        LimitField::AlarmHigh => "Alarm high",
        LimitField::RangeMin => "Range min",
        LimitField::RangeMax => "Range max",
        LimitField::Hold => "Hold time",
    }
}

/// Returns what is said of `field` on hover.
fn hint(field: LimitField) -> &'static str {
    match field {
        LimitField::Hold => "How long a value has to be outside before there is an alert",
        _ => field_name(field),
    }
}

/// The levels a state may have, in words.
pub(crate) const LEVELS: [(LimitLevel, &str); 3] = [
    (LimitLevel::Normal, "No alert"),
    (LimitLevel::Warning, "Warning"),
    (LimitLevel::Alarm, "Alarm"),
];

/// Returns the accessible name of the choice of the level of `state`.
pub(crate) fn level_name(state: &str) -> String {
    format!("Alert on {state}")
}

/// What the editor keeps between frames.
#[derive(Clone, Default)]
struct Draft {
    /// The channel being edited.
    channel: Option<ChannelId>,
    /// The seven texts.
    texts: [String; 7],
    /// The limits the texts were filled from.
    seeded: Option<LimitSet>,
    /// Why the last Apply was refused.
    error: Option<LimitError>,
}

/// Draws the Limits section of `view` for `channels`, its channels.
pub(crate) fn section(
    ui: &mut egui::Ui,
    view: ViewId,
    channels: &[ChannelId],
    state: &AppState,
    requests: &mut Requests,
) {
    chrome::section(ui, SECTION_TITLE, ("selection_limits", view), false, |ui| {
        body(ui, view, channels, state, requests);
    });
}

/// The channels of `channels` that are loaded and can have limits: all but text.
fn limited<'a>(channels: &'a [ChannelId], state: &'a AppState) -> Vec<&'a ChannelId> {
    channels
        .iter()
        .filter(|id| {
            let channel = state.channel(id);
            channel.is_some_and(|channel| channel.value_type() != ValueType::Text)
        })
        .collect()
}

/// The section's content.
fn body(
    ui: &mut egui::Ui,
    view: ViewId,
    channels: &[ChannelId],
    state: &AppState,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    let candidates = limited(channels, state);
    if candidates.is_empty() {
        ui.label(theme::small(NO_CHANNELS, palette.text_muted));
        return;
    }
    let draft_id = ui.id().with(("limits_draft", view));
    let mut draft = ui
        .data(|data| data.get_temp::<Draft>(draft_id))
        .unwrap_or_default();
    // Keep the pick while its channel is in the view, else the first.
    let picked = draft.channel.as_ref().filter(|id| candidates.contains(id));
    let mut channel = picked.unwrap_or(candidates[0]).clone();
    if candidates.len() > 1 {
        if let Some(chosen) = channel_picker(ui, &channel, &candidates, state) {
            channel = chosen;
        }
    }
    if let Some(known) = state.channel(&channel).filter(|known| has_states(known)) {
        states(ui, known, state, requests);
        draft.channel = Some(channel);
        draft.seeded = None;
        ui.data_mut(|data| data.insert_temp(draft_id, draft));
        return;
    }
    let effective = state.limits_of(&channel);
    if draft.channel.as_ref() != Some(&channel) || draft.seeded != Some(effective) {
        draft.channel = Some(channel.clone());
        draft.texts = effective.texts();
        draft.seeded = Some(effective);
        draft.error = None;
    }
    fields(ui, draft_id, &mut draft);
    buttons(ui, &channel, &mut draft, state, requests);
    ui.data_mut(|data| data.insert_temp(draft_id, draft));
}

/// Returns whether `channel` is on/off or a state.
fn has_states(channel: &Channel) -> bool {
    matches!(channel.value_type(), ValueType::Boolean | ValueType::State)
}

/// The states of `channel`, each with the choice of its level.
fn states(ui: &mut egui::Ui, channel: &Channel, state: &AppState, requests: &mut Requests) {
    let levels = state.state_levels_of(channel.id());
    for name in state_levels::names(channel) {
        let now = levels.map(|levels| levels.get(name)).unwrap_or_default();
        let shown = LEVELS.iter().find(|(level, _)| *level == now);
        let shown = shown.map_or("", |(_, words)| words);
        // A long name is cut, so that the choice beside it stays in the panel.
        let room = ui.available_width() / 2.0;
        let font = egui::FontId::proportional(theme::TEXT_BODY);
        let cut = line::shortened(ui.painter(), name, &font, room);
        let chosen = chrome::setting(ui, cut.as_deref().unwrap_or(name), |ui| {
            let choices = LEVELS.map(|(level, words)| (level, words, level == now));
            field::list(
                ui,
                (("state_level", name), &level_name(name)),
                shown,
                choices,
            )
        });
        if let Some(level) = chosen {
            requests.intents.push(Intent::SetStateLevel {
                channel: channel.id().clone(),
                state: name.to_owned(),
                level,
            });
        }
    }
}

/// The channel picker: a combo of the channels' names, `current` chosen.
/// Returns the channel picked now.
fn channel_picker(
    ui: &mut egui::Ui,
    current: &ChannelId,
    candidates: &[&ChannelId],
    state: &AppState,
) -> Option<ChannelId> {
    let names = state.names_among(candidates.iter().copied());
    let name = |id: &ChannelId| state.name_of(id, &names);
    chrome::setting(ui, CHANNEL_LABEL, |ui| {
        let channels = candidates.iter().map(|id| (*id, name(id), *id == current));
        let id = ("limits_channel", CHANNEL_LABEL);
        field::list(ui, id, &name(current), channels).cloned()
    })
}

/// The four rows of fields, with a reason under the row it belongs to.
fn fields(ui: &mut egui::Ui, draft_id: egui::Id, draft: &mut Draft) {
    let palette = theme::active_palette(ui.ctx());
    let rows: [(&str, &[LimitField]); 4] = [
        (
            "Warning",
            &[LimitField::WarningLow, LimitField::WarningHigh],
        ),
        ("Alarm", &[LimitField::AlarmLow, LimitField::AlarmHigh]),
        ("Range", &[LimitField::RangeMin, LimitField::RangeMax]),
        ("Hold", &[LimitField::Hold]),
    ];
    for (title, fields) in rows {
        // The low one first; each says which it is on hover.
        chrome::setting(ui, title, |ui| {
            let width = pair_width(ui, 0.0);
            for &bound in fields {
                let refused = draft.error.is_some_and(|error| error.field == bound);
                let edit = egui::TextEdit::singleline(&mut draft.texts[bound.index()])
                    .id(draft_id.with(bound.index()))
                    .margin(theme::FIELD_MARGIN)
                    .desired_width(width)
                    .text_color_opt(refused.then_some(palette.limit_alarm));
                field::text(ui, field_name(bound), edit).on_hover_text(hint(bound));
            }
            if title == "Hold" {
                ui.label(theme::small("s", palette.text_muted));
            }
        });
        if let Some(error) = draft.error.filter(|error| fields.contains(&error.field)) {
            ui.label(theme::small(error.reason, palette.limit_alarm));
        }
    }
}

/// Apply and Reset.
fn buttons(
    ui: &mut egui::Ui,
    channel: &ChannelId,
    draft: &mut Draft,
    state: &AppState,
    requests: &mut Requests,
) {
    ui.horizontal(|ui| {
        if ui.button(APPLY_LABEL).clicked() {
            let texts: [&str; 7] = std::array::from_fn(|index| draft.texts[index].as_str());
            match LimitSet::from_text(&texts) {
                Ok(set) => {
                    draft.error = None;
                    requests.intents.push(Intent::SetChannelLimits {
                        channel: channel.clone(),
                        limits: Some(set),
                    });
                }
                Err(error) => draft.error = Some(error),
            }
        }
        let overridden = state
            .display(channel)
            .is_some_and(|display| display.limits.is_some());
        if ui
            .add_enabled(overridden, egui::Button::new(RESET_LABEL))
            .clicked()
        {
            draft.error = None;
            requests.intents.push(Intent::SetChannelLimits {
                channel: channel.clone(),
                limits: None,
            });
        }
    });
}
