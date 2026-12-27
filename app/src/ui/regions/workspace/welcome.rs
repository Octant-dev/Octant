//! # Welcome Page
//!
//! What the window shows under the top bar while nothing is open: the title and
//! the tagline; a button that opens a recording, one that connects a live
//! source and a link to the built-in sample; what is being opened; any
//! notices, such as why a file did not open; and at the foot that files can be
//! dropped, and the version. Files opened before are listed under the link. The column is at the left and scrolls when the
//! window is short; the [picture] lies behind it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/workspace/welcome.rs` | UI regions | Arturo de los Rios | 2026-11-14 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws the page in the given area; the open button pushes [`FileCommand::ChooseFiles`], the Connect button opens the [`ConnectForm`], the sample link [`FileCommand::OpenSample`], a notice's close button `DismissNotice` |
//! | [`TITLE`], [`TAGLINE`], [`OPEN_CARD`], [`SAMPLE_CARD`], [`DROP_HINT`], [`RECENT_TITLE`], [`FORGET_RECENT`] | const | the page's text |
//! | [`column`](fn@column) | fn | where the page's column sits in an area |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`] (notices, files being opened, files opened last, the picture chosen); [`Intent`]; [`ConnectForm`]; [`Requests`]; [`FileCommand`]; [`picture::paint`]; [`notices::show`]; [`VERSION`]; [`Icon`]; [`crate::theme`] |
//! | Used by | [`super::render`] |
//!
//! ## Layout
//!
//! ```text
//!                                          . . . . . . . . . . . .
//!   Welcome to Octant                    . . : : :::::::::: : : . .
//!   Look at, record and analyze …         . : ::::########:::: : .
//!   [ Open a recording… ] [ Connect… ]       ~~~^~~~^^~~~~^~~~~
//!   Open the sample recording              ~~~~^^~~~~~^^^~~~~~~~
//!
//!   Drop files anywhere to open them   Octant 1.0.0
//! ```
//!
//! With files opened before, a **Recent** list follows the sample link: a row
//! per file, its name and folder. A click opens it, and its right-click menu
//! takes it off the list.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{notices, picture};
use crate::requests::{FileCommand, Requests};
use crate::state::{AppState, Intent};
use crate::theme;
use crate::ui::regions::connect::form::ConnectForm;
use crate::ui::regions::connect::CONNECT_BUTTON;
use crate::ui::regions::status::VERSION;
use crate::ui::widgets::scroll;
use crate::ui::widgets::Icon;
use crate::ui::{format, shortcuts};
use eframe::egui;

/// The page title.
pub(crate) const TITLE: &str = "Welcome to Octant";
/// The line under the title: what Octant is for.
pub(crate) const TAGLINE: &str =
    "Look at, record and analyze time-series data from files and live devices.";
/// The open button's text, also its accessible name.
pub(crate) const OPEN_CARD: &str = "Open a recording…";
/// The sample link's text, also its accessible name.
pub(crate) const SAMPLE_CARD: &str = "Open the sample recording";
/// The hint that files can be dropped.
pub(crate) const DROP_HINT: &str = "Drop files anywhere to open them";

/// The heading of the files opened last.
pub(crate) const RECENT_TITLE: &str = "Recent";
/// The item that takes a file off that list.
pub(crate) const FORGET_RECENT: &str = "Remove from this list";

/// Size of the line under it.
const TAGLINE_SIZE: f32 = 15.0;
/// Widest that line gets before it wraps.
const TAGLINE_WIDTH: f32 = 340.0;
/// Widest the column gets.
const COLUMN_MAX_WIDTH: f32 = 440.0;
/// Space left of the column in a window at least [`WIDE_FROM`] wide.
const WIDE_LEFT: f32 = 104.0;
/// The width from which the column keeps [`WIDE_LEFT`].
const WIDE_FROM: f32 = 900.0;
/// Space kept between the column and the area's sides and top.
const MARGIN: f32 = 24.0;
/// Height of the page's usual content, title to sample link. Used only to
/// place it; notices make it taller, and the page then scrolls.
const BLOCK_HEIGHT: f32 = 220.0;
/// Gap above the files opened last.
const RECENT_GAP: f32 = 30.0;
/// Height of their heading, and of a row.
const RECENT_ROW: f32 = 34.0;
/// Room left and right of a row's text, outside the column's edges.
const RECENT_PADDING: f32 = 8.0;
/// Gap between the title and the tagline.
const TAGLINE_GAP: f32 = 12.0;
/// Gap between the tagline and the buttons.
const BUTTONS_GAP: f32 = 26.0;
/// Gap between the buttons, and between them and the link.
const GAP: f32 = 10.0;
/// Height of a button.
const BUTTON_HEIGHT: f32 = 38.0;
/// Room left and right of a button's text.
const BUTTON_PADDING: f32 = 17.0;
/// Gap between an icon and the text after it.
const ICON_GAP: f32 = 8.0;
/// Height of the line at the area's foot.
const FOOT_HEIGHT: f32 = 44.0;

