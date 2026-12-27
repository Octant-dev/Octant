//! # Plot Legend Parts
//!
//! What both ways of drawing a plot share in their legends and their hover
//! readout: the marker that shows a channel's color (a dash or a dot), the
//! fonts, and the box of values under the pointer (beside it, pinned to a
//! corner, or none).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/legend.rs` | UI views | Arturo de los Rios | 2026-11-18 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`MARKER`], [`draw_marker`] | const, fn | the marker's width, and drawing it in a channel's color |
//! | [`legend_fonts`] | fn | the fonts of a legend's names and values |
//! | [`NO_DATA`] | const | what is said where a channel has no value |
//! | [`hover_lines`] | fn | the hover box's lines: the time (and the value under the pointer), then each shown channel's value |
//! | [`draw_hover_box`] | fn | draws the box as the plot's [`HoverInfo`] says, inside the plot's area |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Marker`], [`HoverInfo`]; [`line::elided`](elided); [`super::prepared::Prepared`]; [`super::paint`]; [`super::text`]; [`crate::theme`] |
//! | Used by | [`super::overlay`], [`super::grouped`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::paint::{hline, SMALL_TEXT};
use super::prepared::Prepared;
use super::text;
use crate::state::views::{HoverInfo, Marker};
use crate::theme;
use crate::ui::widgets::line::elided;
use eframe::egui;
use octant_origin::{TimeWindow, Timestamp};
use std::fmt::Write as _;
use std::sync::Arc;

/// Width of a legend marker: a dash's length, a dot's diameter and room.
pub(super) const MARKER: f32 = 12.0;
/// Radius of a dot marker.
const DOT_RADIUS: f32 = 3.5;
/// Gap between the pointer and the hover box, and between the box and the
/// area's edge when pinned.
const BOX_GAP: f32 = 12.0;
/// Font size of a legend name.
const LEGEND_NAME_SIZE: f32 = 11.5;

/// The fonts the legend uses: the name, and the value.
pub(super) fn legend_fonts() -> (egui::FontId, egui::FontId) {
    (
        egui::FontId::proportional(LEGEND_NAME_SIZE),
        egui::FontId::monospace(SMALL_TEXT),
    )
}

/// Draws a marker in `color`, starting at `x` and centred on `y`.
pub(super) fn draw_marker(
    painter: &egui::Painter,
    marker: Marker,
    (x, y): (f32, f32),
    color: egui::Color32,
) {
    match marker {
        Marker::Dash => hline(painter, y, x, x + MARKER, color),
        Marker::Dot => {
            painter.circle_filled(egui::pos2(x + MARKER / 2.0, y), DOT_RADIUS, color);
        }
    }
}

/// What the hover says for a channel that has no value at the pointer's time.
pub(crate) const NO_DATA: &str = "no data";

