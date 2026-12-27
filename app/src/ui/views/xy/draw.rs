//! # XY View: Drawing
//!
//! Draws an XY view: its axes, the limit lines of its channels, and the pairs
//! of each Y as points, as a line or as the picture of a density.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/xy/draw.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`axes`] | fn | the frame, the grid lines, the ticks and their labels |
//! | [`limits`] | fn | dashed lines at the limits of X (across) and of each Y (along) |
//! | [`pairs`] | fn | the pairs of one Y |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Frame`]; [`crate::ui::widgets::axis`] (ticks and labels); [`crate::ui::views::plot::limits::dash`] |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::frame::Frame;
use super::pairs::{Loaded, Point};
#[cfg(test)]
use super::seen;
use crate::state::views::XyStyle;
use crate::state::AppState;
use crate::theme::{self, Palette};
use crate::ui::views::plot::limits::dash;
use crate::ui::widgets::axis::{label_under, Ticks};
use eframe::egui;
use octant_origin::LimitLevel;

/// Points between two ticks, about.
const TICK_SPACING: f32 = 80.0;
/// Room between a value and the area left of which it is.
const VALUE_GAP: f32 = 6.0;

/// Draws the frame, the grid lines, the ticks and their labels. Returns how
/// much room the labels of Y need left of the area.
pub(super) fn axes(painter: &egui::Painter, frame: &Frame, palette: &Palette) -> f32 {
    let rect = frame.rect;
    let font = egui::FontId::proportional(theme::TEXT_LABEL);
    let faint = egui::Stroke::new(1.0, palette.separator.gamma_multiply(0.5));
    let across = Ticks::spaced(frame.fit.x, rect.width(), TICK_SPACING);
    for (value, label) in across.labelled() {
        let at = frame.point_of(value, frame.fit.y.0);
        painter.vline(at.x, rect.y_range(), faint);
        let at = egui::pos2(at.x, rect.bottom() + 4.0);
        label_under(painter, at, label, font.clone(), palette.text_muted);
    }
    let mut needed: f32 = 0.0;
    let up = Ticks::spaced(frame.fit.y, rect.height(), TICK_SPACING * 0.6);
    for (value, label) in up.labelled() {
        let at = frame.point_of(frame.fit.x.0, value);
        painter.hline(rect.x_range(), at.y, faint);
        let place = painter.text(
            egui::pos2(rect.left() - VALUE_GAP, at.y),
            egui::Align2::RIGHT_CENTER,
            label,
            font.clone(),
            palette.text_muted,
        );
        needed = needed.max(place.width() + 2.0 * VALUE_GAP);
    }
    painter.rect_stroke(
        rect,
        0.0,
        egui::Stroke::new(1.0, palette.separator),
        egui::StrokeKind::Inside,
    );
    needed
}

/// Draws the dashed lines at the limits of the channels `loaded`, X first,
/// each once.
pub(super) fn limits(
    painter: &egui::Painter,
    frame: &Frame,
    loaded: &[Loaded<'_>],
    state: &AppState,
    palette: &Palette,
) {
    let mut seen: Vec<(bool, f64, LimitLevel)> = Vec::new();
    for (index, loaded) in loaded.iter().enumerate() {
        for (value, level) in state.limits_of(loaded.id).bounds() {
            let line = (index == 0, value, level);
            if !seen.contains(&line) {
                seen.push(line);
            }
        }
    }
    let painter = painter.with_clip_rect(frame.rect.expand(1.0));
    for (is_x, value, level) in seen {
        let (low, high) = if is_x { frame.fit.x } else { frame.fit.y };
        if value < low.min(high) || value > low.max(high) {
            continue;
        }
        #[cfg(test)]
        seen::line(is_x, value, level);
        let ends = if is_x {
            let at = frame.point_of(value, frame.fit.y.0).x;
            [
                egui::pos2(at, frame.rect.top()),
                egui::pos2(at, frame.rect.bottom()),
            ]
        } else {
            let at = frame.point_of(frame.fit.x.0, value).y;
            [
                egui::pos2(frame.rect.left(), at),
                egui::pos2(frame.rect.right(), at),
            ]
        };
        dash(&painter, ends, level, palette);
    }
}

/// Draws the pairs `points` of a Y in `color`, in the `style` of the view.
pub(super) fn pairs(
    painter: &egui::Painter,
    frame: &Frame,
    points: &[Point],
    style: XyStyle,
    color: egui::Color32,
) {
    let screen = points
        .iter()
        .filter(|point| point.x.is_finite() && point.y.is_finite())
        .map(|point| frame.point_of(point.x, point.y));
    match style {
        XyStyle::Points => {
            painter.extend(screen.map(|at| egui::Shape::circle_filled(at, 1.8, color)));
        }
        XyStyle::Lines => {
            let line = egui::Stroke::new(1.5, color);
            painter.add(egui::Shape::line(screen.collect(), line));
        }
    }
}
