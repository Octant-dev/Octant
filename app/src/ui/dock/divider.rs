//! # Dock Divider
//!
//! The divider between two children of a split: a 6 pt hit band with a 1 pt
//! line, a resize cursor, and dragging that moves share from one neighbour
//! to the other. Dragging pushes [`Intent::ResizeSplit`]; the state clamps
//! and renormalizes.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/dock/divider.rs` | UI dock | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws one divider and handles its drag |
//! | [`dragged_fractions`] | fn | the shares after moving a divider by a distance: a pure function |
//! | [`DIVIDER_LABEL`] | const | the divider's accessible name |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::Divider`]; [`Requests`], [`crate::state::Intent`]; [`crate::state::layout::MIN_FRACTION`]; [`crate::theme`] |
//! | Used by | [`super::show`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::Divider;
use crate::requests::Requests;
use crate::state::layout::MIN_FRACTION;
use crate::state::{Intent, SplitAxis};
use crate::theme;
use eframe::egui;

/// A divider's accessible name.
pub(crate) const DIVIDER_LABEL: &str = "Divider";

/// Returns `fractions` with the divider after child `index` moved by `delta`
/// points of `room`: the left (upper) neighbour grows by what the right
/// (lower) one loses. Neither goes below [`MIN_FRACTION`].
pub(crate) fn dragged_fractions(
    fractions: &[f32],
    index: usize,
    delta: f32,
    room: f32,
) -> Vec<f32> {
    let mut result = fractions.to_vec();
    if room <= 0.0 || index + 1 >= result.len() {
        return result;
    }
    let most_down = -(result[index] - MIN_FRACTION).max(0.0);
    let most_up = (result[index + 1] - MIN_FRACTION).max(0.0);
    let shift = (delta / room).clamp(most_down, most_up);
    result[index] += shift;
    result[index + 1] -= shift;
    result
}

/// Draws `divider` and sends [`Intent::ResizeSplit`] while it is dragged.
pub(crate) fn show(ui: &mut egui::Ui, divider: &Divider, requests: &mut Requests) {
    let palette = theme::active_palette(ui.ctx());
    let id = egui::Id::new(("dock_divider", &divider.path, divider.index));
    let response = ui.interact(divider.rect, id, egui::Sense::drag());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, DIVIDER_LABEL));
    let active = response.hovered() || response.dragged();
    if active {
        ui.ctx().set_cursor_icon(match divider.axis {
            SplitAxis::Row => egui::CursorIcon::ResizeHorizontal,
            SplitAxis::Column => egui::CursorIcon::ResizeVertical,
        });
    }
    let stroke = egui::Stroke::new(1.0_f32, palette.border_strong);
    let painter = ui.painter_at(divider.rect);
    let center = divider.rect.center();
    // The gap between the sheets shows the divider; a line, that it is held.
    if active {
        match divider.axis {
            SplitAxis::Row => painter.vline(center.x, divider.rect.y_range(), stroke),
            SplitAxis::Column => painter.hline(divider.rect.x_range(), center.y, stroke),
        };
    }
    if response.dragged() {
        let delta = match divider.axis {
            SplitAxis::Row => response.drag_delta().x,
            SplitAxis::Column => response.drag_delta().y,
        };
        if delta != 0.0 {
            requests.intents.push(Intent::ResizeSplit {
                path: divider.path.clone(),
                fractions: dragged_fractions(
                    &divider.fractions,
                    divider.index,
                    delta,
                    divider.room,
                ),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_moves_share_between_the_neighbours() {
        let moved = dragged_fractions(&[0.5, 0.5], 0, 100.0, 1000.0);
        assert!((moved[0] - 0.6).abs() < 1e-4 && (moved[1] - 0.4).abs() < 1e-4);
        let back = dragged_fractions(&[0.5, 0.5], 0, -100.0, 1000.0);
        assert!((back[0] - 0.4).abs() < 1e-4);
        let middle = dragged_fractions(&[0.2, 0.3, 0.5], 1, 100.0, 1000.0);
        assert!((middle[0] - 0.2).abs() < 1e-4, "an outer child stays");
        assert!((middle[1] - 0.4).abs() < 1e-4 && (middle[2] - 0.4).abs() < 1e-4);
    }

    #[test]
    fn dragging_stops_at_the_minimum_and_ignores_no_room() {
        let far = dragged_fractions(&[0.5, 0.5], 0, 10_000.0, 1000.0);
        assert!((far[1] - MIN_FRACTION).abs() < 1e-4, "{far:?}");
        assert!((far.iter().sum::<f32>() - 1.0).abs() < 1e-4);
        assert_eq!(dragged_fractions(&[0.5, 0.5], 0, 50.0, 0.0), vec![0.5, 0.5]);
        assert_eq!(
            dragged_fractions(&[0.5, 0.5], 1, 50.0, 100.0),
            vec![0.5, 0.5]
        );
    }
}
