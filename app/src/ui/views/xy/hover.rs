//! # XY View: Hover
//!
//! What an XY view says of the pair under the pointer: over points the nearest
//! one with its time, over a density how many pairs the cell has.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/xy/hover.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | marks the pair the pointer is over and says what it is |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Frame`]; [`note::tip`]; [`crate::ui::views::plot::text`] |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::frame::Frame;
use super::pairs::{cell, Computed, Loaded, Point};
#[cfg(test)]
use super::seen;
use crate::state::{align, AppState};
use crate::theme;
use crate::ui::views::plot::text::{number_text, time_text};
use crate::ui::widgets::note;
use eframe::egui;

/// How far from the pointer a pair is still the one it is over, in points.
const HOVER_REACH: f32 = 10.0;

/// Marks the pair of `computed` the pointer is over and says what it is: the
/// nearest point within [`HOVER_REACH`], else the cell of a density. `x` is the
/// channel whose samples the times are of.
pub(super) fn show(
    ui: &egui::Ui,
    area: egui::Rect,
    frame: &Frame,
    computed: &Computed,
    x: Loaded<'_>,
    state: &AppState,
) {
    let pointer = ui.input(|input| input.pointer.hover_pos());
    let Some(pointer) = pointer.filter(|at| frame.rect.contains(*at)) else {
        return;
    };
    if let Some(point) = nearest(frame, computed, pointer) {
        let ring = egui::Stroke::new(1.5, theme::active_palette(ui.ctx()).text_primary);
        let at = frame.point_of(point.x, point.y);
        ui.painter_at(area).circle_stroke(at, 4.0, ring);
        note::tip(ui, area, pointer, point_text(&point, x, state));
    } else if let Some(text) = cell_text(frame, computed, pointer) {
        note::tip(ui, area, pointer, text);
    }
}

/// Returns the point within [`HOVER_REACH`] of `pointer` that is nearest to it.
fn nearest(frame: &Frame, computed: &Computed, pointer: egui::Pos2) -> Option<Point> {
    let mut best: Option<(f32, Point)> = None;
    for point in computed
        .columns
        .iter()
        .flat_map(|column| column.points.iter().flatten())
    {
        if !(point.x.is_finite() && point.y.is_finite()) {
            continue;
        }
        let distance = frame.point_of(point.x, point.y).distance(pointer);
        if distance <= HOVER_REACH && best.is_none_or(|(least, _)| distance < least) {
            best = Some((distance, *point));
        }
    }
    best.map(|(_, point)| point)
}

/// Returns what to say of `point`: its x, y and the time of its sample of `x`.
fn point_text(point: &Point, x: Loaded<'_>, state: &AppState) -> String {
    let origin = state
        .time()
        .map(|window| *window.extent().start())
        .unwrap_or_default();
    let time = x.channel.times().get(point.index);
    let when = time.map_or_else(String::new, |time| {
        time_text(align::to_view(*time, x.offset), origin)
    });
    let text = format!(
        "x {}\ny {}\nt {when} s",
        number_text(point.x),
        number_text(point.y)
    );
    #[cfg(test)]
    seen::hovered(seen::Hovered {
        x: point.x,
        y: point.y,
        time: Some(when),
        count: None,
    });
    text
}

/// Returns what to say of the cells of the densities under `pointer`: where it
/// is and how many pairs they hold, or `None` when no Y is a density.
fn cell_text(frame: &Frame, computed: &Computed, pointer: egui::Pos2) -> Option<String> {
    let (x, y) = frame.value_at(pointer);
    let columns = computed.columns.iter();
    let densities = columns.filter(|column| column.points.is_none());
    let counts = densities.filter_map(|column| {
        let density = &column.density;
        let (across, down) = cell(&frame.fit, (density.width, density.height), x, y)?;
        density.counts.get(down * density.width + across).copied()
    });
    let total = counts.reduce(u32::saturating_add)?;
    #[cfg(test)]
    seen::hovered(seen::Hovered {
        x,
        y,
        time: None,
        count: Some(total),
    });
    Some(format!(
        "x {}\ny {}\n{total} pairs",
        number_text(x),
        number_text(y)
    ))
}
