//! # Table Header
//!
//! The header of a table: the name of each column with its unit under it, read
//! in full wherever there is room, and the menu that takes a column out.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/table/header.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`height`] | fn | the height of a header whose names have so many lines |
//! | [`widths`] | fn | how wide the header of each column is |
//! | [`paint`] | fn | paints the header and offers each column's menu |
//! | [`COLUMN_PREFIX`], [`REMOVE_LABEL`] | const | what each header's accessible name starts with, and the one item of its menu |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::grid`], [`super::geometry`]; [`crate::ui::widgets::line`]; [`crate::theme`] |
//! | Used by | [`super`] |
//!
//! ## Design
//!
//! The names stand on one line while all of them fit beside each other. When they
//! do not, those of several words take two, broken where the two are most alike in
//! width, and the header is a line higher. A name that has no room even so ends
//! in `…`, and the pointer over it says the whole of it.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::columns::PAD;
use super::geometry::Geometry;
use super::grid::{Column, Grid, TIME_HEADER};
#[cfg(test)]
use super::seen;
use crate::requests::Requests;
use crate::state::{Intent, ViewId};
use crate::theme;
use crate::ui::widgets::line::{on_two_lines, shortened, text_width};
use eframe::egui;
use std::sync::Arc;

/// What a column's accessible name starts with: `Column: pressure [bar]`.
pub(crate) const COLUMN_PREFIX: &str = "Column: ";
/// The one item of a column's menu.
pub(crate) const REMOVE_LABEL: &str = "Remove from view";
/// The height of a line of a name.
const NAME_LINE: f32 = 13.0;
/// From the bottom of the header to the middle of the units.
const UNIT_RISE: f32 = 12.0;
/// From the bottom of the header to the bottom of the names.
const NAME_RISE: f32 = 20.0;
/// Space over the names.
const ABOVE: f32 = 7.0;

/// Returns the height of a header whose names have `lines` lines.
pub(super) fn height(lines: usize) -> f32 {
    let names = NAME_LINE * lines as f32;
    ABOVE + names + NAME_RISE
}

/// The letters of the names and of the units.
fn fonts() -> (egui::FontId, egui::FontId) {
    (
        egui::FontId::proportional(theme::TEXT_LABEL),
        egui::FontId::proportional(theme::TEXT_CAPTION),
    )
}

/// Returns how wide `name` is on two lines, broken at the space that leaves the
/// wider of them narrowest; on one, if it is one word.
fn folded(name: &str, width: impl Fn(&str) -> f32) -> f32 {
    let halves = name.match_indices(' ').map(|(at, _)| name.split_at(at));
    let halves = halves.map(|(one, other)| width(one).max(width(other.trim_start())));
    halves.reduce(f32::min).unwrap_or_else(|| width(name))
}

/// Returns how wide the name or the unit of each column of `grid` is, whichever
/// is wider, when the names may take `lines` lines.
pub(super) fn widths(ui: &egui::Ui, grid: &Grid<'_>, lines: usize) -> Vec<f32> {
    let (name_font, unit_font) = fonts();
    let painter = ui.painter();
    let columns = grid.columns.iter().map(|column| {
        let width = |text: &str| text_width(painter, text, &name_font);
        let name = if lines > 1 {
            folded(&column.label, width)
        } else {
            width(&column.label)
        };
        let unit = column.unit.as_deref();
        let unit = unit.map_or(0.0, |unit| text_width(painter, unit, &unit_font));
        // Whole points, so that rounding never cuts the last letter.
        name.max(unit).ceil() + 1.0
    });
    columns.collect()
}

/// Lays `text` out in `width` points on at most `lines` lines, `align`ed, and
/// ends it in `…` where it has no room.
fn lay_out(
    painter: &egui::Painter,
    (text, font, color): (&str, egui::FontId, egui::Color32),
    (width, lines, align): (f32, usize, egui::Align),
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, width);
    job.halign = align;
    job.wrap = egui::text::TextWrapping {
        max_width: width.max(0.0),
        max_rows: lines,
        break_anywhere: lines == 1,
        overflow_character: Some('\u{2026}'),
    };
    painter.layout_job(job)
}

