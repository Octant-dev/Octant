//! # Measurement table
//!
//! The table under a plot while both its cursors are set: for each channel the
//! plot shows, what the channel holds between cursor A and cursor B. A number
//! channel has its value at A and at B, Δ (the one at B minus the one at A), its
//! min, max, mean, RMS, σ and its samples; an on/off channel its value at A and at
//! B, its share of time on and its rising edges; a state channel one row for each
//! state that has time in the range or that it is in at a cursor. Each kind of
//! channel has a section of its own, with its own header.
//! The mean, RMS and σ weigh by time or by sample, as the plot's switch says.
//!
//! The table is worked out each frame from [`octant_origin::compute`], for the
//! plots on screen only, and the numbers are the ones `compute` gives: a
//! source with an offset is asked for its own matching stretch, through
//! [`crate::state::align`].
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/measure.rs` | UI views | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Table`], [`Section`], [`Row`] | struct | the table as text: a head, and a section for each kind of channel with its header and one row for each channel (or state) |
//! | [`Table::of`] | fn | works the table out for a plot between two cursors, or `None` while one is missing |
//! | [`Table::text`] | fn | the table as tab-separated text, header included |
//! | [`height`] | fn | how tall the table is for a number of rows in a plot of a given height |
//! | [`show`] | fn | draws the table in an area, with the switch and the Copy button, and copies it on Ctrl C too |
//! | [`COLUMNS`], [`BOOLEAN_COLUMNS`], [`STATE_COLUMNS`] | const | the column titles of each section |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`octant_origin::compute`]; [`crate::state::align`]; [`super::text`]; [`Intent::SetBasis`] |
//! | Used by | [`super::panel::show`], which gives the table the foot of the plot's area |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::legend::NO_DATA;
use super::role::Roles;
use super::text;
use crate::requests::Requests;
use crate::state::views::{Basis, PlotView};
use crate::state::{align, AppState, Intent, ViewId};
use crate::theme;
use crate::ui::shortcuts;
use crate::ui::widgets::{button, line, scroll};
use eframe::egui;
use octant_origin::{compute, Channel, DataView, TimeRange, Timestamp, Value, ValueType};

/// The titles of the columns of a number channel's row. In every section what
/// the channel has at the cursors comes first, so a narrow plot shows it.
pub(crate) const COLUMNS: [&str; 10] = [
    "Channel",
    "At A",
    "At B",
    "Δ (B − A)",
    "Min",
    "Max",
    "Mean",
    "RMS",
    "σ",
    "Samples",
];
/// The titles of the columns of an on/off channel's row.
pub(crate) const BOOLEAN_COLUMNS: [&str; 6] =
    ["Channel", "At A", "At B", "On", "Time on", "Rising edges"];
/// The titles of the columns of a state's row.
pub(crate) const STATE_COLUMNS: [&str; 5] = ["Channel", "State", "Held at", "Time", "Entries"];
/// The button that copies the table.
pub(crate) const COPY_LABEL: &str = "Copy";
/// Nothing to say in a cell.
const NONE: &str = "—";
/// The height of a row, in points, with the gap under it.
const ROW_HEIGHT: f32 = 18.0;
/// The gap between rows, in points.
const ROW_GAP: f32 = 2.0;
/// What the table's own frame and the head's spacing take besides its lines.
const FRAME: f32 = 16.0;
/// The gap under a section, in points.
const SECTION_GAP: f32 = 4.0;
/// The height of the head and of the header, in points.
const HEAD_HEIGHT: f32 = 30.0;
/// The most of a plot's height the table takes.
const MOST_OF_PLOT: f32 = 0.5;
/// The least a plot keeps for itself, in points.
const LEAST_PLOT: f32 = 80.0;
/// The width of a cell.
const CELL_WIDTH: f32 = 92.0;

/// One row of the table.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    /// The channel's label, with the state's after it for a state row.
    pub(crate) name: String,
    /// The cells after the name, as many as the section's columns less one.
    pub(crate) cells: Vec<String>,
}

/// The rows of one kind of channel, under their own header.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Section {
    /// The titles of the columns.
    pub(crate) columns: &'static [&'static str],
    /// The rows.
    pub(crate) rows: Vec<Row>,
}

