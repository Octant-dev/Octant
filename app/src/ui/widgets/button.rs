//! # Buttons
//!
//! The button shapes the shell uses beside the theme's own outlined button.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/widgets/button.rs` | UI widgets | Arturo de los Rios | 2026-10-30 |
//!
//! ## Interface
//!
//! | Item | Kind | Looks like | Used by |
//! |---|---|---|---|
//! | [`icon`] | fn | bare icon, no frame | top-bar toggles |
//! | [`segments`], [`segment`] | fn | a framed switch, and one of its choices: the chosen one raised | the Selection panel, the dialogs, the timeline, the measurement table |
//! | [`row`] | fn | a line of a list to pick from, with no outline | the Connect and Align forms |
//! | [`column()`] | fn | icons above each other in a frame, at the upper right of a picture | the map, the 3D view |
//! | [`checkbox`] | fn | a square box with slightly round corners, and its label | the Selection panel, menus, the terminal |
//!
//! Each returns the `egui::Response`; the caller reacts to `clicked()` and
//! adds tooltips.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Icon`]; [`crate::theme`] |
//! | Used by | the top bar, timeline and dialog regions; the plot, XY and terminal views |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::Icon;
use crate::theme;
use eframe::egui;

/// Shows a frameless, icon-only button.
///
/// `hit_size` is the clickable square; the icon (`icon_size`) is centered in
/// it. Add a tooltip with [`egui::Response::on_hover_text`].
pub(crate) fn icon(
    ui: &mut egui::Ui,
    icon: Icon,
    hit_size: f32,
    icon_size: f32,
    tint: egui::Color32,
) -> egui::Response {
    let response = ui.add(
        egui::Button::new("")
            .frame(false)
            .min_size(egui::Vec2::splat(hit_size)),
    );
    icon.paint(ui, response.rect.center(), icon_size, tint);
    response
}

/// Side of a button in a [`column()`], points.
const SIDE: f32 = 26.0;
/// From a column to the edge of its area, points.
const EDGE: f32 = 8.0;

/// Shows the icons `all`, each with what it does, above each other at the upper
/// right of `area`, and returns the one that was pressed. An area too small for
/// them has none.
pub(crate) fn column(ui: &mut egui::Ui, area: egui::Rect, all: &[(Icon, &str)]) -> Option<Icon> {
    let palette = theme::active_palette(ui.ctx());
    let corner = area.right_top() + egui::vec2(-EDGE - SIDE, EDGE);
    let size = egui::vec2(SIDE, SIDE * all.len() as f32);
    let rect = egui::Rect::from_min_size(corner, size);
    if !area.contains_rect(rect) {
        return None;
    }
    let painter = ui.painter_at(area);
    painter.rect_filled(rect, theme::CONTROL_RADIUS, palette.panel_background);
    let edge = egui::Stroke::new(1.0, palette.separator);
    painter.rect_stroke(rect, theme::CONTROL_RADIUS, edge, egui::StrokeKind::Inside);
    let layout = egui::UiBuilder::new().max_rect(rect);
    let pressed = ui.scope_builder(layout, |ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        ui.spacing_mut().button_padding = egui::Vec2::ZERO;
        let mut pressed = None;
        for (shown, label) in all {
            let button = icon(ui, *shown, SIDE, 14.0, palette.text_secondary);
            button
                .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, *label));
            if button.on_hover_text(*label).clicked() {
                pressed = Some(*shown);
            }
        }
        pressed
    });
    pressed.inner
}

/// Shows a checkbox with `label`. egui rounds the box by the radius of a
/// button, which makes one this small a circle; here it has the radius of a
/// small part.
pub(crate) fn checkbox(ui: &mut egui::Ui, checked: &mut bool, label: &str) -> egui::Response {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        for widget in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
        ] {
            widget.corner_radius = theme::SMALL_RADIUS.into();
            // An empty box still shows its outline.
            widget.bg_stroke.width = 1.0;
        }
        ui.checkbox(checked, label)
    })
    .inner
}

/// Space between a switch's frame and its choices.
const SEGMENT_INSET: i8 = 2;
/// Space beside and above the words of a choice.
const SEGMENT_PADDING: egui::Vec2 = egui::vec2(7.0, 1.0);
/// The strength of the text color a switch's frame is filled with.
const SEGMENT_FRAME: f32 = 0.06;

/// Shows a switch: one frame around the choices `add` draws with
/// [`segment`]. They follow the direction of `ui`, or go left to right in a
/// column.
pub(crate) fn segments(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let palette = theme::active_palette(ui.ctx());
    let framed = |ui: &mut egui::Ui| {
        egui::Frame::new()
            .fill(palette.text_primary.gamma_multiply(SEGMENT_FRAME))
            .corner_radius(theme::CONTROL_RADIUS)
            .inner_margin(SEGMENT_INSET)
            .show(ui, |ui| {
                let spacing = ui.spacing_mut();
                spacing.item_spacing.x = 0.0;
                spacing.button_padding = SEGMENT_PADDING;
                spacing.interact_size.y = theme::PANEL_ROW_HEIGHT - 2.0 * f32::from(SEGMENT_INSET);
                add(ui);
            });
    };
    if ui.layout().is_horizontal() && ui.layout().main_wrap() {
        framed(ui);
    } else if ui.layout().is_horizontal() {
        // As high as a button, however high the row it is in.
        let size = egui::vec2(ui.available_width(), theme::PANEL_ROW_HEIGHT);
        ui.allocate_ui_with_layout(size, *ui.layout(), framed);
    } else {
        ui.horizontal(framed);
    }
}

/// Shows one choice of a switch: `text`, raised while `selected`, with the
/// accessible name `name`.
pub(crate) fn segment(ui: &mut egui::Ui, selected: bool, text: &str, name: &str) -> egui::Response {
    let palette = theme::active_palette(ui.ctx());
    let (color, fill, outline) = match (selected, palette.dark) {
        (true, true) => (
            palette.text_primary,
            palette.selection_background,
            egui::Color32::TRANSPARENT,
        ),
        (true, false) => (
            palette.text_primary,
            palette.plot_background,
            palette.border_strong,
        ),
        (false, _) => (
            palette.text_secondary,
            egui::Color32::TRANSPARENT,
            egui::Color32::TRANSPARENT,
        ),
    };
    let words = theme::small(text, color);
    let mut button = egui::Button::new(words)
        .corner_radius(theme::SMALL_RADIUS)
        .stroke(egui::Stroke::new(1.0_f32, outline));
    if selected {
        button = button.fill(fill);
    }
    let response = ui.add(button);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), selected, name)
    });
    response
}

/// Shows a line of a list to pick from: filled while `selected` or under the
/// pointer, never outlined, so a list does not look like a column of buttons.
pub(crate) fn row(
    ui: &mut egui::Ui,
    selected: bool,
    text: impl Into<egui::WidgetText>,
) -> egui::Response {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        for widget in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
        ] {
            widget.bg_stroke = egui::Stroke::NONE;
        }
        ui.selectable_label(selected, text.into())
    })
    .inner
}
