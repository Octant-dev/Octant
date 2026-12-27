//! # Plot Overlay
//!
//! The overlay way of drawing a plot: every channel of the plot in one area, in
//! the Instrument design. A legend line above the area (wrapping onto a
//! second line when long), value labels on the left and time labels below with
//! a faint grid, no border, a trace per channel (lines for numbers, steps for
//! on/off and state; dots on the samples only with Show samples), a crosshair
//! with a tooltip and a dot on each trace under the pointer, solid measurement
//! cursors with lettered tags above the area (with both placed, a color each and
//! the tags inside the area), and the plot's right-click menu. The lanes way is in
//! [`super::grouped`], and the table of what lies between the cursors in
//! [`super::measure`].
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/overlay.rs` | UI views | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws an overlaid plot's content in a panel's area and turns its gestures into intents |
//! | [`shown_range`] | fn | the value range a plot's overlay showed in its last frame, for the Selection panel's range fields |
//! | [`left_gutter`], [`LEFT_GUTTER`], [`LABEL_GAP`] | fn, const | the width kept for the value axis's labels: as wide as the widest needs, never less than the design's |
//! | [`entries`] | module | the legend above the area |
//!
//! ```text
//! │ ─ Tank pressure 3.2 bar   ─ Line pressure 0.0 bar         ← legend line
//! │      ┌A┐                                  ┌B┐             ← cursor tags
//! │ 40 ──┼──────────────────────────────────────  gutters: left 48,
//! │ 20 ──┼───╱‾‾‾‾‾‾‾‾‾‾╲                         top 44, right 16,
//! │  0 ──┼__╱             ╲_______________        bottom 28
//! │      0 s       5 s       10 s       15 s
//! ```
//!
//! | Input | Effect |
//! |---|---|
//! | drag | pan time; drag vertically to pan the value axis (it becomes manual) |
//! | scroll | zoom time; with Shift, zoom the value axis |
//! | double-click | show everything: the whole time range, an automatic value axis |
//! | click, Shift click | place cursor A, B |
//! | click a legend entry | hide or show that channel in this plot |
//! | right-click a legend entry | the channel's color and line width |
//! | right-click elsewhere | Place cursor A or B here, Clear cursors, Automatic value axis, Show samples, Legend and hover (names, values, marker, hover style), Remove channel, Close plot |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`PlotView`], [`AppState`]; [`super::panel`] (gestures, hover sharing); [`super::prepared`] (the channels made ready); [`super::frame`] (the value range); [`super::trace`], [`super::gaps`], [`super::marks`] (what is drawn); [`super::menu`]; [`super::axes`]; [`crate::theme`] |
//! | Used by | [`super::panel::show`], for a plot whose stacking is overlay and that has channels |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod entries;

use super::axes::{self, VALUE_SPACING};
use super::frame::{drawn_range, Frame};
use super::gaps::shade_gaps;
use super::menu::{plot_menu, Menu};
use super::panel::{self, Pointer};
use super::prepared::{prepare, Prepared};
use super::scale::TimeScale;
use super::trace::{draw_hover_marks, draw_traces};
use super::{area as areas, legend, marks};
use crate::requests::Requests;
use crate::state::views::{HoverInfo, PlotView, ValueRange};
use crate::state::{AppState, Cursors, Intent, ViewId};
use crate::theme;
use crate::ui::traces;
use crate::ui::widgets::axis::Ticks;
use crate::ui::widgets::steady;
use eframe::egui;
use entries::{draw_legend, lay_out_legend, legend_cells, legend_entries, LEGEND_LINE};
use octant_origin::{lod, TimeWindow, Timestamp};

/// Width of the value-axis gutter.
pub(crate) const LEFT_GUTTER: f32 = 48.0;
/// Height of the time-axis gutter.
const BOTTOM_GUTTER: f32 = 28.0;
/// Space above the plot area.
const TOP_GUTTER: f32 = 44.0;
/// Space to the right of the plot area.
const RIGHT_GUTTER: f32 = 16.0;
/// Wheel zoom of the value axis per scroll point.
const WHEEL_ZOOM: f64 = 0.0025;

