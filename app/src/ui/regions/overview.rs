//! # Timeline overview
//!
//! The canvas under the Timeline panel's rows: everything that is open on one
//! time axis, with a ruler, a lane for each source (and, opened, a thin lane
//! for each of its channels), the events, the two cursors, the playhead and
//! the live head, and the visible range as a brush that pans and resizes it.
//!
//! The cost of a lane is its width, never its samples: for each pixel column
//! the lane asks whether the source has data there (inside its span and not
//! inside a gap that is at least a column wide) by a binary search of its
//! gaps, and the columns that agree are drawn as one rectangle. A source of 10
//! million samples paints no more than one of 10. The first version of this
//! canvas drew a rectangle for each sample and ran the GPU out of time; the
//! shape count of a frame is a tested bound.
//!
//! The overview has no state of its own: it reads [`AppState`] and pushes the
//! intents the plots push. A drag of the brush's middle is
//! [`TimeWindow::pan`], its edges [`TimeWindow::set_visible_start`] and
//! [`TimeWindow::set_visible_end`], and a drag on the empty canvas draws a new
//! range; each ends as [`Intent::SetVisibleRange`], which pauses following as
//! a plot's pan does. Whether a source's channels are opened is the canvas's
//! own, in the context's memory.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/overview.rs` | UI regions | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws the canvas in the rest of the panel and pushes [`Intent::SetVisibleRange`], [`Intent::SetCursor`] and the intents of a click on an event |
//! | [`min_height`] | fn | the height that keeps one lane for each of four sources visible |
//! | [`OVERVIEW_LABEL`], [`BRUSH_LABEL`], [`BRUSH_START_LABEL`], [`BRUSH_END_LABEL`] | const | the accessible names of the canvas, the brush and its two edges |
//! | [`Cell`], [`Run`], [`classify`], [`runs`] | enum, struct, fn | what a lane has in each pixel column, and the columns that agree |
//! | [`Lane`] | struct | the time columns and gaps of a source or a channel, as a lane reads them |
//! | [`Drag`], [`brush_range`] | enum, fn | which part of the brush a drag holds and the range it asks for |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`] (sources, the time window, cursors, playhead, alerts); [`TimeScale`]; [`crate::state::align`]; [`super::source_explorer::events::go_to`]; [`crate::theme`] |
//! | Used by | [`super::timeline::render`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::requests::Requests;
use crate::state::{align, AppState, CursorId, Intent, Source};
use crate::theme;
use crate::ui::traces;
use crate::ui::traces::{small_trace, trace_extent};
use crate::ui::views::plot::events::clusters;
use crate::ui::views::plot::scale::TimeScale;
use crate::ui::views::plot::{alert_marks, text};
use crate::ui::widgets::line::{elided, elided_middle, is_cut, text_width};
use crate::ui::widgets::scroll;
use eframe::egui;
use octant_origin::{
    Channel, ChannelKind, Samples, TimeRange, TimeWindow, Timestamp, MIN_VISIBLE_SPAN,
};
use std::sync::Arc;

/// The canvas's accessible name.
pub(crate) const OVERVIEW_LABEL: &str = "Timeline overview";
/// The brush's accessible name: it is the visible range.
pub(crate) const BRUSH_LABEL: &str = "Range brush";
/// The accessible name of the brush's left edge.
pub(crate) const BRUSH_START_LABEL: &str = "Range brush start";
/// The accessible name of the brush's right edge.
pub(crate) const BRUSH_END_LABEL: &str = "Range brush end";
/// The accessible name of the button that opens a source's channel lanes.
pub(crate) const OPEN_PREFIX: &str = "Show the channels of ";
/// The accessible name of the button that closes them.
pub(crate) const CLOSE_PREFIX: &str = "Hide the channels of ";

