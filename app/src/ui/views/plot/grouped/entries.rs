//! # Legend of a Plot in Lanes
//!
//! The column at the left of the lanes: per channel its marker, its name with
//! its source and its chip, and its value, each clipped to a column of its own.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/grouped/entries.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Legend`] | struct | what the column is drawn from |
//! | [`draw_legend`] | fn | draws the caption and the entries |
//! | [`entry_button`] | fn | makes an entry a button, with the channel's menu |
//! | [`more_label`] | fn | says how many entries have no room |
//! | [`room`] | fn | how wide the names have to be |
//! | [`chip_width`] | fn | how wide a chip is |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::plan`], [`super::space`]; [`crate::ui::views::plot::legend`] (markers, names cut to fit); [`crate::ui::views::plot::settings`] (the channel's menu); [`crate::theme`] |
//! | Used by | [`super`], [`super::titles`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::lanes::Lane;
use super::plan::Plan;
use super::space::{legend_lines, LEGEND_INSET, LEGEND_STEP, NAME_MIN};
use super::titles;
use crate::requests::Requests;
use crate::state::grouping::LaneKind;
use crate::state::names::with_source;
use crate::state::views::Highlight;
use crate::state::{CursorId, Intent, ViewId};
use crate::theme;
use crate::ui::views::plot::legend::{self, legend_fonts, MARKER};
use crate::ui::views::plot::prepared::{legend_value, Prepared, Reads};
use crate::ui::views::plot::role::Role;
use crate::ui::views::plot::settings;
use crate::ui::widgets::line;
use eframe::egui;

/// Font size of a legend chip.
const CHIP_TEXT: f32 = 9.0;

/// Returns where the `+n more` of a lane may paint: the legend column, and
/// only the rows of the lane's own `band`.
fn lane_clip(column: egui::Rect, band: egui::Rect) -> egui::Rect {
    egui::Rect::from_x_y_ranges(column.x_range(), band.y_range())
}

/// What the legend column is drawn from.
pub(super) struct Legend<'a> {
    /// The plot's lanes, and where the column's parts go.
    pub(super) plan: &'a Plan<'a>,
    /// The plot's view.
    pub(super) view: ViewId,
    /// When its values are read.
    pub(super) reads: Reads<'a>,
}

impl Legend<'_> {
    /// The source of `item` to say after its name: none while the plot has only
    /// one, nor where the name says which of two flights it is.
    fn source_of<'i>(&self, item: &'i Prepared<'_>) -> Option<&'i str> {
        (self.plan.sources && item.role == Role::Own).then(|| item.channel.id().source())
    }
}

