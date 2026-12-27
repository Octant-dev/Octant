//! # Notes over a View
//!
//! Words over a view, most often a picture: in the middle while there is nothing
//! to show, in a corner beside what there is, and beside the pointer.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/widgets/note.rs` | UI widgets | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`middle`] | fn | says something in the middle of an area |
//! | [`hint`] | fn | says in the middle of a view what it needs |
//! | [`corner`] | fn | says something in the lower left corner of an area |
//! | [`tip`] | fn | says something in a small box beside the pointer |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::theme`] |
//! | Used by | [`crate::ui::views::scene`], [`crate::ui::views::map`]; [`crate::ui::views::xy`] (the tip); [`crate::ui::views::table`], [`crate::ui::views::readouts`], [`crate::ui::views::alerts`] (the hint) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::theme;
use eframe::egui;

/// Lays `text` out for `area`, at least 80 points wide.
fn laid_out(
    ui: &egui::Ui,
    area: egui::Rect,
    text: &str,
    size: f32,
    color: egui::Color32,
) -> std::sync::Arc<egui::Galley> {
    let font = egui::FontId::proportional(size);
    let width = (area.width() - 32.0).max(80.0);
    ui.painter().layout(text.to_owned(), font, color, width)
}

/// Says `text` in the middle of `area`, the whole of a view that has nothing to
/// show: what it needs. Not selectable, so that it does not take the pointer
/// from the view's gestures.
pub(crate) fn hint(ui: &mut egui::Ui, area: egui::Rect, text: &str) {
    let palette = theme::active_palette(ui.ctx());
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space((area.height() / 2.0 - theme::TEXT_BODY).max(0.0));
            let words = theme::body(text, palette.text_muted);
            ui.add(egui::Label::new(words).selectable(false));
        });
    });
}

/// Says `text` over a picture, in the lower left corner of `area`.
pub(crate) fn corner(ui: &egui::Ui, area: egui::Rect, text: &str) {
    let palette = theme::active_palette(ui.ctx());
    let galley = laid_out(ui, area, text, theme::TEXT_LABEL, palette.text_primary);
    let pad = egui::vec2(8.0, 5.0);
    let size = galley.size() + pad * 2.0;
    let corner = area.left_bottom() + egui::vec2(8.0, -8.0 - size.y);
    let painter = ui.painter_at(area);
    let back = egui::Rect::from_min_size(corner, size);
    painter.rect_filled(back, 0.0, palette.panel_background);
    painter.galley(corner + pad, galley, palette.text_primary);
}

/// From the pointer to the box beside it.
const BESIDE: egui::Vec2 = egui::vec2(12.0, 12.0);

/// Says `text` in a small box beside `pointer`: below it at its right, or on
/// the other side where that would leave `area`.
pub(crate) fn tip(ui: &egui::Ui, area: egui::Rect, pointer: egui::Pos2, text: String) {
    let palette = theme::active_palette(ui.ctx());
    let canvas = ui.painter_at(area);
    let font = egui::FontId::proportional(theme::TEXT_LABEL);
    let galley = canvas.layout(text, font, palette.text_primary, f32::INFINITY);
    let size = galley.size() + egui::vec2(10.0, 6.0);
    let place = |at: f32, off: f32, size: f32, end: f32| {
        if at + off + size > end {
            at - off - size
        } else {
            at + off
        }
    };
    let corner = egui::pos2(
        place(pointer.x, BESIDE.x, size.x, area.right()),
        place(pointer.y, BESIDE.y, size.y, area.bottom()),
    );
    let back = egui::Rect::from_min_size(corner, size);
    canvas.rect_filled(back, theme::SMALL_RADIUS, palette.panel_background);
    let edge = egui::Stroke::new(1.0, palette.separator);
    canvas.rect_stroke(back, theme::SMALL_RADIUS, edge, egui::StrokeKind::Inside);
    canvas.galley(corner + egui::vec2(5.0, 3.0), galley, palette.text_primary);
}

/// Says `text` in the middle of `area`.
pub(crate) fn middle(ui: &egui::Ui, area: egui::Rect, text: &str, color: egui::Color32) {
    let galley = laid_out(ui, area, text, theme::TEXT_BODY, color);
    let at = area.center() - galley.size() * 0.5;
    ui.painter_at(area).galley(at, galley, color);
}