/// The height of the ruler.
const RULER_HEIGHT: f32 = 18.0;
/// The height of a source's lane.
const LANE_HEIGHT: f32 = 16.0;
/// The most a source's lane grows to when the timeline has room.
const LANE_MAX_HEIGHT: f32 = 72.0;
/// The height from which a lane also names the channel it draws.
const NAMED_FROM: f32 = 30.0;
/// The height of a channel's thin lane.
const CHANNEL_HEIGHT: f32 = 12.0;
/// The gap under a lane.
const LANE_GAP: f32 = 3.0;
/// The width of the gutter where the lanes are named.
const GUTTER: f32 = 130.0;
/// Where the name of a lane begins in the gutter, right of its triangle.
const NAME_AT: f32 = 14.0;
/// The size of the name of a channel's thin lane.
const CHANNEL_NAME: f32 = 9.0;
/// The room between a tick of the ruler and its label.
const LABEL_GAP: f32 = 3.0;
/// The room right of the canvas.
const RIGHT_PAD: f32 = 12.0;
/// The width of a brush edge's handle.
const HANDLE: f32 = 8.0;
/// How near, in points, a click or the pointer must be to an event's tick.
const TICK_REACH: f32 = 4.0;
/// The sources the canvas keeps a lane visible for before it scrolls.
const LANES_KEPT: f32 = 4.0;
/// The room the canvas keeps above its lanes.
const TOP_PAD: f32 = 2.0;
/// A drag shorter than this, in points, draws no new range.
const MIN_DRAW: f32 = 3.0;
/// The fill of a lane over its span.
const FILL_ALPHA: f32 = 0.55;
/// The same under a channel's outline.
const UNDER_ALPHA: f32 = 0.03;
/// The strength of a lane's own background.
const LANE_ALPHA: f32 = 0.14;
/// The strength of a channel's outline: the lanes are a map, not a plot.
const OUTLINE_ALPHA: f32 = 0.7;
/// The fill of the visible range.
const BRUSH_ALPHA: f32 = 0.06;
/// The room between a lane's edge and the outline in it.
const OUTLINE_PAD: f32 = 3.0;

/// What a lane has in a pixel column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Cell {
    /// Nothing: before the first sample or after the last.
    Empty,
    /// A gap the source's samples leave, at least a column wide.
    Gap,
    /// Data.
    Filled,
}

/// Columns `from..to` of a lane that all have `cell`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Run {
    /// The first column.
    pub(crate) from: usize,
    /// The column after the last.
    pub(crate) to: usize,
    /// What they have.
    pub(crate) cell: Cell,
}

/// A time column and the gaps of the channel that holds it.
type Column<'a> = (Samples<'a, Timestamp>, &'a [(Timestamp, Timestamp)]);

/// The data a lane reads: one entry for each distinct time column of the
/// source (or the channel's own), each with its gaps, and the offset the
/// views show it by.
pub(crate) struct Lane<'a> {
    /// The time columns, sorted, each with the gaps of its channel.
    pub(crate) columns: Vec<Column<'a>>,
    /// How far later than recorded the views show it.
    pub(crate) offset_ns: i64,
}

impl<'a> Lane<'a> {
    /// Returns the lane of one channel.
    pub(crate) fn of_channel(channel: &'a Channel, offset_ns: i64) -> Self {
        Self {
            columns: vec![(channel.times(), channel.gaps())],
            offset_ns,
        }
    }

    /// Returns the lane of a source: the distinct time columns of its
    /// channels, each once however many channels share it.
    pub(crate) fn of_source(source: &'a Source) -> Self {
        let mut columns: Vec<Column<'a>> = Vec::new();
        for channel in &source.channels {
            let times = channel.times();
            if times.is_empty() || columns.iter().any(|(held, _)| held.shares_storage(&times)) {
                continue;
            }
            columns.push((times, channel.gaps()));
        }
        Self {
            columns,
            offset_ns: source.offset_ns,
        }
    }
}

/// Returns what `lane` has in each of `columns` pixel columns laid over
/// `scale` from x `left`. The work is the number of columns and the log of
/// the gaps: never the samples.
pub(crate) fn classify(lane: &Lane<'_>, scale: &TimeScale, left: f32, columns: usize) -> Vec<Cell> {
    let column_nanos = i128::from(scale.nanos_per_point());
    (0..columns)
        .map(|column| {
            // Column `column` as a range of the source's own times.
            let x = left + column as f32;
            let own = |x: f32| align::to_own(scale.time_of(x), lane.offset_ns);
            let (low, middle, high) = (own(x), own(x + 0.5), own(x + 1.0));
            let mut cell = Cell::Empty;
            for (times, gaps) in &lane.columns {
                let (Some(&first), Some(&last)) = (times.first(), times.last()) else {
                    continue;
                };
                if high < first || low > last {
                    continue;
                }
                let at = gaps.partition_point(|gap| gap.0 <= middle);
                let wide_gap = at
                    .checked_sub(1)
                    .and_then(|index| gaps.get(index))
                    .is_some_and(|gap| {
                        middle < gap.1
                            && i128::from(gap.1.as_nanos()) - i128::from(gap.0.as_nanos())
                                >= column_nanos
                    });
                if wide_gap {
                    cell = cell.max(Cell::Gap);
                } else {
                    return Cell::Filled;
                }
            }
            cell
        })
        .collect()
}

