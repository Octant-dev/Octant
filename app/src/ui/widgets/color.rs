//! # Color Picker
//!
//! A compact color control: a small rounded square in the current color that
//! opens a popover with the theme's pale color sets and a custom picker. It is
//! one widget for every place a color is chosen (a line's color, a state's
//! color), so they all look and behave the same.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/widgets/color.rs` | UI widgets | Arturo de los Rios | 2026-11-18 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`color_button`] | fn | the square and its popover; returns the color picked, or a reset |
//! | [`ColorPick`] | enum | what the user did: picked a color, or went back to the default |
//! | [`SWATCH`] | const | the square's side |
//!
//! ```text
//!   ■  ← the square, in the current color
//!   ┌──────────────────────────┐
//!   │ Pastel  ■ ■ ■ ■ ■ ■ ■ ■  │
//!   │ Stone   ■ ■ ■ ■ ■ ■ ■ ■  │
//!   │ Mist    ■ ■ ■ ■ ■ ■ ■ ■  │
//!   │ Custom  [ picker ]       │
//!   │ Default color            │  ← only when a color was picked
//!   └──────────────────────────┘
//! ```
//!
//! Inside a menu the popover is a submenu (it opens beside the square and
//! keeps the menu open); elsewhere it opens below the square on a click.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`theme::palette::PALE_SETS`], [`Rgb`]; `egui`'s popup, submenu and color picker |
//! | Used by | the plot's channel and state menus ([`crate::ui::views::plot`]) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::Rgb;
use crate::theme::{self, palette};
use eframe::egui;

/// Side of the square that opens the picker.
pub(crate) const SWATCH: f32 = 14.0;
/// Side of a color in the popover's sets.
const CHOICE: f32 = 16.0;
/// Width of the sets' names, so the rows line up.
const SET_NAME: f32 = 46.0;

/// What the user did in the picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ColorPick {
    /// Chose this color.
    Set(Rgb),
    /// Went back to the default color.
    Reset,
}

/// Draws the square in `color`, named `name` for screen readers and tests,
/// and its popover. `picked` says whether the color is one the user chose,
/// which offers a way back to the default. Returns what the user did this
/// frame, if anything.
pub(crate) fn color_button(
    ui: &mut egui::Ui,
    color: egui::Color32,
    name: &str,
    picked: bool,
) -> Option<ColorPick> {
    let response = square(ui, color, name);
    let mut choice = None;
    let content = |ui: &mut egui::Ui| choices(ui, color, picked, &mut choice);
    if egui::containers::menu::is_in_menu(ui) {
        egui::containers::menu::SubMenu::new().show(ui, &response, content);
    } else {
        egui::Popup::menu(&response)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(content);
    }
    choice
}

/// Draws the square itself: the color, a hairline so a dark color shows on a
/// dark menu, and a brighter edge while hovered.
fn square(ui: &mut egui::Ui, color: egui::Color32, name: &str) -> egui::Response {
    let palette = theme::active_palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(SWATCH), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    let edge = if response.hovered() {
        palette.text_secondary
    } else {
        palette.border_strong
    };
    ui.painter().rect_filled(rect, theme::SMALL_RADIUS, color);
    ui.painter().rect_stroke(
        rect,
        theme::SMALL_RADIUS,
        egui::Stroke::new(1.0_f32, edge),
        egui::StrokeKind::Inside,
    );
    response.on_hover_text(name)
}

/// The popover's content: the pale sets, the custom picker and, for a picked
/// color, the way back to the default.
fn choices(
    ui: &mut egui::Ui,
    current: egui::Color32,
    picked: bool,
    choice: &mut Option<ColorPick>,
) {
    let palette = theme::active_palette(ui.ctx());
    let muted = |text: &str| theme::small(text, palette.text_muted);
    ui.spacing_mut().item_spacing = egui::vec2(4.0, 6.0);
    for (set, colors) in &palette::PALE_SETS {
        ui.horizontal(|ui| {
            ui.add_sized(egui::vec2(SET_NAME, CHOICE), egui::Label::new(muted(set)));
            for (index, color) in colors.iter().enumerate() {
                let fill = palette.picked(*color);
                let (rect, response) =
                    ui.allocate_exact_size(egui::Vec2::splat(CHOICE), egui::Sense::click());
                let name = format!("{set} {}", index + 1);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name)
                });
                ui.painter().rect_filled(rect, theme::SMALL_RADIUS, fill);
                if fill == current || response.hovered() {
                    ui.painter().rect_stroke(
                        rect.expand(1.5),
                        theme::SMALL_RADIUS,
                        egui::Stroke::new(1.0_f32, palette.text_primary),
                        egui::StrokeKind::Outside,
                    );
                }
                if response
                    .on_hover_text(palette::to_rgb(fill).hex())
                    .clicked()
                {
                    *choice = Some(ColorPick::Set(*color));
                    ui.close();
                }
            }
        });
    }
    ui.separator();
    ui.label(muted("Custom"));
    let mut custom = current;
    if egui::color_picker::color_picker_color32(ui, &mut custom, egui::color_picker::Alpha::Opaque)
    {
        *choice = Some(ColorPick::Set(palette::to_rgb(custom)));
    }
    if picked {
        ui.separator();
        if ui.button("Default color").clicked() {
            *choice = Some(ColorPick::Reset);
            ui.close();
        }
    }
}
