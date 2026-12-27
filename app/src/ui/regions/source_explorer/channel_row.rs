//! # Sources: Channel Rows
//!
//! The row of one channel under its source: the swatch that shows it in the
//! active view, its name, its last value with a small trace, and its unit.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/source_explorer/channel_row.rs` | UI regions | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`channel_row`] | fn | draws one row and returns its height |
//! | [`SHOW_PREFIX`] | const | the swatch's accessible name starts with it: `Show label` |
//! | [`type_name`] | fn | a value type in words: `float`, `integer`, `boolean`, `state`, `text` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`] (the channel's display, limits, offset and the visible range); [`traces`] (the small trace); [`super::transitions`] (the menu of an on/off or state channel) |
//! | Used by | [`super::render`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::menu::name_menu;
use super::transitions;
use crate::requests::Requests;
use crate::state::{align, AppState, Intent};
use crate::theme;
use crate::ui::traces;
use crate::ui::traces::{small_trace, trace_extent};
use crate::ui::views::plot::text;
use crate::ui::widgets::{scale, steady};
use eframe::egui;
use octant_origin::{Channel, ChannelId, ValueType};
use std::collections::HashSet;

/// Widest a channel's value is drawn; a longer state name is cut.
const VALUE_MAX_WIDTH: f32 = 90.0;
/// The widest the column of units gets for one long unit.
const UNIT_COLUMN_MAX: f32 = 40.0;
/// Width kept for a channel's value and unit, right of its small trace.
const VALUE_COLUMN: f32 = 104.0;
/// Size of a channel's small trace.
const TRACE_SIZE: egui::Vec2 = egui::vec2(44.0, 12.0);
/// Columns of a small trace: one for every point of its width.
const TRACE_PIXELS: usize = 44;
/// Narrowest space left for the name and the small trace in which the trace
/// is drawn.
const TRACE_FROM_WIDTH: f32 = 160.0;
/// Indent of channel rows under their source.
const CHANNEL_INDENT: f32 = 22.0;
/// Side of a channel's swatch.
const SWATCH_SIZE: f32 = 10.0;
/// What a swatch's accessible name starts with, before the channel's label.
pub(crate) const SHOW_PREFIX: &str = "Show ";

/// Returns a value type in words, as the Sources panel shows it.
pub(crate) fn type_name(value_type: ValueType) -> &'static str {
    match value_type {
        ValueType::Float => "float",
        ValueType::Integer => "integer",
        ValueType::Boolean => "boolean",
        ValueType::State => "state",
        ValueType::Text => "text",
    }
}

/// Shows one channel: for a numeric one a swatch in its trace color that
/// adds or removes it in the active view, then its label, its unit and its value type.
pub(super) fn channel_row(
    ui: &mut egui::Ui,
    (source, channel): (&str, &Channel),
    (state, members): (&AppState, Option<&HashSet<&ChannelId>>),
    requests: &mut Requests,
) -> f32 {
    let palette = theme::active_palette(ui.ctx());
    let row = ui.horizontal(|ui| {
        ui.set_min_height(theme::PANEL_ROW_HEIGHT - 4.0);
        ui.spacing_mut().item_spacing.x = 8.0;
        // The swatch sits in the indent, so a channel's label starts at the
        // same x with or without one.
        // A swatch says whether the view it acts on shows the channel; a view
        // that shows no channels, or a text channel, has none.
        let view = state.views().data_view();
        match (state.display(channel.id()), members) {
            (Some(display), Some(members)) => {
                ui.add_space(CHANNEL_INDENT - SWATCH_SIZE - ui.spacing().item_spacing.x);
                let shown = members.contains(channel.id());
                let swatch = visibility_swatch(ui, channel, palette.channel(display), shown);
                if swatch.clicked() {
                    requests.intents.push(Intent::SetChannelInView {
                        view: view.id,
                        channel: channel.id().clone(),
                        shown: !shown,
                    });
                }
            }
            _ => {
                ui.add_space(CHANNEL_INDENT);
            }
        }
        // From the right, so that a long name is cut and not the value.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            unit_column(ui, source, channel.unit());
            value_and_trace(ui, channel, state);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                channel_name(ui, source, channel);
            });
        });
    });
    row.response.rect.height()
}

/// Draws `unit` in the units' column of `source`, as wide as the widest unit
/// shown there, so that the values left of it end at one place. A source with
/// no units has no such column.
fn unit_column(ui: &mut egui::Ui, source: &str, unit: Option<&str>) {
    let palette = theme::active_palette(ui.ctx());
    let galley = ui.painter().layout_no_wrap(
        unit.unwrap_or_default().to_owned(),
        egui::FontId::proportional(theme::TEXT_LABEL),
        palette.text_muted,
    );
    let column = steady::widest(ui.ctx(), ("units", source), galley.size().x);
    // One very long unit does not push every other row's value away.
    let width = column.min(UNIT_COLUMN_MAX).max(galley.size().x);
    if width <= 0.0 {
        return;
    }
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, galley.size().y), egui::Sense::hover());
    if let Some(unit) = unit {
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, unit));
        ui.painter().galley(rect.min, galley, palette.text_muted);
    }
}

