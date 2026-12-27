//! # Plot Settings
//!
//! A plot's settings as sections, so the right-click menus and the Selection
//! panel show the same bodies and cannot drift: the Color and Line width
//! sections of a channel (with, for on/off and state channels, the highlight
//! and a color per state), the legend and hover choices, and the Value range
//! section (Automatic, or a manual low and high), plus the popup that opens a
//! menu from a hover-only rectangle.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/settings.rs` | UI views | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`context_menu`] | fn | opens a popup at a right-click inside the visible part of a rectangle, and shows its content |
//! | [`context_menu_outside`] | fn | the same, except for right-clicks inside some excluded rectangles (a legend's rows) |
//! | [`style_sections`] | fn | Color (a square that opens the picker) and Line width for a channel; pushes [`Intent::SetChannelColor`] and [`Intent::SetChannelStyle`] |
//! | [`channel_sections`] | fn | a channel's whole menu: its style and, for on/off and state channels, its highlight and state colors |
//! | [`choice_row`] | fn | a named switch; returns the choice clicked |
//! | [`display_controls`] | fn | the legend's Names and Values, its Marker and the Hover style; pushes [`Intent::SetLegend`] and [`Intent::SetHoverInfo`] |
//! | [`COLOR_LABEL`] | const | the accessible name of a channel's color square |
//! | [`range_section`] | fn | Value range: Automatic, or Low and High with Apply; pushes the intent its caller makes |
//! | [`fields_id`], [`prefill`] | fn | where the range fields' text is kept, and what it starts as |
//! | [`refresh_fields`] | fn | fills the range fields again when the manual range changes, or, while it is automatic, when the range shown changes and the fields are untouched; never while a field is being edited |
//! | [`opens_menu`] | fn | whether a click opens a rectangle's menu: only in its visible part |
//!
//! The menu's rectangle only hovers, so the page's gestures keep every
//! primary click and drag; the right-click is read from the pointer here.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ChannelDisplay`], [`LineWidth`], [`ValueRange`], [`PlotView`], [`Intent`]; [`super::rows`] (the highlight); [`crate::ui::widgets::color`]; [`crate::theme`] |
//! | Used by | [`super::grouped`] (a lane's menu and legend); [`super::overlay`] (the plot's and each legend item's); [`crate::ui::regions::inspector`] (the Selection panel) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::rows;
use crate::requests::Requests;
use crate::state::grouping::LaneKind;
use crate::state::views::{HoverInfo, LegendOptions, Marker, PlotView, ValueRange};
use crate::state::{ChannelDisplay, Intent, LineWidth, ViewId};
use crate::theme;
use crate::ui::widgets::color::{color_button, ColorPick};
use crate::ui::widgets::{button, chrome, field};
use eframe::egui;
use octant_origin::{Channel, ChannelId};

/// The accessible name of a channel's color square.
pub(crate) const COLOR_LABEL: &str = "Channel color";
/// Gap between a label and its color square in a menu.
pub(crate) const SQUARE_GAP: f32 = 10.0;

/// Returns whether a right-click at `point` opens the menu of the rectangle
/// `rect`: only where it is visible, that is inside `clip`. A lane scrolled
/// half out of its slot has a rect that reaches into the next one, where the
/// click belongs to something else.
pub(super) fn opens_menu(rect: egui::Rect, clip: egui::Rect, point: egui::Pos2) -> bool {
    rect.intersect(clip).contains(point)
}

/// Where the range fields' text is kept for the menu of `response`.
pub(super) fn fields_id(response: &egui::Response) -> egui::Id {
    egui::Popup::default_response_id(response).with("range_fields")
}

/// Returns the text the range fields start with: the manual range, or the
/// automatic fit of the visible values (0 to 1 when there are none).
pub(crate) fn prefill(range: Option<ValueRange>, fit: (f64, f64)) -> (String, String) {
    let (low, high) = match range {
        Some(range) => (range.low, range.high),
        None if fit.0.is_finite() && fit.1.is_finite() => fit,
        None => (0.0, 1.0),
    };
    let show = |value: f64| ((value * 1e4).round() / 1e4).to_string();
    (show(low), show(high))
}

/// Returns the id of the range field `name` (`Low` or `High`) whose text is
/// kept at `fields_id`.
fn field_id(fields_id: egui::Id, name: &str) -> egui::Id {
    fields_id.with(name)
}