/// Draws an entry's name `called`, its source (with several) and its chip in the
/// name column, centred on `y`. The name is cut with `…` to leave room for the
/// source and the chip; a chip that does not fit is left out (its text is in
/// the entry's accessible name).
fn draw_name(
    painter: &egui::Painter,
    legend: &Legend<'_>,
    (item, called): (&Prepared<'_>, &str),
    y: f32,
) {
    let palette = theme::active_palette(painter.ctx());
    let (name_font, _) = legend_fonts();
    let range = legend.plan.columns.name;
    let alpha = if item.hidden { 0.35 } else { 1.0 };
    let chip = legend
        .plan
        .plot
        .highlight
        .get(item.channel.id())
        .and_then(Highlight::chip);
    let chip_room = chip
        .as_deref()
        .map_or(0.0, |chip| 6.0 + chip_width(painter, chip));
    let source = legend.source_of(item);
    let source_room = source.map_or(0.0, |source| {
        6.0 + line::text_width(painter, source, &name_font)
    });
    // The name gives way first, then the source, then the chip.
    let name_room = (range.span() - source_room - chip_room).max(range.span().min(NAME_MIN));
    let name = line::elided(
        painter,
        called,
        &name_font,
        palette.text_primary.gamma_multiply(0.85 * alpha),
        name_room,
    );
    let mut x = range.min;
    let name_width = name.size().x;
    painter.galley(
        egui::pos2(x, y - name.size().y / 2.0),
        name,
        palette.text_primary,
    );
    x += name_width;
    if let Some(source) = source {
        // Whole, or cut where enough of it stays to be read.
        let room = range.max - x - 6.0;
        if room >= source_room - 6.0 - 0.5 || room > NAME_MIN {
            let galley = line::elided(
                painter,
                source,
                &name_font,
                palette.text_muted.gamma_multiply(alpha),
                room,
            );
            let width = galley.size().x;
            painter.galley(
                egui::pos2(x + 6.0, y - galley.size().y / 2.0),
                galley,
                palette.text_muted,
            );
            x += 6.0 + width;
        }
    }
    if let Some(chip) = chip {
        if x + chip_room <= range.max + 0.5 {
            draw_chip(
                painter,
                (x + 6.0, y),
                &chip,
                item.color(palette).gamma_multiply(alpha),
            );
        }
    }
}

/// Draws one legend entry centred on `y`: its marker, then (each in its own
/// column, as the plot's legend options say) its name and its value; makes it
/// a button that hides or shows the channel, with the channel's menu. In a lane
/// by channel there is a `title` for a name, and the value has the color.
/// Returns its rectangle.
fn draw_entry(
    ui: &mut egui::Ui,
    legend: &Legend<'_>,
    (item, title): (&Prepared<'_>, Option<&str>),
    (y, step): (f32, f32),
    requests: &mut Requests,
) -> egui::Rect {
    let palette = theme::active_palette(ui.ctx());
    let columns = legend.plan.columns;
    let band = egui::Rangef::new(y - step / 2.0, y + step / 2.0);
    let (_, value_font) = legend_fonts();
    let alpha = if item.hidden { 0.35 } else { 1.0 };
    if title.is_none() || !columns.values() {
        let marker = ui.painter_at(egui::Rect::from_x_y_ranges(
            egui::Rangef::new(legend.plan.area.left(), columns.marker + MARKER + 1.0),
            band,
        ));
        legend::draw_marker(
            &marker,
            legend.plan.plot.legend.marker,
            (columns.marker, y),
            item.color(palette).gamma_multiply(alpha),
        );
    }
    if columns.names() && legend.plan.plot.legend.names {
        draw_name(
            &ui.painter_at(egui::Rect::from_x_y_ranges(columns.name, band)),
            legend,
            (item, title.unwrap_or(item.channel.label())),
            y,
        );
    }
    let value = legend_value((item.channel, item.offset), &legend.reads);
    let color = match title {
        Some(_) => item.role.value_color(item.display, palette),
        None => palette.text_primary,
    };
    if columns.values() {
        ui.painter_at(egui::Rect::from_x_y_ranges(columns.value, band))
            .text(
                egui::pos2(columns.value.max, y),
                egui::Align2::RIGHT_CENTER,
                &value,
                value_font,
                color.gamma_multiply(alpha),
            );
    }
    let row_rect = egui::Rect::from_min_max(
        egui::pos2(
            legend.plan.area.left() + 4.0,
            y - step.min(LEGEND_STEP) / 2.0,
        ),
        egui::pos2(columns.entry_end() + 4.0, y + step.min(LEGEND_STEP) / 2.0),
    );
    let tell = !columns.names();
    entry_button(ui, legend, item, (row_rect, &value, tell), requests);
    row_rect
}

/// Makes the entry of `item`, which reads `value`, a button in `rect`: a click
/// hides or shows the channel, a right-click opens its menu, and the pointer over
/// it can `tell` whose it is where the entry does not.
pub(super) fn entry_button(
    ui: &mut egui::Ui,
    legend: &Legend<'_>,
    item: &Prepared<'_>,
    (rect, value, tell): (egui::Rect, &str, bool),
    requests: &mut Requests,
) {
    let view = legend.view;
    let response = ui.interact(
        rect,
        ui.id().with(("legend", view, item.channel.id().as_str())),
        egui::Sense::click(),
    );
    // What is painted (or left out for room) is in the accessible name, so a
    // screen reader and the tests read it whatever the column shows.
    let chip = legend
        .plan
        .plot
        .highlight
        .get(item.channel.id())
        .and_then(Highlight::chip);
    // While the plot mixes recordings, the source follows the name.
    let name = match legend.source_of(item) {
        Some(source) => with_source(item.channel.label(), source),
        None => item.name.clone(),
    };
    let label = match chip {
        Some(chip) => format!("{name} {value} ({chip})"),
        None => format!("{name} {value}"),
    };
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, !item.hidden, &label)
    });
    let response = if tell {
        response.on_hover_text(name)
    } else {
        response
    };
    if response.clicked() {
        requests.intents.push(Intent::SetChannelHidden {
            view,
            channel: item.channel.id().clone(),
            hidden: !item.hidden,
        });
    }
    let visible = ui.clip_rect();
    settings::context_menu(
        &response,
        visible,
        |_| {},
        |ui| {
            settings::channel_sections(
                ui,
                view,
                legend.plan.plot,
                item.channel,
                item.display,
                requests,
            );
        },
    );
}

