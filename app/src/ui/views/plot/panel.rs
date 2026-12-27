//! # Plot Panel
//!
//! One plot's panel in the dock: it hands the plot to the way of drawing its
//! stacking asks for ([`super::overlay`] or [`super::grouped`]) and holds what
//! the two share: the time and cursor gestures, making the plot active on a
//! click, and the hover line shared by linked plots.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/panel.rs` | UI views | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws one plot panel's content in an area: overlaid or in lanes; pushes [`Intent::Zoom`], [`Intent::Pan`], [`Intent::ShowAll`], [`Intent::SetCursor`], [`Intent::ClearCursors`], [`Intent::SetActiveView`] |
//! | [`clear_hover`] | fn | starts a frame's hover sharing (called once per frame by the dock) |
//! | [`hover_now`] | fn | the time under a linked plot's pointer as of last frame, for the readouts |
//! | [`take_pointer`], [`Pointer`] | fn, struct (`pub(super)`) | makes a plot's area take the pointer, as both ways of drawing do: the time and cursor gestures, the plot made active by a click, and the hover shared by linked plots |
//! | [`grabbed`], [`peek_hover`] | fn (`pub(super)`) | whether a cursor is being dragged; the hover time, read early for a layout |
//!
//! | Gesture | Effect |
//! |---|---|
//! | scroll wheel | zoom the plot's time range around the time under the pointer |
//! | drag | pan, stopped at the recording's ends |
//! | double-click | show everything |
//! | click | place cursor A, and make this plot's view the active one |
//! | Shift click | place cursor B |
//! | drag near a placed cursor's line | move that cursor |
//! | hover | a line at the pointer's time in **every** linked plot panel, with each value in its legend |
//!
//! The hover time is shared through egui memory for one frame: a panel
//! writes the time under its pointer, and the others read what was written
//! the frame before. It is never application state.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`] (the time window, cursors, views); [`Requests`], [`Intent`]; [`TimeScale`]; [`super::overlay`], [`super::grouped`] |
//! | Used by | [`crate::ui::views::show`] (the dock draws each panel through it) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::scale::TimeScale;
use crate::requests::Requests;
use crate::state::views::{PlotView, Stacking};
use crate::state::{AppState, CursorId, Cursors, Intent, ViewId};
use crate::theme;
use crate::ui::shortcuts;
use eframe::egui;
use octant_origin::Timestamp;

/// Zoom per scrolled point: e^(0.0015 n), so a wheel notch (about 50 points)
/// zooms by about 8 %.
const ZOOM_PER_POINT: f64 = 0.0015;
/// How close, in points, a press must be to a placed cursor's line to grab it.
const GRAB_DISTANCE: f32 = 4.0;

/// Where the hover time of this frame is written, and where the last
/// frame's is read.
fn hover_ids() -> (egui::Id, egui::Id) {
    (
        egui::Id::new("plot_hover_next"),
        egui::Id::new("plot_hover_now"),
    )
}

/// Starts a frame's hover sharing: what the plots wrote last frame becomes
/// what they read, and the slot they write is emptied. Called once per frame,
/// before any plot panel.
pub(crate) fn clear_hover(ctx: &egui::Context) {
    let (next, now) = hover_ids();
    ctx.data_mut(|data| {
        if let Some(time) = data.get_temp::<Timestamp>(next) {
            data.insert_temp(now, time);
        } else {
            data.remove::<Timestamp>(now);
        }
        data.remove::<Timestamp>(next);
    });
}

/// Returns the time under the pointer of a linked plot, as of the last
/// frame, or `None` while no linked plot is hovered: what the readouts read.
pub(crate) fn hover_now(ctx: &egui::Context) -> Option<Timestamp> {
    let (_, now) = hover_ids();
    ctx.data(|data| data.get_temp::<Timestamp>(now))
}

/// Shares `time` as the one under the pointer: what a view that is not a plot
/// calls when the pointer is at a moment of the data.
pub(crate) fn share_hover(ctx: &egui::Context, time: Timestamp) {
    let (next, _) = hover_ids();
    ctx.data_mut(|data| data.insert_temp(next, time));
}

/// Returns whether the plot `view` follows the shared time range.
fn is_linked(state: &AppState, view: ViewId) -> bool {
    state
        .views()
        .get(view)
        .and_then(|view| view.kind.plot_time())
        .is_none_or(|time| time.is_linked())
}