/// Returns `cells` as runs of columns that agree, in order, leaving out the
/// empty ones.
pub(crate) fn runs(cells: &[Cell]) -> Vec<Run> {
    let mut found: Vec<Run> = Vec::new();
    let mut start = 0;
    for index in 1..=cells.len() {
        if index == cells.len() || cells[index] != cells[start] {
            if cells[start] != Cell::Empty {
                found.push(Run {
                    from: start,
                    to: index,
                    cell: cells[start],
                });
            }
            start = index;
        }
    }
    found
}

/// Which part of the brush a drag holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Drag {
    /// The middle: the range moves.
    Body,
    /// The left edge.
    Start,
    /// The right edge.
    End,
    /// The empty canvas: a new range from where the press began.
    New(Timestamp),
}

/// Returns the visible range a drag of `drag` asks for, or `None` while it
/// asks for nothing: the same arithmetic as the plots' pan and the window's
/// own edges. `to` is the time under the pointer and `shift` the nanoseconds
/// a middle drag moves the range this frame.
pub(crate) fn brush_range(
    window: &TimeWindow,
    drag: Drag,
    to: Timestamp,
    shift: i64,
) -> Option<octant_origin::TimeRange> {
    let mut next = window.clone();
    match drag {
        Drag::Body => next.pan(shift),
        Drag::Start => next.set_visible_start(to),
        Drag::End => next.set_visible_end(to),
        Drag::New(from) => next.set_visible(from.min(to)..=from.max(to)),
    }
    let range = next.visible().clone();
    let span = range.end().duration_since(*range.start());
    (span >= MIN_VISIBLE_SPAN).then_some(range)
}

/// What a test reads of what a frame drew.
#[cfg(test)]
pub(crate) mod drawn {
    use std::cell::Cell;

    thread_local! {
        /// The shapes the overview has painted since the last call.
        static SHAPES: Cell<usize> = const { Cell::new(0) };
    }

    /// Counts one more shape.
    pub(super) fn count() {
        SHAPES.with(|shapes| shapes.set(shapes.get() + 1));
    }

    /// Returns the shapes painted since the last call, and starts again.
    pub(crate) fn take() -> usize {
        SHAPES.with(|shapes| shapes.replace(0))
    }
}

/// The painter every shape of the canvas goes through, so that a test can
/// count them.
struct Pen(egui::Painter);

impl Pen {
    /// Makes a pen of `painter`.
    fn new(painter: egui::Painter) -> Self {
        Self(painter)
    }

    /// Counts a shape drawn.
    fn counted() {
        #[cfg(test)]
        drawn::count();
    }

    /// Fills `rect`.
    fn rect(&self, rect: egui::Rect, color: egui::Color32) {
        Self::counted();
        self.0.rect_filled(rect, 0.0, color);
    }

    /// Fills `rect` and draws its outline, with slightly round corners.
    fn frame(&self, rect: egui::Rect, fill: egui::Color32, stroke: egui::Stroke) {
        Self::counted();
        self.0.rect(
            rect,
            theme::SMALL_RADIUS,
            fill,
            stroke,
            egui::StrokeKind::Inside,
        );
    }

    /// Draws a line.
    fn line(&self, from: egui::Pos2, to: egui::Pos2, stroke: egui::Stroke) {
        Self::counted();
        self.0.line_segment([from, to], stroke);
    }

    /// Draws `text` aligned at `pos`.
    fn text(
        &self,
        pos: egui::Pos2,
        align: egui::Align2,
        text: &str,
        size: f32,
        color: egui::Color32,
    ) {
        Self::counted();
        self.0
            .text(pos, align, text, egui::FontId::proportional(size), color);
    }

    /// Draws `galley` from `at`, the middle of its left edge.
    fn galley(&self, at: egui::Pos2, galley: Arc<egui::Galley>, color: egui::Color32) {
        Self::counted();
        let top = at.y - galley.size().y / 2.0;
        self.0.galley(egui::pos2(at.x, top), galley, color);
    }

    /// Draws a line through `points`.
    fn path(&self, points: Vec<egui::Pos2>, stroke: egui::Stroke) {
        Self::counted();
        self.0.add(egui::Shape::line(points, stroke));
    }

    /// Fills a convex polygon.
    fn polygon(&self, points: Vec<egui::Pos2>, color: egui::Color32) {
        Self::counted();
        self.0.add(egui::Shape::convex_polygon(
            points,
            color,
            egui::Stroke::NONE,
        ));
    }

    /// Hatches `rect` with faint diagonals, the `no data` look of the plots.
    fn hatch(&self, rect: egui::Rect, color: egui::Color32) {
        let stroke = egui::Stroke::new(1.0_f32, color);
        let clipped = Self::new(self.0.with_clip_rect(rect));
        let mut x = rect.left() - rect.height();
        while x < rect.right() {
            clipped.line(
                egui::pos2(x, rect.bottom()),
                egui::pos2(x + rect.height(), rect.top()),
                stroke,
            );
            x += 5.0;
        }
    }
}

