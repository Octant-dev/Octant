//! # Legend of a Plot by Channel
//!
//! A lane by channel holds the same channel of several sources. Its legend says
//! once what the lane shows, and under it the value of each source beside the
//! others, in the color of its trace, with the unit after the last. So two
//! flights are compared by reading along one line.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/grouped/titles.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`draw`] | fn | draws the legend of a number lane; that of a lane of rows is drawn by [`super::entries`] |
//! | [`title`] | fn | what a lane shows |
//! | [`reading`] | fn | a value as this legend writes it |
//! | [`room`] | fn | how wide the names have to be for every lane's line to fit |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Lane`], [`Prepared`]; [`super::space`]; [`super::entries`] (an entry is a button there); [`crate::ui::views::plot::legend`] |
//! | Used by | [`super`], [`super::entries`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::entries::{chip_width, entry_button, more_label, Legend};
use super::lanes::Lane;
use super::plan::Plan;
use super::space::{legend_lines, LEGEND_MIN_STEP, NAME_GAP};
use crate::requests::Requests;
use crate::state::grouping::LaneKind;
use crate::state::views::Highlight;
use crate::theme;
use crate::ui::views::plot::legend::{self, legend_fonts, MARKER};
use crate::ui::views::plot::prepared::{legend_reading, Prepared, Reads};
use crate::ui::views::plot::role::Role;
use crate::ui::widgets::line;
use eframe::egui;

/// The least gap between the last value of a line and the unit.
const UNIT_GAP: f32 = 4.0;

/// Returns what the lane of `item` and the same channel of other sources shows.
pub(super) fn title(item: &Prepared<'_>) -> String {
    match item.role {
        // Whose it is, its value says.
        Role::Own | Role::Of(_) => item.channel.label().to_owned(),
        Role::Apart(..) => item.name.clone(),
    }
}

/// Returns the value of `item` as this legend writes it: with its unit when it
/// is `alone` in its lane, and with its sign when it is a difference.
pub(super) fn reading(item: &Prepared<'_>, alone: bool, reads: &Reads<'_>) -> String {
    let (text, measured) = legend_reading((item.channel, item.offset), reads);
    let mut text = item.role.signed(text);
    if let (true, true, Some(unit)) = (measured, alone, item.channel.unit()) {
        text.push(' ');
        text.push_str(unit);
    }
    text
}

/// The distance from one value of a lane to the next, where a value is `width`
/// wide; a marker stands for it in a legend without values.
fn pitch(width: f32) -> f32 {
    (if width > 0.0 { width } else { MARKER }) + NAME_GAP
}

/// Returns how wide the names of `plan` have to be, beside values `value` wide,
/// for every line of the legend of its lanes to fit.
pub(super) fn room(painter: &egui::Painter, plan: &Plan<'_>, value: f32) -> f32 {
    let plot = plan.plot;
    let (name_font, value_font) = legend_fonts();
    let wide = |text: &str, font: &egui::FontId| line::text_width(painter, text, font);
    // What the values take of a line, with the gap before them.
    let values = if value > 0.0 { value + NAME_GAP } else { 0.0 };
    let line = |lane: &Lane| {
        let title = lane.title.as_deref().filter(|_| plot.legend.names);
        let title = title.map_or(0.0, |title| wide(title, &name_font));
        match lane.kind {
            LaneKind::Unit(_) => {
                let first = plan.members(lane).next();
                let unit = first.and_then(|item| item.channel.unit());
                let unit = unit.filter(|_| lane.members.len() > 1 && value > 0.0);
                let all = lane.members.len() as f32 * pitch(value);
                let all = all + unit.map_or(-NAME_GAP, |unit| wide(unit, &value_font));
                title.max(all)
            }
            LaneKind::OnOff | LaneKind::State => {
                let chips = plan.members(lane).filter_map(|item| {
                    let highlight = plot.highlight.get(item.channel.id());
                    let chip = highlight.and_then(Highlight::chip)?;
                    Some(6.0 + chip_width(painter, &chip))
                });
                title + chips.fold(0.0, f32::max) + values
            }
        }
    };
    let widest = plan.lanes.iter().map(line).fold(0.0_f32, f32::max);
    // As wide as nothing would mean that there are no names.
    (widest - values).max(1.0)
}

