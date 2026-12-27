//! # Plot Grouped Lanes
//!
//! The lanes way of drawing a plot: a lane is a group of channels, not one
//! channel. Each unit of number channels is one lane (overlaid on its own
//! axis), all the on/off channels share one lane of 22 pt rows, and all the
//! state channels share another of segmented bands. A legend column runs down
//! the left of every lane, as wide for the whole plot, so time lines up
//! through every lane: per channel a 12 pt dash in its trace color, its name,
//! its source when the plot holds more than one, and its value at the hover,
//! else at A, else the last visible sample, right-aligned in monospace. The
//! grid, the cursors with their tags, the hover and the time labels are the
//! overlay's, drawn once across all lanes.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/grouped.rs` | UI views | Arturo de los Rios | 2026-11-17 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws a plot in lanes in a panel's area and turns its gestures into intents |
//!
//! Everything is worked out first, in [`plan`]: the [`lanes`] and, with [`space`],
//! where they go. Then each part is drawn: a number lane in [`number`], the
//! legend column in [`entries`] and for a plot by channel in [`titles`], what is
//! not shown in [`absent`]; and the right-click has its [`menu`].
//!
//! ```text
//! values at A                      ┌A┐ ┌B┐ Δ 0.150 s                  ← caption, tags
//! ─ chamber pressure  rig A  2.17 bar  4 ┤╲__╱‾‾‾╲                    ← number lane
//! ─ chamber pressure  rig B  1.96 bar  1 ┤                              (overlaid)
//! ───────────────────────────────────────────────────────────────────
//! ─ igniter  rig A           true        ▕███▏                         ← on/off rows
//! ─ main valve  rig A        true        ▕██████████▏
//! ───────────────────────────────────────────────────────────────────
//! ─ mode  rig A              BURN        ▕IDLE ▕BURN      ▕SAFE        ← state rows
//!                                        0 s     1 s     2 s
//! ```
//!
//! | Input | Effect |
//! |---|---|
//! | drag, scroll, double-click, click, Shift click | as in the overlay (time; the value axes are set by each lane's menu) |
//! | click a legend entry | hide or show that channel in this plot |
//! | right-click a legend entry | the channel's color and line width |
//! | right-click a number lane | its value range, Automatic or Manual, for every channel in the lane |
//! | right-click elsewhere | Place cursor A or B here, Clear cursors, Show samples, Legend and hover (names, values, marker, hover style), Rows: Bars or Steps, Remove channel, Close plot |
//!
//! The number lanes share the height the on/off and state rows leave. A lane
//! whose channels do not all fit its height shows as many as fit and `+n more`.
//!
//! In a panel too low for all lanes with air around them, the air goes first and
//! the number lanes shrink to the height of their legend; lanes that have no
//! place even so are left out from the last, and the foot of the legend column
//! says how many channels that hides. Nothing is ever drawn below the lanes'
//! area: the time labels have that strip to themselves.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`PlotView`], [`AppState`]; [`super::panel`] (gestures, hover sharing); [`super::axes`], [`super::rows`], [`super::marks`], [`super::events`], [`super::legend`] (what is drawn); [`TimeScale`]; [`crate::theme`] |
//! | Used by | [`super::panel::show`], for a plot whose stacking is lanes |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod absent;
pub(crate) mod entries;
pub(crate) mod lanes;
mod menu;
mod number;
pub(crate) mod plan;
pub(crate) mod space;
pub(crate) mod titles;

use super::menu::Menu;
use super::paint::{hline, tint, vline, SMALL_TEXT, TAG_SIZE};
use super::panel::{self, Pointer};
use super::prepared::Reads;
use super::scale::TimeScale;
use super::{axes, events, legend, marks, rows, text};
use crate::requests::Requests;
use crate::state::grouping::LaneKind;
use crate::state::views::PlotView;
use crate::state::{AppState, CursorId, Cursors, ViewId};
use crate::theme;
use eframe::egui;
use entries::{draw_legend, Legend};
use lanes::Lane;
use menu::LaneMenu;
use octant_origin::{TimeWindow, Timestamp};
use plan::Plan;

/// Font size of the level names of steps rows.
const LEVEL_TEXT: f32 = 9.5;
/// Opacity of the lane separators.
const SEPARATOR: f32 = 0.08;

