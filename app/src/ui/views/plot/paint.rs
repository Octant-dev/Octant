//! # Plot Paint
//!
//! The strokes, sizes and shades every part of a plot draws with: a crisp line
//! one pixel wide down or across, a color made faint, the size of small text
//! and of a cursor's tag.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/paint.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`vline`], [`hline`] | fn | a line one pixel wide, on a whole pixel |
//! | [`tint`] | fn | a color at a part of its opacity |
//! | [`SMALL_TEXT`], [`TAG_SIZE`] | const | the size of the labels, and of a cursor's tag |
//! | [`TIME_GRID`], [`CURSOR_OPACITY`] | const | how faint the grid's vertical lines and the cursors are |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`eframe::egui`] |
//! | Used by | every part of the plot that paints: [`super::overlay`], [`super::grouped`], [`super::rows`], [`super::marks`], [`super::events`], [`super::gaps`], [`super::legend`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use eframe::egui;

/// Font size of axis labels, the legend and the boxes.
pub(super) const SMALL_TEXT: f32 = 10.5;
/// Opacity of the vertical grid lines.
pub(super) const TIME_GRID: f32 = 0.03;
/// Opacity of the measurement cursors' lines.
pub(super) const CURSOR_OPACITY: f32 = 0.45;
/// Size of a cursor tag.
pub(super) const TAG_SIZE: f32 = 15.0;

/// Returns `color` at `alpha` of its own opacity, for faint lines.
pub(super) fn tint(color: egui::Color32, alpha: f32) -> egui::Color32 {
    // `alpha` is between 0 and 1.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let alpha = (alpha * 255.0).round() as u8;
    egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

/// A vertical one point line at `x`, snapped to the pixel grid.
pub(super) fn vline(painter: &egui::Painter, x: f32, top: f32, bottom: f32, color: egui::Color32) {
    let x = x.round() + 0.5;
    painter.line_segment(
        [egui::pos2(x, top), egui::pos2(x, bottom)],
        egui::Stroke::new(1.0_f32, color),
    );
}

/// A horizontal one point line at `y`, snapped to the pixel grid.
pub(super) fn hline(painter: &egui::Painter, y: f32, left: f32, right: f32, color: egui::Color32) {
    let y = y.round() + 0.5;
    painter.line_segment(
        [egui::pos2(left, y), egui::pos2(right, y)],
        egui::Stroke::new(1.0_f32, color),
    );
}
