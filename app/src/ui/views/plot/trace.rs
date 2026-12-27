//! # Plot Traces
//!
//! A channel's trace in an area: a line through its samples, or, where many
//! samples share a column of pixels, a strip that covers each column from its
//! least value to its greatest, so no spike is lost; broken where the channel
//! has a gap; steps for on/off and state channels; dashes for a channel marked
//! dashed; a dot on each sample when they are few and asked for. And the dots
//! on the traces at the hovered time.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/trace.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`draw_traces`] | fn | draws the traces of channels, the wide ones as one mesh |
//! | [`draw_hover_marks`] | fn | the dots on the traces at the hovered time |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Prepared`], [`Frame`]; [`super::paint`]; [`octant_origin::lod`] (the points of a trace) |
//! | Used by | [`super::overlay`], [`super::grouped`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::frame::Frame;
use super::paint::{tint, vline};
use super::prepared::Prepared;
use super::strip::{self, Strip};
use crate::theme;
use eframe::egui;
use octant_origin::{Timestamp, ValueType};

/// Radius of the dot on a trace at the hovered time.
const HOVER_DOT: f32 = 2.6;
/// Fewest samples at which a trace still draws a dot on each.
const DOT_LIMIT: usize = 200;
/// The length of a dash of a dashed trace, in points, and the space after it.
const DASH: f32 = 6.0;
/// The space between the dashes of a dashed trace, in points.
const DASH_GAP: f32 = 4.0;
/// How close two points of a decimated column are, in pixels, to be one.
const SAME_POINT: f32 = 0.1;

/// Takes `line`, which has just entered the column at `x` at its first value,
/// through the column's smallest and largest values to its last, whose places
/// are `low`, `high` and `last`. It goes to the nearer extreme first and
/// leaves out a point within `same` of the one before: on a slope, where a
/// column starts at one extreme and ends at the other, that is two points and
/// not four, and no stretch is drawn over again.
fn push_column(line: &mut Vec<egui::Pos2>, x: f32, [low, high, last]: [f32; 3], same: f32) {
    let first = line.last().map_or(low, |point| point.y);
    let (near, far) = if (first - low).abs() <= (first - high).abs() {
        (low, high)
    } else {
        (high, low)
    };
    let mut at = first;
    for y in [near, far, last] {
        if (y - at).abs() > same {
            line.push(egui::pos2(x, y));
            at = y;
        }
    }
}

/// Adds the decimated trace of `item` to `mesh`: in every column its strip
/// reaches from the smallest to the largest value, with half the stroke's width
/// above and below.
fn add_strip(
    mesh: egui::Mesh,
    frame: &Frame<'_>,
    item: &Prepared<'_>,
    (stroke, feather): (egui::Stroke, f32),
) -> egui::Mesh {
    let points = &item.trace.points;
    let mut strip = Strip::new(mesh, stroke, feather);
    let mut breaks = item.trace.breaks.iter().copied().peekable();
    for (index, point) in points.iter().enumerate() {
        while breaks.next_if(|at| *at <= index).is_some() {
            strip.end();
        }
        if !point.first.is_finite() || !point.last.is_finite() {
            strip.end();
            continue;
        }
        let (first, last) = (frame.y_of(point.first), frame.y_of(point.last));
        let (mut top, mut bottom) = (first.min(last), first.max(last));
        if point.min < point.max {
            top = top.min(frame.y_of(point.max));
            bottom = bottom.max(frame.y_of(point.min));
        }
        strip.column(frame.time.x_of(point.time), top, bottom, last);
    }
    strip.end();
    strip.into_mesh()
}