/// Space between a value label's right edge and the plot area.
pub(crate) const LABEL_GAP: f32 = 8.0;
/// Space left of the widest value label.
const LABEL_MARGIN: f32 = 4.0;

/// Returns the left gutter the plot `view` uses: as wide as its widest value
/// label needed, never under [`LEFT_GUTTER`]. It was set by the labels of an
/// earlier frame (see [`note_gutter`]), since the labels depend on the value
/// range, which depends on the area the gutter leaves.
pub(crate) fn left_gutter(ctx: &egui::Context, view: ViewId) -> f32 {
    steady::settled_now(ctx, ("plot_gutter", view)).unwrap_or(LEFT_GUTTER)
}

/// Decides the gutter of the next frames from the width `widest` of this
/// frame's widest value label, as [`steady::settled`] does: no label stays
/// cut, and the plot does not change its width with every digit.
fn note_gutter(ctx: &egui::Context, view: ViewId, widest: f32) {
    let needed = (widest + LABEL_GAP + LABEL_MARGIN).max(LEFT_GUTTER).ceil();
    steady::settled(ctx, ("plot_gutter", view), needed);
}

/// Returns the area inside the gutters, below `legend_lines` lines of legend
/// (none: the legend is off), with a left gutter `left` wide.
fn plot_rect(area: egui::Rect, legend_lines: usize, left: f32) -> egui::Rect {
    let extra = legend_lines.saturating_sub(1) as f32 * LEGEND_LINE;
    // With no legend its line is given back, leaving room for the cursor tags.
    let top = if legend_lines == 0 {
        TOP_GUTTER - LEGEND_LINE
    } else {
        TOP_GUTTER + extra
    };
    egui::Rect::from_min_max(
        area.min + egui::vec2(left, top),
        area.max - egui::vec2(RIGHT_GUTTER, BOTTOM_GUTTER),
    )
}

/// Where the value range the overlay of `view` last drew is kept.
fn shown_range_id(view: ViewId) -> egui::Id {
    egui::Id::new(("overlay_shown_range", view))
}

/// Keeps the value range the overlay of `view` draws this frame.
fn remember_range(ctx: &egui::Context, view: ViewId, range: (f64, f64)) {
    ctx.data_mut(|data| data.insert_temp(shown_range_id(view), range));
}

/// Returns the value range the overlay of `view` showed in its last frame,
/// low to high, if it has been drawn.
pub(crate) fn shown_range(ctx: &egui::Context, view: ViewId) -> Option<(f64, f64)> {
    ctx.data(|data| data.get_temp(shown_range_id(view)))
}