/// Shares the hover time `own` (the time under this plot's pointer, if any)
/// and returns the hover time to draw. The hover line is shared by the linked
/// plots; an unlinked plot draws it only while it is hovered itself.
fn shared_hover(
    ui: &egui::Ui,
    state: &AppState,
    view: ViewId,
    own: Option<Timestamp>,
) -> Option<Timestamp> {
    if let Some(time) = own.filter(|_| is_linked(state, view)) {
        share_hover(ui.ctx(), time);
    }
    peek_hover(ui, state, view, own)
}

/// Returns the hover time as [`shared_hover`] would, without sharing `own`:
/// for working out a layout before the plot's gesture area exists.
pub(super) fn peek_hover(
    ui: &egui::Ui,
    state: &AppState,
    view: ViewId,
    own: Option<Timestamp>,
) -> Option<Timestamp> {
    own.or_else(|| {
        is_linked(state, view)
            .then(|| hover_now(ui.ctx()))
            .flatten()
    })
}

/// Makes the plot `view` the active view when its gesture area was clicked or
/// dragged.
fn activate(response: &egui::Response, state: &AppState, view: ViewId, requests: &mut Requests) {
    if (response.clicked() || response.drag_started()) && state.views().active().id != view {
        requests.intents.push(Intent::SetActiveView(view));
    }
}

/// What the pointer does over a plot, as [`take_pointer`] read it.
pub(super) struct Pointer {
    /// The plot area's response.
    pub(super) response: egui::Response,
    /// The time under the pointer, while it is over this plot.
    pub(super) own: Option<Timestamp>,
    /// The time to draw the hover at: that one, or that of a linked plot.
    pub(super) hover: Option<Timestamp>,
}

/// Makes the plot area `rect` of `view`, whose id is `id`, take the pointer and
/// turns what it does into intents (see [`gestures`]). Called before anything is
/// drawn on the area, so that what is drawn later gets the pointer first.
pub(super) fn take_pointer(
    ui: &egui::Ui,
    (rect, id): (egui::Rect, egui::Id),
    time: &TimeScale,
    (view, state): (ViewId, &AppState),
    values: bool,
    requests: &mut Requests,
) -> Pointer {
    let response = ui.interact(rect, id, egui::Sense::click_and_drag());
    let label = || egui::WidgetInfo::labeled(egui::WidgetType::Other, true, super::PLOT_LABEL);
    response.widget_info(label);
    let cursors = state.cursors_for(view);
    gestures(ui, &response, time, view, cursors, values, requests);
    activate(&response, state, view, requests);
    let own = response
        .hover_pos()
        .filter(|pos| rect.contains(*pos))
        .map(|pos| time.time_of(pos.x));
    let hover = shared_hover(ui, state, view, own);
    Pointer {
        response,
        own,
        hover,
    }
}

/// Draws the content of the plot panel of `view` in `area`.
pub(crate) fn show(
    ui: &mut egui::Ui,
    area: egui::Rect,
    view: ViewId,
    plot: &PlotView,
    state: &AppState,
    requests: &mut Requests,
) {
    let Some(window) = state.time_for(view) else {
        return;
    };
    // While both cursors are set the plot gives the foot of its area to the
    // table of what lies between them; otherwise it keeps all of it.
    let table = super::measure::Table::of(state, view, plot);
    let (area, foot) = match &table {
        Some(table) => {
            let height = super::measure::height(table.lines(), area.height());
            let (above, foot) = area.split_top_bottom_at_y(area.bottom() - height);
            (above, (height > 0.0).then_some(foot))
        }
        None => (area, None),
    };
    if let (Some(table), Some(foot)) = (&table, foot) {
        super::measure::show(ui, foot, view, plot.basis, table, requests);
    }
    let background = theme::active_palette(ui.ctx()).plot_background;
    ui.painter_at(area)
        .rect_filled(area, theme::SHEET_BOTTOM, background);
    match plot.stacking {
        Stacking::Overlay => super::overlay::show(ui, area, view, plot, state, &window, requests),
        Stacking::Lanes | Stacking::Channels => {
            super::grouped::show(ui, area, view, plot, state, &window, requests);
        }
    }
}