/// The measurement table of a plot, as text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Table {
    /// What the table covers: the range between the cursors.
    pub(crate) head: String,
    /// The numbers, then the on/off channels, then the states; a section
    /// with no row is left out.
    pub(crate) sections: Vec<Section>,
}

impl Table {
    /// Works the table of the plot `view` out between its two cursors: `None`
    /// while either is missing, or while the plot shows nothing to measure.
    /// Channels the plot hides, and channels that are text, have no row.
    pub(crate) fn of(state: &AppState, view: ViewId, plot: &PlotView) -> Option<Self> {
        let cursors = state.cursors_for(view);
        let (a, b) = (
            cursors.get(crate::state::CursorId::A)?,
            cursors.get(crate::state::CursorId::B)?,
        );
        let (low, high) = if a <= b { (a, b) } else { (b, a) };
        let span = (i128::from(high.as_nanos()) - i128::from(low.as_nanos())) as f64 / 1e9;
        let mut kinds: [Vec<Row>; 3] = Default::default();
        let shown = plot.channels.iter().filter(|id| !plot.hidden.contains(id));
        let names = state.names_among(shown.clone());
        let roles = Roles::new(state, plot);
        for id in shown {
            let Some(channel) = state.channel(id) else {
                continue;
            };
            let offset = state.offset_of(id);
            let own = align::own_range(&(low..=high), offset);
            let at = [a, b].map(|time| value_at(channel, align::to_own(time, offset)));
            let name = roles.name(channel, &names);
            let (kind, rows) = channel_rows(channel, &name, &own, plot.basis, at);
            kinds[kind].extend(rows);
        }
        let [numbers, booleans, states] = kinds;
        let sections: Vec<Section> = [
            (&COLUMNS[..], numbers),
            (&BOOLEAN_COLUMNS[..], booleans),
            (&STATE_COLUMNS[..], states),
        ]
        .into_iter()
        .filter(|(_, rows)| !rows.is_empty())
        .map(|(columns, rows)| Section { columns, rows })
        .collect();
        if sections.is_empty() {
            return None;
        }
        Some(Self {
            head: format!(
                "A to B: {} · {}",
                format_seconds(span),
                plot.basis.name().to_lowercase()
            ),
            sections,
        })
    }

    /// Returns how many lines the table has: a header and the rows of each
    /// section.
    pub(crate) fn lines(&self) -> usize {
        self.sections
            .iter()
            .map(|section| 1 + section.rows.len())
            .sum()
    }

    /// Returns the table as tab-separated text: each section's header, then a
    /// line for each of its rows; a blank line between sections.
    pub(crate) fn text(&self) -> String {
        let sections: Vec<String> = self
            .sections
            .iter()
            .map(|section| {
                let mut text = section.columns.join("\t");
                for row in &section.rows {
                    text.push('\n');
                    text.push_str(&row.name);
                    for cell in &row.cells {
                        text.push('\t');
                        text.push_str(cell);
                    }
                }
                text
            })
            .collect();
        let mut text = sections.join("\n\n");
        text.push('\n');
        text
    }
}

/// Returns what `channel` has at `own`, a time of its own: nothing in a gap,
/// before its first sample and after its last.
fn value_at(channel: &Channel, own: Timestamp) -> Option<Value<'_>> {
    let held = channel.value_at_or_before(own);
    held.filter(|_| channel.has_value_at(own))
        .map(|(_, value)| value)
}

