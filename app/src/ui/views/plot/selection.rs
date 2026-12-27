//! # Plot Selection
//!
//! What the Selection panel shows and edits for the active plot: the channel
//! selected (its value now, and its least, greatest and mean value and its
//! deviation in view), its
//! Channels (color, value, reorder, remove, add), its Value axis, and its
//! Display (stacking, show samples, the rows' style, the legend and the hover
//! box). The bodies of the color, line width and range sections
//! are the right-click menus' own ([`super::settings`]), so the panel and the
//! menus cannot drift.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/selection.rs` | UI views | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`sections`] | fn | draws the plot's sections in the Selection panel; pushes [`Intent::MoveChannelInView`], [`Intent::SetChannelInView`], [`Intent::SetPlotRange`], [`Intent::SetStacking`], [`Intent::SetShowSamples`], [`Intent::SetRows`] and, through the shared sections, [`Intent::SetChannelStyle`], [`Intent::SetLegend`] and [`Intent::SetHoverInfo`] |
//! | [`move_up_name`], [`move_down_name`], [`remove_name`] | fn | the row buttons' accessible names |
//! | [`SHOW_SAMPLES_LABEL`] | const | the Show samples checkbox's name |
//! | [`ADD_CHANNEL_LABEL`] | const | the "Add channel…" menu's name |
//!
//! ```text
//! ▪ chamber pressure
//! 2.173 bar
//! Min                            2.081 bar
//! Max                            2.264 bar
//! ─────────────────────────────────────────
//! Channels (3)
//! ▪ chamber pressure      2.173 bar  ↑ ↓ ×
//! ▪ chamber temperature    22.45 °C  ↑ ↓ ×
//! Add channel…
//! ─────────────────────────────────────────
//! Value axis
//! Range      [Automatic| Manual ]
//! Low, high  [    ] [    ] Apply
//! ```
//!
//! A section is collapsible; whether it is open, and which channel is
//! selected, live in egui memory, not in the workspace. The plot's first number
//! channel is selected until another's name is clicked; clicking the selected
//! one's name closes its values. A lane's value range is per lane, so in lanes mode the Value
//! axis section only says where to set it. There is no Time section: following
//! the timeline and time groups do not exist yet.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`PlotView`], [`AppState`]; [`octant_origin::compute::statistics`], as the measurement table does; [`super::settings`]; [`super::prepared::legend_value`]; [`crate::theme`] |
//! | Used by | [`crate::ui::views::selection`] (the plot kind's arm) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::prepared::{legend_value, Reads};
use super::role::Roles;
use super::{settings, text};
use crate::requests::Requests;
use crate::state::names::Names;
use crate::state::views::{Basis, PlotView, RowStyle, Stacking};
use crate::state::{align, AppState, Intent, ViewId};
use crate::theme;
use crate::ui::widgets::{button, chrome, line};
use eframe::egui;
use octant_origin::{compute, Channel, ChannelId, TimeRange};

/// The accessible name of the Show samples setting, here and in the plot's menu.
pub(crate) const SHOW_SAMPLES_LABEL: &str = "Show samples";
/// The "Add channel…" menu's accessible name.
pub(crate) const ADD_CHANNEL_LABEL: &str = "Add channel\u{2026}";
/// The names of the selected channel's values, in their order.
pub(crate) const DETAILS: [&str; 4] = ["Min", "Max", "Mean", "\u{3c3}"];
/// Size of the selected channel's value, in points.
const VALUE_SIZE: f32 = 26.0;
/// Room on both sides of a row's value.
const VALUE_GAP: f32 = 4.0;
/// The samples in view from which the selected channel's statistics are not
/// worked out every frame.
const MANY_SAMPLES: usize = 50_000;
/// The seconds between two workings out of them then: numbers that change
/// faster cannot be read.
const STATISTICS_EVERY: f64 = 0.1;
/// How far the mark of a selected name reaches past its text.
const NAME_MARK: egui::Vec2 = egui::vec2(3.0, 3.0);
/// Room kept beside a name, besides the row's spacing, for that mark.
const NAME_GAP: f32 = 2.0;

