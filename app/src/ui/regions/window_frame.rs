//! # Window Frame
//!
//! What the system's title bar did, now that the window has none: the
//! minimize, maximize and close buttons at the right end of the top bar, and
//! the window's edges, which resize it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/window_frame.rs` | UI regions | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`render`] | fn | shows the buttons and makes the edges resize the window; called last, over every region |
//! | [`BUTTONS_WIDTH`] | const | the width the top bar keeps free for the buttons |
//! | [`MINIMIZE`], [`MAXIMIZE`], [`RESTORE`], [`CLOSE`] | const | the buttons' names |
//! | [`edge_at`] | fn | which edge or corner of the window a point is on |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::theme`]; [`super::top_bar::window_drag_surface`]; egui viewport commands (minimize, maximize, close, resize) |
//! | Used by | [`crate::app::OctantApp`] (last region of every frame); [`super::top_bar`] (the width) |
//!
//! ## Why a layer of its own
//!
//! A dialog darkens the window and takes every click beside it. The title bar
//! of the system stayed out of that: the window could still be moved,
//! minimized and closed. So the buttons lie above the dialogs, and while one
//! is open the top bar's height moves the window from up here too.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::theme;
use eframe::egui;
use egui::viewport::ResizeDirection;

/// The size of one window button: as high as the bar.
const BUTTON: egui::Vec2 = egui::vec2(40.0, theme::TOP_BAR_HEIGHT);
/// The width of the three buttons.
pub(crate) const BUTTONS_WIDTH: f32 = 3.0 * BUTTON.x;
/// The side of a button's sign.
const SIGN: f32 = 10.0;
/// How far the front window of the restore sign lies from the back one.
const SIGN_SHIFT: f32 = 2.0;
/// How far from the window's edge a press resizes it.
const EDGE: f32 = 4.0;
/// How far along an edge its corners reach.
const CORNER: f32 = 12.0;

/// The minimize button's name.
pub(crate) const MINIMIZE: &str = "Minimize window";
/// The maximize button's name.
pub(crate) const MAXIMIZE: &str = "Maximize window";
/// The maximize button's name while the window is maximized.
pub(crate) const RESTORE: &str = "Restore window";
/// The close button's name.
pub(crate) const CLOSE: &str = "Close window";

/// Shows the window buttons over the top bar's right end, and makes the
/// window's edges resize it unless it is maximized.
pub(crate) fn render(context: &egui::Context) {
    let window = context.content_rect();
    let (maximized, fullscreen) = context.input(|input| {
        let viewport = input.viewport();
        (
            viewport.maximized.unwrap_or(false),
            viewport.fullscreen.unwrap_or(false),
        )
    });
    let bar = window.with_max_y(window.top() + theme::TOP_BAR_HEIGHT);
    let buttons = bar.with_min_x(bar.right() - BUTTONS_WIDTH);
    if context.memory(|memory| memory.top_modal_layer().is_some()) {
        area(
            context,
            "window_bar",
            bar.with_max_x(buttons.left()),
            super::top_bar::window_drag_surface,
        );
    }
    area(context, "window_buttons", buttons, |ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        ui.horizontal(|ui| {
            for sign in [Sign::Minimize, Sign::Maximize { maximized }, Sign::Close] {
                if button(ui, sign) {
                    ui.ctx().send_viewport_cmd(sign.command());
                }
            }
        });
    });
    if !maximized && !fullscreen {
        resize_edges(context, window);
    }
}

/// Shows `add` in a layer above the dialogs, at `rect`.
fn area(context: &egui::Context, name: &str, rect: egui::Rect, add: impl FnOnce(&mut egui::Ui)) {
    egui::Area::new(egui::Id::new(name))
        .order(egui::Order::Tooltip)
        .fixed_pos(rect.min)
        .default_size(rect.size())
        .constrain(false)
        .fade_in(false)
        .show(context, |ui| {
            ui.set_min_size(rect.size());
            add(ui);
        });
}

/// What a window button does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Sign {
    /// Puts the window in the taskbar.
    Minimize,
    /// Fills the screen, or goes back from that.
    Maximize {
        /// Whether the window fills the screen now.
        maximized: bool,
    },
    /// Closes the window.
    Close,
}

impl Sign {
    /// Returns the button's name.
    fn name(self) -> &'static str {
        match self {
            Self::Minimize => MINIMIZE,
            Self::Maximize { maximized: false } => MAXIMIZE,
            Self::Maximize { maximized: true } => RESTORE,
            Self::Close => CLOSE,
        }
    }

    /// Returns what a click asks of the window.
    fn command(self) -> egui::ViewportCommand {
        match self {
            Self::Minimize => egui::ViewportCommand::Minimized(true),
            Self::Maximize { maximized } => egui::ViewportCommand::Maximized(!maximized),
            Self::Close => egui::ViewportCommand::Close,
        }
    }

    /// Paints the sign in the middle of a button, in thin lines.
    fn paint(self, painter: &egui::Painter, center: egui::Pos2, color: egui::Color32) {
        let stroke = egui::Stroke::new(1.0_f32, color);
        let rect = egui::Rect::from_center_size(center, egui::Vec2::splat(SIGN));
        let square = |rect| {
            painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
        };
        match self {
            Self::Minimize => {
                painter.hline(rect.x_range(), center.y, stroke);
            }
            Self::Maximize { maximized: false } => square(rect),
            Self::Maximize { maximized: true } => {
                let front = rect
                    .with_min_y(rect.top() + SIGN_SHIFT)
                    .with_max_x(rect.right() - SIGN_SHIFT);
                square(front);
                // What shows of the window behind it.
                painter.add(egui::Shape::line(
                    vec![
                        egui::pos2(rect.left() + SIGN_SHIFT + 0.5, front.top()),
                        egui::pos2(rect.left() + SIGN_SHIFT + 0.5, rect.top() + 0.5),
                        egui::pos2(rect.right() - 0.5, rect.top() + 0.5),
                        egui::pos2(rect.right() - 0.5, front.bottom() - SIGN_SHIFT - 0.5),
                        egui::pos2(front.right(), front.bottom() - SIGN_SHIFT - 0.5),
                    ],
                    stroke,
                ));
            }
            Self::Close => {
                painter.line_segment([rect.left_top(), rect.right_bottom()], stroke);
                painter.line_segment([rect.right_top(), rect.left_bottom()], stroke);
            }
        }
    }
}

