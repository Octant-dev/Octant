//! # Plot Axes
//!
//! The grid and the labels of a plot, the same in both ways of drawing: time
//! down the whole area with its labels under it, and values across an area with
//! their labels to its left. What is painted is not in the accessibility tree,
//! so each axis has a name that reads its labels out.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/axes.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`draw_time`] | fn | the time grid, its labels, and the name of the time axis |
//! | [`draw_values`] | fn | the value grid of an area, and its labels |
//! | [`name_values`] | fn | the name of a value axis |
//! | [`widest_value`] | fn | how wide the labels of a value axis are |
//! | [`TIME_AXIS_LABEL`], [`VALUE_AXIS_SUFFIX`] | const | what the names of the axes begin with, and what follows what a value axis is of |
//! | [`VALUE_SPACING`] | const | how far apart the labels of a value axis are, about |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Ticks`] (the values), [`TimeScale`] (the times); [`label_under`]; [`super::paint`]; [`crate::theme`] |
//! | Used by | [`super::overlay`], [`super::grouped`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::frame::Frame;
use super::paint::{hline, tint, vline, SMALL_TEXT, TIME_GRID};
use super::scale::TimeScale;
use super::text::axis_seconds;
use crate::state::ViewId;
use crate::theme;
use crate::ui::widgets::axis::{label_under, Ticks};
use crate::ui::widgets::line::text_width;
use eframe::egui;
use octant_origin::Timestamp;

/// What a plot's time axis is called, before its labels: `Time axis: 0 s, 1 s`.
pub(crate) const TIME_AXIS_LABEL: &str = "Time axis";
/// What follows what a value axis is of in its accessible name.
pub(crate) const VALUE_AXIS_SUFFIX: &str = "value axis";
/// The distance between two labels of a value axis, about.
pub(super) const VALUE_SPACING: f32 = 44.0;
/// Opacity of the value grid.
const VALUE_GRID: f32 = 0.05;
/// Half the height of a value's label.
const HALF_LABEL: f32 = 6.0;
/// The space between the area and the time labels under it.
const TIME_LABEL_GAP: f32 = 7.0;

/// The font of the labels.
fn font() -> egui::FontId {
    egui::FontId::monospace(SMALL_TEXT)
}

/// Puts `name` in the accessibility tree for what is painted in `rect`.
fn name(ui: &egui::Ui, rect: egui::Rect, id: egui::Id, name: &str) {
    ui.interact(rect, id, egui::Sense::hover())
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, name));
}

/// Draws the time grid down the plot area `rect` of `view`, and its labels,
/// counted from `origin`, in the strip from there to the foot of the panel's
/// `area`.
pub(super) fn draw_time(
    ui: &egui::Ui,
    time: &TimeScale,
    (rect, area): (egui::Rect, egui::Rect),
    origin: Timestamp,
    view: ViewId,
) {
    let palette = theme::active_palette(ui.ctx());
    let painter = ui.painter_at(area);
    let ticks = time.ticks(origin);
    let labels: Vec<String> = ticks
        .iter()
        .map(|tick| axis_seconds(tick.duration_since(origin)))
        .collect();
    let strip = egui::Rect::from_min_max(
        egui::pos2(rect.left(), rect.bottom()),
        egui::pos2(rect.right(), area.bottom()),
    );
    let called = format!("{TIME_AXIS_LABEL}: {}", labels.join(", "));
    name(ui, strip, ui.id().with(("time_axis", view)), &called);
    let faint = tint(palette.text_primary, TIME_GRID);
    for (tick, label) in ticks.iter().zip(labels) {
        let x = time.x_of(*tick);
        vline(&painter, x, rect.top(), rect.bottom(), faint);
        let at = egui::pos2(x, rect.bottom() + TIME_LABEL_GAP);
        label_under(&painter, at, label, font(), palette.text_muted);
    }
}

/// Names the value axis painted in `strip`, which marks `ticks` and is `of` a
/// plot or of the channels of a lane.
pub(super) fn name_values(ui: &egui::Ui, strip: egui::Rect, id: egui::Id, of: &str, ticks: &Ticks) {
    let called = format!("{of} {VALUE_AXIS_SUFFIX}: {}", ticks.text());
    name(ui, strip, id, &called);
}

/// Returns how wide the widest label of `ticks` is.
pub(super) fn widest_value(painter: &egui::Painter, ticks: &Ticks) -> f32 {
    let widths = ticks
        .labelled()
        .map(|(_, label)| text_width(painter, &label, &font()));
    widths.fold(0.0, f32::max)
}

/// Draws the lines of `ticks` across the area of `frame` with `grid`, and with
/// `labels` their labels, which end at `right` and stay `within` a height: one
/// at its edge moves in by a point or two rather than being cut.
pub(super) fn draw_values(
    (grid, labels): (&egui::Painter, &egui::Painter),
    frame: &Frame<'_>,
    ticks: &Ticks,
    (right, within): (f32, egui::Rangef),
) {
    let palette = theme::active_palette(grid.ctx());
    let faint = tint(palette.text_primary, VALUE_GRID);
    let half = HALF_LABEL.min(within.span() / 2.0);
    for (value, label) in ticks.labelled() {
        let y = frame.y_of(value);
        hline(grid, y, frame.rect.left(), frame.rect.right(), faint);
        labels.text(
            egui::pos2(right, y.clamp(within.min + half, within.max - half)),
            egui::Align2::RIGHT_CENTER,
            label,
            font(),
            palette.text_muted,
        );
    }
}