/// Returns the height that keeps a lane for each of four sources visible.
pub(crate) fn min_height() -> f32 {
    TOP_PAD + RULER_HEIGHT + LANES_KEPT * (LANE_HEIGHT + LANE_GAP) + LANE_GAP
}

/// Returns the color `color` at `alpha` of its strength.
fn faded(color: egui::Color32, alpha: f32) -> egui::Color32 {
    color.gamma_multiply(alpha)
}

/// The id of the memory that says whether the channels of `source` are shown.
fn open_id(source: &str) -> egui::Id {
    egui::Id::new(("overview_open", source))
}

/// Returns whether the channel lanes of `source` are shown.
fn is_open(ctx: &egui::Context, source: &str) -> bool {
    ctx.data(|data| data.get_temp::<bool>(open_id(source)))
        .unwrap_or(false)
}

/// One row of the canvas.
struct Row<'a> {
    /// The source it belongs to.
    source: &'a Source,
    /// The channel, for a channel's thin lane.
    channel: Option<&'a Channel>,
    /// The number channel its lane draws the outline of, if any.
    outline: Option<&'a Channel>,
    /// Its top, from the top of the lanes.
    top: f32,
    /// Its height.
    height: f32,
}

/// Returns the number channel the lane of `source` draws: the first one the
/// active view shows, else the source's first.
fn outlined<'a>(state: &AppState, source: &'a Source) -> Option<&'a Channel> {
    let shown = state.views().active().kind.channels().unwrap_or_default();
    let numbers = || {
        let channels = source.channels.iter();
        channels.filter(|channel| channel.kind() == ChannelKind::Number && channel.is_numeric())
    };
    shown
        .iter()
        .find_map(|id| numbers().find(|channel| channel.id() == id))
        .or_else(|| numbers().next())
}

/// Returns the height of each source's lane in a view `room` high: what the
/// opened channel lanes leave, shared out, between [`LANE_HEIGHT`] and
/// [`LANE_MAX_HEIGHT`].
fn lane_height(state: &AppState, ctx: &egui::Context, room: f32) -> f32 {
    let mut left = room - LANE_GAP;
    let mut lanes = 0.0_f32;
    for source in state.sources() {
        lanes += 1.0;
        left -= LANE_GAP;
        if is_open(ctx, &source.name) {
            let channels = source.channels.len() as f32;
            left -= channels * (CHANNEL_HEIGHT + 1.0) + LANE_GAP;
        }
    }
    (left / lanes.max(1.0))
        .floor()
        .clamp(LANE_HEIGHT, LANE_MAX_HEIGHT)
}

/// Returns the rows of the canvas in a view `room` high, in order, and the
/// height they take.
fn rows<'a>(state: &'a AppState, ctx: &egui::Context, room: f32) -> (Vec<Row<'a>>, f32) {
    let mut rows = Vec::new();
    let high = lane_height(state, ctx, room);
    let mut top = LANE_GAP;
    for source in state.sources() {
        rows.push(Row {
            source,
            channel: None,
            outline: outlined(state, source),
            top,
            height: high,
        });
        top += high + LANE_GAP;
        if is_open(ctx, &source.name) {
            for channel in &source.channels {
                rows.push(Row {
                    source,
                    channel: Some(channel),
                    outline: None,
                    top,
                    height: CHANNEL_HEIGHT,
                });
                top += CHANNEL_HEIGHT + 1.0;
            }
            top += LANE_GAP;
        }
    }
    (rows, top)
}

/// An event's tick, as the pointer can find it.
struct Tick {
    /// Its screen x.
    x: f32,
    /// The lane's vertical range on screen.
    y: egui::Rangef,
    /// The time to go to.
    at: Timestamp,
    /// What the hover says.
    text: String,
}

/// Where the parts of the canvas lie.
struct Layout {
    /// The whole canvas, gutter included.
    outer: egui::Rect,
    /// The ruler along the top.
    ruler: egui::Rect,
    /// What the lanes scroll in.
    lanes_view: egui::Rect,
    /// The canvas proper: the time axis' x range over the ruler and lanes.
    canvas: egui::Rect,
}

impl Layout {
    /// Takes the rest of `ui` for the canvas.
    fn of(ui: &mut egui::Ui) -> Self {
        let height = ui.available_height().max(min_height());
        let (outer, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), height),
            egui::Sense::hover(),
        );
        let ruler = egui::Rect::from_min_size(
            outer.min + egui::vec2(0.0, TOP_PAD),
            egui::vec2(outer.width(), RULER_HEIGHT),
        );
        let lanes_view =
            egui::Rect::from_min_max(egui::pos2(outer.left(), ruler.bottom()), outer.max);
        let x_range = egui::Rangef::new(
            outer.left() + GUTTER,
            (outer.right() - RIGHT_PAD).max(outer.left() + GUTTER + 40.0),
        );
        Self {
            outer,
            ruler,
            lanes_view,
            canvas: egui::Rect::from_x_y_ranges(x_range, outer.y_range()),
        }
    }
}