/// What the range fields were last filled from, and with.
#[derive(Clone, PartialEq)]
struct FilledFrom {
    /// The manual range then.
    range: Option<ValueRange>,
    /// The range shown then, if known.
    shown: Option<(f64, f64)>,
    /// The text put in the fields.
    text: (String, String),
}

/// Fills the range fields kept at `fields_id` with [`prefill`] of `range`
/// (the manual range) and `shown` (the range shown, once known): when they
/// hold nothing yet, when `range` differs from the one they were filled
/// from, or, while the range is automatic, when `shown` has changed and the
/// fields still hold the text they were filled with. Never while one of the
/// two fields has the keyboard focus, so text being typed is kept.
pub(crate) fn refresh_fields(
    ctx: &egui::Context,
    fields_id: egui::Id,
    range: Option<ValueRange>,
    shown: Option<(f64, f64)>,
) {
    let from_id = fields_id.with("filled_from");
    let filled_from = ctx.data(|data| data.get_temp::<FilledFrom>(from_id));
    let current = ctx.data(|data| data.get_temp::<(String, String)>(fields_id));
    let stale = filled_from.is_none_or(|from| {
        from.range != range
            || (range.is_none() && from.shown != shown && current.as_ref() == Some(&from.text))
    });
    let editing = ctx.memory(|memory| {
        memory.focused().is_some_and(|focused| {
            focused == field_id(fields_id, "Low") || focused == field_id(fields_id, "High")
        })
    });
    if stale && !editing {
        let text = prefill(range, shown.unwrap_or((0.0, 1.0)));
        ctx.data_mut(|data| {
            data.insert_temp(fields_id, text.clone());
            data.insert_temp(from_id, FilledFrom { range, shown, text });
        });
    }
}

/// Shows `content` in a popup menu opened by a right-click inside the
/// visible part of `response`'s rectangle (`clip` is what its scroll area
/// shows). `on_open` runs when it opens, to set up the menu's state.
pub(super) fn context_menu(
    response: &egui::Response,
    clip: egui::Rect,
    on_open: impl FnOnce(&egui::Context),
    content: impl FnOnce(&mut egui::Ui),
) {
    context_menu_outside(response, clip, &[], on_open, content);
}

/// Like [`context_menu`], but a right-click inside any of `excluded` (the
/// rows of a legend, say, which have menus of their own) does not open it.
pub(super) fn context_menu_outside(
    response: &egui::Response,
    clip: egui::Rect,
    excluded: &[egui::Rect],
    on_open: impl FnOnce(&egui::Context),
    content: impl FnOnce(&mut egui::Ui),
) {
    let (clicked, pointer) = response.ctx.input(|input| {
        (
            input.pointer.button_clicked(egui::PointerButton::Secondary),
            input.pointer.interact_pos(),
        )
    });
    let opened = clicked
        && pointer.is_some_and(|pos| {
            opens_menu(response.rect, clip, pos)
                && !excluded.iter().any(|row| row.contains(pos))
                // Not through a notice or a window above the plot. (Asked
                // outside the input closure: both read the context.)
                && response.ctx.layer_id_at(pos) == Some(response.layer_id)
        });
    let popup = egui::Popup::default_response_id(response);
    let at_id = popup.with("at");
    if let (true, Some(pos)) = (
        opened,
        response.ctx.input(|input| input.pointer.interact_pos()),
    ) {
        response.ctx.data_mut(|data| data.insert_temp(at_id, pos));
        on_open(&response.ctx);
        egui::Popup::open_id(&response.ctx, popup);
    }
    let at = response
        .ctx
        .data(|data| data.get_temp::<egui::Pos2>(at_id))
        .unwrap_or(response.rect.center());
    // `Popup::menu` would also open on a primary click; only a right-click
    // opens ours, through `open_id` above, so a click on a legend entry that
    // senses clicks is its own.
    egui::Popup::menu(response)
        .open_memory(None::<egui::SetOpenCommand>)
        .at_position(at)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(content);
}