/// Draws the channel's name, cut to the space there is. Its hover says the
/// channel's id and type; an on/off or state channel has a menu.
fn channel_name(ui: &mut egui::Ui, source: &str, channel: &Channel) {
    let palette = theme::active_palette(ui.ctx());
    let name = ui
        .add(
            egui::Label::new(theme::body(channel.label(), palette.text_primary))
                .truncate()
                .sense(egui::Sense::click()),
        )
        .on_hover_text(format!(
            "{}\n{}",
            channel.id().as_str(),
            type_name(channel.value_type())
        ));
    if matches!(channel.value_type(), ValueType::Boolean | ValueType::State) {
        name_menu(&name, |ui| {
            if ui.button(transitions::MARK_TRANSITIONS).clicked() {
                transitions::ask_to_open(ui, source, channel.id());
                ui.close();
            }
        });
    }
}

/// Draws, from the right, the channel's last value in the visible range, in
/// its limit color when it is outside its limits, and a small trace of a
/// number channel over that range.
fn value_and_trace(ui: &mut egui::Ui, channel: &Channel, state: &AppState) {
    let palette = theme::active_palette(ui.ctx());
    let Some(window) = state.time() else {
        return;
    };
    let visible = window.visible();
    let offset = state.offset_of(channel.id());
    let value = channel
        .value_at_or_before(align::to_own(*visible.end(), offset))
        .map(|(_, value)| value);
    let color = value
        .as_ref()
        .and_then(octant_origin::Value::as_f64)
        .map(|number| state.limits_of(channel.id()).level(number))
        .map_or(palette.text_primary, |level| {
            palette.at_level(level, palette.text_primary)
        });
    let text = value.map_or_else(|| "\u{2014}".to_owned(), text::value_text);
    let mut job = egui::text::LayoutJob::simple_singleline(
        text,
        egui::FontId::monospace(theme::TEXT_LABEL),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(VALUE_MAX_WIDTH);
    let galley = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    ui.painter().galley(rect.min, galley, color);
    if channel.value_type() != ValueType::Float || ui.available_width() < TRACE_FROM_WIDTH {
        return;
    }
    // The traces of all rows start at one place, however long the values are.
    let taken = ui.max_rect().right() - ui.available_rect_before_wrap().right();
    ui.add_space((VALUE_COLUMN - taken).max(0.0));
    let (rect, _) = ui.allocate_exact_size(TRACE_SIZE, egui::Sense::hover());
    let kept = traces::kept_traces(ui.ctx(), ("small_trace", channel.id()));
    let asked = traces::Asked {
        channel,
        offset_ns: offset,
        live: state.live_id_of(channel.id()),
    };
    let traces = kept.visible_points(&[asked], visible, TRACE_PIXELS);
    let color = palette.text_secondary;
    let range = (*visible.start(), *visible.end());
    let Some(extent) = traces.first().and_then(trace_extent) else {
        return;
    };
    // Only live data runs through by itself: a recording's trace always fits.
    let scale = if asked.live.is_some() {
        scale::steady(ui.ctx(), ("small_trace", channel.id()), extent, visible)
    } else {
        extent
    };
    for line in traces
        .iter()
        .flat_map(|trace| small_trace(trace, rect, range, scale))
    {
        let stroke = egui::Stroke::new(1.0_f32, color);
        ui.painter().add(egui::Shape::line(line, stroke));
    }
}

/// Draws the channel's swatch: a square in its color, filled while the
/// active view shows the channel and outlined while it does not. It is a checkbox named
/// `Show label` to tests and screen readers.
fn visibility_swatch(
    ui: &mut egui::Ui,
    channel: &Channel,
    color: egui::Color32,
    shown: bool,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::Vec2::splat(SWATCH_SIZE), egui::Sense::click());
    let name = format!("{SHOW_PREFIX}{}", channel.label());
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, shown, &name));
    if shown {
        ui.painter().rect_filled(rect, theme::SWATCH_RADIUS, color);
    } else {
        ui.painter().rect_stroke(
            rect.shrink(0.5),
            theme::SWATCH_RADIUS,
            egui::Stroke::new(1.0_f32, color),
            egui::StrokeKind::Inside,
        );
    }
    response.on_hover_text(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_type_has_a_short_name() {
        for value_type in [
            ValueType::Float,
            ValueType::Integer,
            ValueType::Boolean,
            ValueType::State,
            ValueType::Text,
        ] {
            let name = type_name(value_type);
            assert!(!name.is_empty() && name.len() <= 8, "{name}");
        }
    }
}