/// Draws the overlaid plot of `view` in `area` and turns its input into
/// intents.
pub(crate) fn show(
    ui: &mut egui::Ui,
    area: egui::Rect,
    view: ViewId,
    plot: &PlotView,
    state: &AppState,
    window: &TimeWindow,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    let left = left_gutter(ui.ctx(), view);
    let x_range = egui::Rangef::new(
        area.left() + left,
        (area.right() - RIGHT_GUTTER).max(area.left() + left),
    );
    let time = TimeScale::new(window.visible().clone(), x_range);
    let cursors = state.cursors_for(view);

    // A plot is at most a few thousand points wide.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let pixels = x_range.span().ceil().max(1.0) as usize;
    let (prepared, missing) = prepare(
        &traces::kept_traces(ui.ctx(), view),
        state,
        plot,
        window,
        pixels,
    );
    let resting = legend_entries(&prepared, &missing, (None, cursors, window));
    let grid = lay_out_legend(ui, (area, view), plot.legend, &resting);
    let rect = plot_rect(area, grid.lines, left);

    let Pointer {
        response,
        own,
        hover,
    } = panel::take_pointer(
        ui,
        (rect, ui.id().with(("overlay_plot", view))),
        &time,
        (view, state),
        true,
        requests,
    );

    let shown: Vec<&lod::VisibleTrace> = prepared
        .iter()
        .filter(|item| !item.hidden)
        .map(|item| &item.trace)
        .collect();
    let frame = Frame {
        rect,
        time: &time,
        y: drawn_range(
            ui.ctx(),
            (view, ""),
            plot.range,
            (&shown, areas::is_filled(plot, &prepared)),
            state.plot_follows(view).then(|| window.visible()),
        ),
    };
    remember_range(ui.ctx(), view, frame.y);

    value_gestures(ui, &response, &frame, view, requests);
    let origin = *window.extent().start();
    draw_grid(ui, &frame, area, origin, view);
    if plot.channels.is_empty() {
        super::empty_hint(ui, rect);
    }
    let clipped = ui.painter_at(rect);
    shade_gaps(&clipped, &frame, &prepared.iter().collect::<Vec<_>>());
    super::alert_marks::draw_for(&clipped, &frame, plot, &prepared, palette);
    super::limits::draw_for(&clipped, &frame, plot, &prepared, palette);
    let visible: Vec<&Prepared<'_>> = prepared.iter().filter(|item| !item.hidden).collect();
    areas::fill(&clipped, &frame, &visible, (plot.fill, palette));
    draw_traces(&clipped, &frame, &visible, palette, plot.show_samples);
    draw_cursors(&ui.painter_at(area), &frame, cursors, palette);
    super::events::draw_for(ui, rect, (frame.time, origin), state, &plot.channels);
    if let Some(at) = hover {
        let all: Vec<&Prepared<'_>> = prepared.iter().collect();
        draw_hover_marks(&clipped, &frame, &all, at, own.is_none());
    }
    if let Some(at) = own.zip(response.hover_pos()) {
        draw_hover(ui, &frame, &prepared, at, (origin, window), plot.hover);
    }
    let entries = if hover.is_some() {
        let entries = legend_entries(&prepared, &missing, (hover, cursors, window));
        // A longer value under the pointer gets its room in the next frame.
        legend_cells(ui, view, &entries, plot.legend);
        entries
    } else {
        resting
    };
    let legend_rects = draw_legend(ui, (area, view), &entries, &grid, plot.legend, requests);
    plot_menu(
        ui,
        &response,
        &legend_rects,
        &Menu {
            view,
            plot,
            state,
            cursors,
            time: &time,
        },
        requests,
        |_| {},
        |ui, requests| automatic_axis_item(ui, view, plot, requests),
    );
}

/// The overlay's own menu item: back to the automatic value axis.
fn automatic_axis_item(ui: &mut egui::Ui, view: ViewId, plot: &PlotView, requests: &mut Requests) {
    if ui
        .add_enabled(
            plot.range.is_some(),
            egui::Button::new("Automatic value axis"),
        )
        .clicked()
    {
        requests
            .intents
            .push(Intent::SetPlotRange { view, range: None });
        ui.close();
    }
}

/// Draws the grid and both axes' labels.
fn draw_grid(ui: &egui::Ui, frame: &Frame<'_>, area: egui::Rect, origin: Timestamp, view: ViewId) {
    let rect = frame.rect;
    axes::draw_time(ui, frame.time, (rect, area), origin, view);
    let painter = ui.painter_at(area);
    let ticks = Ticks::spaced(frame.y, rect.height(), VALUE_SPACING);
    let strip = egui::Rect::from_min_max(
        egui::pos2(area.left(), rect.top()),
        egui::pos2(rect.left(), rect.bottom()),
    );
    let id = ui.id().with(("value_axis", view));
    axes::name_values(ui, strip, id, "plot", &ticks);
    // The widest label decides the gutter of the next frames.
    note_gutter(ui.ctx(), view, axes::widest_value(&painter, &ticks));
    let place = (rect.left() - LABEL_GAP, area.y_range());
    axes::draw_values((&painter, &painter), frame, &ticks, place);
}