/// Draws the welcome page inside `area`.
pub(crate) fn show(
    ui: &mut egui::Ui,
    area: egui::Rect,
    state: &AppState,
    form: &mut ConnectForm,
    requests: &mut Requests,
) {
    picture::paint(ui, area, state.welcome_picture());
    let column = column(area, block_height(state));
    let page = egui::Rect::from_min_max(
        area.min,
        egui::pos2(area.right(), (area.bottom() - FOOT_HEIGHT).max(area.top())),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(page), |ui| {
        let shown = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(column.top() - area.top());
                ui.horizontal(|ui| {
                    ui.add_space(column.left() - area.left());
                    ui.vertical(|ui| {
                        ui.set_width(column.width());
                        ui.spacing_mut().item_spacing.y = 0.0;
                        header(ui);
                        ui.add_space(BUTTONS_GAP);
                        ways_to_open(ui, form, requests);
                        opening(ui, state);
                        recent(ui, state, requests);
                        if !state.notices().is_empty() {
                            ui.add_space(BUTTONS_GAP);
                            notices::show(ui, state.notices(), requests);
                        }
                        ui.add_space(MARGIN);
                    });
                });
            });
        scroll::name(ui.ctx(), &shown, "the welcome page");
    });
    foot(ui, area, column.left());
}

/// Returns the height of the page's usual content: with files opened before,
/// their list too.
fn block_height(state: &AppState) -> f32 {
    let files = state.recent().paths().len();
    if files == 0 {
        return BLOCK_HEIGHT;
    }
    let rows = (files + 1) as f32;
    BLOCK_HEIGHT + RECENT_GAP + rows * RECENT_ROW
}

/// Returns where the page's column sits in `area`: at its left, at most
/// [`COLUMN_MAX_WIDTH`] wide with at least [`MARGIN`] on each side, its block
/// of `block` points in the middle of the height and never closer than
/// [`MARGIN`] to the top.
pub(crate) fn column(area: egui::Rect, block: f32) -> egui::Rect {
    let inset = if area.width() >= WIDE_FROM {
        WIDE_LEFT
    } else {
        MARGIN
    };
    let width = (area.width() - inset - MARGIN).clamp(0.0, COLUMN_MAX_WIDTH);
    let top = area.top() + ((area.height() - block) / 2.0).max(MARGIN);
    egui::Rect::from_min_max(
        egui::pos2(area.left() + inset, top),
        egui::pos2(area.left() + inset + width, area.bottom().max(top)),
    )
}

/// Draws the title and the tagline.
fn header(ui: &mut egui::Ui) {
    let palette = theme::active_palette(ui.ctx());
    ui.add(
        egui::Label::new(
            egui::RichText::new(TITLE)
                .family(theme::medium())
                .size(theme::TEXT_TITLE)
                .color(palette.text_primary),
        )
        .wrap(),
    );
    ui.add_space(TAGLINE_GAP);
    ui.scope(|ui| {
        ui.set_max_width(TAGLINE_WIDTH.min(ui.available_width()));
        ui.add(
            egui::Label::new(
                egui::RichText::new(TAGLINE)
                    .size(TAGLINE_SIZE)
                    .color(palette.text_secondary),
            )
            .wrap(),
        );
    });
}

