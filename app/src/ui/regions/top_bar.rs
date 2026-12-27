//! # Top Bar
//!
//! The application bar: where the user is, the search field, the live links,
//! Record and Mark, the Settings and theme buttons, the pages of views
//! ([`super::pages`]), and the toggles that hide
//! and show the side panels and the timeline. The bar's empty space is also the
//! native window's drag handle: drag to move, double-click to maximize. The
//! window has no title bar of the system's: its buttons lie at the bar's right
//! end, drawn by [`super::window_frame`].
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/top_bar.rs` | UI regions | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`render`] | fn | shows the bar; the panel toggles flip [`PanelVisibility`] directly (widget state), the theme toggle emits [`Intent::SetColorScheme`], and the Settings button (a gear, beside the theme toggle) opens the [`SettingsDialog`](super::settings_dialog::SettingsDialog) |
//! | [`MARK_BUTTON`], [`mark`] | const, fn | the Mark button (shown while a source is open, disabled with a reason when a file has no cursor A) and what a mark asks for: [`LiveCommand::MarkRecording`] for a recording source, [`Intent::AddEvent`] otherwise; the `M` key in [`crate::app`] uses the same |
//! | [`theme_toggle_label`] | fn | what the theme toggle does: `"Switch to light theme"` or `"Switch to dark theme"` |
//! | [`window_command`] | fn | what a gesture on the bar asks of the window: maximize or restore on double-click, move on drag |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`panel_frame`]; [`AppState`] (color scheme), [`ColorScheme`], [`Intent`]; [`PanelVisibility`], [`UiState`]; [`super::status`], [`super::find`], [`super::record`], [`super::pages`]; [`button::icon`], [`Icon`]; [`crate::theme`]; egui viewport commands (drag, maximize) |
//! | Used by | [`crate::app::OctantApp`] (first region of every frame) |
//!
//! ## Layout
//!
//! ```text
//! R  bench / Plot 1      [ Find a channel, view or command  Ctrl K ]     ● Receiving 100 Hz  Record Mark │ ⚙ ◐ │ ◧ ▭ ◨ │ ─ □ ×
//! ```
//!
//! A panel toggle is bright while its region is shown and muted while it is
//! hidden. The theme toggle switches between the dark and the light color
//! scheme; its label says which one a click shows. Commands that need
//! features Octant does not have yet are left out rather than drawn dead.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::panel_frame;
use super::settings_dialog::SETTINGS_BUTTON;
use crate::requests::{LiveCommand, Requests};
use crate::state::{AppState, ColorScheme, Intent, MarkPlan, MARK_NEEDS_CURSOR};
use crate::theme;
use crate::ui::widgets::{button, Icon};
use crate::ui::{PanelVisibility, UiState};
use eframe::egui;

/// Clickable side of the toggle buttons.
const TOGGLE_HIT_SIZE: f32 = 24.0;

/// Shows the top bar. The panel toggles flip `ui_state.panels` directly; the theme
/// toggle pushes [`Intent::SetColorScheme`].
pub(crate) fn render(
    ui: &mut egui::Ui,
    state: &AppState,
    ui_state: &mut UiState,
    frame_time: Option<&str>,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    egui::Panel::top("application_bar")
        .show_separator_line(false)
        .exact_size(theme::TOP_BAR_HEIGHT)
        .frame(panel_frame(palette).inner_margin(egui::Margin {
            left: 6,
            right: 6,
            top: 4,
            bottom: 4,
        }))
        .show(ui, |ui| {
            window_drag_surface(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Under the window buttons; the bar's margin is part of it.
                ui.add_space(super::window_frame::BUTTONS_WIDTH - 6.0);
                ui.separator();
                let welcome = super::workspace::is_welcome(state);
                if !welcome {
                    panel_toggles(ui, &mut ui_state.panels);
                    ui.separator();
                    super::pages::render(ui, state, requests);
                    ui.separator();
                }
                if let Some(scheme) = theme_toggle(ui, state.color_scheme()) {
                    requests.intents.push(Intent::SetColorScheme(scheme));
                }
                if settings_button(ui) {
                    ui_state.settings_dialog.show();
                }
                mark_button(ui, state, requests);
                if let Some(info) = super::record::only(state) {
                    super::record::show(ui, info, theme::TEXT_BODY, requests);
                }
                ui.add_space(8.0);
                super::status::alerts_item(ui, state, requests);
                // The welcome page has every way to begin on it.
                let finder = (!welcome).then_some(&mut ui_state.finder);
                super::status::render(ui, state, frame_time, finder);
            });
        });
}

/// The Mark button's name.
pub(crate) const MARK_BUTTON: &str = "Mark";

/// Shows the Mark button: it marks the source [`AppState::mark_plan`] names,
/// and is disabled, with the reason as its tooltip, when there is none.
fn mark_button(ui: &mut egui::Ui, state: &AppState, requests: &mut Requests) {
    let plan = state.mark_plan();
    // With no source open there is nothing to mark: no button.
    if plan == MarkPlan::Nothing {
        return;
    }
    ui.separator();
    let reason = (plan == MarkPlan::NeedsCursor).then_some(MARK_NEEDS_CURSOR);
    let response = ui.add_enabled(reason.is_none(), egui::Button::new(MARK_BUTTON));
    let response = match reason {
        Some(reason) => response.on_disabled_hover_text(reason),
        None => response.on_hover_text("Mark this moment (M)"),
    };
    if response.clicked() {
        mark(plan, requests);
    }
}