/// Draws the measurement cursors through [`super::marks`]: with one placed the
/// tag sits just above the area in a dimmed text color, with both inside its
/// bottom in their own colors.
fn draw_cursors(
    painter: &egui::Painter,
    frame: &Frame<'_>,
    cursors: &Cursors,
    palette: &theme::Palette,
) {
    let one_fill = {
        let base = palette.text_primary;
        // Nine tenths of a channel stays within a byte.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let dim = |channel: u8| (f32::from(channel) * 0.9).round() as u8;
        egui::Color32::from_rgb(dim(base.r()), dim(base.g()), dim(base.b()))
    };
    marks::draw(
        painter,
        frame.rect,
        |at| frame.time.x_of(at),
        cursors,
        marks::Tags {
            one: marks::TagAt::Above(16.0),
            both: marks::TagAt::Bottom,
            one_fill,
        },
    );
}

/// Draws the crosshair at `pointer` and the values at `at` as the plot's
/// hover choice `mode` says: beside the pointer, pinned to the area's corner,
/// or not at all (see [`legend::draw_hover_box`]).
fn draw_hover(
    ui: &egui::Ui,
    frame: &Frame<'_>,
    prepared: &[Prepared<'_>],
    (at, pointer): (Timestamp, egui::Pos2),
    (origin, window): (Timestamp, &TimeWindow),
    mode: HoverInfo,
) {
    let palette = theme::active_palette(ui.ctx());
    let rect = frame.rect;
    let faint = egui::Stroke::new(1.0_f32, palette.text_muted.gamma_multiply(0.6));
    let crosshair = ui.painter_at(rect);
    crosshair.vline(pointer.x, rect.y_range(), faint);
    crosshair.hline(rect.x_range(), pointer.y, faint);
    let lines = legend::hover_lines(
        prepared,
        (at, Some(frame.value_at(pointer.y))),
        (origin, window),
        palette,
    );
    legend::draw_hover_box(ui, mode, &lines, pointer, rect);
}

/// Pans and zooms the value axis. The axis becomes the plot's manual range.
fn value_gestures(
    ui: &egui::Ui,
    response: &egui::Response,
    frame: &Frame<'_>,
    view: ViewId,
    requests: &mut Requests,
) {
    let (low, high) = frame.y;
    let set = |low: f64, high: f64, requests: &mut Requests| {
        if let Some(range) = ValueRange::new(low, high) {
            requests.intents.push(Intent::SetPlotRange {
                view,
                range: Some(range),
            });
        }
    };
    if response.dragged_by(egui::PointerButton::Primary) && !panel::grabbed(ui, response) {
        let dy = response.drag_delta().y;
        if dy != 0.0 {
            let delta = f64::from(dy / frame.rect.height().max(1.0)) * (high - low);
            set(low + delta, high + delta, requests);
        }
    }
    if response.hovered() && ui.input(|input| input.modifiers.shift) {
        let scroll = ui.input(|input| input.smooth_scroll_delta);
        let wheel = f64::from(scroll.y + scroll.x);
        let factor = (-wheel * WHEEL_ZOOM).exp();
        if let (true, Some(pointer)) = ((factor - 1.0).abs() > 1e-6, response.hover_pos()) {
            let anchor = frame.value_at(pointer.y);
            set(
                anchor - (anchor - low) * factor,
                anchor + (high - anchor) * factor,
                requests,
            );
        }
    }
    if response.double_clicked() {
        requests
            .intents
            .push(Intent::SetPlotRange { view, range: None });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plot_area_leaves_the_prototypes_gutters() {
        let area = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(500.0, 300.0));
        let rect = plot_rect(area, 1, LEFT_GUTTER);
        assert!((rect.left() - area.left() - 48.0).abs() < 1e-3);
        assert!((rect.top() - area.top() - 44.0).abs() < 1e-3);
        assert!((area.right() - rect.right() - 16.0).abs() < 1e-3);
        assert!((area.bottom() - rect.bottom() - 28.0).abs() < 1e-3);
        let wrapped = plot_rect(area, 2, LEFT_GUTTER);
        assert!(
            (wrapped.top() - rect.top() - 18.0).abs() < 1e-3,
            "a second legend line pushes the area down"
        );
        let none = plot_rect(area, 0, LEFT_GUTTER);
        assert!(
            (rect.top() - none.top() - 18.0).abs() < 1e-3,
            "with the legend off its line is given back"
        );
    }
}
