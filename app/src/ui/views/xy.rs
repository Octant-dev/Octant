//! # XY View
//!
//! One channel against others: X along the bottom, each Y up the side in its
//! channel's colour, a dot or a line for each pair of a sample of X and the
//! sample of Y at its time. The pairs are those in the view's time range
//! (linked to the plots' or its own). With more than [`pairs::POINT_LIMIT`]
//! pairs the view draws a density instead, a count for each pixel of the
//! area, so every pair is in the picture.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/xy.rs` | UI views | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws the view's area: axes, ticks, limit lines, pairs, and the pair under the pointer |
//! | [`AREA_LABEL`], [`HINT`] | const | the name of the drawing area, and what an empty view says |
//!
//! | Part | What it does |
//! |---|---|
//! | [`pairs`] | the pairs, worked out a few milliseconds a frame |
//! | [`frame`] | the values at the edges, and the way between values and points |
//! | [`draw`](mod@draw) | the axes, the limit lines, the points and lines |
//! | [`density`] | the pictures of the densities |
//! | [`hover`] | what is under the pointer |
//! | [`selection`] | the Selection panel's part |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | its parts; [`AppState`] (the channels, their colors and limits, the time shown) |
//! | Used by | [`super`] (the kind's dispatch) |
//!
//! ## Design
//!
//! - **The axes follow the answer.** The edges of the area come from the extent
//!   of the channels over the time shown, padded a little. They are drawn from
//!   the answer that is on show, so a picture and its axes are always from the
//!   same walk, and the picture before it stays until the next is done.
//! - **Equal aspect** widens the shorter axis around its middle so that a unit
//!   of X and of Y take as many points ([`frame::fit_for`]); a circle is round.
//! - **Hover.** Over points, the nearest pair within a few points of the
//!   pointer, with its time; over a density, the cell and how many pairs it
//!   holds.
//! - **Limit lines** are dashed, at the set bounds of the X channel (across)
//!   and of each Y (along), in the warning and alarm colours, unless the view's
//!   Limit lines setting is off.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod density;
pub(crate) mod draw;
pub(crate) mod frame;
pub(crate) mod hover;
pub(crate) mod pairs;
#[cfg(test)]
pub(crate) mod seen;
pub(crate) mod selection;
#[cfg(test)]
mod tests;

use crate::state::views::XyView;
use crate::state::{AppState, ViewId};
use crate::theme::{self, Palette};
use density::Pictures;
use eframe::egui;
use frame::{grid_side, wanted_fit, Frame};
use octant_origin::ChannelId;
use pairs::{Computed, Loaded, Request, Work, SLICE};
use std::sync::{Arc, Mutex};

/// The name of the drawing area, for tests and screen readers.
pub(crate) const AREA_LABEL: &str = "XY plot";
/// What an empty XY view says.
pub(crate) const HINT: &str = "Add an X channel and a Y channel from Sources";
/// Least room left of the plot for the Y labels.
const LEFT: f32 = 58.0;
/// Room under the plot for the X labels.
const BOTTOM: f32 = 26.0;
/// Room above and right of the plot.
const EDGE: f32 = 10.0;

/// What the view keeps between frames.
#[derive(Clone, Default)]
struct Look {
    /// The walk in hand and the last answer.
    work: Arc<Mutex<Work>>,
    /// The pictures of the densities of the last answer.
    pictures: Pictures,
    /// The room the widest Y labels so far took, and of which channels: it
    /// only grows while these are shown, so the plot does not swing.
    left: (f32, Vec<ChannelId>),
}