/// Returns the hover box's lines: the time at `at` (and `value`, the value
/// under the pointer, when the plot has one axis), then each shown channel's
/// value at `at`, in its color.
pub(super) fn hover_lines(
    prepared: &[Prepared<'_>],
    (at, value): (Timestamp, Option<f64>),
    (origin, window): (Timestamp, &TimeWindow),
    palette: &theme::Palette,
) -> Vec<(String, egui::Color32)> {
    let visible = window.visible();
    let decimals = text::header_decimals(visible.end().duration_since(*visible.start()));
    let time = text::header_seconds(at.duration_since(origin), decimals);
    let head = match value {
        Some(value) => format!("t = {time}   y = {value:.4}"),
        None => format!("t = {time}"),
    };
    let mut lines = vec![(head, palette.text_secondary)];
    for item in prepared.iter().filter(|item| !item.hidden) {
        if !item.has_value_at(at) {
            // In a gap, before the first sample or after the last: the plot
            // draws no line there, so the hover says so.
            lines.push((format!("{}  {NO_DATA}", item.name), palette.text_muted));
        } else if let Some((_, value)) = item.value_at_or_before(at) {
            let mut reading = text::value_text(value);
            if let Some(unit) = item.channel.unit() {
                reading.push(' ');
                reading.push_str(unit);
            }
            if item.offset != 0 {
                // The run's own time beside the aligned one.
                let own = item.own_time(at).duration_since(origin);
                let _ = write!(reading, "  own {}", text::header_seconds(own, decimals));
            }
            lines.push((
                format!("{}  {reading}", item.name),
                item.role.value_color(item.display, palette),
            ));
        }
    }
    lines
}

/// Draws the hover box of `lines` in `area` as `mode` says: beside `pointer`
/// (flipped to stay inside), pinned to the area's top-right corner, or not at
/// all. It never leaves `area`. Names it for screen readers and tests.
pub(super) fn draw_hover_box(
    ui: &egui::Ui,
    mode: HoverInfo,
    lines: &[(String, egui::Color32)],
    pointer: egui::Pos2,
    area: egui::Rect,
) {
    if mode == HoverInfo::Off || lines.is_empty() {
        return;
    }
    let palette = theme::active_palette(ui.ctx());
    let clipped = ui.painter_at(area);
    let font = egui::FontId::monospace(SMALL_TEXT);
    let galleys: Vec<Arc<egui::Galley>> = lines
        .iter()
        .map(|(text, color)| elided(&clipped, text, &font, *color, area.width() - 12.0))
        .collect();
    let line_height = SMALL_TEXT + 4.0;
    let width = galleys
        .iter()
        .map(|galley| galley.size().x)
        .fold(0.0_f32, f32::max)
        + 12.0;
    let height = galleys.len() as f32 * line_height + 8.0;
    let size = egui::vec2(width, height);
    let corner = if mode == HoverInfo::Pinned {
        egui::pos2(area.right() - width - BOX_GAP, area.top() + BOX_GAP)
    } else {
        let mut corner = pointer + egui::Vec2::splat(BOX_GAP + 2.0);
        if corner.x + size.x > area.right() {
            corner.x = pointer.x - size.x - BOX_GAP - 2.0;
        }
        if corner.y + size.y > area.bottom() {
            corner.y = pointer.y - size.y - BOX_GAP - 2.0;
        }
        corner
    };
    // Kept inside the area, whatever its size.
    let corner = egui::pos2(
        corner
            .x
            .clamp(area.left(), (area.right() - width).max(area.left())),
        corner
            .y
            .clamp(area.top(), (area.bottom() - height).max(area.top())),
    );
    let rect = egui::Rect::from_min_size(corner, size);
    clipped.rect_filled(
        rect,
        theme::CONTROL_RADIUS,
        palette.panel_background.gamma_multiply(0.94),
    );
    clipped.rect_stroke(
        rect,
        theme::CONTROL_RADIUS,
        egui::Stroke::new(1.0_f32, palette.separator),
        egui::StrokeKind::Inside,
    );
    for (index, galley) in galleys.into_iter().enumerate() {
        let top = rect.top() + 4.0 + index as f32 * line_height;
        clipped.galley(
            egui::pos2(rect.left() + 6.0, top),
            galley,
            palette.text_primary,
        );
    }
    let name = format!(
        "Hover: {}",
        lines
            .iter()
            .map(|(text, _)| text.as_str())
            .collect::<Vec<_>>()
            .join("; ")
    );
    // Painted text is not in the accessibility tree; this names the box.
    ui.interact(rect, ui.id().with("hover_box"), egui::Sense::hover())
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &name));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ChannelDisplay;
    use crate::ui::views::plot::testing::{at, prepared, with_holes};

    #[test]
    fn a_dash_is_12_points_long_and_a_dot_has_a_3_5_point_radius() {
        let ctx = egui::Context::default();
        let color = egui::Color32::from_rgb(200, 40, 40);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            draw_marker(ui.painter(), Marker::Dash, (10.0, 20.0), color);
            draw_marker(ui.painter(), Marker::Dot, (40.0, 20.0), color);
        });
        output.textures_delta.clear();
        let shapes: Vec<&egui::Shape> =
            output.shapes.iter().map(|clipped| &clipped.shape).collect();
        let dash = shapes.iter().find_map(|shape| match shape {
            egui::Shape::LineSegment { points, stroke } => Some((*points, *stroke)),
            _ => None,
        });
        let (points, stroke) = dash.expect("a dash is a line");
        assert!(
            ((points[1].x - points[0].x) - MARKER).abs() < 1e-3,
            "{points:?}"
        );
        assert!((MARKER - 12.0).abs() < 1e-6);
        assert_eq!(stroke.color, color);
        let dot = shapes.iter().find_map(|shape| match shape {
            egui::Shape::Circle(circle) => Some(*circle),
            _ => None,
        });
        let dot = dot.expect("a dot is a circle");
        assert!((dot.radius - 3.5).abs() < 1e-6, "{}", dot.radius);
        assert_eq!(dot.fill, color);
        assert_eq!(
            dot.center,
            egui::pos2(46.0, 20.0),
            "centred in the marker's width"
        );
    }

    #[test]
    fn the_hover_reads_the_source_at_its_own_time_and_says_no_data_inside_its_shifted_gap() {
        let gapped = with_holes("a/g", &[(20, 60)]);
        let display = ChannelDisplay::new(0);
        let moved = prepared(&gapped, &display, 5, &(at(-50)..=at(150)));
        let window = TimeWindow::new(at(0)..=at(99));
        let lines = |hover: Timestamp| {
            let moved = std::slice::from_ref(&moved);
            hover_lines(moved, (hover, None), (at(0), &window), &theme::DARK)
        };
        // Shown at 10 s, the source is at its own 5 s: the value 5, and where.
        let read = lines(at(10));
        assert!(read[1].0.contains("5.000"), "{read:?}");
        assert!(read[1].0.contains("own 5.00 s"), "{read:?}");
        // The gap, 19 to 60 s of its own, sits at 24 to 65 s as shown.
        assert!(
            lines(at(40))[1].0.ends_with("no data"),
            "{:?}",
            lines(at(40))
        );
        assert!(!lines(at(30))[1].0.contains("own"), "no own time in a gap");
        // Where the source has no gap, at its own 62 s: shown at 67 s.
        assert!(lines(at(67))[1].0.contains("own 62.00 s"));
    }
}