/// Returns the room the longest name of the channels of `plan` takes, with its
/// source (when the plot has several) and its chip.
pub(super) fn room(painter: &egui::Painter, plan: &Plan<'_>) -> f32 {
    let (font, _) = legend_fonts();
    let entries = plan.prepared.iter().map(|item| {
        let mut entry = line::text_width(painter, item.channel.label(), &font);
        if plan.sources {
            entry += 6.0 + line::text_width(painter, item.channel.id().source(), &font);
        }
        let highlight = plan.plot.highlight.get(item.channel.id());
        if let Some(chip) = highlight.and_then(Highlight::chip) {
            entry += 6.0 + chip_width(painter, &chip);
        }
        entry
    });
    entries.fold(0.0, f32::max)
}

/// Returns the width of a chip with `text`.
pub(super) fn chip_width(painter: &egui::Painter, text: &str) -> f32 {
    line::text_width(painter, text, &egui::FontId::monospace(CHIP_TEXT)) + 8.0
}

/// Draws a chip with `text` at `(x, y)`: an outline and the text in `color`
/// at 60 % and 100 %.
fn draw_chip(painter: &egui::Painter, (x, y): (f32, f32), text: &str, color: egui::Color32) {
    let rect = egui::Rect::from_min_size(
        egui::pos2(x, y - 7.0),
        egui::vec2(chip_width(painter, text), 14.0),
    );
    painter.rect_stroke(
        rect,
        theme::SMALL_RADIUS,
        egui::Stroke::new(1.0_f32, color.gamma_multiply(0.6)),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::monospace(CHIP_TEXT),
        color,
    );
}

/// Draws the legend column: the caption above the first lane (when values
/// show), and per channel its entry. Clicking an entry hides or shows its
/// channel; right-clicking it opens the channel's menu. Returns the entries'
/// rectangles.
pub(super) fn draw_legend(
    ui: &mut egui::Ui,
    legend: &Legend<'_>,
    requests: &mut Requests,
) -> Vec<egui::Rect> {
    if !legend.plan.columns.entries {
        // Names and values are both off: no entries, not even markers. The
        // Selection panel's Channels list still reaches every channel.
        return Vec::new();
    }
    let palette = theme::active_palette(ui.ctx());
    let column = egui::Rect::from_min_max(
        legend.plan.area.min,
        egui::pos2(legend.plan.columns.axis.min, legend.plan.area.bottom()),
    );
    let painter = ui.painter_at(column);
    if legend.plan.columns.values() {
        let caption = if legend.reads.hover.is_some() {
            "values at hover"
        } else if legend.reads.cursors.get(CursorId::A).is_some() {
            "values at A"
        } else {
            "values last"
        };
        painter.text(
            egui::pos2(
                legend.plan.area.left() + LEGEND_INSET,
                legend.plan.geometry.body.top() - 10.0,
            ),
            egui::Align2::LEFT_CENTER,
            caption,
            egui::FontId::proportional(overlay_caption_size()),
            palette.text_muted,
        );
    }
    let mut rects = Vec::new();
    for (lane, band) in legend.plan.placed() {
        match (&lane.kind, &lane.title) {
            (LaneKind::OnOff | LaneKind::State, title) => {
                let rows = lane.rows(band, legend.plan.geometry.pad);
                for (place, (index, top, height)) in rows.into_iter().enumerate() {
                    // A title is said once, beside the first row.
                    let title = title.as_deref();
                    let title = title.map(|title| if place == 0 { title } else { "" });
                    rects.push(draw_entry(
                        ui,
                        legend,
                        (&legend.plan.prepared[index], title),
                        // The entry of a row is centred on it.
                        (top + height / 2.0, height),
                        requests,
                    ));
                }
            }
            (LaneKind::Unit(_), Some(_)) => {
                rects.extend(titles::draw(ui, legend, (lane, band), requests));
            }
            (LaneKind::Unit(_), None) => {
                let painter = painter.with_clip_rect(lane_clip(column, band));
                rects.extend(draw_list(ui, legend, (lane, band), &painter, requests));
            }
        }
    }
    rects
}