/// The accessible name of the button that moves a channel up.
pub(crate) fn move_up_name(label: &str) -> String {
    format!("Move {label} up")
}

/// The accessible name of the button that moves a channel down.
pub(crate) fn move_down_name(label: &str) -> String {
    format!("Move {label} down")
}

/// The accessible name of the button that removes a channel.
pub(crate) fn remove_name(label: &str) -> String {
    format!("Remove {label}")
}

/// Draws the sections of the plot `plot` of the view `view`.
pub(crate) fn sections(
    ui: &mut egui::Ui,
    view: ViewId,
    plot: &PlotView,
    state: &AppState,
    requests: &mut Requests,
) {
    let selected = selected_channel(ui.ctx(), view, plot, state);
    if let Some(channel) = selected.as_ref().and_then(|id| state.channel(id)) {
        details(ui, view, plot, channel, state);
    }
    let title = format!("Channels ({})", plot.channels.len());
    chrome::section(ui, &title, "selection_channels", true, |ui| {
        channels(ui, view, plot, (state, selected.as_ref()), requests);
    });
    chrome::section(ui, "Value axis", "selection_value_axis", true, |ui| {
        value_axis(ui, view, plot, requests);
    });
    chrome::section(ui, "Display", "selection_display", true, |ui| {
        display(ui, view, plot, requests);
    });
    crate::ui::views::limits_editor::section(ui, view, &plot.channels, state, requests);
}

/// A small button named `name`, showing `glyph`.
fn small_button(ui: &mut egui::Ui, glyph: &str, name: &str, enabled: bool) -> egui::Response {
    let palette = theme::active_palette(ui.ctx());
    let button = egui::Button::new(egui::RichText::new(glyph).color(palette.text_muted))
        .small()
        .stroke(egui::Stroke::NONE)
        .frame_when_inactive(false);
    let response = ui.add_enabled(enabled, button);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, name));
    response
}

/// The Channels section: a row per channel, and "Add channel…".
fn channels(
    ui: &mut egui::Ui,
    view: ViewId,
    plot: &PlotView,
    (state, selected): (&AppState, Option<&ChannelId>),
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    let reads = Reads {
        hover: None,
        cursors: state.cursors_for(view),
        visible_end: state
            .time_for(view)
            .map(|time| *time.visible().end())
            .unwrap_or_default(),
    };
    let roles = Roles::new(state, plot);
    let names = state.names_among(&plot.channels);
    let count = plot.channels.len();
    for (index, id) in plot.channels.iter().enumerate() {
        let channel = state.channel(id);
        let display = state.display(id);
        let role = roles.of(id);
        let label = channel.map_or_else(
            || id.as_str().to_owned(),
            |channel| roles.name(channel, &names),
        );
        let row = ui.horizontal(|ui| {
            if let Some(display) = display.filter(|_| channel.is_some()) {
                chrome::swatch(ui, role.color(display, palette));
            }
            // From the right edge: the buttons, the value, and the name in
            // what is left.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if small_button(ui, "\u{d7}", &remove_name(&label), true).clicked() {
                    requests.intents.push(Intent::SetChannelInView {
                        view,
                        channel: id.clone(),
                        shown: false,
                    });
                }
                let down = small_button(ui, "\u{2193}", &move_down_name(&label), index + 1 < count);
                if down.clicked() {
                    requests.intents.push(move_to(view, id, index + 1));
                }
                let up = small_button(ui, "\u{2191}", &move_up_name(&label), index > 0);
                if up.clicked() {
                    requests.intents.push(move_to(view, id, index - 1));
                }
                ui.add_space(VALUE_GAP);
                let shown = channel.filter(|_| display.is_some());
                if let Some(channel) = shown {
                    let value = role.signed(legend_value((channel, state.offset_of(id)), &reads));
                    ui.label(
                        egui::RichText::new(value)
                            .family(egui::FontFamily::Monospace)
                            .size(theme::TEXT_LABEL)
                            .color(palette.text_secondary),
                    );
                    ui.add_space(VALUE_GAP);
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    // Room for the mark of a selected name on both sides.
                    ui.add_space(NAME_GAP);
                    let Some(channel) = shown else {
                        let missing = egui::RichText::new(format!(
                            "{} \u{2014} {}",
                            id.as_str(),
                            state.missing_text(id)
                        ));
                        let missing = missing.size(theme::TEXT_BODY).color(palette.text_muted);
                        ui.add(egui::Label::new(missing).truncate());
                        return;
                    };
                    if channel.is_numeric() {
                        let open = selected == Some(id);
                        if selectable_name(ui, open, &label).clicked() {
                            select(ui.ctx(), view, (!open).then(|| id.clone()));
                        }
                    } else {
                        let font = egui::FontId::proportional(theme::TEXT_BODY);
                        let color = palette.text_primary;
                        line::name(ui, &label, &font, color, egui::Sense::hover());
                    }
                });
            });
        });
        // The same Color and Line width sections as a lane's menu.
        if let Some(display) = display {
            settings::context_menu(
                &row.response,
                ui.clip_rect(),
                |_| {},
                |ui| {
                    settings::style_sections(ui, id, display, requests);
                },
            );
        }
    }
    add_channel(ui, view, plot, state, requests);
}

