//! # Table Scrolling
//!
//! Where a table is: its top row, moved by the wheel, the keys, the scrollbar,
//! the marked row and live data.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/table/scroll.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Look`] | struct | what the table remembers between frames: where it is, not what it holds |
//! | [`scroll_by_input`], [`scroll_by_bar`] | fn | move the top row by the wheel and the keys, and by the scrollbar |
//! | [`settle`] | fn | keeps the top row in range, on live data and on the marked row |
//! | [`paint_scrollbar`] | fn | the scrollbar |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::grid`], [`super::geometry`]; [`AppState`] (following, the marked time) |
//! | Used by | [`super`], [`super::select`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::geometry::{Geometry, ROW_HEIGHT};
use super::grid::Grid;
use crate::state::AppState;
use crate::theme;
use eframe::egui;
use octant_origin::table::RowKey;
use octant_origin::{TimeRange, Timestamp};

/// The accessible name of the scrollbar.
const SCROLLBAR_LABEL: &str = "Table scrollbar";
/// Height of the scrollbar's thumb.
const THUMB: f32 = 28.0;
/// The text scale of a wheel notch: points of scrolling that are one row.
const ROWS_PER_POINT: f32 = 1.0 / ROW_HEIGHT;

/// What the table remembers between frames: where it is, not what it holds.
#[derive(Clone, Copy, Default)]
pub(super) struct Look {
    /// The key of the top row; `None` before the first frame.
    pub(super) top: Option<RowKey>,
    /// Whether the user scrolled away from the newest row.
    detached: bool,
    /// Whether following was paused at the last frame.
    paused: bool,
    /// How far the columns are scrolled, in points.
    pub(super) scroll_x: f32,
    /// A part of a row the wheel has scrolled and not yet moved by.
    carry: f32,
    /// Where a selection began.
    pub(super) anchor: Option<RowKey>,
    /// Where it ends.
    pub(super) focus: Option<RowKey>,
    /// The marked row at the last frame.
    marked: Option<RowKey>,
    /// The first and last row drawn at the last frame.
    pub(super) shown: Option<(RowKey, RowKey)>,
}

/// Moves `look.top` by the wheel, the keys and the sideways wheel while the
/// pointer is over the table. Returns whether the top row moved.
pub(super) fn scroll_by_input(
    ui: &egui::Ui,
    geo: &Geometry,
    grid: &Grid<'_>,
    look: &mut Look,
) -> bool {
    let (delta, shift) = ui.input(|input| (input.smooth_scroll_delta, input.modifiers.shift));
    // A key pressed in a field moves its caret, not the table.
    let typing = ui.ctx().egui_wants_keyboard_input();
    let pressed = |key| !typing && ui.input(|input| input.key_pressed(key));
    let (along, across) = if shift {
        (0.0, delta.y + delta.x)
    } else {
        (delta.y, delta.x)
    };
    look.scroll_x = (look.scroll_x - across).clamp(0.0, geo.max_x);
    look.carry -= along * ROWS_PER_POINT;
    #[allow(clippy::cast_possible_truncation)]
    let mut rows = look.carry.trunc() as i64;
    {
        look.carry -= rows as f32;
    }
    let page = i64::try_from(geo.fit.saturating_sub(1).max(1)).unwrap_or(1);
    rows += if pressed(egui::Key::PageDown) {
        page
    } else {
        0
    } - if pressed(egui::Key::PageUp) { page } else { 0 };
    let merge = &grid.merge;
    let Some(top) = look.top.or_else(|| merge.first()) else {
        return false;
    };
    let target = if pressed(egui::Key::Home) {
        merge.first()
    } else if pressed(egui::Key::End) {
        grid.max_top(geo.fit)
    } else if rows > 0 {
        let ahead = merge.rows(top, usize::try_from(rows).unwrap_or(0) + 1);
        ahead.last().map(|row| row.key)
    } else if rows < 0 {
        Some(merge.back(top, usize::try_from(-rows).unwrap_or(0)))
    } else {
        None
    };
    look.top = target.or(look.top);
    target.is_some()
}