/// Draws the traces of `items`, the first at the back: a decimated one as a
/// [strip](Strip), any other as [`draw_trace`] does.
pub(super) fn draw_traces(
    painter: &egui::Painter,
    frame: &Frame<'_>,
    items: &[&Prepared<'_>],
    palette: &theme::Palette,
    samples: bool,
) {
    let feather = painter.pixels_per_point().recip();
    let spare = strip::spare(painter.ctx());
    let mut strips = spare.take();
    let mut meshes = 0_usize;
    let mut draw = |mesh: egui::Mesh| {
        if !mesh.is_empty() {
            meshes += 1;
            let painter = strip::apart(painter, meshes);
            painter.add(egui::Shape::mesh(spare.keep(mesh)));
        }
    };
    for item in items {
        if is_strip(item) {
            if strips.vertices.len() + item.trace.points.len() * 4 > strip::PIECE {
                draw(std::mem::replace(&mut strips, spare.take()));
            }
            let stroke = egui::Stroke::new(item.display.width.points(), item.color(palette));
            strips = add_strip(strips, frame, item, (stroke, feather));
        } else {
            draw(std::mem::replace(&mut strips, spare.take()));
            draw_trace(painter, frame, item, palette, samples);
        }
    }
    draw(strips);
}

/// Returns whether the trace of `item` is drawn as a [strip](Strip).
fn is_strip(item: &Prepared<'_>) -> bool {
    let stepped = matches!(
        item.channel.value_type(),
        ValueType::Boolean | ValueType::State
    );
    item.trace.decimated && !stepped && !item.display.dashed
}

/// Draws one trace: a line through the samples with vertical min–max bars
/// where they were decimated, steps for on/off and state channels, and a dot
/// on each sample when `samples` is on and there are few.
fn draw_trace(
    painter: &egui::Painter,
    frame: &Frame<'_>,
    item: &Prepared<'_>,
    palette: &theme::Palette,
    samples: bool,
) {
    let color = item.color(palette);
    let stroke = egui::Stroke::new(item.display.width.points(), color);
    let stepped = matches!(
        item.channel.value_type(),
        ValueType::Boolean | ValueType::State
    );
    let same = SAME_POINT / painter.pixels_per_point();
    let mut line: Vec<egui::Pos2> = Vec::with_capacity(item.trace.points.len() * 4);
    let flush = |line: &mut Vec<egui::Pos2>| {
        if line.len() >= 2 && item.display.dashed {
            painter.extend(egui::Shape::dashed_line(
                &std::mem::take(line),
                stroke,
                DASH,
                DASH_GAP,
            ));
        } else if line.len() >= 2 {
            painter.add(egui::Shape::line(std::mem::take(line), stroke));
        } else {
            line.clear();
        }
    };
    let mut breaks = item.trace.breaks.iter().copied().peekable();
    for (index, point) in item.trace.points.iter().enumerate() {
        // A gap lies before this point: the line ends at the one before.
        while breaks.next_if(|at| *at <= index).is_some() {
            flush(&mut line);
        }
        if !point.first.is_finite() || !point.last.is_finite() {
            flush(&mut line);
            continue;
        }
        let x = frame.time.x_of(point.time);
        if stepped {
            if let Some(previous) = line.last().copied() {
                line.push(egui::pos2(x, previous.y));
            }
        }
        line.push(egui::pos2(x, frame.y_of(point.first)));
        if point.min < point.max {
            let ends = [point.min, point.max, point.last].map(|value| frame.y_of(value));
            push_column(&mut line, x, ends, same);
        }
    }
    flush(&mut line);
    if samples && !item.trace.decimated && item.trace.points.len() < DOT_LIMIT {
        for point in &item.trace.points {
            if point.first.is_finite() {
                painter.circle_filled(
                    egui::pos2(frame.time.x_of(point.time), frame.y_of(point.first)),
                    item.display.width.points() + 0.8,
                    color,
                );
            }
        }
    }
}

/// Draws what marks the hovered time `at`: a dot on each shown trace, and,
/// when the hover comes from another plot (`shared`), a faint line.
pub(super) fn draw_hover_marks(
    painter: &egui::Painter,
    frame: &Frame<'_>,
    prepared: &[&Prepared<'_>],
    at: Timestamp,
    shared: bool,
) {
    let palette = theme::active_palette(painter.ctx());
    let x = frame.time.x_of(at);
    if shared {
        vline(
            painter,
            x,
            frame.rect.top(),
            frame.rect.bottom(),
            tint(palette.text_primary, 0.18),
        );
    }
    for item in prepared.iter().filter(|item| !item.hidden) {
        let value = item
            .value_at_or_before(at)
            .filter(|_| item.has_value_at(at))
            .and_then(|(_, value)| value.as_f64());
        if let Some(value) = value {
            painter.circle_filled(
                egui::pos2(x, frame.y_of(value)),
                HOVER_DOT,
                item.color(palette),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ChannelDisplay;
    use crate::ui::views::plot::testing::{at, painted, painted_clipped, prepared, with_holes};
    use octant_origin::Channel;

    /// How many paths in the channel's color a trace of `channel` is painted
    /// as, solid or dashed.
    fn pieces(channel: &Channel, dashed: bool) -> usize {
        let range = at(0)..=at(99);
        let display = ChannelDisplay {
            dashed,
            ..ChannelDisplay::new(0)
        };
        let item = prepared(channel, &display, 0, &range);
        let color = theme::DARK.channel(&display);
        let shapes = painted(&range, |painter, frame| {
            draw_traces(painter, frame, &[&item], &theme::DARK, false);
        });
        let own = |shape: &&egui::Shape| match shape {
            egui::Shape::Path(path) => {
                matches!(path.stroke.color, egui::epaint::ColorMode::Solid(solid) if solid == color)
            }
            egui::Shape::LineSegment { stroke, .. } => stroke.color == color,
            _ => false,
        };
        shapes.iter().filter(own).count()
    }

    /// The places a line visits in a column it enters at `first`.
    fn visited(first: f32, ends: [f32; 3]) -> Vec<f32> {
        let mut line = vec![egui::pos2(7.0, first)];
        push_column(&mut line, 7.0, ends, 0.1);
        assert!(line.iter().all(|point| (point.x - 7.0).abs() < 1e-6));
        line.iter().map(|point| point.y).collect()
    }

    #[test]
    fn a_column_on_a_slope_is_two_points_and_no_column_loses_an_extreme() {
        // Up the screen the values grow: the smallest is the lowest place.
        assert_eq!(visited(90.0, [90.0, 50.0, 50.0]), [90.0, 50.0], "rising");
        assert_eq!(visited(50.0, [90.0, 50.0, 90.0]), [50.0, 90.0], "falling");
        assert_eq!(visited(89.95, [90.0, 50.0, 50.05]), [89.95, 50.0], "noise");
        // A spike: out to its top and back, whichever side it is on.
        assert_eq!(visited(90.0, [90.0, 10.0, 89.0]), [90.0, 10.0, 89.0]);
        assert_eq!(visited(10.0, [90.0, 10.0, 11.0]), [10.0, 90.0, 11.0]);
        // Both extremes inside the column: the nearer first.
        assert_eq!(visited(60.0, [90.0, 10.0, 50.0]), [60.0, 90.0, 10.0, 50.0]);
        assert_eq!(visited(30.0, [90.0, 10.0, 50.0]), [30.0, 10.0, 90.0, 50.0]);
        assert_eq!(visited(50.0, [50.02, 50.0, 50.01]), [50.0], "flat");
    }

    #[test]
    fn the_strips_of_many_traces_are_pieces_that_egui_does_not_join() {
        let noise = |index: i64| f64::from(u8::try_from(index * 7_919 % 251).unwrap());
        let samples = (0..100_000).map(|index| (at(0), index, noise(index)));
        let channel = Channel::float(
            octant_origin::ChannelId::parse("a/x").unwrap(),
            samples.map(|(from, index, value)| {
                (
                    Timestamp::from_nanos(from.as_nanos() + index * 990_000),
                    value,
                )
            }),
        );
        let range = at(0)..=at(99);
        let display = ChannelDisplay::new(0);
        let item = prepared(&channel, &display, 0, &range);
        assert!(is_strip(&item));
        let shapes = painted_clipped(&range, |painter, frame| {
            draw_traces(painter, frame, &[&item; 40], &theme::DARK, false);
        });
        let context = egui::Context::default();
        let mut first = context.run_ui(egui::RawInput::default(), |_| {});
        first.textures_delta.clear();
        let drawn = context.tessellate(shapes, 1.0);
        let vertices = drawn.iter().map(|one| match &one.primitive {
            egui::epaint::Primitive::Mesh(mesh) => mesh.vertices.len(),
            egui::epaint::Primitive::Callback(_) => 0,
        });
        let vertices: Vec<usize> = vertices.collect();
        // 20 bytes each, below the 508 KB from which a block gets pages of its own.
        assert!(vertices.iter().all(|count| *count < 25_000), "{vertices:?}");
        assert!(vertices.iter().sum::<usize>() > 100_000, "{vertices:?}");
    }

    #[test]
    fn a_dashed_trace_is_painted_as_dashes() {
        let channel = with_holes("a/x", &[]);
        assert_eq!(pieces(&channel, false), 1, "one line");
        let dashes = pieces(&channel, true);
        assert!(dashes > 20, "a line of dashes: {dashes}");
    }
}
