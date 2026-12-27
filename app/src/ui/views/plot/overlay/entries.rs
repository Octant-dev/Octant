//! # Overlay Legend
//!
//! The legend above an overlaid plot: what each entry says (a channel's name,
//! with its source after it where two channels have one name, and its value),
//! how much room the entries need, and drawing them in the columns
//! [`super::super::legend_grid`] lays out, each a button that hides or shows
//! its channel.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/overlay/entries.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`legend_entries`] | fn | what the legend says: the channels with their values, then the ones that are not loaded |
//! | [`lay_out_legend`], [`legend_cells`] | fn | the columns of the legend, and the room each entry needs |
//! | [`draw_legend`] | fn | draws the entries and turns their clicks into intents |
//! | [`Entry`] | struct | one entry |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Prepared`], [`MissingChannel`]; [`super::super::legend_grid`]; [`super::super::legend`]; [`super::super::settings`] (an entry's menu) |
//! | Used by | [`super::show`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::requests::Requests;
use crate::state::views::LegendOptions;
use crate::state::{ChannelDisplay, Cursors, Intent, ViewId};
use crate::theme;
use crate::ui::views::plot::legend::{self, legend_fonts};
use crate::ui::views::plot::legend_grid::{value_room, Cell, Grid, MORE, NAME_AT, VALUE_GAP};
use crate::ui::views::plot::prepared::{legend_value, MissingChannel, Prepared, Reads};
use crate::ui::views::plot::settings;
use crate::ui::widgets::line;
use crate::ui::widgets::steady;
use eframe::egui;
use octant_origin::{ChannelId, TimeWindow, Timestamp};

/// Height of one legend line.
pub(super) const LEGEND_LINE: f32 = 18.0;
/// The largest share of the panel's height the legend takes.
const LEGEND_SHARE: f32 = 0.25;
/// Inset of the legend from the area's left edge.
const LEGEND_INSET: f32 = 16.0;
/// Distance from the area's top to the legend's first line's middle.
const LEGEND_FIRST_LINE: f32 = 18.0;

/// One legend entry: what it says and how it is drawn.
pub(super) struct Entry {
    /// The channel's name.
    pub(super) name: String,
    /// Its value and unit at the legend's time; empty for a missing channel.
    pub(super) value: String,
    /// The channel and its display; `None` for a channel that is not loaded.
    pub(super) channel: Option<(ChannelId, ChannelDisplay)>,
    /// Whether this plot hides it.
    pub(super) hidden: bool,
}

impl Entry {
    /// The entry's accessible name: the name, then the value.
    fn label(&self) -> String {
        if self.value.is_empty() {
            self.name.clone()
        } else {
            format!("{} {}", self.name, self.value)
        }
    }
}