/// Turns scroll, drag, click and Escape (only while the pointer is over the
/// plot) on the plot into intents. A click
/// places cursor A (Shift: B); a drag that starts within [`GRAB_DISTANCE`] of
/// a placed cursor moves it, any other drag pans. With `values`, the plot has
/// a value axis of its own: Shift with the wheel belongs to it, not to time.
fn gestures(
    ui: &egui::Ui,
    response: &egui::Response,
    time: &TimeScale,
    view: ViewId,
    cursors: &Cursors,
    values: bool,
    requests: &mut Requests,
) {
    // What is before the plots in the order of Escape has taken it already (see
    // `ui::shortcuts`). The pointer is tested with `contains_pointer`: `hovered` is
    // false while another layer is over the plot, and with no menu open the
    // press still belongs to the plot the pointer is over.
    if response.contains_pointer()
        && !ui.ctx().egui_wants_keyboard_input()
        && shortcuts::escape(ui.ctx())
    {
        requests.intents.push(Intent::ClearCursors { view });
    }
    let grab = response.id.with("grab");
    if response.drag_started() {
        let origin = ui.input(|input| input.pointer.press_origin());
        let grabbed = origin.and_then(|pos| nearest_cursor(cursors, time, pos.x));
        ui.memory_mut(|memory| memory.data.insert_temp(grab, grabbed));
    }
    let grabbed = ui
        .memory(|memory| memory.data.get_temp::<Option<CursorId>>(grab))
        .flatten();
    let near = response
        .hover_pos()
        .is_some_and(|pos| nearest_cursor(cursors, time, pos.x).is_some());
    if near || (grabbed.is_some() && response.dragged()) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if response.drag_stopped() {
        ui.memory_mut(|memory| memory.data.remove::<Option<CursorId>>(grab));
    }
    if response.double_clicked() {
        requests.intents.push(Intent::ShowAll { view: Some(view) });
        return;
    }
    if response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            let which = if ui.input(|input| input.modifiers.shift) {
                CursorId::B
            } else {
                CursorId::A
            };
            requests.intents.push(Intent::SetCursor {
                view,
                which,
                at: time.time_of(pos.x),
            });
        }
    }
    if response.dragged() {
        match (grabbed, response.interact_pointer_pos()) {
            (Some(which), Some(pos)) => requests.intents.push(Intent::SetCursor {
                view,
                which,
                at: time.time_of(pos.x),
            }),
            (Some(_), None) => {}
            (None, _) => {
                let dx = response.drag_delta().x;
                if dx != 0.0 {
                    requests.intents.push(Intent::Pan {
                        view,
                        shift: saturating_nanos(time.shift_for(dx)),
                    });
                }
            }
        }
    }
    let shift = ui.input(|input| input.modifiers.shift);
    if response.hovered() && !(values && shift) {
        let scroll = ui.input(|input| {
            if values {
                input.smooth_scroll_delta.y + input.smooth_scroll_delta.x
            } else {
                input.smooth_scroll_delta.y
            }
        });
        if let (true, Some(pointer)) = (scroll != 0.0, response.hover_pos()) {
            requests.intents.push(Intent::Zoom {
                view,
                factor: (-f64::from(scroll) * ZOOM_PER_POINT).exp(),
                around: time.time_of(pointer.x),
            });
        }
    }
}

/// Returns whether a cursor is being dragged by `response`: its press began on a
/// placed cursor's line.
pub(super) fn grabbed(ui: &egui::Ui, response: &egui::Response) -> bool {
    ui.memory(|memory| {
        memory
            .data
            .get_temp::<Option<CursorId>>(response.id.with("grab"))
    })
    .flatten()
    .is_some()
}

/// Returns the placed cursor whose line is within [`GRAB_DISTANCE`] of screen
/// `x`, the nearest when both are.
fn nearest_cursor(cursors: &Cursors, time: &TimeScale, x: f32) -> Option<CursorId> {
    [CursorId::A, CursorId::B]
        .into_iter()
        .filter_map(|which| {
            let distance = (time.x_of(cursors.get(which)?) - x).abs();
            (distance <= GRAB_DISTANCE).then_some((which, distance))
        })
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .map(|(which, _)| which)
}

/// Returns `nanos` rounded to a whole number, saturating at the `i64` range.
// `as` saturates for floats, which is the intent here.
#[allow(clippy::cast_possible_truncation)]
fn saturating_nanos(nanos: f64) -> i64 {
    nanos.round() as i64
}