/// Draws a plot in lanes in `area` and turns its input into intents.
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
    let cursors = state.cursors_for(view);
    let plan = Plan::of(ui, (area, view), (plot, state), window);
    let body = plan.geometry.body;
    let time = TimeScale::new(window.visible().clone(), body.x_range());
    let origin = *window.extent().start();
    let Pointer {
        response,
        own,
        hover,
    } = panel::take_pointer(
        ui,
        (body, ui.id().with(("lanes_plot", view))),
        &time,
        (view, state),
        false,
        requests,
    );

    axes::draw_time(ui, &time, (body, area), origin, view);
    if plot.channels.is_empty() {
        super::empty_hint(ui, body);
    }
    let lane_menus = draw_lanes(ui, &plan, (&time, window), hover, view);
    draw_cursors(ui, (body, area), &time, cursors, window);
    events::draw(ui, body, &time, origin, &state.events_among(&plot.channels));
    if let Some(at) = hover {
        // Another plot's hover is fainter than the pointer's own.
        let opacity = if own.is_none() { 0.18 } else { 0.3 };
        let color = tint(palette.text_primary, opacity);
        let painter = ui.painter_at(body);
        vline(&painter, time.x_of(at), body.top(), body.bottom(), color);
    }
    if let (Some(at), Some(pointer)) = (own, response.hover_pos()) {
        let lines = legend::hover_lines(&plan.prepared, (at, None), (origin, window), palette);
        legend::draw_hover_box(ui, plot.hover, &lines, pointer, body);
    }
    let column = Legend {
        plan: &plan,
        view,
        reads: Reads {
            hover,
            cursors,
            visible_end: *window.visible().end(),
        },
    };
    let legend_rects = draw_legend(ui, &column, requests);
    absent::draw(ui, &plan, view);
    let menu = Menu {
        view,
        plot,
        state,
        cursors,
        time: &time,
    };
    menu::show(ui, &response, &legend_rects, &menu, &lane_menus, requests);
}

/// Returns the part of `band` over the x range `x`: a region that drawing is
/// clipped to, so nothing in one part of a lane reaches another.
fn region(band: egui::Rect, x: egui::Rangef) -> egui::Rect {
    egui::Rect::from_x_y_ranges(x, band.y_range())
}

/// Draws every lane of `plan` in its band, with a faint line between the bands.
/// Returns what each number lane tells the menu.
fn draw_lanes(
    ui: &egui::Ui,
    plan: &Plan<'_>,
    (time, window): (&TimeScale, &TimeWindow),
    hover: Option<Timestamp>,
    view: ViewId,
) -> Vec<LaneMenu> {
    let palette = theme::active_palette(ui.ctx());
    let painter = ui.painter_at(plan.area);
    let faint = tint(palette.text_primary, SEPARATOR);
    let (left, right) = (plan.area.left(), plan.geometry.body.right());
    for band in plan.geometry.bands.iter().skip(1) {
        hline(&painter, band.top(), left, right, faint);
    }
    let mut menus = Vec::new();
    for (lane, band) in plan.placed() {
        match lane.kind {
            LaneKind::Unit(_) => {
                menus.push(number::draw(ui, plan, (lane, band), (time, view), hover));
            }
            LaneKind::OnOff | LaneKind::State => {
                draw_rows(ui, plan, (lane, band), (time, window));
            }
        }
    }
    menus
}

/// Draws the on/off or state rows of `lane` in `band`, one per channel, each
/// in the plot's row style (see [`rows`]): the rows clipped to the lanes'
/// area, their level names (steps) to the axis column. A row that has no place
/// in the band is left out.
fn draw_rows(
    ui: &egui::Ui,
    plan: &Plan<'_>,
    (lane, band): (&Lane, egui::Rect),
    (time, window): (&TimeScale, &TimeWindow),
) {
    let (plot, body, axis) = (plan.plot, plan.geometry.body, plan.columns.axis);
    let painters = rows::Painters {
        plot: ui.painter_at(region(band, body.x_range())),
        axis: ui.painter_at(region(band, axis)),
    };
    let over = rows::Over {
        body,
        axis_right: axis.max,
        time,
        visible: window.visible(),
    };
    for (index, top, height) in lane.rows(band, plan.geometry.pad) {
        let item = &plan.prepared[index];
        let row = rows::Row {
            item,
            highlight: &rows::highlight_of(plot, item.channel),
            top,
            height,
            style: plot.rows,
        };
        rows::draw_row(&painters, &row, &over);
    }
}

/// Draws the cursors through every lane, each with its tag above the lanes;
/// with both placed they take a color each and their time difference follows.
fn draw_cursors(
    ui: &egui::Ui,
    (body, area): (egui::Rect, egui::Rect),
    time: &TimeScale,
    cursors: &Cursors,
    window: &TimeWindow,
) {
    let palette = theme::active_palette(ui.ctx());
    let painter = ui.painter_at(area);
    let both = cursors.get(CursorId::A).is_some() && cursors.get(CursorId::B).is_some();
    // The tags sit above the lanes, one or both placed.
    let above = marks::TagAt::Above(TAG_SIZE + 3.0);
    let right_edge = marks::draw(
        &painter,
        body,
        |at| time.x_of(at),
        cursors,
        marks::Tags {
            one: above,
            both: above,
            one_fill: palette.text_primary.gamma_multiply(0.9),
        },
    );
    if let (true, Some(a), Some(b)) = (both, cursors.get(CursorId::A), cursors.get(CursorId::B)) {
        let visible = window.visible();
        let decimals = text::header_decimals(visible.end().duration_since(*visible.start()));
        let delta = i128::from(b.as_nanos()) - i128::from(a.as_nanos());
        let label = format!("\u{394}  {}", text::delta_seconds(delta, decimals));
        painter.text(
            egui::pos2(right_edge + 8.0, body.top() - TAG_SIZE / 2.0 - 3.0),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::monospace(SMALL_TEXT),
            palette.text_secondary,
        );
    }
}

#[cfg(test)]
mod tests {}