/// A channel's name that selects it: a label as wide as its text, so the row
/// keeps its room for the value, with a mark behind it while it is selected or
/// under the pointer.
fn selectable_name(ui: &mut egui::Ui, selected: bool, label: &str) -> egui::Response {
    let mark = ui.painter().add(egui::Shape::Noop);
    let font = egui::FontId::proportional(theme::TEXT_BODY);
    let color = theme::active_palette(ui.ctx()).text_primary;
    let response = line::name(ui, label, &font, color, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label)
    });
    if selected || response.hovered() || response.has_focus() {
        let visuals = &ui.visuals().widgets;
        let fill = if selected {
            ui.visuals().selection.bg_fill
        } else {
            visuals.hovered.weak_bg_fill
        };
        ui.painter().set(
            mark,
            egui::Shape::rect_filled(response.rect.expand2(NAME_MARK), theme::SWATCH_RADIUS, fill),
        );
    }
    response
}

/// Where the channel selected in `view` is kept.
fn selected_id(view: ViewId) -> egui::Id {
    egui::Id::new(("selection_channel", view))
}

/// Selects `channel` in `view`, or none.
fn select(ctx: &egui::Context, view: ViewId, channel: Option<ChannelId>) {
    ctx.data_mut(|data| data.insert_temp(selected_id(view), channel));
}

/// Returns the channel of `plot` whose values show: the one selected; the
/// first number channel while none was chosen or the chosen one has left the
/// plot; none when the user closed it.
fn selected_channel(
    ctx: &egui::Context,
    view: ViewId,
    plot: &PlotView,
    state: &AppState,
) -> Option<ChannelId> {
    match ctx.data(|data| data.get_temp::<Option<ChannelId>>(selected_id(view))) {
        Some(None) => None,
        Some(Some(chosen)) if plot.channels.contains(&chosen) => Some(chosen),
        _ => plot
            .channels
            .iter()
            .find(|id| state.channel(id).is_some_and(Channel::is_numeric))
            .cloned(),
    }
}