/// Draws the rows in a scroll area over `layout.lanes_view` and returns where
/// the events' ticks are.
fn draw_lanes(
    ui: &mut egui::Ui,
    state: &AppState,
    layout: &Layout,
    scale: &TimeScale,
) -> Vec<Tick> {
    let (rows, content_height) = rows(state, ui.ctx(), layout.lanes_view.height());
    let mut ticks: Vec<Tick> = Vec::new();
    let lanes_view = layout.lanes_view;
    let shown = egui::ScrollArea::vertical()
        .id_salt("overview_lanes")
        .auto_shrink([false, false])
        .scroll_source(
            egui::scroll_area::ScrollSource::MOUSE_WHEEL
                | egui::scroll_area::ScrollSource::SCROLL_BAR,
        )
        .max_height(lanes_view.height())
        .show_viewport(
            &mut ui.new_child(egui::UiBuilder::new().max_rect(lanes_view)),
            |ui, _viewport| {
                ui.set_min_height(content_height.max(lanes_view.height()));
                let top = ui.min_rect().top();
                let pen = Pen::new(ui.painter_at(lanes_view));
                for row in &rows {
                    let band = egui::Rect::from_x_y_ranges(
                        layout.canvas.x_range(),
                        egui::Rangef::new(top + row.top, top + row.top + row.height),
                    );
                    if band.bottom() < lanes_view.top() || band.top() > lanes_view.bottom() {
                        continue;
                    }
                    draw_row(
                        ui,
                        (state, &pen),
                        row,
                        band,
                        (scale, layout.outer.left()),
                        &mut ticks,
                    );
                }
            },
        );
    scroll::name(ui.ctx(), &shown, "the overview");
    ticks
}

/// The brush and the canvas under it, as the pointer sees them.
struct Pointer {
    /// The empty canvas.
    canvas: egui::Response,
    /// The brush's middle.
    body: egui::Response,
    /// Its left edge.
    start: egui::Response,
    /// Its right edge.
    end: egui::Response,
    /// The brush as a rectangle.
    band: egui::Rect,
}

impl Pointer {
    /// Makes the interactions, in the order that puts the edges on top, and
    /// names them.
    fn of(ui: &mut egui::Ui, layout: &Layout, scale: &TimeScale, visible: &TimeRange) -> Self {
        let id = egui::Id::new("timeline_overview");
        let slider = |response: &egui::Response, name: &'static str| {
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Slider, true, name));
        };
        let canvas = ui.interact(
            layout.canvas,
            id.with("canvas"),
            egui::Sense::click_and_drag(),
        );
        slider(&canvas, OVERVIEW_LABEL);
        let (left, right) = (scale.x_of(*visible.start()), scale.x_of(*visible.end()));
        let band = egui::Rect::from_x_y_ranges(
            egui::Rangef::new(left, right.max(left + 1.0)),
            layout.canvas.y_range(),
        );
        let body = ui.interact(band, id.with("body"), egui::Sense::click_and_drag());
        slider(&body, BRUSH_LABEL);
        let handle = |x: f32| {
            egui::Rect::from_x_y_ranges(
                egui::Rangef::new(x - HANDLE / 2.0, x + HANDLE / 2.0),
                layout.canvas.y_range(),
            )
        };
        let start = ui.interact(handle(left), id.with("start"), egui::Sense::drag());
        slider(&start, BRUSH_START_LABEL);
        let end = ui.interact(handle(right), id.with("end"), egui::Sense::drag());
        slider(&end, BRUSH_END_LABEL);
        for response in [&start, &end] {
            if response.hovered() || response.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
        }
        if body.hovered() && !start.hovered() && !end.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        Self {
            canvas,
            body,
            start,
            end,
            band,
        }
    }

    /// Returns the range the drag in progress asks for: an edge, the middle
    /// or a new range from the empty canvas.
    fn drag(
        &self,
        ui: &egui::Ui,
        window: &TimeWindow,
        scale: &TimeScale,
        pointer: Option<egui::Pos2>,
    ) -> Option<TimeRange> {
        let to = |pointer: Option<egui::Pos2>| pointer.map(|pos| scale.time_of(pos.x));
        if self.start.dragged() {
            brush_range(window, Drag::Start, to(pointer)?, 0)
        } else if self.end.dragged() {
            brush_range(window, Drag::End, to(pointer)?, 0)
        } else if self.body.dragged() {
            // The range moves with the pointer, the way a plot's content does
            // not: right is later.
            let shift = -scale.shift_for(self.body.drag_delta().x);
            brush_range(
                window,
                Drag::Body,
                *window.visible().start(),
                saturating(shift),
            )
        } else if self.canvas.dragged() {
            let origin = ui.input(|input| input.pointer.press_origin())?;
            let pointer = pointer?;
            if (pointer.x - origin.x).abs() < MIN_DRAW {
                return None;
            }
            brush_range(
                window,
                Drag::New(scale.time_of(origin.x)),
                to(Some(pointer))?,
                0,
            )
        } else {
            None
        }
    }
}

