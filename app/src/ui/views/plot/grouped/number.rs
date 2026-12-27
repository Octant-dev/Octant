//! # Number Lane
//!
//! Draws a lane of numbers: its value grid and labels, a trace for each channel
//! on the one axis of the lane, and a dot on each at the hover.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/grouped/number.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`draw`] | fn | draws the lane, and returns what the menu needs of it |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::lanes`], [`super::plan`]; [`crate::ui::views::plot::axes`], [`crate::ui::views::plot::trace`], [`crate::ui::views::plot::gaps`], [`crate::ui::views::plot::limits`], [`crate::ui::views::plot::alert_marks`], [`crate::ui::views::plot::area`] |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::lanes::{curves, lane_ticks, Lane};
use super::menu::LaneMenu;
use super::plan::Plan;
use super::region;
use crate::state::ViewId;
use crate::theme;
use crate::ui::views::plot::frame::Frame;
use crate::ui::views::plot::gaps::shade_gaps;
use crate::ui::views::plot::prepared::Prepared;
use crate::ui::views::plot::scale::TimeScale;
use crate::ui::views::plot::trace::{draw_hover_marks, draw_traces};
use crate::ui::views::plot::{alert_marks, area, axes, limits};
use eframe::egui;
use octant_origin::{ChannelId, Timestamp};

/// Draws the number lane `lane` of `plan` in `band`: its value grid over the
/// lanes' area, its labels in the axis column, a trace per channel on the lane's
/// one axis, and a dot per trace at the `hover`. Returns what its menu needs.
pub(super) fn draw(
    ui: &egui::Ui,
    plan: &Plan<'_>,
    (lane, band): (&Lane, egui::Rect),
    (time, view): (&TimeScale, ViewId),
    hover: Option<Timestamp>,
) -> LaneMenu {
    let palette = theme::active_palette(ui.ctx());
    let (plot, body) = (plan.plot, plan.geometry.body);
    let members: Vec<&Prepared<'_>> = plan.members(lane).collect();
    let rect = egui::Rect::from_x_y_ranges(body.x_range(), curves(&band));
    let frame = Frame {
        rect,
        time,
        y: lane.range,
    };
    draw_axis(ui, plan, (lane, band), &frame, view);
    let clipped = ui.painter_at(rect);
    shade_gaps(&clipped, &frame, &members);
    let marked = members.iter().copied();
    alert_marks::draw_for(&clipped, &frame, plot, marked.clone(), palette);
    if !plot.hide_limit_lines {
        limits::draw(&clipped, &frame, &limits::lines_of(marked), palette);
    }
    let visible: Vec<&Prepared<'_>> = members
        .iter()
        .copied()
        .filter(|item| !item.hidden)
        .collect();
    area::fill(&clipped, &frame, &visible, (plot.fill, palette));
    draw_traces(&clipped, &frame, &visible, palette, plot.show_samples);
    if let Some(at) = hover {
        draw_hover_marks(&clipped, &frame, &members, at, false);
    }
    let ids = members.iter().map(|item| item.channel.id());
    let channels: Vec<ChannelId> = ids.cloned().collect();
    LaneMenu {
        rect: region(band, body.x_range()),
        range: channels.iter().find_map(|id| plot.ranges.get(id)).copied(),
        channels,
        fit: frame.y,
    }
}

/// Draws the value grid and the labels of `lane` in `band`, and names its axis
/// for the accessibility tree by what the lane shows.
fn draw_axis(
    ui: &egui::Ui,
    plan: &Plan<'_>,
    (lane, band): (&Lane, egui::Rect),
    frame: &Frame<'_>,
    view: ViewId,
) {
    let column = plan.columns.axis;
    let ticks = lane_ticks(frame.y, frame.rect.height());
    let of = lane.title.clone().unwrap_or_else(|| {
        let labels: Vec<&str> = plan
            .members(lane)
            .map(|item| item.channel.label())
            .collect();
        labels.join(", ")
    });
    let strip = egui::Rect::from_x_y_ranges(column, frame.rect.y_range());
    let id = ui.id().with(("value_axis", view, band.top().to_bits()));
    axes::name_values(ui, strip, id, &of, &ticks);
    let grid = ui.painter_at(region(band, frame.rect.x_range()));
    let labels = ui.painter_at(region(band, column));
    axes::draw_values(
        (&grid, &labels),
        frame,
        &ticks,
        (column.max, band.y_range()),
    );
}
