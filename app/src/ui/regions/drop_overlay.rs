//! # Drop Overlay
//!
//! While files are dragged over the window, covers it with a dimmed layer
//! and a dashed frame saying what a drop will do: "Drop to open" and how
//! many files. Dropping anywhere opens them; the overlay is only the cue.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/drop_overlay.rs` | UI regions | Arturo de los Rios | 2026-11-14 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`render`] | fn | paints the overlay while files hover over the window |
//! | [`caption`] | fn | the text for a number of hovering files |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | egui's hovered files; [`chrome::dashed_rect`], [`Icon`]; [`crate::theme`] |
//! | Used by | [`crate::app::OctantApp`] (after the regions, so it is drawn above them) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::theme;
use crate::ui::widgets::{chrome, Icon};
use eframe::egui;

/// Opacity of the dimmed layer.
const DIM: f32 = 0.88;
/// Inset of the dashed frame from the window's edge.
const FRAME_INSET: f32 = 16.0;
/// Dash and gap length of the frame.
const DASH: f32 = 8.0;
/// Corner radius of the frame's backing.
const RADIUS: u8 = theme::SHEET_RADIUS;
/// Opacity of the frame's fill.
const FRAME_FILL: f32 = 0.4;
/// Opacity of the frame's dashed outline, in the accent color.
const FRAME_STROKE: f32 = 0.8;
/// Width of the frame's dashed outline.
const FRAME_STROKE_WIDTH: f32 = 1.5;
/// How far above the frame's center the icon sits.
const ICON_ABOVE: f32 = 28.0;
/// How far below the frame's center the caption sits.
const CAPTION_BELOW: f32 = 10.0;
/// Side of the icon above the caption.
const ICON_SIDE: f32 = 32.0;

/// Paints the overlay over the whole window while files hover over it, on
/// a foreground layer above every panel.
pub(crate) fn render(ui: &egui::Ui) {
    let hovering = ui.input(|input| input.raw.hovered_files.len());
    if hovering == 0 {
        return;
    }
    let context = ui.ctx().clone();
    let screen = context.content_rect();
    egui::Area::new(egui::Id::new("drop_overlay"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .interactable(false)
        .show(&context, |ui| {
            ui.set_min_size(screen.size());
            paint(ui, screen, hovering);
        });
    context.request_repaint();
}

/// Paints the dimmed layer, the dashed frame, the icon and the caption.
fn paint(ui: &egui::Ui, screen: egui::Rect, hovering: usize) {
    let palette = theme::active_palette(ui.ctx());
    let painter = ui.painter();
    painter.rect_filled(screen, 0.0, palette.app_background.gamma_multiply(DIM));
    let frame = screen.shrink(FRAME_INSET);
    painter.rect_filled(
        frame,
        RADIUS,
        palette.surface_overlay.gamma_multiply(FRAME_FILL),
    );
    let stroke = egui::Stroke::new(
        FRAME_STROKE_WIDTH,
        palette.accent.gamma_multiply(FRAME_STROKE),
    );
    chrome::dashed_rect(painter, frame, stroke, DASH);
    let center = frame.center();
    Icon::Download.paint(
        ui,
        center - egui::vec2(0.0, ICON_ABOVE),
        ICON_SIDE,
        palette.accent,
    );
    painter.text(
        center + egui::vec2(0.0, CAPTION_BELOW),
        egui::Align2::CENTER_CENTER,
        caption(hovering),
        egui::FontId::new(theme::TEXT_LEAD, theme::medium()),
        palette.text_primary,
    );
}

/// Returns the overlay's caption for `files` hovering files.
pub(crate) fn caption(files: usize) -> String {
    if files == 1 {
        "Drop to open".to_owned()
    } else {
        format!("Drop to open {files} files")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_caption_counts_the_files() {
        assert_eq!(caption(1), "Drop to open");
        assert_eq!(caption(3), "Drop to open 3 files");
    }
}