/// Draws the two buttons and the link to the sample.
fn ways_to_open(ui: &mut egui::Ui, form: &mut ConnectForm, requests: &mut Requests) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
        let open = button(ui, OPEN_CARD, Some(Icon::OpenRecording));
        if open
            .on_hover_text(shortcuts::text(shortcuts::OPEN))
            .clicked()
        {
            requests.run(FileCommand::ChooseFiles);
        }
        if button(ui, CONNECT_BUTTON, None).clicked() {
            form.show();
        }
    });
    ui.add_space(GAP);
    if sample_link(ui).clicked() {
        requests.run(FileCommand::OpenSample);
    }
}

/// Says which files are being opened, a line each.
fn opening(ui: &mut egui::Ui, state: &AppState) {
    let palette = theme::active_palette(ui.ctx());
    let files = state.opening().iter().map(|opening| opening.file.clone());
    let workspace = state.pending_workspace();
    let workspace = workspace.map(|pending| format!("workspace {}", pending.file));
    for name in workspace.into_iter().chain(files) {
        ui.add_space(GAP);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = ICON_GAP;
            ui.add(egui::Spinner::new().size(theme::ICON_SIZE));
            ui.label(theme::body(
                format!("Opening {name}\u{2026}"),
                palette.text_secondary,
            ));
        });
    }
}

/// Draws a large button, clicked by mouse or by Space or Enter once focused:
/// with an `icon` the page's main one, filled; without, an outlined one.
fn button(ui: &mut egui::Ui, text: &str, icon: Option<Icon>) -> egui::Response {
    let palette = theme::active_palette(ui.ctx());
    let main = icon.is_some();
    let ink = if main {
        palette.panel_background
    } else {
        palette.text_primary
    };
    let font = egui::FontId::new(theme::TEXT_LEAD, theme::medium());
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, ink);
    let before = if main {
        theme::ICON_SIZE + ICON_GAP
    } else {
        0.0
    };
    let width = galley.size().x + before + 2.0 * BUTTON_PADDING;
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, BUTTON_HEIGHT), egui::Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), text));
    let hovered = response.hovered();
    let (fill, border) = match (main, hovered) {
        (true, false) => (palette.accent, palette.accent),
        (true, true) => (palette.accent.gamma_multiply(0.88), palette.accent),
        (false, false) => (palette.panel_background, palette.border_strong),
        (false, true) => (palette.surface_overlay, palette.border_strong),
    };
    ui.painter().rect(
        rect,
        theme::CONTROL_RADIUS,
        fill,
        egui::Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(3.0),
            theme::SHEET_RADIUS,
            egui::Stroke::new(1.5_f32, palette.accent),
            egui::StrokeKind::Inside,
        );
    }
    let left = rect.left() + BUTTON_PADDING;
    if let Some(icon) = icon {
        let center = egui::pos2(left + theme::ICON_SIZE / 2.0, rect.center().y);
        icon.paint(ui, center, theme::ICON_SIZE, ink);
    }
    let at = egui::pos2(left + before, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, ink);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Draws the link that opens the sample recording, its icon before it.
fn sample_link(ui: &mut egui::Ui) -> egui::Response {
    let palette = theme::active_palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = ICON_GAP;
        let size = egui::vec2(theme::ICON_SIZE, 24.0);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        Icon::Recording.paint(ui, rect.center(), theme::ICON_SIZE, palette.text_secondary);
        ui.link(
            egui::RichText::new(SAMPLE_CARD)
                .size(theme::TEXT_LEAD)
                .underline()
                .color(palette.text_secondary),
        )
        .on_hover_text("Ten channels from a test run, built into Octant")
    })
    .inner
}

/// Draws the files opened last, a row each.
fn recent(ui: &mut egui::Ui, state: &AppState, requests: &mut Requests) {
    let files = state.recent().paths();
    if files.is_empty() {
        return;
    }
    let palette = theme::active_palette(ui.ctx());
    ui.add_space(RECENT_GAP);
    let heading = egui::vec2(ui.available_width(), RECENT_ROW);
    let left = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(heading, left, |ui| {
        ui.set_min_height(RECENT_ROW);
        ui.label(theme::body(RECENT_TITLE, palette.text_muted));
    });
    for path in files {
        let response = recent_row(ui, path);
        if response.clicked() {
            requests.run(FileCommand::Open(vec![path.clone()]));
        }
        response.context_menu(|ui| {
            if ui.button(FORGET_RECENT).clicked() {
                requests.intents.push(Intent::ForgetRecent(path.clone()));
                ui.close();
            }
        });
    }
}