/// Returns the rows of `channel`, called `name`, over `own` (its own times), with `at`, its
/// values at the cursors A and B, and the section they belong to: 0 for numbers,
/// 1 for on/off, 2 for states.
fn channel_rows(
    channel: &Channel,
    name: &str,
    own: &TimeRange,
    basis: Basis,
    at: [Option<Value<'_>>; 2],
) -> (usize, Vec<Row>) {
    match channel.data() {
        DataView::Float(_) | DataView::Integer(_) => (
            0,
            vec![number_row(channel, name.to_owned(), own, basis, at)],
        ),
        DataView::Boolean(_) => {
            let stats = compute::boolean_statistics(channel, own);
            let over_time = stats.map_or_else(
                || [NONE; 3].map(str::to_owned),
                |stats| {
                    [
                        format!("{:.1} %", stats.share_true * 100.0),
                        format_seconds(stats.true_time),
                        stats.rising_edges.to_string(),
                    ]
                },
            );
            let at_cursors = at.map(|value| value_cell(value, None));
            let cells = at_cursors.into_iter().chain(over_time).collect();
            (
                1,
                vec![Row {
                    name: name.to_owned(),
                    cells,
                }],
            )
        }
        DataView::State { .. } => {
            let Some(stats) = compute::state_statistics(channel, own) else {
                return (2, Vec::new());
            };
            let labels = channel.state_labels().unwrap_or_default();
            let rows = stats
                .states
                .iter()
                .map(|share| (share, held_at(share.code, at)))
                .filter(|(share, held)| {
                    share.seconds > 0.0 || share.entries > 0 || held.as_str() != NONE
                })
                .map(|(share, held)| {
                    let title = usize::try_from(share.code)
                        .ok()
                        .and_then(|code| labels.get(code))
                        .cloned()
                        .unwrap_or_else(|| format!("state {}", share.code));
                    Row {
                        name: name.to_owned(),
                        cells: vec![
                            title,
                            held,
                            format_seconds(share.seconds),
                            share.entries.to_string(),
                        ],
                    }
                })
                .collect();
            (2, rows)
        }
        DataView::Text(_) => (0, Vec::new()),
    }
}

/// Returns which cursors a state channel is at the state `code` at.
fn held_at(code: u32, at: [Option<Value<'_>>; 2]) -> String {
    let held = at.map(|value| matches!(value, Some(Value::State { code: now, .. }) if now == code));
    match held {
        [true, true] => "A and B",
        [true, false] => "A",
        [false, true] => "B",
        [false, false] => NONE,
    }
    .to_owned()
}

/// Returns the row of the number channel `channel`.
fn number_row(
    channel: &Channel,
    name: String,
    own: &TimeRange,
    basis: Basis,
    at: [Option<Value<'_>>; 2],
) -> Row {
    let unit = channel.unit();
    let stats = compute::statistics(channel, own);
    let moments = stats.as_ref().and_then(|stats| match basis {
        Basis::Sample => Some(stats.by_sample),
        Basis::Time => stats.by_time,
    });
    let moment = |pick: fn(&compute::Moments) -> f64| {
        let moment = moments.as_ref().map(pick);
        moment.map_or_else(
            || NONE.to_owned(),
            |value| text::number_with_unit(value, unit),
        )
    };
    let extreme = |pick: fn(&compute::Statistics) -> f64| match stats.as_ref().map(pick) {
        // The least and the greatest of whole numbers are whole.
        Some(value) if channel.value_type() == ValueType::Integer => {
            with_unit(format!("{value:.0}"), unit)
        }
        Some(value) => text::number_with_unit(value, unit),
        None => NONE.to_owned(),
    };
    let [a, b] = at;
    Row {
        name,
        cells: vec![
            value_cell(a, unit),
            value_cell(b, unit),
            change_cell(a, b, unit),
            extreme(|stats| stats.min),
            extreme(|stats| stats.max),
            moment(|m| m.mean),
            moment(|m| m.rms),
            moment(|m| m.std_dev),
            stats.as_ref().map_or(0, |stats| stats.samples).to_string(),
        ],
    }
}

/// Returns `text` with `unit` after it, if there is one.
fn with_unit(mut text: String, unit: Option<&str>) -> String {
    if let Some(unit) = unit.filter(|unit| !unit.is_empty()) {
        text.push(' ');
        text.push_str(unit);
    }
    text
}

/// Returns what a channel has at a cursor, as the legend writes it.
fn value_cell(value: Option<Value<'_>>, unit: Option<&str>) -> String {
    match value {
        Some(Value::Float(number)) => text::number_with_unit(number, unit),
        Some(value) => with_unit(text::value_text(value), unit),
        None => NO_DATA.to_owned(),
    }
}

/// Returns the change from `a` to `b` with its sign, exact for whole numbers;
/// a dash where a channel has no value at a cursor.
fn change_cell(a: Option<Value<'_>>, b: Option<Value<'_>>, unit: Option<&str>) -> String {
    let change = match (a, b) {
        (Some(Value::Integer(a)), Some(Value::Integer(b))) => {
            (i128::from(b) - i128::from(a)).to_string()
        }
        (Some(Value::Float(a)), Some(Value::Float(b))) if (b - a).is_finite() => {
            text::number_text(b - a)
        }
        _ => return NONE.to_owned(),
    };
    let sign = if change.starts_with('-') { "" } else { "+" };
    with_unit(format!("{sign}{change}"), unit)
}

/// Returns seconds as `1.250 s`.
fn format_seconds(seconds: f64) -> String {
    format!("{seconds:.3} s")
}

/// The gap between two columns, in points.
const COLUMN_GAP: f32 = 8.0;
/// The least a channel's name column is cut to, in points.
const MIN_NAME: f32 = 96.0;

/// Returns the width of each column of a section given the width of the text
/// each holds at the most (`naturals`, the name column first) and the width
/// `available`. Each column is [`CELL_WIDTH`] wide, or its text when that is
/// wider, while they fit; when they do not, the name column gives way first,
/// down to [`MIN_NAME`], and then the number columns come down to their
/// text, so a number is never cut. Where even that is too wide the table
/// scrolls.
pub(crate) fn column_widths(naturals: &[f32], available: f32) -> Vec<f32> {
    let ideal: Vec<f32> = naturals
        .iter()
        .map(|natural| natural.max(CELL_WIDTH))
        .collect();
    let gaps = COLUMN_GAP * naturals.len().saturating_sub(1) as f32;
    let total: f32 = ideal.iter().sum::<f32>() + gaps;
    if total <= available || naturals.is_empty() {
        return ideal;
    }
    let mut widths = ideal.clone();
    let mut over = total - available;
    // The name column first.
    let name_room = (widths[0] - MIN_NAME).max(0.0);
    let cut = over.min(name_room);
    widths[0] -= cut;
    over -= cut;
    // Then the numbers, in proportion to what each can give up.
    let slack: f32 = (1..widths.len()).map(|i| ideal[i] - naturals[i]).sum();
    if over > 0.0 && slack > 0.0 {
        let share = (over / slack).min(1.0);
        for index in 1..widths.len() {
            widths[index] -= (ideal[index] - naturals[index]) * share;
        }
    }
    widths
}

/// Returns the widths of the columns of `section` in `available` points.
fn section_widths(ui: &egui::Ui, section: &Section, available: f32) -> Vec<f32> {
    let measure = |text: &str, font: egui::FontId| {
        ui.ctx()
            .fonts_mut(|fonts| fonts.layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE))
            .size()
            .x
    };
    let label = egui::FontId::proportional(theme::TEXT_LABEL);
    let mono = egui::FontId::new(theme::TEXT_LABEL, theme::typography::mono_medium());
    let mut naturals: Vec<f32> = section
        .columns
        .iter()
        .map(|title| measure(title, label.clone()))
        .collect();
    for row in &section.rows {
        naturals[0] = naturals[0].max(measure(&row.name, label.clone()));
        for (index, cell) in row.cells.iter().enumerate() {
            naturals[index + 1] = naturals[index + 1].max(measure(cell, mono.clone()));
        }
    }
    let mut widths = column_widths(&naturals, available);
    // The table fills the plot's width: what is left goes to every column.
    let count = widths.len() as f32;
    let left = available - widths.iter().sum::<f32>() - COLUMN_GAP * (count - 1.0);
    if left > 0.0 {
        for width in &mut widths {
            *width += left / count;
        }
    }
    widths
}

/// Draws the header and the rows of `section` in columns `widths` wide: the
/// name is cut with an ellipsis where it does not fit, a number never is and
/// ends at the column's right edge. A thin line lies over each row.
fn section_lines(ui: &mut egui::Ui, section: &Section, widths: &[f32], palette: &theme::Palette) {
    let name = egui::FontId::proportional(theme::TEXT_LABEL);
    let titles = section.columns.iter().copied();
    line_of(ui, widths, titles, ([&name, &name], palette.text_muted));
    let number = egui::FontId::new(theme::TEXT_LABEL, theme::typography::mono_medium());
    for row in &section.rows {
        let top = ui.cursor().top() - ROW_GAP / 2.0;
        ui.painter().hline(
            ui.max_rect().x_range(),
            top,
            egui::Stroke::new(1.0_f32, palette.separator),
        );
        let cells = std::iter::once(&row.name).chain(&row.cells);
        let color = ui.visuals().text_color();
        line_of(
            ui,
            widths,
            cells.map(String::as_str),
            ([&name, &number], color),
        );
    }
}

/// Draws one line of a section, a cell in each column: the first in the first
/// of `fonts`, the others in the second.
fn line_of<'a>(
    ui: &mut egui::Ui,
    widths: &[f32],
    cells: impl Iterator<Item = &'a str>,
    (fonts, color): ([&egui::FontId; 2], egui::Color32),
) {
    let height = ROW_HEIGHT - ROW_GAP;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = COLUMN_GAP;
        for (index, text) in cells.enumerate() {
            let width = widths.get(index).copied().unwrap_or(CELL_WIDTH);
            let layout = if index == 0 {
                egui::Layout::left_to_right(egui::Align::Center)
            } else {
                egui::Layout::right_to_left(egui::Align::Center)
            };
            ui.allocate_ui_with_layout(egui::vec2(width, height), layout, |ui| {
                ui.set_width(width);
                if index == 0 {
                    line::name(ui, text, fonts[0], color, egui::Sense::hover());
                } else {
                    let text = egui::RichText::new(text)
                        .font(fonts[1].clone())
                        .color(color);
                    ui.add(egui::Label::new(text).selectable(false).extend());
                }
            });
        }
    });
}