/// Adds the Color and Line width sections for the channel `id` to `ui`.
pub(super) fn style_sections(
    ui: &mut egui::Ui,
    id: &ChannelId,
    display: &ChannelDisplay,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(theme::small("Color", palette.text_muted));
        // The square follows the label: a layout that fills the row would
        // stretch the menu to the window.
        ui.add_space(SQUARE_GAP);
        let pick = color_button(
            ui,
            palette.channel(display),
            COLOR_LABEL,
            display.color.is_some(),
        );
        if let Some(pick) = pick {
            requests.intents.push(Intent::SetChannelColor {
                channel: id.clone(),
                color: match pick {
                    ColorPick::Set(color) => Some(color),
                    ColorPick::Reset => None,
                },
            });
        }
    });
    ui.separator();
    ui.label(theme::small("Line width", palette.text_muted));
    for width in LineWidth::ALL {
        let selected = display.width == width;
        let label = capitalized(width.name());
        let item = ui.selectable_label(selected, &label);
        let name = format!("Line width: {label}");
        item.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, &name)
        });
        if item.clicked() {
            requests.intents.push(Intent::SetChannelStyle {
                channel: id.clone(),
                trace: None,
                width: Some(width),
            });
            ui.close();
        }
    }
}

/// Adds a channel's whole menu to `ui`: its color and line width and, for an
/// on/off or state channel, its highlight with a color per state. The legend
/// entries of both ways of drawing open this, so they offer the same.
pub(super) fn channel_sections(
    ui: &mut egui::Ui,
    view: ViewId,
    plot: &PlotView,
    channel: &Channel,
    display: &ChannelDisplay,
    requests: &mut Requests,
) {
    style_sections(ui, channel.id(), display, requests);
    if matches!(
        LaneKind::of(channel),
        Some(LaneKind::OnOff | LaneKind::State)
    ) {
        let highlight = rows::highlight_of(plot, channel);
        rows::menu::highlight_menu(ui, view, (channel, display), &highlight, requests);
    }
}

/// A row of choices named `label`, each a selectable item whose accessible
/// name is `label: name`; returns the one clicked, if it is not `current`.
pub(crate) fn choice_row<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    current: T,
    choices: &[(T, &str)],
) -> Option<T> {
    let mut chosen = None;
    chrome::setting(ui, label, |ui| {
        button::segments(ui, |ui| {
            for (value, name) in choices {
                let selected = current == *value;
                let item = button::segment(ui, selected, name, &format!("{label}: {name}"));
                if item.clicked() && !selected {
                    chosen = Some(*value);
                }
            }
        });
    });
    chosen
}

/// Adds the legend and hover choices of the plot `view` to `ui`: whether the
/// legend shows names and values (each on its own, so a narrow panel can
/// keep the one it needs), its marker, and how the values under the pointer
/// show. The Selection panel and the plot's menu both use it.
pub(crate) fn display_controls(
    ui: &mut egui::Ui,
    view: ViewId,
    plot: &PlotView,
    requests: &mut Requests,
) {
    let legend = plot.legend;
    chrome::setting(ui, "Legend", |ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        for (part, name) in [(true, "Names"), (false, "Values")] {
            // Each on its own, so two boxes and not a switch.
            let mut on = if part { legend.names } else { legend.values };
            let item = button::checkbox(ui, &mut on, name);
            let full = format!("Legend: {name}");
            item.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, &full)
            });
            if item.changed() {
                let mut changed = legend;
                if part {
                    changed.names = on;
                } else {
                    changed.values = on;
                }
                requests.intents.push(Intent::SetLegend {
                    view,
                    legend: changed,
                });
            }
        }
    });
    if let Some(marker) = choice_row(
        ui,
        "Marker",
        legend.marker,
        &[(Marker::Dash, "Dash"), (Marker::Dot, "Dot")],
    ) {
        requests.intents.push(Intent::SetLegend {
            view,
            legend: LegendOptions { marker, ..legend },
        });
    }
    let choices: Vec<(HoverInfo, &str)> = HoverInfo::ALL
        .iter()
        .map(|hover| (*hover, hover.name()))
        .collect();
    if let Some(hover) = choice_row(ui, "Hover", plot.hover, &choices) {
        requests.intents.push(Intent::SetHoverInfo { view, hover });
    }
}

/// Room for the Apply button after the range fields.
const APPLY_WIDTH: f32 = 50.0;

/// Returns the width of each of two fields side by side in the rest of the
/// row, which keeps `after` points for what follows them.
pub(crate) fn pair_width(ui: &egui::Ui, after: f32) -> f32 {
    // Both fields' own margins and the gaps between the three.
    ((ui.available_width() - after) / 2.0 - 20.0).clamp(30.0, 72.0)
}