/// Draws the canvas in the rest of the panel.
pub(crate) fn show(ui: &mut egui::Ui, state: &AppState, requests: &mut Requests) {
    let Some(window) = state.time() else {
        return;
    };
    let palette = theme::active_palette(ui.ctx());
    let layout = Layout::of(ui);
    let scale = TimeScale::new(window.extent().clone(), layout.canvas.x_range());
    draw_ruler(
        &Pen::new(ui.painter_at(layout.ruler)),
        layout.ruler,
        &scale,
        window,
        palette,
    );
    let ticks = draw_lanes(ui, state, &layout, &scale);
    let brush = Pointer::of(ui, &layout, &scale, window.visible());
    // The overlays, over the lanes.
    let over = Pen::new(ui.painter_at(egui::Rect::from_x_y_ranges(
        egui::Rangef::new(layout.outer.left(), layout.outer.right()),
        egui::Rangef::new(layout.ruler.top(), layout.outer.bottom()),
    )));
    draw_overlays(&over, state, &scale, (layout.canvas, brush.band), palette);
    // The pointer: a drag, a click, the hover over a tick.
    let pointer = ui.input(|input| input.pointer.interact_pos());
    if let Some(range) = brush.drag(ui, window, &scale, pointer) {
        requests.intents.push(Intent::SetVisibleRange(range));
    }
    let (Some(pointer), clicked) = (pointer, brush.canvas.clicked() || brush.body.clicked()) else {
        return;
    };
    let near = ticks
        .iter()
        .filter(|tick| tick.y.contains(pointer.y) && (tick.x - pointer.x).abs() <= TICK_REACH)
        .min_by(|a, b| (a.x - pointer.x).abs().total_cmp(&(b.x - pointer.x).abs()));
    if clicked {
        if let Some(tick) = near {
            crate::ui::regions::source_explorer::events::go_to(tick.at, state, requests);
        } else if layout.canvas.contains(pointer) {
            requests.intents.push(Intent::SetCursor {
                view: state.views().active().id,
                which: CursorId::A,
                at: scale.time_of(pointer.x),
            });
        }
    } else if let Some(tick) = near {
        if brush.canvas.hovered() || brush.body.hovered() {
            brush.canvas.on_hover_text_at_pointer(&tick.text);
        }
    }
}

/// Returns `nanos` rounded to a whole number, saturating at the `i64` range.
// `as` saturates for floats, which is the intent here.
#[allow(clippy::cast_possible_truncation)]
fn saturating(nanos: f64) -> i64 {
    nanos.round() as i64
}

/// Draws the ruler: a tick and a label at each round time.
fn draw_ruler(
    pen: &Pen,
    ruler: egui::Rect,
    scale: &TimeScale,
    window: &TimeWindow,
    palette: &theme::Palette,
) {
    let origin = *window.extent().start();
    for tick in scale.ticks(origin) {
        let x = scale.x_of(tick);
        let label = text::axis_seconds(tick.duration_since(origin));
        pen.line(
            egui::pos2(x, ruler.bottom() - 4.0),
            egui::pos2(x, ruler.bottom()),
            egui::Stroke::new(1.0_f32, palette.border_strong),
        );
        // Right of its tick; left of it where the ruler ends.
        let font = egui::FontId::proportional(theme::TEXT_CAPTION);
        let end = x + LABEL_GAP + text_width(&pen.0, &label, &font);
        let (x, align) = if end <= ruler.right() {
            (x + LABEL_GAP, egui::Align2::LEFT_CENTER)
        } else {
            (x - LABEL_GAP, egui::Align2::RIGHT_CENTER)
        };
        let at = egui::pos2(x, ruler.center().y - 2.0);
        pen.text(at, align, &label, theme::TEXT_CAPTION, palette.text_muted);
    }
}