/// Asks for what `plan` says: an event for the recorder, a held one, or one
/// in a file's run file. A plan that cannot mark asks for nothing.
pub(crate) fn mark(plan: MarkPlan, requests: &mut Requests) {
    match plan {
        MarkPlan::Recording { live, event, .. } => {
            requests.run(LiveCommand::MarkRecording(live, event));
        }
        MarkPlan::Session { source, event } | MarkPlan::OnFile { source, event } => {
            requests.intents.push(Intent::AddEvent { source, event });
        }
        MarkPlan::NeedsCursor | MarkPlan::Nothing => {}
    }
}

/// Shows the three region toggles, right to left: Selection, timeline,
/// Sources.
fn panel_toggles(ui: &mut egui::Ui, panels: &mut PanelVisibility) {
    ui.spacing_mut().item_spacing.x = 2.0;
    toggle(
        ui,
        Icon::RightPanelToggle,
        "Selection",
        &mut panels.selection,
    );
    toggle(
        ui,
        Icon::BottomPanelToggle,
        "Timeline",
        &mut panels.timeline,
    );
    toggle(ui, Icon::LeftPanelToggle, "Sources", &mut panels.sources);
}

/// Shows one toggle for the region `name`, flipping `shown` when clicked.
fn toggle(ui: &mut egui::Ui, icon: Icon, name: &str, shown: &mut bool) {
    let palette = theme::active_palette(ui.ctx());
    let tint = if *shown {
        palette.text_primary
    } else {
        palette.text_muted
    };
    let response = button::icon(ui, icon, TOGGLE_HIT_SIZE, theme::ICON_SIZE, tint);
    let label = format!("{} {name}", if *shown { "Hide" } else { "Show" });
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *shown, &label)
    });
    if response.on_hover_text(&label).clicked() {
        *shown = !*shown;
    }
}

/// Shows the theme toggle for the `current` scheme; returns the other scheme
/// when it is clicked.
fn theme_toggle(ui: &mut egui::Ui, current: ColorScheme) -> Option<ColorScheme> {
    let palette = theme::active_palette(ui.ctx());
    let label = theme_toggle_label(current);
    let response = button::icon(
        ui,
        Icon::ThemeToggle,
        TOGGLE_HIT_SIZE,
        theme::ICON_SIZE,
        palette.text_secondary,
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    response
        .on_hover_text(label)
        .clicked()
        .then(|| current.toggled())
}

/// Shows the Settings button, a gear; returns whether it was clicked.
fn settings_button(ui: &mut egui::Ui) -> bool {
    let palette = theme::active_palette(ui.ctx());
    let response = button::icon(
        ui,
        Icon::Settings,
        TOGGLE_HIT_SIZE,
        theme::ICON_SIZE,
        palette.text_secondary,
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), SETTINGS_BUTTON)
    });
    response.on_hover_text(SETTINGS_BUTTON).clicked()
}

/// Returns what the theme toggle does from `current`: `"Switch to light
/// theme"` while dark, `"Switch to dark theme"` while light.
pub(crate) fn theme_toggle_label(current: ColorScheme) -> &'static str {
    match current {
        ColorScheme::Dark => "Switch to light theme",
        ColorScheme::Light => "Switch to dark theme",
    }
}

/// Makes the bar's empty space a window drag handle: drag to move,
/// double-click to maximize or restore. The buttons are laid out after it,
/// so they sit on top and keep their own clicks.
pub(super) fn window_drag_surface(ui: &mut egui::Ui) {
    let response = ui.interact(
        ui.max_rect(),
        ui.id().with("window_drag_surface"),
        egui::Sense::click_and_drag(),
    );
    let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
    if let Some(command) = window_command(
        response.double_clicked(),
        response.drag_started_by(egui::PointerButton::Primary),
        maximized,
    ) {
        ui.ctx().send_viewport_cmd(command);
    }
}

/// Returns what a gesture on the bar asks of the window: a double-click
/// flips maximized, a primary drag moves the window, anything else nothing.
///
/// The move starts only once the pointer has moved. Starting it on the press
/// hands the pointer to the system's move loop, which on Windows swallows
/// the second click of a double-click.
pub(crate) fn window_command(
    double_clicked: bool,
    drag_started: bool,
    maximized: bool,
) -> Option<egui::ViewportCommand> {
    if double_clicked {
        Some(egui::ViewportCommand::Maximized(!maximized))
    } else if drag_started {
        Some(egui::ViewportCommand::StartDrag)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_double_click_flips_maximized_and_a_drag_moves_the_window() {
        assert_eq!(
            window_command(true, false, false),
            Some(egui::ViewportCommand::Maximized(true))
        );
        assert_eq!(
            window_command(true, false, true),
            Some(egui::ViewportCommand::Maximized(false))
        );
        assert_eq!(
            window_command(false, true, false),
            Some(egui::ViewportCommand::StartDrag)
        );
        assert_eq!(window_command(false, false, true), None);
    }

    #[test]
    fn a_double_click_wins_over_a_drag_in_the_same_frame() {
        assert_eq!(
            window_command(true, true, false),
            Some(egui::ViewportCommand::Maximized(true))
        );
    }

    #[test]
    fn the_theme_toggle_names_the_scheme_a_click_shows() {
        assert_eq!(
            theme_toggle_label(ColorScheme::Dark),
            "Switch to light theme"
        );
        assert_eq!(
            theme_toggle_label(ColorScheme::Light),
            "Switch to dark theme"
        );
    }
}