/// Returns the legend's entries: each loaded channel with its value at
/// `hover`, else at A, else at the last visible sample, then the missing ones.
pub(super) fn legend_entries(
    prepared: &[Prepared<'_>],
    missing: &[MissingChannel],
    (hover, cursors, window): (Option<Timestamp>, &Cursors, &TimeWindow),
) -> Vec<Entry> {
    let reads = Reads {
        hover,
        cursors,
        visible_end: *window.visible().end(),
    };
    let mut entries: Vec<Entry> = prepared
        .iter()
        .map(|item| Entry {
            name: item.name.clone(),
            value: legend_value((item.channel, item.offset), &reads),
            channel: Some((item.channel.id().clone(), *item.display)),
            hidden: item.hidden,
        })
        .collect();
    entries.extend(missing.iter().map(|missing| Entry {
        name: missing.name.clone(),
        value: String::new(),
        channel: None,
        hidden: false,
    }));
    entries
}

/// Lays the legend out for `area`: its columns, by `entries`, what it says
/// without a hover (so it does not jump about under the pointer), at most a quarter of
/// the panel high, so the plot keeps its room however many channels there
/// are.
pub(super) fn lay_out_legend(
    ui: &egui::Ui,
    (area, view): (egui::Rect, ViewId),
    options: LegendOptions,
    entries: &[Entry],
) -> Grid {
    if !options.names && !options.values {
        // Neither names nor values: no legend at all, not even markers.
        return Grid::default();
    }
    Grid::new(
        &legend_cells(ui, view, entries, options),
        legend_width(area),
        legend_max_lines(area.height()),
    )
}

/// Returns the width the legend has in `area`.
fn legend_width(area: egui::Rect) -> f32 {
    (area.width() - 2.0 * LEGEND_INSET).max(0.0)
}

/// Returns how many legend lines fit in a quarter of a panel `height` points
/// tall: at least one.
fn legend_max_lines(height: f32) -> usize {
    // A panel is a few hundred points high: the count is small.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let lines = (height * LEGEND_SHARE / LEGEND_LINE).floor().max(1.0) as usize;
    lines
}

/// Returns what each entry needs, as `options` show it: its name (a missing
/// channel's always shows) and the room its value keeps.
pub(super) fn legend_cells(
    ui: &egui::Ui,
    view: ViewId,
    entries: &[Entry],
    options: LegendOptions,
) -> Vec<Cell> {
    let (name_font, value_font) = legend_fonts();
    let painter = ui.painter();
    let character = line::text_width(painter, "0", &value_font);
    entries
        .iter()
        .map(|entry| Cell {
            name: if options.names || entry.channel.is_none() {
                line::text_width(painter, &entry.name, &name_font)
            } else {
                0.0
            },
            value: match &entry.channel {
                Some((id, _)) if options.values => {
                    let needed = value_room(&entry.value) as f32 * character;
                    steady::widest(ui.ctx(), ("legend", view, id), needed)
                }
                _ => 0.0,
            },
        })
        .collect()
}

/// Draws one legend entry in `row_rect` (clipped to it and to `area`): its
/// marker, then, as `options` say, its name (cut with `…` to leave room for
/// the value) and its value. Makes it a button that hides or shows the
/// channel, with the channel's color and line width on a right-click (whose
/// menu shows inside `clip`).
fn draw_legend_entry(
    ui: &mut egui::Ui,
    (area, row_rect, clip): (egui::Rect, egui::Rect, egui::Rect),
    (view, index, entry): (ViewId, usize, &Entry),
    options: LegendOptions,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    let (name_font, value_font) = legend_fonts();
    let alpha = if entry.hidden { 0.35 } else { 1.0 };
    let painter = ui.painter_at(row_rect.intersect(area));
    let y = row_rect.center().y;
    let mut text_x = row_rect.left();
    if let Some((_, display)) = &entry.channel {
        legend::draw_marker(
            &painter,
            options.marker,
            (row_rect.left(), y),
            palette.channel(display).gamma_multiply(alpha),
        );
        text_x += NAME_AT;
    }
    let value_width = if options.values && !entry.value.is_empty() {
        line::text_width(&painter, &entry.value, &value_font)
    } else {
        0.0
    };
    if options.names || entry.channel.is_none() {
        let name_color = if entry.channel.is_some() {
            palette.text_primary.gamma_multiply(0.85 * alpha)
        } else {
            palette.text_muted
        };
        let value_room = if value_width > 0.0 {
            value_width + VALUE_GAP
        } else {
            0.0
        };
        let room = row_rect.right() - text_x - value_room;
        let name = line::elided(&painter, &entry.name, &name_font, name_color, room);
        painter.galley(
            egui::pos2(text_x, y - name.size().y / 2.0),
            name,
            name_color,
        );
    }
    if value_width > 0.0 {
        painter.text(
            egui::pos2(row_rect.right(), y),
            egui::Align2::RIGHT_CENTER,
            &entry.value,
            value_font,
            palette.text_primary.gamma_multiply(alpha),
        );
    }
    let sense = if entry.channel.is_some() {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let response = ui.interact(row_rect, ui.id().with(("legend", view, index)), sense);
    let label = entry.label();
    response.widget_info(|| match entry.channel {
        Some(_) => {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, !entry.hidden, &label)
        }
        None => egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &label),
    });
    let response = if options.names {
        response
    } else {
        // With the names off, the pointer still says whose entry it is.
        response.on_hover_text(&entry.name)
    };
    if let Some((id, display)) = &entry.channel {
        if response.clicked() {
            requests.intents.push(Intent::SetChannelHidden {
                view,
                channel: id.clone(),
                hidden: !entry.hidden,
            });
        }
        let (id, display) = (id.clone(), *display);
        settings::context_menu(
            &response,
            clip,
            |_| {},
            |ui| {
                settings::style_sections(ui, &id, &display, requests);
            },
        );
    }
}

/// Draws the legend above the plot area: per entry its marker in the trace
/// color, then, as `options` say, the name and, at the right end of its
/// column, the value in monospace; a name is cut with `…` when even a whole
/// line is too short; a last `+n more` when entries did not fit. Clicking an
/// entry hides or shows its channel; its right-click menu is the channel's
/// color and line width. Returns the entries' rectangles.
pub(super) fn draw_legend(
    ui: &mut egui::Ui,
    (area, view): (egui::Rect, ViewId),
    entries: &[Entry],
    grid: &Grid,
    options: LegendOptions,
    requests: &mut Requests,
) -> Vec<egui::Rect> {
    let palette = theme::active_palette(ui.ctx());
    let clip = ui.clip_rect();
    let place = |(line, left, width): (usize, f32, f32)| {
        let middle = LEGEND_FIRST_LINE + line as f32 * LEGEND_LINE;
        egui::Rect::from_min_size(
            area.min + egui::vec2(LEGEND_INSET + left, middle - LEGEND_LINE / 2.0),
            egui::vec2(width, LEGEND_LINE),
        )
    };
    let mut rects = Vec::with_capacity(grid.shown);
    for (index, entry) in entries.iter().enumerate().take(grid.shown) {
        let rect = place(grid.cell(index));
        draw_legend_entry(
            ui,
            (area, rect, clip),
            (view, index, entry),
            options,
            requests,
        );
        rects.push(rect);
    }
    if grid.hidden > 0 {
        let more = format!("+{} more", grid.hidden);
        let (line, left) = grid.more(legend_width(area));
        let rect = place((line, left, MORE));
        ui.painter_at(area).text(
            rect.left_center(),
            egui::Align2::LEFT_CENTER,
            &more,
            legend_fonts().0,
            palette.text_muted,
        );
        // Painted text is not in the accessibility tree; this names it.
        ui.interact(
            rect,
            ui.id().with(("legend_more", view)),
            egui::Sense::hover(),
        )
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &more));
    }
    rects
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_legend_takes_a_quarter_of_the_height_at_most() {
        // A quarter of 200 pt holds two 18 pt lines; a tiny panel still one.
        assert_eq!(legend_max_lines(200.0), 2);
        assert_eq!(legend_max_lines(10.0), 1);
    }
}
