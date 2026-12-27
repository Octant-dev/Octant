//! # Table Geometry
//!
//! Where the parts of a table are: its header, its rows, its scrollbar, and its
//! columns from left to right.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/table/geometry.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Geometry`] | struct | the parts and what fits; [`Geometry::of`] lays them out, [`Geometry::in_sight`] says which columns show |
//! | [`widest`] | fn | the widest text a column has shown, which decides how wide it is |
//! | [`ROW_HEIGHT`] | const | the height of a row |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::columns`] (the widths); [`super::header`] (what the names need); [`steady`] |
//! | Used by | [`super`] and its parts |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::columns::{self, Need, PAD};
use super::grid::{Grid, TIME_HEADER};
use super::header;
use crate::state::ViewId;
use crate::ui::widgets::steady;
use eframe::egui;

/// Height of a row, in points.
pub(super) const ROW_HEIGHT: f32 = 20.0;
/// The narrowest the time column is.
const TIME_WIDTH: f32 = 112.0;
/// Width of the scrollbar's track.
const SCROLLBAR_WIDTH: f32 = 12.0;

/// Remembers that a text of `width` was shown in the column `key` of the table
/// `view` and returns the widest so far; 0 asks without telling.
pub(super) fn widest(ui: &egui::Ui, view: ViewId, key: &str, width: f32) -> f32 {
    steady::widest(ui.ctx(), ("table_cell", view, key), width)
}

/// Returns what each column of `grid` needs for its name in `lines` lines, its
/// unit and the values the table `view` has shown in it.
fn needs(ui: &egui::Ui, view: ViewId, grid: &Grid<'_>, lines: usize) -> Vec<Need> {
    let values = grid.columns.iter();
    let values = values.map(|column| widest(ui, view, column.id.as_str(), 0.0));
    let names = header::widths(ui, grid, lines);
    let both = names.into_iter().zip(values);
    both.map(|(name, value)| Need::new(name, value)).collect()
}

/// Returns how many lines the names of `grid` take in the `room` its columns
/// have, and what each column then needs: a second line only where it helps.
fn fold(ui: &egui::Ui, view: ViewId, grid: &Grid<'_>, room: f32) -> (usize, Vec<Need>) {
    let one = needs(ui, view, grid, 1);
    if columns::fit(&one, room) {
        return (1, one);
    }
    let two = needs(ui, view, grid, 2);
    if two == one {
        (1, one)
    } else {
        (2, two)
    }
}

/// Where the parts of the table are, and what fits.
pub(super) struct Geometry {
    /// The header's band.
    pub(super) head: egui::Rect,
    /// Where the rows are.
    pub(super) body: egui::Rect,
    /// The scrollbar's track.
    pub(super) track: egui::Rect,
    /// How many rows fit.
    pub(super) fit: usize,
    /// How many lines the names in the header take.
    pub(super) lines: usize,
    /// The width of the time column.
    pub(super) time: f32,
    /// From the right of the time column to the left of each channel column,
    /// and to the right of the last.
    pub(super) edges: Vec<f32>,
    /// How far the columns can be scrolled sideways.
    pub(super) max_x: f32,
}

impl Geometry {
    /// Lays out the table `view` in `area`, whose columns are those of `grid`:
    /// as wide as their names and the values they have shown ask.
    pub(super) fn of(ui: &egui::Ui, area: egui::Rect, view: ViewId, grid: &Grid<'_>) -> Self {
        let time = (widest(ui, view, TIME_HEADER, 0.0) + 2.0 * PAD).max(TIME_WIDTH);
        let (lines, needs) = fold(ui, view, grid, area.width() - SCROLLBAR_WIDTH - time);
        let head =
            egui::Rect::from_min_size(area.min, egui::vec2(area.width(), header::height(lines)));
        let body = egui::Rect::from_min_max(
            egui::pos2(area.left(), head.bottom()),
            egui::pos2(area.right() - SCROLLBAR_WIDTH, area.bottom()),
        );
        let track = egui::Rect::from_min_max(egui::pos2(body.right(), head.bottom()), area.max);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let fit = ((body.height() / ROW_HEIGHT).floor() as usize).max(1);
        let room = body.width() - time;
        let mut edges = vec![0.0];
        let mut edge = 0.0;
        for width in columns::widths(&needs, room) {
            edge += width;
            edges.push(edge);
        }
        // Rounding is no reason to scroll.
        let max_x = if edge - room > 0.5 { edge - room } else { 0.0 };
        Self {
            head,
            body,
            track,
            fit,
            lines,
            time,
            edges,
            max_x,
        }
    }

    /// Returns where channel column `index` is from left to right, given how far
    /// the columns are scrolled.
    fn across(&self, index: usize, scroll_x: f32) -> egui::Rangef {
        let origin = self.head.left() + self.time - scroll_x;
        egui::Rangef::new(origin + self.edges[index], origin + self.edges[index + 1])
    }

    /// Returns which channel columns are in sight, and where.
    pub(super) fn in_sight(&self, scroll_x: f32) -> Vec<(usize, egui::Rangef)> {
        let from = self.head.left() + self.time;
        (0..self.edges.len() - 1)
            .map(|index| (index, self.across(index, scroll_x)))
            .filter(|(_, across)| across.min < self.body.right() && across.max > from)
            .collect()
    }
}