/// Paints the name of a column and its `unit` under it, `align`ed in `cell`
/// with the space of a cell's text at both sides. Returns where the letters of
/// the name are, and whether it was cut.
fn paint_head(
    painter: &egui::Painter,
    (cell, lines): (egui::Rect, usize),
    align: egui::Align,
    (label, unit): (&str, Option<&str>),
    (color, muted): (egui::Color32, egui::Color32),
) -> (egui::Rect, bool) {
    let (name_font, unit_font) = fonts();
    let inner = cell.shrink2(egui::vec2(PAD, 0.0));
    // A galley hangs from the side it is aligned to.
    let x = if align == egui::Align::Max {
        inner.right()
    } else {
        inner.left()
    };
    if let Some(unit) = unit {
        let galley = lay_out(painter, (unit, unit_font, muted), (inner.width(), 1, align));
        let top = cell.bottom() - UNIT_RISE - galley.size().y / 2.0;
        painter.galley(egui::pos2(x, top), galley, muted);
    }
    let lay_out_name = |name: &str| {
        let room = (inner.width(), lines, align);
        lay_out(painter, (name, name_font.clone(), color), room)
    };
    let mut galley = lay_out_name(label);
    // A name that is cut keeps its source: two columns may differ in it alone.
    let kept = if !galley.elided {
        None
    } else if lines == 1 {
        shortened(painter, label, &name_font, inner.width())
    } else {
        on_two_lines(painter, label, &name_font, inner.width())
    };
    if let Some(kept) = &kept {
        galley = lay_out_name(kept);
    }
    let at = egui::pos2(x, cell.bottom() - NAME_RISE - galley.size().y);
    let (text, cut) = (
        galley.rect.translate(at.to_vec2()),
        galley.elided || kept.is_some(),
    );
    painter.galley(at, galley, color);
    (text, cut)
}

/// Paints the header of the table `view`: the time column's and each column's
/// in sight, with a menu on a channel's.
pub(super) fn paint(
    ui: &mut egui::Ui,
    geo: &Geometry,
    grid: &Grid<'_>,
    scroll_x: f32,
    view: ViewId,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    let head = geo.head;
    let clip = egui::Rect::from_min_max(egui::pos2(head.left() + geo.time, head.top()), head.max);
    let painter = ui.painter_at(head);
    painter.rect_filled(head, 0.0, palette.plot_background);
    painter.hline(
        head.x_range(),
        head.bottom(),
        egui::Stroke::new(1.0_f32, palette.separator),
    );
    for (index, across) in geo.in_sight(scroll_x) {
        let column = &grid.columns[index];
        let cell = egui::Rect::from_x_y_ranges(across, head.y_range());
        let color = if column.channel.is_some() {
            palette.text_secondary
        } else {
            palette.text_muted
        };
        let (text, cut) = paint_head(
            &ui.painter_at(cell.intersect(clip)),
            (cell, geo.lines),
            egui::Align::Max,
            (&column.label, column.unit.as_deref()),
            (color, palette.text_muted),
        );
        #[cfg(test)]
        seen::HEADED.with(|headed| {
            headed.borrow_mut().push(seen::Headed {
                name: column.name(),
                cell,
                text,
                cut,
            });
        });
        let whole = !cut && text.left() >= clip.left() && text.right() <= clip.right();
        let place = (cell.intersect(clip), index);
        column_menu(ui, place, (column, whole), view, requests);
    }
    // The time column's header stays over the columns.
    let time = egui::Rect::from_min_size(head.min, egui::vec2(geo.time, head.height()));
    painter.rect_filled(time, 0.0, palette.plot_background);
    ui.interact(
        time,
        ui.id().with(("table_time_header", view)),
        egui::Sense::hover(),
    )
    .widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Other,
            true,
            format!("{COLUMN_PREFIX}{TIME_HEADER}"),
        )
    });
    paint_head(
        &painter,
        (time, 1),
        egui::Align::Min,
        ("Time", Some("s")),
        (palette.text_secondary, palette.text_muted),
    );
}

/// Makes the header of `column`, the one at `index` whose part in sight is
/// `cell`, say its name under the pointer unless the `whole` of it is in sight,
/// and offer to remove its channel from the table `view`.
fn column_menu(
    ui: &egui::Ui,
    (cell, index): (egui::Rect, usize),
    (column, whole): (&Column<'_>, bool),
    view: ViewId,
    requests: &mut Requests,
) {
    let response = ui.interact(
        cell,
        ui.id().with(("table_header", view, index)),
        egui::Sense::click(),
    );
    let name = format!("{COLUMN_PREFIX}{}", column.name());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, &name));
    let response = if whole {
        response
    } else {
        response.on_hover_text(column.name())
    };
    response.context_menu(|ui| {
        if ui.button(REMOVE_LABEL).clicked() {
            requests.intents.push(Intent::SetChannelInView {
                view,
                channel: column.id.clone(),
                shown: false,
            });
            ui.close();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_of_several_words_is_folded_where_its_halves_are_most_alike() {
        let width = |text: &str| text.chars().count() as f32;
        let folded = |name: &str| folded(name, width);
        // "Main engine 1" over "chamber temperature".
        assert!((folded("Main engine 1 chamber temperature") - 19.0).abs() < 0.01);
        assert!((folded("Dynamic pressure") - 8.0).abs() < 0.01);
        assert!((folded("Altitude") - 8.0).abs() < 0.01, "one word");
        assert!(folded("").abs() < 0.01, "no word");
    }
}
