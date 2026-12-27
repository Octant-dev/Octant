//! # Plot Cursor Marks
//!
//! The one drawing of the measurement cursors both ways of drawing a plot
//! share: a solid 1 pt line for each placed cursor across the plot's area,
//! and its tag, a small box with the cursor's letter. With one cursor the
//! line and tag take the theme's text color; with both, each its own color
//! (`Palette::measure`). Where the tags sit, and the one-cursor tag color,
//! are the caller's: the overlay puts them above the area with one cursor
//! and inside its bottom with both, the lanes above the lanes. A cursor
//! outside the visible range is not drawn.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/marks.rs` | UI views | Arturo de los Rios | 2026-11-18 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`draw`] | fn | draws the placed cursors' lines and tags; returns the right edge of the tags |
//! | [`Tags`], [`TagAt`] | struct, enum | where the tags go with one cursor and with both, and the one-cursor tag color |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Cursors`]; [`super::paint`]; [`crate::theme`] |
//! | Used by | [`super::overlay`], [`super::grouped`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::paint::{tint, vline, CURSOR_OPACITY, SMALL_TEXT, TAG_SIZE};
use crate::state::{CursorId, Cursors};
use crate::theme;
use eframe::egui;
use octant_origin::Timestamp;

/// Where a tag sits against the cursors' area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum TagAt {
    /// Its top this far above the area's top.
    Above(f32),
    /// Inside the area's bottom.
    Bottom,
}

/// How the tags are drawn.
#[derive(Clone, Copy, Debug)]
pub(super) struct Tags {
    /// Where they sit with one cursor placed.
    pub(super) one: TagAt,
    /// Where they sit with both placed.
    pub(super) both: TagAt,
    /// The tag's fill with one cursor placed.
    pub(super) one_fill: egui::Color32,
}

/// Draws the placed `cursors` across `area` (time to x by `x_of`), each with
/// its tag; returns the right edge of the rightmost tag drawn (the area's left
/// edge when none is).
pub(super) fn draw(
    painter: &egui::Painter,
    area: egui::Rect,
    x_of: impl Fn(Timestamp) -> f32,
    cursors: &Cursors,
    tags: Tags,
) -> f32 {
    let palette = theme::active_palette(painter.ctx());
    let both = cursors.get(CursorId::A).is_some() && cursors.get(CursorId::B).is_some();
    let one_line = tint(palette.text_primary, CURSOR_OPACITY);
    let font = egui::FontId::new(SMALL_TEXT, theme::typography::mono_medium());
    let mut right_edge = area.left();
    for (index, (which, tag)) in [(CursorId::A, "A"), (CursorId::B, "B")]
        .into_iter()
        .enumerate()
    {
        let Some(at) = cursors.get(which) else {
            continue;
        };
        let x = x_of(at);
        if x < area.left() || x > area.right() {
            continue;
        }
        let (line, fill, place) = if both {
            (palette.measure[index], palette.measure[index], tags.both)
        } else {
            (one_line, tags.one_fill, tags.one)
        };
        let top = match place {
            TagAt::Above(gap) => area.top() - gap,
            TagAt::Bottom => area.bottom() - TAG_SIZE - 2.0,
        };
        vline(painter, x, area.top(), area.bottom(), line);
        let width = painter
            .layout_no_wrap(tag.to_owned(), font.clone(), palette.plot_background)
            .size()
            .x
            + 8.0;
        let width = width.max(TAG_SIZE);
        let tag_rect = egui::Rect::from_min_size(
            egui::pos2((x - width / 2.0).round(), top),
            egui::vec2(width, TAG_SIZE),
        );
        painter.rect_filled(tag_rect, theme::SMALL_RADIUS, fill);
        painter.text(
            tag_rect.center(),
            egui::Align2::CENTER_CENTER,
            tag,
            font.clone(),
            palette.plot_background,
        );
        right_edge = right_edge.max(tag_rect.right());
    }
    right_edge
}