/// Draws one row: its name (and, for a source, the button that opens its
/// channels), its lane and its events' ticks. Returns through `ticks` where
/// the events are.
fn draw_row(
    ui: &mut egui::Ui,
    (state, pen): (&AppState, &Pen),
    row: &Row<'_>,
    band: egui::Rect,
    (scale, gutter_left): (&TimeScale, f32),
    ticks: &mut Vec<Tick>,
) {
    let palette = theme::active_palette(ui.ctx());
    let source = row.source;
    let name_rect = egui::Rect::from_x_y_ranges(
        egui::Rangef::new(gutter_left + 2.0, band.left() - 6.0),
        band.y_range(),
    );
    draw_name(ui, pen, row, name_rect);
    // The lane.
    pen.rect(band, faded(palette.border_strong, LANE_ALPHA));
    let lane = match row.channel {
        None => Lane::of_source(source),
        Some(channel) => Lane::of_channel(channel, source.offset_ns),
    };
    let columns = band.width().floor().max(0.0);
    // The width of a lane in columns: a few thousand at most.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let columns = columns as usize;
    let cells = classify(&lane, scale, band.left(), columns);
    let alpha = if row.outline.is_some() {
        UNDER_ALPHA
    } else {
        FILL_ALPHA
    };
    let fill = faded(palette.accent, alpha);
    for run in runs(&cells) {
        let (from, to) = (band.left() + run.from as f32, band.left() + run.to as f32);
        let rect = egui::Rect::from_x_y_ranges(egui::Rangef::new(from, to), band.y_range());
        match run.cell {
            Cell::Filled => pen.rect(rect, fill),
            Cell::Gap => pen.hatch(rect, faded(palette.text_primary, 0.18)),
            Cell::Empty => {}
        }
    }
    if let Some(channel) = row.outline {
        let color = state
            .display(channel.id())
            .map_or(palette.text_secondary, |display| palette.channel(display));
        let x = band.x_range();
        let time = scale.time_of(x.min)..=scale.time_of(x.max);
        let kept = traces::kept_traces(ui.ctx(), ("overview", channel.id()));
        let asked = traces::Asked {
            channel,
            offset_ns: source.offset_ns,
            live: state.live_id_of(channel.id()),
        };
        let trace = kept.visible_points(&[asked], &time, columns).swap_remove(0);
        let inside = band.shrink2(egui::vec2(0.0, OUTLINE_PAD));
        let extent = trace_extent(&trace).unwrap_or_default();
        for line in small_trace(&trace, inside, (*time.start(), *time.end()), extent) {
            pen.path(
                line,
                egui::Stroke::new(1.0_f32, faded(color, OUTLINE_ALPHA)),
            );
        }
    }
    let alerts = state.alerts().of_source(&source.name);
    let own = row.channel.map(octant_origin::Channel::id);
    let alerts = alerts.filter(|alert| own.is_none_or(|own| alert.is_of(own)));
    let alerts = alerts.map(|alert| (alert, source.offset_ns));
    for (line, mark) in alert_marks::marks(alerts, scale, band) {
        pen.rect(line, mark.color(palette));
    }
    if row.channel.is_none() {
        draw_marks(pen, source, band, scale, ticks);
    }
}

/// Draws the name of `row` in `name_rect`: for a source the triangle and its
/// file, a button that opens or closes its channel lanes; for a channel its
/// label.
fn draw_name(ui: &mut egui::Ui, pen: &Pen, row: &Row<'_>, name_rect: egui::Rect) {
    let palette = theme::active_palette(ui.ctx());
    let source = row.source;
    let left = name_rect.left() + NAME_AT;
    let room = name_rect.right() - left;
    match row.channel {
        None => {
            let open = is_open(ui.ctx(), &source.name);
            let button = ui.interact(
                egui::Rect::from_min_size(
                    name_rect.min,
                    egui::vec2(name_rect.width(), name_rect.height()),
                ),
                egui::Id::new(("overview_disclosure", &source.name)),
                egui::Sense::click(),
            );
            let name = if open {
                format!("{CLOSE_PREFIX}{}", source.file)
            } else {
                format!("{OPEN_PREFIX}{}", source.file)
            };
            button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
            if button.clicked() {
                ui.ctx()
                    .data_mut(|data| data.insert_temp(open_id(&source.name), !open));
            }
            // With room, the channel of the outline under the file.
            let named = row.outline.filter(|_| row.height >= NAMED_FROM);
            let y = name_rect.center().y - if named.is_some() { 7.0 } else { 0.0 };
            if let Some(channel) = named {
                let font = egui::FontId::proportional(theme::TEXT_CAPTION);
                let color = palette.text_muted;
                let label = elided(&pen.0, channel.label(), &font, color, room);
                pen.galley(egui::pos2(left, y + 14.0), label, color);
            }
            let font = egui::FontId::proportional(theme::TEXT_LABEL);
            let file = elided_middle(&pen.0, &source.file, &font, palette.text_secondary, room);
            if is_cut(&file, &source.file) {
                button.on_hover_text(&source.file);
            }
            pen.galley(egui::pos2(left, y), file, palette.text_secondary);
            // The disclosure triangle, drawn: the font has no glyph for one.
            let centre = egui::pos2(name_rect.left() + 5.0, y);
            let points = if open {
                vec![
                    centre + egui::vec2(-4.0, -2.5),
                    centre + egui::vec2(4.0, -2.5),
                    centre + egui::vec2(0.0, 3.0),
                ]
            } else {
                vec![
                    centre + egui::vec2(-2.5, -4.0),
                    centre + egui::vec2(-2.5, 4.0),
                    centre + egui::vec2(3.0, 0.0),
                ]
            };
            pen.polygon(points, palette.text_secondary);
        }
        Some(channel) => {
            let font = egui::FontId::proportional(CHANNEL_NAME);
            let label = elided(&pen.0, channel.label(), &font, palette.text_muted, room);
            let at = egui::pos2(left, name_rect.center().y);
            pen.galley(at, label, palette.text_muted);
        }
    }
}