/// Draws the legend of the number lane `lane` in its `band`: its title, and
/// under it a value for each of its channels, a button as every entry is. Values
/// the line has no room for are counted after the title. Returns the entries'
/// rectangles.
pub(super) fn draw(
    ui: &mut egui::Ui,
    legend: &Legend<'_>,
    (lane, band): (&Lane, egui::Rect),
    requests: &mut Requests,
) -> Vec<egui::Rect> {
    let palette = theme::active_palette(ui.ctx());
    let columns = legend.plan.columns;
    let (name_font, value_font) = legend_fonts();
    let across = egui::Rangef::new(columns.marker, columns.entry_end().max(columns.marker));
    let painter = ui.painter_at(egui::Rect::from_x_y_ranges(across, band.y_range()));
    let title = lane
        .title
        .as_deref()
        .filter(|_| legend.plan.plot.legend.names);
    let (first, step, _) = legend_lines(band.height(), 1 + usize::from(title.is_some()));
    let mut y = band.top() + first;
    let pitch = pitch(columns.value.span());
    // A column is a few hundred points wide.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let fits = ((across.span() + NAME_GAP) / pitch).floor().max(1.0) as usize;
    let shown = lane.members.len().min(fits);
    if let Some(title) = title {
        let mut room = across.span();
        if shown < lane.members.len() {
            let at = egui::pos2(across.max, y);
            let count = lane.members.len() - shown;
            room -= more_label(
                ui,
                &painter,
                (legend.view, at),
                egui::Align2::RIGHT_CENTER,
                count,
            );
            room -= NAME_GAP;
        }
        let color = palette.text_primary.gamma_multiply(0.85);
        let galley = line::elided(&painter, title, &name_font, color, room);
        let top = y - galley.size().y / 2.0;
        painter.galley(egui::pos2(across.min, top), galley, color);
        y += step;
    }
    if y + LEGEND_MIN_STEP / 2.0 > band.bottom() + 0.5 {
        return Vec::new();
    }
    let x_of = |place: usize| across.min + place as f32 * pitch;
    let alone = lane.members.len() == 1;
    let mut rects = Vec::new();
    let mut end = across.min;
    for (place, item) in legend.plan.members(lane).take(shown).enumerate() {
        let x = x_of(place);
        let alpha = if item.hidden { 0.35 } else { 1.0 };
        let color = item
            .role
            .value_color(item.display, palette)
            .gamma_multiply(alpha);
        let value = reading(item, alone, &legend.reads);
        if columns.values() {
            let left = egui::Align2::LEFT_CENTER;
            let drawn = painter.text(egui::pos2(x, y), left, &value, value_font.clone(), color);
            end = drawn.right();
        } else {
            legend::draw_marker(&painter, legend.plan.plot.legend.marker, (x, y), color);
        }
        let rect = egui::Rect::from_min_max(
            egui::pos2(x - NAME_GAP / 2.0, y - step / 2.0),
            egui::pos2(x + pitch - NAME_GAP / 2.0, y + step / 2.0),
        );
        rects.push(rect);
        entry_button(ui, legend, item, (rect, &value, true), requests);
    }
    let first = legend.plan.members(lane).next();
    let unit = first.and_then(|item| item.channel.unit());
    if let Some(unit) = unit.filter(|_| !alone && columns.values()) {
        // Under the units of the other lanes, or nearer where the line is short.
        let last = across.max - line::text_width(&painter, unit, &value_font);
        let x = x_of(shown).min(last);
        if x >= end + UNIT_GAP {
            painter.text(
                egui::pos2(x, y),
                egui::Align2::LEFT_CENTER,
                unit,
                value_font,
                palette.text_muted,
            );
        }
    }
    rects
}
