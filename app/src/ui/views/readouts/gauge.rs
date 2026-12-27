//! # Gauges and bars
//!
//! What a readout card draws when it is a gauge or a bar: a track over the
//! channel's range, filled to the value, with a tick at each limit. The
//! shapes are worked out from numbers alone ([`Gauge`]), so a test can check
//! them without a frame.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/readouts/gauge.rs` | UI views | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Gauge`] | struct | a range, a value in it and the limit ticks, as fractions of the range |
//! | [`Gauge::new`] | fn | builds it from the range rule's range, the value and the channel's limits |
//! | [`Gauge::fraction`] | fn | where a value lies in the range, clamped to 0..=1 |
//! | [`arc_point`], [`arc_points`] | fn | a point, and points along the gauge's arc, by fraction of its sweep |
//! | [`arc_metrics`] | fn | the stroke and the radius of an arc drawn in a square, so a card can fit its number inside |
//! | [`draw_arc`], [`draw_bar`] | fn | paint a gauge in a square, or a bar in the rectangle of its track |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`LimitSet`], [`LimitLevel`], [`Palette`] |
//! | Used by | [`super`] (the card) |
//!
//! ## Shape
//!
//! The arc sweeps 270 degrees, from the lower left over the top to the lower
//! right, and the number sits in its opening. The bar is a thin horizontal
//! track under the number. Both fill from the low end of the range to the
//! value, clamped to the range, in the color of the value's level; a tick at
//! each limit inside the range is in the color of its level.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::limits::LimitSet;
use crate::theme::Palette;
use eframe::egui;
use octant_origin::LimitLevel;

/// Where the arc starts, in radians clockwise from the right: the lower left.
const ARC_START: f32 = 0.75 * std::f32::consts::PI;
/// How far the arc sweeps: 270 degrees.
const ARC_SWEEP: f32 = 1.5 * std::f32::consts::PI;
/// Segments of a full arc; a shorter stretch has a share of them, at least 2.
const ARC_SEGMENTS: usize = 72;

/// A range, a value in it and the limits' ticks.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Gauge {
    /// The range's low end.
    pub(crate) low: f64,
    /// The range's high end.
    pub(crate) high: f64,
    /// The value, `None` when there is none to show.
    pub(crate) value: Option<f64>,
    /// Each limit inside the range: where it lies (0 to 1) and its level.
    pub(crate) ticks: Vec<(f64, LimitLevel)>,
}

impl Gauge {
    /// Builds a gauge over `range` for `value`, with a tick for each bound of
    /// `limits` that lies inside the range.
    pub(crate) fn new(range: (f64, f64), value: Option<f64>, limits: &LimitSet) -> Self {
        let mut gauge = Self {
            low: range.0,
            high: range.1,
            value,
            ticks: Vec::new(),
        };
        gauge.ticks = limits
            .bounds()
            .into_iter()
            .filter(|(bound, _)| (range.0..=range.1).contains(bound))
            .map(|(bound, level)| (gauge.fraction(bound), level))
            .collect();
        gauge
    }

    /// Returns where `value` lies in the range: 0 at the low end, 1 at the
    /// high end, clamped to both.
    pub(crate) fn fraction(&self, value: f64) -> f64 {
        ((value - self.low) / (self.high - self.low)).clamp(0.0, 1.0)
    }

    /// Returns how much of the track the value fills, `None` for no value.
    pub(crate) fn filled(&self) -> Option<f64> {
        self.value
            .filter(|value| !value.is_nan())
            .map(|value| self.fraction(value))
    }
}

/// Returns the point at the fraction `at` (0 to 1) of the gauge's sweep, on a
/// circle of `radius` round `center`.
pub(crate) fn arc_point(center: egui::Pos2, radius: f32, at: f64) -> egui::Pos2 {
    #[allow(clippy::cast_possible_truncation)]
    let angle = ARC_START + ARC_SWEEP * at.clamp(0.0, 1.0) as f32;
    center + radius * egui::vec2(angle.cos(), angle.sin())
}

/// Returns the points of the gauge's arc from the fraction `from` to the
/// fraction `to` of its sweep, on a circle of `radius` round `center`.
pub(crate) fn arc_points(
    center: egui::Pos2,
    radius: f32,
    (from, to): (f64, f64),
) -> Vec<egui::Pos2> {
    let from = from.clamp(0.0, 1.0);
    let to = to.clamp(from, 1.0);
    let span = to - from;
    // The share of the full arc's segments, never fewer than two points.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let steps = ((span * ARC_SEGMENTS as f64).ceil() as usize).max(2);
    (0..=steps)
        .map(|step| {
            let share = from + span * (step as f64 / steps as f64);
            arc_point(center, radius, share)
        })
        .collect()
}

/// Returns the stroke width and the radius (to the middle of the stroke) of
/// the arc drawn in a square `side` points wide. Both grow with the square, so
/// a card's arc looks the same at every size.
pub(crate) fn arc_metrics(side: f32) -> (f32, f32) {
    let thickness = (side * 0.07).max(2.0);
    let radius = (side / 2.0 - thickness * 1.6).max(1.0);
    (thickness, radius)
}

/// Paints `gauge` as an arc in the largest circle that fits `rect`, filled in
/// `fill`.
pub(crate) fn draw_arc(
    painter: &egui::Painter,
    rect: egui::Rect,
    gauge: &Gauge,
    fill: egui::Color32,
    palette: &Palette,
) {
    let (thickness, radius) = arc_metrics(rect.width().min(rect.height()));
    let center = rect.center();
    painter.add(egui::Shape::line(
        arc_points(center, radius, (0.0, 1.0)),
        egui::Stroke::new(thickness, palette.separator),
    ));
    if let Some(filled) = gauge.filled().filter(|filled| *filled > 0.0) {
        painter.add(egui::Shape::line(
            arc_points(center, radius, (0.0, filled)),
            egui::Stroke::new(thickness, fill),
        ));
    }
    for (at, level) in &gauge.ticks {
        painter.line_segment(
            [
                arc_point(center, radius - thickness * 0.5, *at),
                arc_point(center, radius + thickness * 1.4, *at),
            ],
            egui::Stroke::new(1.5, palette.at_level(*level, palette.text_muted)),
        );
    }
}

/// Paints `gauge` as a bar whose track is `rect`, filled in `fill`; the ticks
/// reach above the track by 0.6 of its height.
pub(crate) fn draw_bar(
    painter: &egui::Painter,
    rect: egui::Rect,
    gauge: &Gauge,
    fill: egui::Color32,
    palette: &Palette,
) {
    let thickness = rect.height();
    let track = rect;
    painter.rect_filled(track, crate::theme::SMALL_RADIUS, palette.separator);
    if let Some(filled) = gauge.filled().filter(|filled| *filled > 0.0) {
        #[allow(clippy::cast_possible_truncation)]
        let width = track.width() * filled as f32;
        painter.rect_filled(
            egui::Rect::from_min_size(track.min, egui::vec2(width, thickness)),
            crate::theme::SMALL_RADIUS,
            fill,
        );
    }
    for (at, level) in &gauge.ticks {
        #[allow(clippy::cast_possible_truncation)]
        let x = track.left() + track.width() * *at as f32;
        painter.line_segment(
            [
                egui::pos2(x, track.top() - thickness * 0.6),
                egui::pos2(x, track.bottom()),
            ],
            egui::Stroke::new(1.5, palette.at_level(*level, palette.text_muted)),
        );
    }
}

#[cfg(test)]
mod tests;