/// Returns how tall the table is in a plot of `plot_height` points, for
/// `lines` lines (headers and rows): all of them when they fit, else the most the plot can spare
/// (they scroll).
pub(crate) fn height(lines: usize, plot_height: f32) -> f32 {
    let wanted = HEAD_HEIGHT + lines as f32 * ROW_HEIGHT + 3.0 * SECTION_GAP + FRAME;
    let spare = (plot_height - LEAST_PLOT)
        .max(0.0)
        .min(plot_height * MOST_OF_PLOT);
    wanted.min(spare)
}

/// Draws `table` in `area` for the plot `view`: the head with the by-time and
/// by-sample switch, the header and the rows, which scroll when they do not
/// fit. Ctrl C with the pointer over it copies it as tab-separated text.
pub(crate) fn show(
    ui: &mut egui::Ui,
    area: egui::Rect,
    view: ViewId,
    basis: Basis,
    table: &Table,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    ui.painter()
        .rect_filled(area, theme::SHEET_BOTTOM, palette.plot_background);
    ui.painter().hline(
        area.x_range(),
        area.top(),
        egui::Stroke::new(1.0_f32, palette.separator),
    );
    let hovered = ui.rect_contains_pointer(area);
    if hovered && shortcuts::copies(ui.ctx()) {
        ui.ctx().copy_text(table.text());
    }
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(area.shrink2(egui::vec2(12.0, 4.0))),
        |ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.set_height(HEAD_HEIGHT - 4.0);
                    ui.label(theme::small(&table.head, palette.text_secondary));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let copy = ui.add(egui::Button::new(
                            egui::RichText::new(COPY_LABEL).size(theme::TEXT_LABEL),
                        ));
                        if copy
                            .on_hover_text(format!(
                                "Copy the table as tab-separated text ({} over it)",
                                shortcuts::text(shortcuts::COPY)
                            ))
                            .clicked()
                        {
                            ui.ctx().copy_text(table.text());
                        }
                        button::segments(ui, |ui| {
                            for choice in [Basis::Sample, Basis::Time] {
                                let name = choice.name();
                                if button::segment(ui, basis == choice, name, name).clicked() {
                                    requests.intents.push(Intent::SetBasis {
                                        view,
                                        basis: choice,
                                    });
                                }
                            }
                        });
                    });
                });
                // A row is as tall as `ROW_HEIGHT` says, so `height` is right.
                ui.spacing_mut().interact_size.y = ROW_HEIGHT - ROW_GAP;
                let width = ui.available_width();
                let shown = egui::ScrollArea::both()
                    .id_salt(("measurements", view))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = ROW_GAP;
                        for section in &table.sections {
                            let widths = section_widths(ui, section, width);
                            section_lines(ui, section, &widths, palette);
                            ui.add_space(SECTION_GAP);
                        }
                    });
                scroll::name(ui.ctx(), &shown, "the measurements");
            });
        },
    );
}

#[cfg(test)]
mod tests;