/// Shows one window button; returns whether it was clicked. Close turns red
/// under the pointer.
fn button(ui: &mut egui::Ui, sign: Sign) -> bool {
    let palette = theme::active_palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(BUTTON, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), sign.name())
    });
    let lit = response.hovered() || response.has_focus();
    let (fill, color) = match (lit, sign) {
        (false, _) => (egui::Color32::TRANSPARENT, palette.text_secondary),
        (true, Sign::Close) => (palette.error, egui::Color32::WHITE),
        (true, _) => (palette.selection_background, palette.text_primary),
    };
    ui.painter().rect_filled(rect, 0.0, fill);
    sign.paint(ui.painter(), rect.center(), color);
    response.clicked()
}

/// Makes the edges of `window` resize it, over whatever lies there.
fn resize_edges(context: &egui::Context, window: egui::Rect) {
    let Some(pointer) = context.input(|input| input.pointer.latest_pos()) else {
        return;
    };
    let Some(direction) = edge_at(window, pointer) else {
        return;
    };
    // While a button is held, something else is being dragged past the edge.
    if context.input(|input| input.pointer.any_down() && !input.pointer.any_pressed()) {
        return;
    }
    // Under the pointer only, so that the press goes to the edge alone.
    let spot = egui::Rect::from_center_size(pointer, egui::Vec2::splat(2.0 * EDGE));
    area(context, "window_edge", spot, |ui| {
        let response = ui.interact(spot, ui.id().with("resize"), egui::Sense::drag());
        let pressed = ui.input(|input| input.pointer.primary_pressed());
        if pressed && response.is_pointer_button_down_on() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
        }
    });
    context.set_cursor_icon(cursor(direction));
}

/// Returns the edge or corner of `window` that `point` is on, if any.
pub(crate) fn edge_at(window: egui::Rect, point: egui::Pos2) -> Option<ResizeDirection> {
    if !window.contains(point) || window.shrink(EDGE).contains(point) {
        return None;
    }
    let (north, south) = (
        point.y - window.top() < CORNER,
        window.bottom() - point.y < CORNER,
    );
    let (west, east) = (
        point.x - window.left() < CORNER,
        window.right() - point.x < CORNER,
    );
    Some(match (north, south, west, east) {
        (true, _, true, _) => ResizeDirection::NorthWest,
        (true, _, _, true) => ResizeDirection::NorthEast,
        (_, true, true, _) => ResizeDirection::SouthWest,
        (_, true, _, true) => ResizeDirection::SouthEast,
        (true, ..) => ResizeDirection::North,
        (_, true, ..) => ResizeDirection::South,
        (_, _, true, _) => ResizeDirection::West,
        _ => ResizeDirection::East,
    })
}

/// Returns the pointer's shape over the edge `direction`.
fn cursor(direction: ResizeDirection) -> egui::CursorIcon {
    match direction {
        ResizeDirection::North => egui::CursorIcon::ResizeNorth,
        ResizeDirection::South => egui::CursorIcon::ResizeSouth,
        ResizeDirection::East => egui::CursorIcon::ResizeEast,
        ResizeDirection::West => egui::CursorIcon::ResizeWest,
        ResizeDirection::NorthEast => egui::CursorIcon::ResizeNorthEast,
        ResizeDirection::SouthEast => egui::CursorIcon::ResizeSouthEast,
        ResizeDirection::NorthWest => egui::CursorIcon::ResizeNorthWest,
        ResizeDirection::SouthWest => egui::CursorIcon::ResizeSouthWest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edges_and_corners_of_the_window_resize_it_and_its_inside_does_not() {
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        for (x, y, expected) in [
            (1.0, 1.0, Some(ResizeDirection::NorthWest)),
            (10.0, 1.0, Some(ResizeDirection::NorthWest)),
            (400.0, 1.0, Some(ResizeDirection::North)),
            (799.0, 5.0, Some(ResizeDirection::NorthEast)),
            (1.0, 300.0, Some(ResizeDirection::West)),
            (799.0, 300.0, Some(ResizeDirection::East)),
            (2.0, 599.0, Some(ResizeDirection::SouthWest)),
            (400.0, 599.0, Some(ResizeDirection::South)),
            (795.0, 599.0, Some(ResizeDirection::SouthEast)),
            (400.0, 300.0, None),
            (6.0, 6.0, None),
            (801.0, 300.0, None),
        ] {
            assert_eq!(edge_at(window, egui::pos2(x, y)), expected, "{x} {y}");
        }
    }
}
