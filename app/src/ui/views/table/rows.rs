//! # Table Rows
//!
//! Draws the rows of a table: the marked and the selected ones tinted, the
//! values at the right of their cells in the color of their limit level, and
//! the time column over the rest.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/table/rows.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`draw`] | fn | draws the rows that fit |
//! | [`cell_text`] | fn | the text of a cell |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::grid`], [`super::geometry`]; [`crate::ui::views::plot::text`] (how values and times read); [`Palette::at_level`](crate::theme::Palette::at_level); [`crate::theme`] |
//! | Used by | [`super`], [`super::select`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::columns::PAD;
use super::geometry::{widest, Geometry, ROW_HEIGHT};
use super::grid::{Column, Grid, TIME_HEADER};
#[cfg(test)]
use super::seen;
use crate::state::{AppState, ViewId};
use crate::theme;
use crate::ui::views::plot::text::{time_text, value_text};
use crate::ui::widgets::line::elided;
use eframe::egui;
use octant_origin::table::{Row, RowKey};
use octant_origin::Channel;
use std::sync::Arc;

/// How strongly the marked row is tinted.
const MARKED: f32 = 0.25;
/// Width of the line at the start of the marked row.
const MARK_WIDTH: f32 = 2.0;

/// The rows of a table that are not like the others.
#[derive(Clone, Copy)]
pub(super) struct Picked {
    /// The row at the marked time.
    pub(super) marked: Option<RowKey>,
    /// The first and the last row selected.
    pub(super) selection: Option<(RowKey, RowKey)>,
}

/// The letters of the times and the values.
fn cell_font() -> egui::FontId {
    egui::FontId::monospace(theme::TEXT_BODY)
}

/// Returns the text of a cell: sample `at` of `channel`.
pub(super) fn cell_text(channel: &Channel, at: usize) -> String {
    channel.value(at).map(value_text).unwrap_or_default()
}

/// Returns the color of the sample `at` of the `channel` of `column`: that of
/// its limit level, for a number.
fn cell_color(
    state: &AppState,
    column: &Column<'_>,
    (channel, at): (&Channel, usize),
    palette: &theme::Palette,
) -> egui::Color32 {
    let number = channel
        .value(at)
        .and_then(|value| value.as_f64())
        .filter(|_| channel.is_numeric());
    number.map_or(palette.text_primary, |number| {
        let level = state.limits_of(column.id).level(number);
        palette.at_level(level, palette.text_primary)
    })
}

/// Lays the value `text` out in `room` points, cut where it is too long. Returns
/// it with how wide it is in full.
fn lay_out(
    painter: &egui::Painter,
    text: &str,
    color: egui::Color32,
    room: f32,
) -> (f32, Arc<egui::Galley>) {
    let font = cell_font();
    let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), color);
    let width = galley.size().x;
    if width > room + 0.5 {
        (width, elided(painter, text, &font, color, room))
    } else {
        (width, galley)
    }
}

/// Remembers that texts of these `widths` were drawn in the columns of the
/// table `view` with these keys. A longer one than ever has its room from the
/// next frame on, which is asked for.
fn remember<'a>(ui: &egui::Ui, view: ViewId, widths: impl Iterator<Item = (&'a str, f32)>) {
    for (key, width) in widths {
        if width > widest(ui, view, key, 0.0) {
            widest(ui, view, key, width.ceil() + 1.0);
            ui.ctx().request_repaint();
        }
    }
}

/// Tints the `band` of a row by whether it is `marked` or `selected`, and draws
/// the line under it.
fn paint_band(
    painter: &egui::Painter,
    band: egui::Rect,
    (marked, selected): (bool, bool),
    palette: &theme::Palette,
) {
    if selected {
        painter.rect_filled(band, 0.0, palette.selection_background);
    }
    if marked {
        painter.rect_filled(band, 0.0, palette.accent.gamma_multiply(MARKED));
        let mark = egui::Rect::from_min_size(band.min, egui::vec2(MARK_WIDTH, ROW_HEIGHT));
        painter.rect_filled(mark, 0.0, palette.accent);
    }
    painter.hline(
        band.x_range(),
        band.bottom(),
        egui::Stroke::new(1.0_f32, palette.separator.gamma_multiply(0.5)),
    );
}

/// Paints the time `text` of a row in the first column of its `band`, which stays
/// where it is, over the others. Returns how wide it is.
fn paint_time(
    painter: &egui::Painter,
    (band, width): (egui::Rect, f32),
    text: &str,
    marked: bool,
    palette: &theme::Palette,
) -> f32 {
    let cell = egui::Rect::from_min_size(band.min, egui::vec2(width, ROW_HEIGHT));
    painter.rect_filled(cell, 0.0, palette.plot_background);
    if marked {
        painter.rect_filled(cell, 0.0, palette.accent.gamma_multiply(MARKED));
    }
    let drawn = painter.text(
        egui::pos2(cell.left() + PAD, band.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        cell_font(),
        palette.text_secondary,
    );
    drawn.width()
}

/// Draws the rows `rows` of the table `view`, whose columns are scrolled by
/// `scroll_x`. Remembers the widest text of each column.
pub(super) fn draw(
    ui: &egui::Ui,
    (geo, grid): (&Geometry, &Grid<'_>),
    (rows, picked): (&[Row], Picked),
    scroll_x: f32,
    (state, view): (&AppState, ViewId),
) {
    let palette = theme::active_palette(ui.ctx());
    let body = geo.body;
    let painter = ui.painter_at(body);
    let from = egui::pos2(body.left() + geo.time, body.top());
    let columns_painter = ui.painter_at(egui::Rect::from_min_max(from, body.max));
    let visible = geo.in_sight(scroll_x);
    let mut widths = vec![0.0_f32; visible.len()];
    let mut time_width = 0.0_f32;
    for (line, row) in rows.iter().enumerate() {
        let top = body.top() + ROW_HEIGHT * line as f32;
        let band = egui::Rect::from_min_size(
            egui::pos2(body.left(), top),
            egui::vec2(body.width(), ROW_HEIGHT),
        );
        let marked = picked.marked == Some(row.key);
        let selection = picked.selection;
        let selected = selection.is_some_and(|(from, to)| from <= row.key && row.key <= to);
        let time = time_text(row.key.time, grid.origin);
        #[cfg(test)]
        seen::row(row.key, &time, grid.columns.len(), (marked, selected));
        paint_band(&painter, band, (marked, selected), palette);
        for ((index, across), widest) in visible.iter().zip(&mut widths) {
            let column = &grid.columns[*index];
            let Some((channel, sample)) = column.sample(row) else {
                continue;
            };
            let text = cell_text(channel, sample);
            let color = cell_color(state, column, (channel, sample), palette);
            let cell = egui::Rect::from_x_y_ranges(*across, band.y_range());
            let (width, galley) = lay_out(&columns_painter, &text, color, cell.width() - 2.0 * PAD);
            *widest = widest.max(width);
            let at = egui::pos2(
                cell.right() - PAD - galley.size().x,
                cell.center().y - galley.size().y / 2.0,
            );
            #[cfg(test)]
            seen::value(*index, (&text, color), (at.x, galley.elided));
            columns_painter.galley(at, galley, color);
        }
        time_width = time_width.max(paint_time(
            &painter,
            (band, geo.time),
            &time,
            marked,
            palette,
        ));
    }
    let columns = visible.iter().zip(widths);
    let columns = columns.map(|((index, _), width)| (grid.columns[*index].id.as_str(), width));
    remember(ui, view, columns.chain([(TIME_HEADER, time_width)]));
}