/// Draws the XY view `xy` in `area`.
pub(crate) fn show(
    ui: &mut egui::Ui,
    area: egui::Rect,
    view: ViewId,
    xy: &XyView,
    state: &AppState,
) {
    let palette = theme::active_palette(ui.ctx());
    ui.painter_at(area)
        .rect_filled(area, 0.0, palette.panel_background_alt);
    #[cfg(test)]
    seen::begin();
    let id = ui.id().with(("xy_look", view));
    let mut look: Look = ui.ctx().data(|data| data.get_temp(id)).unwrap_or_default();
    if look.left.1 != xy.channels {
        look.left = (LEFT, xy.channels.clone());
    }
    let rect = egui::Rect::from_min_max(
        egui::pos2(area.left() + look.left.0, area.top() + EDGE),
        egui::pos2(area.right() - EDGE, area.bottom() - BOTTOM),
    );
    let loaded: Vec<Loaded<'_>> = xy
        .channels
        .iter()
        .filter_map(|id| {
            Some(Loaded {
                id,
                channel: state.channel(id)?,
                offset: state.offset_of(id),
            })
        })
        .collect();
    let first_is_x = loaded.first().map(|loaded| loaded.id) == xy.x();
    let (Some(window), true, true) = (state.time_for(view), first_is_x, !xy.ys().is_empty()) else {
        hint(ui, area, palette);
        return;
    };
    if rect.width() < 20.0 || rect.height() < 20.0 {
        return;
    }
    let range = window.visible().clone();
    let follows = state.plot_follows(view).then_some((ui.ctx(), view));
    let Some(fit) = wanted_fit(&loaded, &range, rect, xy.equal_aspect, follows) else {
        hint(ui, area, palette);
        return;
    };
    let request = Request {
        x: loaded[0],
        ys: &loaded[1..],
        range,
        fit,
        grid: (grid_side(rect.width()), grid_side(rect.height())),
    };
    let work = Arc::clone(&look.work);
    if let Ok(mut work) = work.lock() {
        if work.advance(&request, SLICE) {
            ui.ctx().request_repaint();
        }
        if let Some(computed) = work.result() {
            let answer = (computed, work.generation());
            let needed = draw(
                ui,
                area,
                rect,
                (xy, &loaded),
                answer,
                &mut look.pictures,
                state,
            );
            if needed > look.left.0 {
                look.left.0 = needed.ceil();
                ui.ctx().request_repaint();
            }
        }
    }
    let response = ui.interact(rect, id.with("area"), egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, AREA_LABEL));
    ui.ctx().data_mut(|data| data.insert_temp(id, look));
}

/// Draws the answer `computed`, the `generation`th, to what the view `xy` of
/// the channels `loaded` asked, in `rect` of its `area`. Returns how much room
/// the Y labels need left of `rect`.
fn draw(
    ui: &egui::Ui,
    area: egui::Rect,
    rect: egui::Rect,
    (xy, loaded): (&XyView, &[Loaded<'_>]),
    (computed, generation): (&Computed, u64),
    pictures: &mut Pictures,
    state: &AppState,
) -> f32 {
    let palette = theme::active_palette(ui.ctx());
    let frame = Frame {
        rect,
        fit: computed.fit,
    };
    let needed = draw::axes(&ui.painter_at(area), &frame, palette);
    if !xy.hide_limit_lines {
        draw::limits(ui.painter(), &frame, loaded, state, palette);
    }
    // The answer may be to what was asked before the channels changed.
    let key = &computed.key;
    let color = |id| {
        let display = state.display(id);
        display.map_or(palette.text_muted, |display| palette.channel(display))
    };
    let colors: Vec<egui::Color32> = key.ys().iter().map(color).collect();
    pictures.renew(ui.ctx(), (computed, generation), &colors);
    let painter = ui.painter_at(rect);
    for (index, (column, color)) in computed.columns.iter().zip(&colors).enumerate() {
        if let Some(points) = &column.points {
            draw::pairs(&painter, &frame, points, xy.style, *color);
        } else if let Some(picture) = pictures.of(index) {
            let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            painter.image(picture.id(), rect, whole, egui::Color32::WHITE);
        }
    }
    if let Some(x) = loaded.iter().find(|loaded| Some(loaded.id) == key.x()) {
        hover::show(ui, area, &frame, computed, *x, state);
    }
    #[cfg(test)]
    seen::shown(computed, pictures.colors(), rect);
    needed
}

/// Says what the view needs.
fn hint(ui: &egui::Ui, area: egui::Rect, palette: &Palette) {
    ui.painter_at(area).text(
        area.center(),
        egui::Align2::CENTER_CENTER,
        HINT,
        egui::FontId::proportional(theme::TEXT_BODY),
        palette.text_muted,
    );
}
