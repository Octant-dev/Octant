//! # Settings dialog
//!
//! The small dialog the top bar's **Settings** button opens: the theme, the
//! picture of the welcome page and the memory live sources share, and the way to
//! the list of keyboard shortcuts. It floats in the middle of the window and has no
//! Apply or Cancel: a choice is a setting at once, as the theme toggle's is.
//! Escape or **Close** closes it. What it chooses is remembered between
//! launches (`crate::settings`); the dialog itself only pushes intents.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/settings_dialog.rs` | UI regions | Arturo de los Rios | 2026-12-14 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`SettingsDialog`] | struct | whether the dialog is open: widget state, kept in [`crate::ui::UiState`] |
//! | [`render`] | fn | draws the dialog while it is open; **Dark** and **Light** push [`Intent::SetColorScheme`], a picture's name [`Intent::SetWelcomePicture`], the slider pushes [`Intent::SetLiveMemory`] when a drag ends (and at once for a key or a click) |
//! | [`SETTINGS_BUTTON`], [`DARK`], [`LIGHT`], [`LIVE_MEMORY`], [`CLOSE`] | const | the accessible names of the controls; a picture's is [`WelcomePicture::name`] |
//! | [`SAMPLED_CHANNELS`] | const | 64: the number of channels the dialog works the samples kept out for |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`] (color scheme, the welcome picture, the live memory chosen and its ceiling, `live_window_at`), [`Intent`]; [`crate::numbers::count`]; [`crate::theme`]; `eframe::egui` |
//! | Used by | [`crate::app::OctantApp`] (draws it every frame), [`super::top_bar`] (its button opens it) |
//!
//! ## Layout
//!
//! ```text
//! Settings                                      Close
//! Theme            [ Dark ] [ Light ]
//! Welcome picture  [ Strands ] [ Turn ] [ Burn ] [ Liftoff ] [ Ascent ]
//! Live memory      ───────●────────  1 024 MiB
//!                  At 64 channels each channel keeps 695 652 samples.
//!                  Takes effect at the next connection, for open sources too. Up to 12 000 MiB.
//! [ Keyboard shortcuts ]
//! ```
//!
//! The light theme has no fire: it offers Strands and Turn, marks the one that
//! shows and says where the others are.
//!
//! The slider runs from 256 MiB to the ceiling (`crate::settings`: 75 % of
//! the memory where Octant can read it, else 4 GiB). While it is dragged the
//! samples line follows the thumb and nothing is pushed, so a drag does not
//! write the settings file on every frame.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::shortcuts_dialog::SHORTCUTS;
use crate::requests::Requests;
use crate::state::live::MIN_LIVE_MIB;
use crate::state::{AppState, ColorScheme, Intent, WelcomePicture};
use crate::theme;
use crate::ui::widgets::{button, chrome};
use crate::ui::{shortcuts, UiState};
use eframe::egui;

/// The top bar button's accessible name.
pub(crate) const SETTINGS_BUTTON: &str = "Settings";
/// The dark theme's button.
pub(crate) const DARK: &str = "Dark";
/// The light theme's button.
pub(crate) const LIGHT: &str = "Light";
/// The live memory slider's name.
pub(crate) const LIVE_MEMORY: &str = "Live memory";
/// The accessible name of the number beside the slider.
const MIB_TYPED: &str = "Live memory in MiB";
/// The Close button.
pub(crate) const CLOSE: &str = "Close";
/// The number of channels the samples line is worked out for.
pub(crate) const SAMPLED_CHANNELS: usize = 64;
/// The dialog's content width, in points.
const WIDTH: f32 = 380.0;
/// The slider's step, in MiB.
const STEP_MIB: f64 = 32.0;

/// Whether the Settings dialog is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SettingsDialog {
    /// Whether it is shown.
    open: bool,
}

impl SettingsDialog {
    /// Opens the dialog.
    pub(crate) fn show(&mut self) {
        self.open = true;
    }

    /// Returns whether the dialog is open.
    pub(crate) fn is_open(self) -> bool {
        self.open
    }

    /// Closes it.
    pub(crate) fn close(&mut self) {
        self.open = false;
    }
}

/// The memory a drag of the slider has reached, kept in egui's memory until
/// the drag ends.
#[derive(Clone, Copy)]
struct Dragging(u64);

/// What the user pressed that leaves the dialog.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Left {
    /// Nothing: it stays open.
    Stays,
    /// Close.
    Closed,
    /// The way to the list of shortcuts.
    ForShortcuts,
}

/// Draws the dialog while it is open.
pub(crate) fn render(
    context: &egui::Context,
    state: &AppState,
    ui_state: &mut UiState,
    requests: &mut Requests,
) {
    if !ui_state.settings_dialog.open {
        return;
    }
    let palette = theme::active_palette(context);
    let area = egui::Area::new(egui::Id::new("settings_dialog"))
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO);
    let left = chrome::dialog(context, area, WIDTH, |ui| {
        // A slider's rail as raised as the dialog would not show.
        ui.visuals_mut().widgets.inactive.bg_fill = palette.selection_background;
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        contents(ui, state, requests)
    });
    if left != Left::Stays {
        ui_state.settings_dialog.close();
    }
    if left == Left::ForShortcuts {
        ui_state.shortcuts_dialog.show();
    }
}

