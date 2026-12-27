//! # Notices
//!
//! Messages for the user, such as why a file did not open: one framed row
//! each, with an icon in its level's color, the text, and a close button
//! that dismisses it. Shown on the welcome page under the open card, and
//! over the plot's top-right corner.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/workspace/notices.rs` | UI regions | Arturo de los Rios | 2026-11-14 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws the notices one under another; a close button pushes [`Intent::DismissNotice`]; the pointer over an Info notice pushes [`Intent::HoldNotice`], and an Info notice is drawn with the accent color and a dot, not the warning's |
//!
//! Each close button's accessible name is `Dismiss: <the notice's text>`,
//! so it is unique and says what it dismisses.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Notice`], [`NoticeLevel`], [`Intent`]; [`Requests`]; [`button::icon`], [`Icon`]; [`crate::theme`] |
//! | Used by | the welcome page and the plot page |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::requests::Requests;
use crate::state::{Intent, Notice, NoticeLevel};
use crate::theme;
use crate::ui::widgets::{button, Icon};
use eframe::egui;

/// A notice's corner radius.
const NOTICE_RADIUS: u8 = theme::SHEET_RADIUS;
/// Opacity of a notice's border, in its level's color.
const NOTICE_BORDER: f32 = 0.6;
/// Inner margin of a notice: horizontal, vertical.
const NOTICE_MARGIN: egui::Margin = egui::Margin::symmetric(10, 4);
/// Gap between notices.
const NOTICE_GAP: f32 = 8.0;

/// Draws `notices` one under another, pushing [`Intent::DismissNotice`]
/// for a close button clicked.
pub(crate) fn show(ui: &mut egui::Ui, notices: &[Notice], requests: &mut Requests) {
    for (index, notice) in notices.iter().enumerate() {
        if index > 0 {
            ui.add_space(NOTICE_GAP);
        }
        let (dismissed, hovered) = notice_row(ui, notice);
        if dismissed {
            requests.intents.push(Intent::DismissNotice(notice.id));
        } else if hovered && notice.level == NoticeLevel::Info {
            // The pointer holds an Info notice open.
            requests.intents.push(Intent::HoldNotice(notice.id));
        }
    }
}

/// Draws one notice: its icon, its text and a close button; returns whether
/// the close button was clicked and whether the pointer is over the notice.
fn notice_row(ui: &mut egui::Ui, notice: &Notice) -> (bool, bool) {
    let palette = theme::active_palette(ui.ctx());
    let tint = match notice.level {
        NoticeLevel::Error | NoticeLevel::Warning => palette.warning,
        NoticeLevel::Info => palette.accent,
    };
    let framed = egui::Frame::NONE
        .fill(palette.panel_background_alt)
        .stroke(egui::Stroke::new(
            1.0_f32,
            tint.gamma_multiply(NOTICE_BORDER),
        ))
        .corner_radius(NOTICE_RADIUS)
        .inner_margin(NOTICE_MARGIN)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if notice.level == NoticeLevel::Info {
                    // No icon: a dot in the accent color, so it is not read as
                    // a problem.
                    let (rect, _) = ui.allocate_exact_size(
                        egui::Vec2::splat(theme::ICON_SIZE),
                        egui::Sense::hover(),
                    );
                    ui.painter()
                        .circle_filled(rect.center(), theme::ICON_SIZE / 4.0, tint);
                } else {
                    Icon::Warning.show(ui, theme::ICON_SIZE, tint);
                }
                let text_width =
                    ui.available_width() - theme::PANEL_ROW_HEIGHT - ui.spacing().item_spacing.x;
                ui.allocate_ui(egui::vec2(text_width.max(0.0), 0.0), |ui| {
                    ui.add(
                        egui::Label::new(theme::body(&notice.text, palette.text_primary)).wrap(),
                    );
                });
                let close = button::icon(
                    ui,
                    Icon::Close,
                    theme::PANEL_ROW_HEIGHT,
                    theme::ICON_SIZE,
                    palette.text_muted,
                );
                let label = format!("Dismiss: {}", notice.text);
                close.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &label)
                });
                close.on_hover_text("Dismiss").clicked()
            })
            .inner
        });
    (framed.inner, framed.response.hovered())
}
