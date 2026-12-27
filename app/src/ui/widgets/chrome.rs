//! # Panel Chrome
//!
//! The pieces panels and bars share: the content inset, the title row,
//! a panel's sections, settings and values, the dialogs' frame, the top bar's
//! label-value pair and a dashed outline.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/widgets/chrome.rs` | UI widgets | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`panel_content`] | fn | runs content inset by the side-panel margin |
//! | [`panel_title_bar`] | fn | the panel's sentence-case title, inset like its content |
//! | [`panel_title_bar_with`] | fn | the same, with content at the row's right end (right to left); returns the row's rectangle |
//! | [`status_pair`] | fn | `Label: value`, as in the top bar |
//! | [`setting`] | fn | a setting: its name in a column, then its control |
//! | [`swatch`] | fn | a channel's color as a small square |
//! | [`value_row`] | fn | a name on the left and its value at the right edge |
//! | [`section`] | fn | a captioned part of a side panel under a thin line, which a click on the caption closes |
//! | [`dialog`], [`dialog_line`] | fn | a dialog over the darkened window, and a line across it |
//! | [`dashed_rect`] | fn | a rectangle's outline as a dashed line, as on a drop target |
//!
//! ```text
//! Sources                             ← panel_title_bar
//! Sources: 2                          ← status_pair
//! ```
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::theme`] |
//! | Used by | the Sources, Selection and Timeline regions; the top bar (status pairs); the drop overlay (dashed frame); the Connect and Settings dialogs |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::theme;
use eframe::egui;

/// Shows `content` inset by the standard side-panel margin.
pub(crate) fn panel_content<R>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(theme::PANEL_CONTENT_MARGIN, 0))
        .show(ui, content)
        .inner
}

/// Shows a panel title row: the title on the left, vertically centered in a
/// row of [`theme::TITLE_ROW_HEIGHT`].
pub(crate) fn panel_title_bar(ui: &mut egui::Ui, title: &str) {
    let _ = panel_title_bar_with(ui, title, |_| {});
}

/// Shows a panel title row like [`panel_title_bar`], with `trailing` drawn at
/// its right end (right to left: the first thing it adds is the rightmost),
/// and returns the row's rectangle.
pub(crate) fn panel_title_bar_with(
    ui: &mut egui::Ui,
    title: &str,
    trailing: impl FnOnce(&mut egui::Ui),
) -> egui::Rect {
    let palette = theme::active_palette(ui.ctx());
    let mut row = egui::Rect::NOTHING;
    panel_content(ui, |ui| {
        let drawn = ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), theme::TITLE_ROW_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(theme::body(title, palette.text_primary).family(theme::medium()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), trailing);
            },
        );
        row = drawn.response.rect;
    });
    row
}

/// Width of the column of the names of settings.
const SETTING_NAME: f32 = 64.0;

/// Shows a setting: its name in a column of its own, so that the controls of
/// the settings under each other line up, then what `add` draws. Returns what
/// `add` does.
pub(crate) fn setting<R>(ui: &mut egui::Ui, name: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let palette = theme::active_palette(ui.ctx());
    let row = ui.horizontal(|ui| {
        let left = ui.cursor().left();
        let name = ui.label(theme::body(name, palette.text_muted));
        ui.add_space((left + SETTING_NAME - name.rect.right()).max(0.0));
        add(ui)
    });
    row.inner
}

/// Side of a [`swatch`].
const SWATCH: f32 = 10.0;

/// Shows a channel's color as a small square.
pub(crate) fn swatch(ui: &mut egui::Ui, color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(SWATCH), egui::Sense::hover());
    ui.painter().rect_filled(rect, theme::SWATCH_RADIUS, color);
}

/// Height of a [`value_row`].
const VALUE_ROW: f32 = 20.0;

/// Shows a value on a line of its own: its name on the left, in `color`, and
/// the value at the right edge, so that values under each other line up. It
/// is one node, named `name  value`.
pub(crate) fn value_row(ui: &mut egui::Ui, name: &str, color: egui::Color32, value: &str) {
    let palette = theme::active_palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), VALUE_ROW),
        egui::Sense::hover(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("{name}  {value}"))
    });
    let painter = ui.painter();
    painter.text(
        rect.left_center(),
        egui::Align2::LEFT_CENTER,
        name,
        egui::FontId::proportional(theme::TEXT_BODY),
        color,
    );
    painter.text(
        rect.right_center(),
        egui::Align2::RIGHT_CENTER,
        value,
        egui::FontId::monospace(theme::TEXT_BODY),
        palette.text_primary,
    );
}

/// How much a dialog darkens the window behind it, on dark and on light.
const BACKDROP: [u8; 2] = [153, 89];
/// Room between a dialog's edge and what it holds.
pub(crate) const DIALOG_MARGIN: i8 = 16;

/// Shows a dialog `width` points wide in `area`, over the darkened window,
/// which takes no clicks while it is shown.
pub(crate) fn dialog<R>(
    context: &egui::Context,
    area: egui::Area,
    width: f32,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let palette = theme::active_palette(context);
    let frame = egui::Frame::new()
        .fill(palette.panel_background_alt)
        .stroke(egui::Stroke::new(1.0_f32, palette.border_strong))
        .corner_radius(theme::SHEET_RADIUS)
        .inner_margin(DIALOG_MARGIN);
    let id = area.layer().id;
    egui::Modal::new(id)
        .area(
            area.kind(egui::UiKind::Modal)
                .sense(egui::Sense::hover())
                .order(egui::Order::Foreground)
                .interactable(true),
        )
        .backdrop_color(egui::Color32::from_black_alpha(
            BACKDROP[usize::from(!palette.dark)],
        ))
        .frame(frame)
        .show(context, |ui| {
            ui.set_width(width);
            add(ui)
        })
        .inner
}

/// Draws a thin line across a dialog, from edge to edge.
pub(crate) fn dialog_line(ui: &mut egui::Ui) {
    let palette = theme::active_palette(ui.ctx());
    ui.add_space(8.0);
    let x = ui.max_rect().x_range().expand(f32::from(DIALOG_MARGIN));
    ui.painter().hline(
        x,
        ui.cursor().top(),
        egui::Stroke::new(1.0_f32, palette.separator),
    );
    ui.add_space(10.0);
}

/// Room above and under the caption of a section.
const SECTION_ROOM: f32 = 6.0;

/// Shows a section of a side panel: a thin line across the panel, the
/// caption `title`, and what `add` draws under it, on the caption's left
/// edge. A click on the caption closes or opens it; whether it is open is
/// kept in egui memory under `salt`.
pub(crate) fn section(
    ui: &mut egui::Ui,
    title: &str,
    salt: impl std::hash::Hash + std::fmt::Debug,
    open: bool,
    add: impl FnOnce(&mut egui::Ui),
) {
    let palette = theme::active_palette(ui.ctx());
    let id = ui.make_persistent_id(salt);
    let mut state =
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, open);
    ui.add_space(SECTION_ROOM);
    let line = ui.cursor().top();
    ui.painter().hline(
        ui.max_rect()
            .x_range()
            .expand(f32::from(theme::PANEL_CONTENT_MARGIN)),
        line,
        egui::Stroke::new(1.0_f32, palette.separator),
    );
    ui.add_space(SECTION_ROOM);
    let (rect, caption) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), theme::PANEL_ROW_HEIGHT),
        egui::Sense::click(),
    );
    caption.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::CollapsingHeader,
            true,
            state.is_open(),
            title,
        )
    });
    if caption.clicked() {
        state.toggle(ui);
    }
    let strong = caption.hovered() || caption.has_focus();
    let color = if strong {
        palette.text_primary
    } else {
        palette.text_muted
    };
    ui.painter().text(
        rect.left_center(),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::new(theme::TEXT_LABEL, theme::medium()),
        color,
    );
    // The arrow says there is more, or that the caption can be clicked.
    if strong || !state.is_open() {
        let middle = egui::pos2(rect.right() - 5.0, rect.center().y);
        let tip = if state.is_open() {
            [
                egui::vec2(-3.5, -1.5),
                egui::vec2(0.0, 2.0),
                egui::vec2(3.5, -1.5),
            ]
        } else {
            [
                egui::vec2(-1.5, -3.5),
                egui::vec2(2.0, 0.0),
                egui::vec2(-1.5, 3.5),
            ]
        };
        ui.painter().line(
            tip.map(|offset| middle + offset).to_vec(),
            egui::Stroke::new(1.2_f32, color),
        );
    }
    state.show_body_unindented(ui, add);
}

/// Shows a `Label: value` pair of the top bar: the label muted, the
/// value in primary text.
pub(crate) fn status_pair(ui: &mut egui::Ui, label: &str, value: &str) {
    let palette = theme::active_palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(theme::body(format!("{label}:"), palette.text_muted));
        ui.label(theme::body(value, palette.text_primary));
    });
}

/// Draws the outline of `rect` as a dashed line: dashes and gaps `dash`
/// long, in `stroke`.
pub(crate) fn dashed_rect(
    painter: &egui::Painter,
    rect: egui::Rect,
    stroke: egui::Stroke,
    dash: f32,
) {
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ];
    for edge in corners.windows(2) {
        painter.extend(egui::Shape::dashed_line(edge, stroke, dash, dash));
    }
}
