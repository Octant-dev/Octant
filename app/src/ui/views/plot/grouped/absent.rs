//! # What a Plot in Lanes Does Not Show
//!
//! The rows of the channels that are not in the recordings, and how many
//! channels a panel is too low for.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/grouped/absent.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`draw`] | fn | draws both |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::plan`] |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::plan::Plan;
use super::space::{LEGEND_INSET, ROW};
use crate::state::ViewId;
use crate::theme;
use crate::ui::views::plot::legend::legend_fonts;
use eframe::egui;

/// Widest the place of a missing channel is for the accessibility tree.
const ROW_WIDTH: f32 = 320.0;

/// Draws the rows of the channels missing from the recordings, in the band
/// after the last lane of `plan`, and how many channels the panel is too low for.
pub(super) fn draw(ui: &egui::Ui, plan: &Plan<'_>, view: ViewId) {
    let band = plan.geometry.bands.get(plan.lanes.len());
    let shown = band.map_or(0, |band| draw_missing(ui, plan, *band));
    draw_left_out(ui, plan, view, &plan.left_out(shown));
}

/// Says at the foot of the legend column, beside the time labels, how many
/// channels a panel too low leaves out, and under the pointer their `names`. In
/// a plot without a legend it stands above the lanes.
fn draw_left_out(ui: &egui::Ui, plan: &Plan<'_>, view: ViewId, names: &[&str]) {
    if names.is_empty() {
        return;
    }
    let palette = theme::active_palette(ui.ctx());
    let (area, body) = (plan.area, plan.geometry.body);
    let middle = if plan.columns.entries {
        body.bottom() + 13.0
    } else {
        body.top() - 10.0
    };
    let more = format!("+{} more", names.len());
    let drawn = ui.painter_at(area).text(
        egui::pos2(area.left() + LEGEND_INSET, middle),
        egui::Align2::LEFT_CENTER,
        &more,
        legend_fonts().0,
        palette.text_muted,
    );
    let response = ui.interact(
        drawn.expand(3.0),
        ui.id().with(("left_out", view)),
        egui::Sense::hover(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &more));
    response.on_hover_text(format!("No room for: {}", names.join(", ")));
}

/// Draws the rows of the channels of `plan` that are not loaded, muted, in
/// `band`. Returns how many have a place in it.
fn draw_missing(ui: &egui::Ui, plan: &Plan<'_>, band: egui::Rect) -> usize {
    let palette = theme::active_palette(ui.ctx());
    let (name_font, _) = legend_fonts();
    let painter = ui.painter_at(band);
    for (row, name) in plan.missing.iter().enumerate() {
        let centre = band.top() + plan.geometry.pad + row as f32 * ROW + ROW / 2.0;
        if centre + ROW / 2.0 > band.bottom() + 0.01 {
            return row;
        }
        painter.text(
            egui::pos2(band.left() + LEGEND_INSET, centre),
            egui::Align2::LEFT_CENTER,
            name,
            name_font.clone(),
            palette.text_muted,
        );
        let rect = egui::Rect::from_min_size(
            egui::pos2(band.left(), centre - ROW / 2.0),
            egui::vec2(band.width().min(ROW_WIDTH), ROW),
        );
        ui.interact(rect, ui.id().with(("missing", row)), egui::Sense::hover())
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, name));
    }
    plan.missing.len()
}