/// Moves `look.top` to the time under the scrollbar's pointer while the
/// thumb is dragged or the track clicked. Returns whether it moved.
pub(super) fn scroll_by_bar(
    ui: &mut egui::Ui,
    id: egui::Id,
    geo: &Geometry,
    grid: &Grid<'_>,
    look: &mut Look,
) -> bool {
    let bar = ui.interact(
        geo.track,
        id.with("scrollbar"),
        egui::Sense::click_and_drag(),
    );
    bar.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::ScrollBar, true, SCROLLBAR_LABEL)
    });
    let Some(pointer) = bar
        .interact_pointer_pos()
        .filter(|_| bar.is_pointer_button_down_on() || bar.clicked())
    else {
        return false;
    };
    let usable = (geo.track.height() - THUMB).max(1.0);
    let share = f64::from(((pointer.y - geo.track.top() - THUMB / 2.0) / usable).clamp(0.0, 1.0));
    let start = i128::from(grid.extent.start().as_nanos());
    let span = i128::from(grid.extent.end().as_nanos()) - start;
    #[allow(clippy::cast_possible_truncation)]
    let at = start + (span as f64 * share) as i128;
    look.top = Some(RowKey::at(Timestamp::saturating_from_nanos(at)));
    true
}

/// Settles `look` after the user's input: the top row is never past the
/// point where the last row is the bottom one, a table that follows live data
/// keeps its newest row in view, and a marked row that moved out of sight is
/// scrolled to.
pub(super) fn settle(
    look: &mut Look,
    moved: bool,
    state: &AppState,
    grid: &Grid<'_>,
    fit: usize,
) -> Option<RowKey> {
    let merge = &grid.merge;
    if moved {
        if let (Some(top), Some(limit)) = (look.top, grid.max_top(fit)) {
            if top >= limit {
                look.top = Some(limit);
                look.detached = false;
            } else {
                look.detached = true;
            }
        }
    }
    let paused = state.follow_paused();
    if look.paused && !paused {
        look.detached = false;
    }
    look.paused = paused;
    if state.follows_live_data() && !look.detached {
        look.top = grid.max_top(fit).or(look.top);
    }
    // The rows it was at may be gone: a column removed, a source moved.
    if let (Some(top), Some(limit)) = (look.top, grid.max_top(fit)) {
        look.top = Some(top.min(limit));
    }
    let marked = state.table_time().and_then(|time| merge.at_or_before(time));
    if marked != look.marked {
        look.marked = marked;
        if let Some(row) = marked {
            let seen = look
                .shown
                .is_some_and(|(first, last)| first <= row && row <= last);
            if !moved && !seen {
                let top = merge.back(row, fit / 2);
                look.top = Some(grid.max_top(fit).map_or(top, |limit| top.min(limit)));
            }
        }
    }
    marked
}

/// Returns how far down the extent `top` is, from 0 to 1.
fn thumb_share(top: RowKey, extent: &TimeRange) -> f32 {
    let start = i128::from(extent.start().as_nanos());
    let span = i128::from(extent.end().as_nanos()) - start;
    if span <= 0 {
        return 0.0;
    }
    #[allow(clippy::cast_possible_truncation)]
    let share = ((i128::from(top.time.as_nanos()) - start) as f64 / span as f64) as f32;
    share.clamp(0.0, 1.0)
}

/// Paints the scrollbar's track, and its thumb where `top` is in the `extent`.
pub(super) fn paint_scrollbar(
    painter: &egui::Painter,
    track: egui::Rect,
    (top, extent): (RowKey, &TimeRange),
    palette: &theme::Palette,
) {
    let share = thumb_share(top, extent);
    painter.rect_filled(track, 0.0, palette.plot_background);
    let usable = (track.height() - THUMB).max(0.0);
    let thumb = egui::Rect::from_min_size(
        egui::pos2(track.left() + 2.0, track.top() + usable * share),
        egui::vec2(track.width() - 4.0, THUMB.min(track.height())),
    );
    painter.rect_filled(thumb, theme::SMALL_RADIUS, palette.border_strong);
}
