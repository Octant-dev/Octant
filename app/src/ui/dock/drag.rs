//! # Dock Drag and Drop
//!
//! Moving a view by dragging its tab. While a tab is dragged the panel under
//! the pointer shows where it would go: its tabs (the middle of the panel or
//! its tab bar), or a new panel along one of its edges (the outer quarter on
//! each side). Releasing there moves it ([`Intent::MoveView`]); releasing
//! anywhere else, or Escape, cancels. The drag is UI-only state in egui
//! memory, like the maximized panel.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/dock/drag.rs` | UI dock | Arturo de los Rios | 2026-11-18 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`begin`] | fn | starts dragging a view (a tab bar calls it when a tab's drag starts) |
//! | [`dragged`] | fn | the view being dragged, if any |
//! | [`zone`] | fn | where a drop at a point lands on a panel: a plain function of rectangles |
//! | [`preview`] | fn | the part of a panel a zone fills, as the preview shows it |
//! | [`show`] | fn | draws the preview and the dragged tab's label, and drops or cancels |
//! | [`EDGE_SHARE`] | const | how deep an edge zone reaches into a panel |
//!
//! ```text
//! ┌──────────────────────────────┐
//! │ tab bar: into the tabs       │
//! ├──────┬────────────────┬──────┤
//! │      │      Top       │      │
//! │ Left ├────────────────┤ Right│   the outer quarter on each side
//! │      │  into the tabs │      │   is an edge; the middle, the tabs
//! │      ├────────────────┤      │
//! │      │     Bottom     │      │
//! └──────┴────────────────┴──────┘
//! ```
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Dock`], [`Intent`], [`ViewId`]; [`super::Panel`], [`super::TAB_BAR_HEIGHT`]; [`crate::theme`] |
//! | Used by | [`super::show`] (the preview and the drop); [`super::tabs`] (starting a drag) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{Panel, TAB_BAR_HEIGHT};
use crate::requests::Requests;
use crate::state::{AppState, Dock, Intent, ViewId};
use crate::theme;
use eframe::egui;

/// How deep an edge zone reaches into a panel, as a share of its width or
/// height.
pub(crate) const EDGE_SHARE: f32 = 0.25;
/// Opacity of the preview's fill.
const PREVIEW_FILL: f32 = 0.12;
/// Gap between the pointer and the dragged tab's label.
const LABEL_GAP: f32 = 14.0;

/// The egui memory slot of the dragged view.
fn dragged_id() -> egui::Id {
    egui::Id::new("dock_dragged")
}

/// Starts dragging `view`.
pub(crate) fn begin(ctx: &egui::Context, view: ViewId) {
    ctx.data_mut(|data| data.insert_temp(dragged_id(), view));
}

/// Returns the view being dragged, if any.
pub(crate) fn dragged(ctx: &egui::Context) -> Option<ViewId> {
    ctx.data(|data| data.get_temp::<ViewId>(dragged_id()))
}

/// Ends the drag, dropped or not.
pub(crate) fn end(ctx: &egui::Context) {
    ctx.data_mut(|data| data.remove::<ViewId>(dragged_id()));
}

/// Returns where a drop at `point` lands on a panel at `rect`: its tabs over
/// its tab bar or in its middle, else the edge whose zone (the outer
/// [`EDGE_SHARE`] of the content) holds the point, the nearest one where two
/// overlap; `None` outside the panel.
pub(crate) fn zone(rect: egui::Rect, point: egui::Pos2) -> Option<Dock> {
    if !rect.contains(point) {
        return None;
    }
    let content = egui::Rect::from_min_max(
        egui::pos2(rect.left(), rect.top() + TAB_BAR_HEIGHT),
        rect.max,
    );
    if point.y < content.top() || content.width() <= 0.0 || content.height() <= 0.0 {
        return Some(Dock::Center);
    }
    let left = (point.x - content.left()) / content.width();
    let right = (content.right() - point.x) / content.width();
    let top = (point.y - content.top()) / content.height();
    let bottom = (content.bottom() - point.y) / content.height();
    let nearest = [
        (left, Dock::Left),
        (right, Dock::Right),
        (top, Dock::Top),
        (bottom, Dock::Bottom),
    ]
    .into_iter()
    .filter(|(share, _)| *share < EDGE_SHARE)
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .map(|(_, dock)| dock);
    Some(nearest.unwrap_or(Dock::Center))
}

/// Returns the part of a panel at `rect` that `dock` fills: the content for
/// its tabs, or the half along the edge.
pub(crate) fn preview(rect: egui::Rect, dock: Dock) -> egui::Rect {
    let content = egui::Rect::from_min_max(
        egui::pos2(rect.left(), rect.top() + TAB_BAR_HEIGHT),
        rect.max,
    );
    let half_width = content.width() / 2.0;
    let half_height = content.height() / 2.0;
    match dock {
        Dock::Center => content,
        Dock::Left => content.with_max_x(content.left() + half_width),
        Dock::Right => content.with_min_x(content.right() - half_width),
        Dock::Top => content.with_max_y(content.top() + half_height),
        Dock::Bottom => content.with_min_y(content.bottom() - half_height),
    }
}

/// While a view is dragged over `panels`: draws where it would go and its
/// tab's label by the pointer; on release over a panel, pushes the move;
/// on release elsewhere or Escape, cancels.
pub(crate) fn show(ui: &egui::Ui, panels: &[Panel], state: &AppState, requests: &mut Requests) {
    let ctx = ui.ctx();
    let Some(view) = dragged(ctx) else {
        return;
    };
    if state.views().get(view).is_none() {
        end(ctx);
        return;
    }
    let pointer = ui.input(|input| input.pointer.interact_pos());
    let target = pointer.and_then(|point| {
        panels
            .iter()
            .find_map(|panel| zone(panel.rect, point).map(|dock| (panel, dock)))
    });
    let released = ui.input(|input| input.pointer.any_released());
    let down = ui.input(|input| input.pointer.primary_down());
    if released || !down {
        if let (true, Some((panel, dock))) = (released, target) {
            requests.intents.push(Intent::MoveView {
                view,
                target: panel.active,
                dock,
            });
        }
        end(ctx);
        return;
    }
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    let palette = theme::active_palette(ctx);
    let overlay = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("dock_drag_preview"),
    ));
    if let Some((panel, dock)) = target {
        let rect = preview(panel.rect, dock).shrink(2.0);
        overlay.rect_filled(
            rect,
            theme::SHEET_RADIUS,
            palette.accent.gamma_multiply(PREVIEW_FILL),
        );
        overlay.rect_stroke(
            rect,
            theme::SHEET_RADIUS,
            egui::Stroke::new(1.0_f32, palette.accent.gamma_multiply(0.6)),
            egui::StrokeKind::Inside,
        );
    }
    if let Some(point) = pointer {
        let title = state
            .views()
            .get(view)
            .map(|view| crate::ui::views::plot::tab_title(view, state))
            .unwrap_or_default();
        let galley = overlay.layout_no_wrap(
            title,
            egui::FontId::new(theme::TEXT_BODY, theme::medium()),
            palette.text_primary,
        );
        let rect = egui::Rect::from_min_size(
            point + egui::vec2(LABEL_GAP, LABEL_GAP),
            galley.size() + egui::vec2(16.0, 8.0),
        );
        overlay.rect_filled(rect, theme::CONTROL_RADIUS, palette.panel_background_alt);
        overlay.rect_stroke(
            rect,
            theme::CONTROL_RADIUS,
            egui::Stroke::new(1.0_f32, palette.separator),
            egui::StrokeKind::Inside,
        );
        overlay.galley(
            rect.min + egui::vec2(8.0, 4.0),
            galley,
            palette.text_primary,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel() -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(400.0, 328.0))
    }

    #[test]
    fn the_outer_quarters_are_edges_and_the_middle_and_tab_bar_are_tabs() {
        let rect = panel();
        // The content starts under the 34 pt tab bar: 100..500 by 84..378.
        let at = |x: f32, y: f32| zone(rect, egui::pos2(x, y));
        assert_eq!(at(300.0, 60.0), Some(Dock::Center), "the tab bar");
        assert_eq!(at(300.0, 228.0), Some(Dock::Center), "the middle");
        assert_eq!(at(120.0, 228.0), Some(Dock::Left));
        assert_eq!(at(480.0, 228.0), Some(Dock::Right));
        assert_eq!(at(300.0, 96.0), Some(Dock::Top));
        assert_eq!(at(300.0, 370.0), Some(Dock::Bottom));
        // In a corner the nearest edge wins.
        assert_eq!(at(104.0, 120.0), Some(Dock::Left));
        assert_eq!(at(180.0, 86.0), Some(Dock::Top));
        assert_eq!(at(50.0, 228.0), None, "outside");
    }

    #[test]
    fn a_preview_fills_the_content_or_the_half_at_its_edge() {
        let rect = panel();
        let content = egui::Rect::from_min_max(egui::pos2(100.0, 84.0), egui::pos2(500.0, 378.0));
        assert_eq!(preview(rect, Dock::Center), content);
        assert_eq!(preview(rect, Dock::Left), content.with_max_x(300.0));
        assert_eq!(preview(rect, Dock::Right), content.with_min_x(300.0));
        assert_eq!(preview(rect, Dock::Top), content.with_max_y(231.0));
        assert_eq!(preview(rect, Dock::Bottom), content.with_min_y(231.0));
    }
}