/// The switch for the welcome page's picture: those the theme has.
fn picture_choice(ui: &mut egui::Ui, state: &AppState, requests: &mut Requests) {
    let palette = theme::active_palette(ui.ctx());
    let scheme = state.color_scheme();
    let shown = state.welcome_picture().shown_in(scheme);
    ui.label(theme::small("Welcome picture", palette.text_secondary));
    button::segments(ui, |ui| {
        for picture in WelcomePicture::ALL {
            if !picture.is_for(scheme) {
                continue;
            }
            let chosen = picture == shown;
            let name = picture.name();
            if button::segment(ui, chosen, name, name).clicked() && !chosen {
                requests.intents.push(Intent::SetWelcomePicture(picture));
            }
        }
    });
    if scheme == ColorScheme::Light {
        ui.label(theme::small(
            "The dark theme also has Burn, Liftoff and Ascent.",
            palette.text_muted,
        ));
    }
}

/// The dialog's contents; returns what was pressed that leaves it.
fn contents(ui: &mut egui::Ui, state: &AppState, requests: &mut Requests) -> Left {
    let palette = theme::active_palette(ui.ctx());
    let mut left = Left::Stays;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Settings")
                .family(theme::medium())
                .size(theme::TEXT_LEAD)
                .color(palette.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(CLOSE).clicked() {
                left = Left::Closed;
            }
        });
    });
    chrome::dialog_line(ui);

    ui.label(theme::small("Theme", palette.text_secondary));
    button::segments(ui, |ui| {
        for (name, scheme) in [(DARK, ColorScheme::Dark), (LIGHT, ColorScheme::Light)] {
            let chosen = state.color_scheme() == scheme;
            if button::segment(ui, chosen, name, name).clicked() && !chosen {
                requests.intents.push(Intent::SetColorScheme(scheme));
            }
        }
    });
    ui.add_space(4.0);
    picture_choice(ui, state, requests);
    ui.add_space(4.0);

    live_memory(ui, state, requests);
    ui.add_space(4.0);
    let keys = shortcuts::text(shortcuts::KEYS);
    if ui.button(SHORTCUTS).on_hover_text(keys).clicked() {
        left = Left::ForShortcuts;
    }
    left
}

/// The memory a live source may keep: a slider and the number it is at, and
/// what that is good for.
fn live_memory(ui: &mut egui::Ui, state: &AppState, requests: &mut Requests) {
    let palette = theme::active_palette(ui.ctx());
    ui.label(theme::small(LIVE_MEMORY, palette.text_secondary));
    let drag_id = egui::Id::new("settings_live_memory_drag");
    let dragged: Option<Dragging> = ui.data(|data| data.get_temp(drag_id));
    let ceiling = state.live_ceiling_mib().max(MIN_LIVE_MIB);
    let mut mib = dragged.map_or_else(|| state.live_memory_mib(), |dragging| dragging.0);
    // The number is not the slider's own, which would have no name.
    let chosen = ui.horizontal(|ui| {
        let slider = egui::Slider::new(&mut mib, MIN_LIVE_MIB..=ceiling)
            .step_by(STEP_MIB)
            .show_value(false);
        let slider = ui.add(slider);
        slider.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Slider, ui.is_enabled(), LIVE_MEMORY)
        });
        let number = egui::DragValue::new(&mut mib)
            .range(MIN_LIVE_MIB..=ceiling)
            .speed(STEP_MIB)
            .suffix(" MiB");
        let number = ui.add(number);
        number.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::DragValue, ui.is_enabled(), MIB_TYPED)
        });
        slider.union(number)
    });
    let chosen = chosen.inner;
    if chosen.dragged() {
        ui.data_mut(|data| data.insert_temp(drag_id, Dragging(mib)));
    } else {
        ui.data_mut(|data| data.remove::<Dragging>(drag_id));
    }
    // A drag pushes once, when it ends; a key press or a click at once.
    if (chosen.drag_stopped() || (chosen.changed() && !chosen.dragged()))
        && mib != state.live_memory_mib()
    {
        requests.intents.push(Intent::SetLiveMemory(mib));
    }
    let samples = AppState::live_window_at(mib, SAMPLED_CHANNELS);
    ui.label(theme::body(
        format!(
            "At {SAMPLED_CHANNELS} channels each channel keeps {} samples.",
            crate::numbers::count(samples)
        ),
        palette.text_primary,
    ));
    ui.label(
        theme::small(format!(
            "Takes effect at the next connection, for open sources too. At most {} MiB on this computer.",
            crate::numbers::count(ceiling)
        ), palette.text_muted),
    );
}