/// Shows the selected channel: its name, its value now in large digits, and
/// its least, greatest and mean value and its deviation over the visible
/// range: the measurement table's numbers, the last two by the plot's basis.
/// Em dashes when no sample is in view.
fn details(ui: &mut egui::Ui, view: ViewId, plot: &PlotView, channel: &Channel, state: &AppState) {
    let palette = theme::active_palette(ui.ctx());
    let (id, unit) = (channel.id(), channel.unit());
    let Some(visible) = state.time_for(view).map(|time| time.visible().clone()) else {
        return;
    };
    let offset = state.offset_of(id);
    let roles = Roles::new(state, plot);
    let role = roles.of(id);
    ui.horizontal(|ui| {
        if let Some(display) = state.display(id) {
            chrome::swatch(ui, role.color(display, palette));
        }
        let name = roles.name(channel, &state.names_among(&plot.channels));
        let font = egui::FontId::new(theme::TEXT_BODY, theme::medium());
        line::name(ui, &name, &font, palette.text_primary, egui::Sense::hover());
    });
    let reads = Reads {
        hover: None,
        cursors: state.cursors_for(view),
        visible_end: *visible.end(),
    };
    let value = role.signed(legend_value((channel, offset), &reads));
    ui.horizontal(|ui| {
        let number = unit.and_then(|unit| value.strip_suffix(unit));
        ui.label(
            egui::RichText::new(number.unwrap_or(&value).trim_end())
                .family(egui::FontFamily::Monospace)
                .size(VALUE_SIZE)
                .color(palette.text_primary),
        );
        if let (Some(_), Some(unit)) = (number, unit) {
            ui.label(egui::RichText::new(unit).color(palette.text_muted));
        }
    });
    let between = statistics(ui.ctx(), view, channel, &align::own_range(&visible, offset));
    let moments = between.as_ref().and_then(|between| match plot.basis {
        Basis::Sample => Some(between.by_sample),
        Basis::Time => between.by_time,
    });
    let values = [
        between.as_ref().map(|between| between.min),
        between.as_ref().map(|between| between.max),
        moments.as_ref().map(|moments| moments.mean),
        moments.as_ref().map(|moments| moments.std_dev),
    ];
    for (name, value) in DETAILS.into_iter().zip(values) {
        let value = text::number_with_unit(value.unwrap_or(f64::NAN), unit);
        chrome::value_row(ui, name, palette.text_muted, &value);
    }
}

/// Returns the statistics of `channel` over `range` for the selected channel of
/// `view`: worked out now, or, while many samples are in view, those of at
/// most [`STATISTICS_EVERY`] ago, with a frame asked for when they are due.
fn statistics(
    ctx: &egui::Context,
    view: ViewId,
    channel: &Channel,
    range: &TimeRange,
) -> Option<compute::Statistics> {
    /// The channel, when its statistics were worked out, and they.
    type Kept = (ChannelId, f64, Option<compute::Statistics>);
    let work = || compute::statistics(channel, range);
    if channel.range_in(range).len() < MANY_SAMPLES {
        return work();
    }
    let kept_id = egui::Id::new(("selection_statistics", view));
    let now = ctx.input(|input| input.time);
    if let Some((id, at, kept)) = ctx.data(|data| data.get_temp::<Kept>(kept_id)) {
        let left = at + STATISTICS_EVERY - now;
        if id == *channel.id() && left > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            return kept;
        }
    }
    let between = work();
    ctx.data_mut(|data| data.insert_temp(kept_id, (channel.id().clone(), now, between)));
    between
}

/// Returns the intent moving `channel` of `view` to place `to`.
fn move_to(view: ViewId, channel: &ChannelId, to: usize) -> Intent {
    Intent::MoveChannelInView {
        view,
        channel: channel.clone(),
        to,
    }
}

/// The "Add channel…" menu: the loaded number channels the plot does not
/// show.
fn add_channel(
    ui: &mut egui::Ui,
    view: ViewId,
    plot: &PlotView,
    state: &AppState,
    requests: &mut Requests,
) {
    let button = ui.menu_button(ADD_CHANNEL_LABEL, |ui| {
        // Built when the menu is open, not every frame.
        let shown: std::collections::HashSet<&ChannelId> = plot.channels.iter().collect();
        let channels = state.sources().iter().flat_map(|source| &source.channels);
        let candidates: Vec<&Channel> = channels
            .filter(|channel| channel.is_numeric() && state.display(channel.id()).is_some())
            .filter(|channel| !shown.contains(channel.id()))
            .collect();
        let names: Names<'_> = candidates.iter().copied().collect();
        if candidates.is_empty() {
            ui.label("No more channels");
        }
        for channel in candidates {
            if ui.button(names.name(channel)).clicked() {
                requests.intents.push(Intent::SetChannelInView {
                    view,
                    channel: channel.id().clone(),
                    shown: true,
                });
                ui.close();
            }
        }
    });
    button.response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, ADD_CHANNEL_LABEL)
    });
}