/// Draws the row of the file at `path`: its name, then its folder, each cut
/// with an ellipsis where it does not fit.
fn recent_row(ui: &mut egui::Ui, path: &std::path::Path) -> egui::Response {
    let palette = theme::active_palette(ui.ctx());
    let name = path.file_name().unwrap_or(path.as_os_str());
    let name = name.to_string_lossy();
    let folder = path.parent().map(format::path).unwrap_or_default();
    let size = egui::vec2(ui.available_width(), RECENT_ROW);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), name.as_ref())
    });
    let ground = rect.expand2(egui::vec2(RECENT_PADDING, 0.0));
    if response.hovered() {
        ui.painter()
            .rect_filled(ground, theme::CONTROL_RADIUS, palette.surface_overlay);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            ground,
            theme::CONTROL_RADIUS,
            egui::Stroke::new(1.5_f32, palette.accent),
            egui::StrokeKind::Inside,
        );
    }
    let cut = |text: &str, size: f32, color: egui::Color32, width: f32| {
        let font = egui::FontId::proportional(size);
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
        ui.painter().layout_job(job)
    };
    let primary = palette.text_primary;
    let title = cut(&name, theme::TEXT_LEAD, primary, rect.width());
    let after = title.size().x + 2.0 * ICON_GAP;
    let muted = palette.text_muted;
    let place = cut(&folder, theme::TEXT_BODY, muted, rect.width() - after);
    let middle = |galley: &egui::Galley| rect.center().y - galley.size().y / 2.0;
    let at = egui::pos2(rect.left(), middle(&title));
    ui.painter().galley(at, title, primary);
    if after < rect.width() {
        let at = egui::pos2(rect.left() + after, middle(&place));
        ui.painter().galley(at, place, muted);
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format::path(path))
}

/// Draws the line at the foot of `area`, from `left`: that files can be
/// dropped, and the version.
fn foot(ui: &mut egui::Ui, area: egui::Rect, left: f32) {
    let palette = theme::active_palette(ui.ctx());
    let line = egui::Rect::from_min_max(
        egui::pos2(left, (area.bottom() - FOOT_HEIGHT).max(area.top())),
        egui::pos2(area.right().max(left), area.bottom()),
    );
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.scope_builder(egui::UiBuilder::new().max_rect(line).layout(layout), |ui| {
        ui.spacing_mut().item_spacing.x = ICON_GAP;
        let size = egui::Vec2::splat(theme::ICON_SIZE);
        let (icon, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        Icon::Download.paint(ui, icon.center(), theme::ICON_SIZE, palette.text_muted);
        for text in [DROP_HINT, VERSION] {
            ui.label(theme::body(text, palette.text_muted));
            ui.add_space(ICON_GAP);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(width: f32, height: f32) -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(0.0, 44.0), egui::vec2(width, height))
    }

    #[test]
    fn the_column_is_at_the_left_and_in_the_middle_of_the_height() {
        let wide = area(1500.0, 800.0);
        let column = column(wide, BLOCK_HEIGHT);
        assert!((column.left() - WIDE_LEFT).abs() < 1e-3);
        assert!((column.width() - COLUMN_MAX_WIDTH).abs() < 1e-3);
        let below = wide.bottom() - column.top() - BLOCK_HEIGHT;
        assert!((column.top() - wide.top() - below).abs() < 1e-3);
    }

    #[test]
    fn a_narrow_area_keeps_a_margin_on_each_side() {
        let narrow = area(320.0, 400.0);
        let column = column(narrow, BLOCK_HEIGHT);
        assert!((column.left() - (narrow.left() + MARGIN)).abs() < 1e-3);
        assert!((column.right() - (narrow.right() - MARGIN)).abs() < 1e-3);
    }

    #[test]
    fn a_short_area_keeps_the_block_off_the_top_edge() {
        let short = area(1200.0, 60.0);
        assert!((column(short, BLOCK_HEIGHT).top() - (short.top() + MARGIN)).abs() < 1e-3);
    }

    #[test]
    fn a_degenerate_area_gives_an_empty_column_not_a_panic() {
        let tiny = area(1.0, 1.0);
        let column = column(tiny, BLOCK_HEIGHT);
        assert!(column.width() >= 0.0 && column.height() >= 0.0);
    }
}