/// Draws the live head and the events' ticks on the lane of `source` in
/// `band`, and records where the ticks are in `ticks`.
fn draw_marks(
    pen: &Pen,
    source: &Source,
    band: egui::Rect,
    scale: &TimeScale,
    ticks: &mut Vec<Tick>,
) {
    let palette = theme::active_palette(pen.0.ctx());
    // The live head, and the events, on the source's own lane.
    if source.is_live() {
        if let Some(span) = source.aligned_span() {
            let x = scale.x_of(*span.end());
            pen.rect(
                egui::Rect::from_x_y_ranges(egui::Rangef::new(x - 1.0, x + 1.5), band.y_range()),
                palette.ok,
            );
        }
    }
    let Some(run) = &source.run else {
        return;
    };
    let mut events: Vec<(f32, Timestamp, String)> = run
        .events()
        .into_iter()
        .map(|event| {
            let at = align::to_view(event.at, source.offset_ns);
            (scale.x_of(at), at, event.label)
        })
        .collect();
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    let xs: Vec<f32> = events.iter().map(|event| event.0).collect();
    for group in clusters(&xs) {
        let (x, at, label) = &events[group.first];
        if *x < band.left() || *x > band.right() {
            continue;
        }
        pen.line(
            egui::pos2(*x, band.top()),
            egui::pos2(*x, band.bottom()),
            egui::Stroke::new(1.5_f32, palette.event),
        );
        let text = if group.count > 1 {
            format!("{label} (+{})", group.count - 1)
        } else {
            label.clone()
        };
        ticks.push(Tick {
            x: *x,
            y: band.y_range(),
            at: *at,
            text,
        });
    }
}

/// Draws what lies over the lanes: the brush, the two cursors, the playhead.
fn draw_overlays(
    pen: &Pen,
    state: &AppState,
    scale: &TimeScale,
    (canvas, band): (egui::Rect, egui::Rect),
    palette: &theme::Palette,
) {
    // The lanes, not the ruler: a faint light in an outline.
    let band = egui::Rect::from_min_max(
        egui::pos2(band.left(), band.top() + TOP_PAD + RULER_HEIGHT),
        egui::pos2(band.right(), band.bottom() - 1.0),
    );
    pen.frame(
        band,
        faded(palette.accent, BRUSH_ALPHA),
        egui::Stroke::new(1.0_f32, palette.text_secondary),
    );
    for x in [band.left(), band.right()] {
        pen.rect(
            egui::Rect::from_center_size(egui::pos2(x, band.center().y), egui::vec2(4.0, 14.0)),
            palette.accent,
        );
    }
    let view = state.views().active().id;
    let cursors = state.cursors_for(view);
    for (which, color) in [
        (CursorId::A, palette.measure[0]),
        (CursorId::B, palette.measure[1]),
    ] {
        if let Some(at) = cursors.get(which) {
            let x = scale.x_of(at);
            if canvas.x_range().contains(x) {
                pen.line(
                    egui::pos2(x, canvas.top()),
                    egui::pos2(x, canvas.bottom()),
                    egui::Stroke::new(1.0_f32, color),
                );
            }
        }
    }
    if let Some(playhead) = state.playhead() {
        let x = scale.x_of(playhead.time);
        if canvas.x_range().contains(x) {
            pen.line(
                egui::pos2(x, canvas.top()),
                egui::pos2(x, canvas.bottom()),
                egui::Stroke::new(1.5_f32, palette.text_primary),
            );
        }
    }
}

#[cfg(test)]
mod tests;