/// The Value axis section: the overlay's range, or where a lane's is set.
fn value_axis(ui: &mut egui::Ui, view: ViewId, plot: &PlotView, requests: &mut Requests) {
    match plot.stacking {
        Stacking::Overlay => {
            let fields = ui.id().with(("selection_range_fields", view));
            settings::refresh_fields(
                ui.ctx(),
                fields,
                plot.range,
                super::overlay::shown_range(ui.ctx(), view),
            );
            settings::range_section(ui, plot.range, fields, |range| {
                requests.intents.push(Intent::SetPlotRange { view, range });
            });
        }
        Stacking::Lanes | Stacking::Channels => {
            let palette = theme::active_palette(ui.ctx());
            ui.label(theme::small(
                "Per lane: right-click a lane",
                palette.text_muted,
            ));
        }
    }
}

/// The Display section: stacking, rows, samples, and the legend and hover
/// choices.
fn display(ui: &mut egui::Ui, view: ViewId, plot: &PlotView, requests: &mut Requests) {
    let stackings = [
        (Stacking::Overlay, "Overlay"),
        (Stacking::Lanes, "Lanes"),
        (Stacking::Channels, "By channel"),
    ];
    if let Some(stacking) = settings::choice_row(ui, "Stacking", plot.stacking, &stackings) {
        let intent = Intent::SetStacking { view, stacking };
        requests.intents.push(intent);
    }
    let rows = match plot.stacking {
        Stacking::Overlay => false,
        Stacking::Lanes | Stacking::Channels => true,
    };
    if rows {
        let styles = [(RowStyle::Bars, "Bars"), (RowStyle::Steps, "Steps")];
        if let Some(rows) = settings::choice_row(ui, "Rows", plot.rows, &styles) {
            requests.intents.push(Intent::SetRows { view, rows });
        }
    }
    settings::display_controls(ui, view, plot, requests);
    let mut samples = plot.show_samples;
    if button::checkbox(ui, &mut samples, SHOW_SAMPLES_LABEL).changed() {
        requests.intents.push(Intent::SetShowSamples {
            view,
            shown: samples,
        });
    }
    let mut filled = plot.fill;
    if button::checkbox(ui, &mut filled, super::area::FILL_LABEL).changed() {
        requests.intents.push(Intent::SetPlotFill { view, filled });
    }
    let mut lines = !plot.hide_limit_lines;
    if button::checkbox(ui, &mut lines, super::limits::LIMIT_LINES_LABEL).changed() {
        requests
            .intents
            .push(Intent::SetLimitLines { view, shown: lines });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use octant_origin::Timestamp;

    /// How many samples [`statistics`] says are in view when `count` are, at
    /// the time `now`.
    fn counted(ctx: &egui::Context, now: f64, count: u32) -> u64 {
        let at = |index: u32| Timestamp::from_nanos(i64::from(index));
        let id = ChannelId::parse("a/b").unwrap();
        let channel = Channel::float(id, (0..count).map(|index| (at(index), f64::from(index))));
        let input = egui::RawInput {
            time: Some(now),
            ..egui::RawInput::default()
        };
        let mut found = None;
        let mut output = ctx.run_ui(input, |ui| {
            found = statistics(ui.ctx(), ViewId(1), &channel, &(at(0)..=at(count)));
        });
        output.textures_delta.clear();
        found.unwrap().samples
    }

    #[test]
    fn the_values_of_many_samples_follow_ten_times_a_second_and_of_few_at_once() {
        let ctx = egui::Context::default();
        assert_eq!(counted(&ctx, 1.0, 60_001), 60_001);
        assert_eq!(counted(&ctx, 1.05, 60_101), 60_001, "not due yet");
        assert_eq!(counted(&ctx, 1.11, 60_201), 60_201);
        assert_eq!(counted(&ctx, 1.12, 101), 101);
        assert_eq!(counted(&ctx, 1.13, 201), 201);
    }
}
