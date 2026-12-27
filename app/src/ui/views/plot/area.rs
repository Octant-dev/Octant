//! # Area Under a Curve
//!
//! Fills what lies between a number trace and zero: for a trace that says how
//! far two things are apart, so that how much it is reads at a glance, and for
//! every number trace of a plot that asks for it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/area.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`fill`] | fn | draws the areas between traces and zero |
//! | [`is_filled`] | fn | whether a plot that overlays its channels fills any |
//! | [`FILL_LABEL`] | const | the setting's name |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Frame`] (the scales), [`Prepared`], [`Role`]; `octant_origin::lod` |
//! | Used by | [`super::overlay`], [`super::grouped`], [`super::menu`], [`super::selection`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::frame::Frame;
use super::paint::tint;
use super::prepared::Prepared;
use super::role::Role;
use crate::state::views::PlotView;
use crate::theme;
use eframe::egui;
use octant_origin::lod::VisibleTrace;
use octant_origin::ValueType;

/// The accessible name of the setting, here and in the plot's menu.
pub(crate) const FILL_LABEL: &str = "Fill down to zero";
/// How much of its color the area under a trace has.
const AREA: f32 = 0.16;

/// Returns whether `item` is drawn as a line through numbers.
fn is_number(item: &Prepared<'_>) -> bool {
    matches!(
        item.channel.value_type(),
        ValueType::Float | ValueType::Integer
    )
}

/// Returns whether `plot`, which overlays the channels `prepared`, fills the
/// area of any: its value axis then has zero in it.
pub(super) fn is_filled(plot: &PlotView, prepared: &[Prepared<'_>]) -> bool {
    plot.fill && prepared.iter().any(|item| !item.hidden && is_number(item))
}

/// Fills the area between zero and each trace of `items` that says how far two
/// things are apart, or each number trace when `all` are asked for. Where a
/// trace breaks off, so does its area.
pub(super) fn fill(
    painter: &egui::Painter,
    frame: &Frame<'_>,
    items: &[&Prepared<'_>],
    (all, palette): (bool, &theme::Palette),
) {
    for item in items {
        if matches!(item.role, Role::Apart(..)) || (all && is_number(item)) {
            let color = item.role.value_color(item.display, palette);
            let mesh = mesh(frame, &item.trace, tint(color, AREA));
            if !mesh.is_empty() {
                painter.add(egui::Shape::mesh(mesh));
            }
        }
    }
}

/// The triangles of the area.
fn mesh(frame: &Frame<'_>, trace: &VisibleTrace, color: egui::Color32) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    // Zero may be far out of a range set by hand: the edge then stands for it.
    let edges = frame.rect.y_range();
    let ground = frame.y_of(0.0).clamp(edges.min, edges.max);
    let mut breaks = trace.breaks.iter().copied().peekable();
    // The last point drawn, with its value.
    let mut last: Option<(egui::Pos2, f64)> = None;
    for (index, point) in trace.points.iter().enumerate() {
        while breaks.next_if(|at| *at <= index).is_some() {
            last = None;
        }
        let x = frame.time.x_of(point.time);
        // A column of many samples is entered at one value and left at another.
        for value in [point.first, point.last] {
            if !value.is_finite() {
                last = None;
                continue;
            }
            let here = (egui::pos2(x, frame.y_of(value)), value);
            if let Some((from, before)) = last {
                // Where it crosses zero there are two areas.
                if before.min(value) < 0.0 && before.max(value) >= 0.0 {
                    #[allow(clippy::cast_possible_truncation, reason = "a share of 1")]
                    let share = (before / (before - value)) as f32;
                    let zero = egui::pos2(egui::lerp(from.x..=x, share), ground);
                    strip(&mut mesh, (from, zero), ground, color);
                    strip(&mut mesh, (zero, here.0), ground, color);
                } else {
                    strip(&mut mesh, (from, here.0), ground, color);
                }
            }
            last = Some(here);
        }
    }
    mesh
}

/// Adds what lies between the line from `from` to `to` and `ground`.
fn strip(
    mesh: &mut egui::Mesh,
    (from, to): (egui::Pos2, egui::Pos2),
    ground: f32,
    color: egui::Color32,
) {
    if to.x <= from.x {
        return;
    }
    let Ok(first) = u32::try_from(mesh.vertices.len()) else {
        return;
    };
    for corner in [
        from,
        egui::pos2(from.x, ground),
        to,
        egui::pos2(to.x, ground),
    ] {
        mesh.colored_vertex(corner, color);
    }
    mesh.add_triangle(first, first + 1, first + 2);
    mesh.add_triangle(first + 2, first + 1, first + 3);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::views::plot::scale::TimeScale;
    use octant_origin::{lod, Channel, ChannelId, Timestamp};

    /// The area of the triangles of `mesh`.
    fn size(mesh: &egui::Mesh) -> f32 {
        let corner = |index: &u32| mesh.vertices[*index as usize].pos;
        let (triangles, _) = mesh.indices.as_chunks::<3>();
        triangles
            .iter()
            .map(|three| {
                let [a, b, c] = three.each_ref().map(corner);
                ((b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y)).abs() / 2.0
            })
            .sum()
    }

    /// The area under a trace of `values`, one each second, with a square for
    /// each second and each unit of value of 10 points.
    fn squares(values: &[f64], breaks: &[usize]) -> f32 {
        let at =
            |second: usize| Timestamp::from_nanos(i64::try_from(second).unwrap() * 1_000_000_000);
        let samples = values.iter().enumerate().map(|(k, value)| (at(k), *value));
        let channel = Channel::float(ChannelId::parse("a/x").unwrap(), samples);
        let range = at(0)..=at(10);
        let mut trace = lod::visible_points(&channel, &range, 1_000);
        trace.breaks = breaks.to_vec();
        let rect = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(100.0, 100.0));
        let time = TimeScale::new(range, rect.x_range());
        let frame = Frame {
            rect,
            time: &time,
            y: (-5.0, 5.0),
        };
        size(&mesh(&frame, &trace, egui::Color32::WHITE)) / 100.0
    }

    #[test]
    fn the_area_is_that_between_the_curve_and_zero() {
        let near = |found: f32, want: f32| assert!((found - want).abs() < 1e-3, "{found} {want}");
        near(squares(&[2.0, 2.0, 2.0], &[]), 4.0);
        near(squares(&[0.0, 2.0], &[]), 1.0);
        near(squares(&[-1.0, -1.0], &[]), 1.0);
        // Two triangles where it crosses zero, not one that folds over.
        near(squares(&[2.0, -2.0], &[]), 1.0);
        near(squares(&[3.0, -1.0], &[]), 1.25);
        // Nothing where there is no curve.
        near(squares(&[2.0, 2.0, 2.0], &[2]), 2.0);
        near(squares(&[2.0, f64::NAN, 2.0, 2.0], &[]), 2.0);
        near(squares(&[2.0], &[]), 0.0);
        near(squares(&[], &[]), 0.0);
    }
}