/// Draws the entries of the number lane `lane`, one under the other in its
/// `band`. When not all of them fit, the last line says how many more there are,
/// with `painter`. Returns the entries' rectangles.
fn draw_list(
    ui: &mut egui::Ui,
    legend: &Legend<'_>,
    (lane, band): (&Lane, egui::Rect),
    painter: &egui::Painter,
    requests: &mut Requests,
) -> Vec<egui::Rect> {
    let (first, step, fits) = legend_lines(band.height(), lane.members.len());
    let shown = if lane.members.len() > fits {
        fits.saturating_sub(1).max(1)
    } else {
        lane.members.len()
    };
    let y_of = |line: usize| band.top() + first + line as f32 * step;
    let mut rects = Vec::new();
    for (line, item) in legend.plan.members(lane).take(shown).enumerate() {
        rects.push(draw_entry(
            ui,
            legend,
            (item, None),
            (y_of(line), step),
            requests,
        ));
    }
    // On a single line it has no place: the plot's own count has it then.
    if shown < lane.members.len() && fits > 1 {
        let at = egui::pos2(legend.plan.columns.marker, y_of(shown));
        let count = lane.members.len() - shown;
        more_label(
            ui,
            painter,
            (legend.view, at),
            egui::Align2::LEFT_CENTER,
            count,
        );
    }
    rects
}

/// Writes `+n more` at `at`, where `count` entries have no room. Returns how wide
/// it is.
pub(super) fn more_label(
    ui: &egui::Ui,
    painter: &egui::Painter,
    (view, at): (ViewId, egui::Pos2),
    align: egui::Align2,
    count: usize,
) -> f32 {
    let palette = theme::active_palette(ui.ctx());
    let more = format!("+{count} more");
    let (font, _) = legend_fonts();
    let drawn = painter.text(at, align, &more, font, palette.text_muted);
    // Painted text is not in the accessibility tree; this names it.
    ui.interact(
        drawn,
        ui.id().with(("more", view, at.y.to_bits())),
        egui::Sense::hover(),
    )
    .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &more));
    drawn.width()
}

/// The caption's font size: the legend's names.
fn overlay_caption_size() -> f32 {
    legend_fonts().0.size
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lanes_more_text_is_clipped_to_its_own_band() {
        let column = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(300.0, 400.0));
        let band = egui::Rect::from_min_max(egui::pos2(0.0, 100.0), egui::pos2(500.0, 160.0));
        let clip = lane_clip(column, band);
        assert_eq!(
            clip,
            egui::Rect::from_min_max(egui::pos2(0.0, 100.0), egui::pos2(300.0, 160.0))
        );
        // Text painted through it, centred below the band, leaves no shape.
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.painter_at(column).with_clip_rect(clip);
            painter.text(
                egui::pos2(10.0, 170.0),
                egui::Align2::LEFT_CENTER,
                "+3 more",
                egui::FontId::monospace(10.0),
                egui::Color32::WHITE,
            );
        });
        output.textures_delta.clear();
        assert!(
            output
                .shapes
                .iter()
                .all(|shape| shape.clip_rect.bottom() <= 160.0),
            "{:?}",
            output
                .shapes
                .iter()
                .map(|s| s.clip_rect)
                .collect::<Vec<_>>()
        );
    }
}