/// Adds the value range settings to `ui`: Automatic, or a manual low and
/// high typed into fields (kept in `fields_id`) and applied. `current` is
/// the range now; `choose` is called with the one chosen (`None`: automatic).
pub(crate) fn range_section(
    ui: &mut egui::Ui,
    current: Option<ValueRange>,
    fields_id: egui::Id,
    choose: impl FnOnce(Option<ValueRange>),
) {
    let automatic = current.is_none();
    let mut fields = ui
        .data(|data| data.get_temp::<(String, String)>(fields_id))
        .unwrap_or_default();
    let read = |fields: &(String, String)| {
        let low = fields.0.trim().parse::<f64>().ok();
        low.zip(fields.1.trim().parse::<f64>().ok())
            .and_then(|(low, high)| ValueRange::new(low, high))
    };
    let mut asked = None;
    chrome::setting(ui, "Range", |ui| {
        button::segments(ui, |ui| {
            if button::segment(ui, automatic, "Automatic", "Value range: Automatic").clicked() {
                asked = Some(None);
            }
            // Holds the range typed below, which starts as the one shown.
            let manual = button::segment(ui, !automatic, "Manual", "Value range: Manual");
            if let (true, Some(range)) = (manual.clicked(), read(&fields)) {
                asked = Some(Some(range));
            }
        });
    });
    chrome::setting(ui, "Low, high", |ui| {
        let width = pair_width(ui, APPLY_WIDTH);
        for (name, text) in [("Low", &mut fields.0), ("High", &mut fields.1)] {
            let edit = egui::TextEdit::singleline(text)
                .id(field_id(fields_id, name))
                .margin(theme::FIELD_MARGIN)
                .desired_width(width);
            field::text(ui, name, edit);
        }
        let parsed = read(&fields);
        let apply = ui.add_enabled(parsed.is_some(), egui::Button::new("Apply"));
        if let (true, Some(range)) = (apply.clicked(), parsed) {
            asked = Some(Some(range));
        }
    });
    if let Some(range) = asked {
        choose(range);
        ui.close();
    }
    ui.data_mut(|data| data.insert_temp(fields_id, fields));
}

/// Returns `word` with its first letter in capitals.
fn capitalized(word: &str) -> String {
    let mut letters = word.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs one frame of a plot area with a right-click at `at` in `events`;
    /// returns whether its menu content was drawn. With `cover`, a window
    /// lies over the plot's right half.
    fn right_click(cover: bool, at: egui::Pos2) -> bool {
        let ctx = egui::Context::default();
        let area = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(200.0, 200.0));
        let mut opened = false;
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(400.0, 400.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let response = ui.allocate_rect(area, egui::Sense::hover());
                if cover {
                    egui::Area::new(egui::Id::new("notice"))
                        .fixed_pos(egui::pos2(100.0, 0.0))
                        .show(ui.ctx(), |ui| {
                            ui.allocate_space(egui::vec2(100.0, 200.0));
                        });
                }
                context_menu(&response, area, |_| {}, |_| opened = true);
            });
            output.textures_delta.clear();
        };
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![]);
        frame(vec![egui::Event::PointerMoved(at)]);
        frame(vec![button(true)]);
        frame(vec![button(false)]);
        frame(vec![]);
        opened
    }

    #[test]
    fn a_menu_does_not_open_through_a_window_above_the_plot() {
        assert!(right_click(false, egui::pos2(150.0, 100.0)), "a bare plot");
        assert!(
            right_click(true, egui::pos2(50.0, 100.0)),
            "beside the window"
        );
        assert!(
            !right_click(true, egui::pos2(150.0, 100.0)),
            "under the window"
        );
    }

    #[test]
    fn a_menu_opens_only_inside_the_visible_part_of_its_lane() {
        let rect = egui::Rect::from_min_max(egui::pos2(0.0, 80.0), egui::pos2(100.0, 120.0));
        let clip = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(100.0, 100.0));
        assert!(
            opens_menu(rect, clip, egui::pos2(50.0, 90.0)),
            "visible part"
        );
        assert!(
            !opens_menu(rect, clip, egui::pos2(50.0, 110.0)),
            "inside the rect, outside the clip"
        );
        assert!(
            !opens_menu(rect, clip, egui::pos2(50.0, 40.0)),
            "outside the rect"
        );
    }

    #[test]
    fn the_range_fields_start_from_the_range_or_the_fit() {
        let manual = ValueRange::new(2.0, 8.5);
        assert_eq!(prefill(manual, (0.0, 1.0)), ("2".into(), "8.5".into()));
        assert_eq!(prefill(None, (1.23456, 2.0)), ("1.2346".into(), "2".into()));
        assert_eq!(
            prefill(None, (f64::INFINITY, f64::NEG_INFINITY)),
            ("0".into(), "1".into())
        );
    }
}
