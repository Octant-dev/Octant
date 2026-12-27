//! # Theme
//!
//! Octant's visual language as named tokens, in a dark and a light color
//! scheme, and the code that installs them into egui. This file builds the
//! egui styles, switches between the schemes, and re-exports the tokens.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/theme/mod.rs` | Theme | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`install`] | fn | installs the fonts and both styles, and shows a color scheme |
//! | [`show`] | fn | switches egui to a color scheme; does nothing when it is already shown |
//! | [`shows`] | fn | whether egui shows a color scheme |
//! | [`active_palette`] | fn | the [`Palette`] of the scheme egui is showing |
//! | [`style`] | fn | the complete `egui::Style` for a palette |
//! | [`Palette`], [`DARK`], [`LIGHT`] | re-exports | from [`palette`](mod@palette) |
//! | size tokens ([`PANEL_ROW_HEIGHT`], [`ICON_SIZE`], …) | re-exports | from [`sizing`] |
//! | type tokens ([`TEXT_BODY`], [`medium`], …) | re-exports | from [`typography`] |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`palette`](mod@palette), [`sizing`], [`typography`]; [`ColorScheme`]; `eframe::egui` |
//! | Used by | [`crate::app::OctantApp`] ([`install`]); [`crate::ui::theme_transition`] ([`shows`], [`show`]); every region and widget ([`active_palette`] and the tokens) |
//!
//! ## Rule
//!
//! Regions and widgets never write a literal color or font size. They take
//! colors from [`active_palette`] and sizes from the tokens re-exported here, so the
//! whole look changes in one place.
//!
//! ```mermaid
//! flowchart LR
//!     subgraph tokens["Tokens"]
//!         palette["palette<br/>DARK · LIGHT"]
//!         typography["typography<br/>sizes · families · fonts"]
//!         sizing["sizing<br/>rows · icons · margins"]
//!     end
//!     palette & typography & sizing --> builder["style(palette)<br/>one egui::Style per scheme"]
//!     typography --> fonts["font_definitions()"]
//!     builder & fonts --> install["install(ctx, scheme)"]
//!     scheme["AppState::color_scheme"] --> show["show(ctx, scheme)<br/>by the theme transition, between frames"]
//!     show --> active["egui's active theme"]
//!     active --> lookup["active_palette(ctx)"]
//!     lookup -. "palette.text_muted" .-> ui["regions · widgets"]
//! ```
//!
//! ## Two schemes, one source of truth
//!
//! egui keeps one style per [`egui::Theme`]; [`install`] sets both, built
//! from [`DARK`] and [`LIGHT`]. Which one is shown is application state
//! ([`ColorScheme`], changed through an intent), and [`show`] makes egui
//! follow it. [`active_palette`] asks egui which theme it is showing, so egui's own
//! widgets and Octant's painting always use the same scheme. Following the
//! operating system's theme is deliberately not offered: the choice is the
//! user's, in the top bar.
//!
//! **When** the switch happens matters. egui hands each pass a root `Ui`
//! carrying the style of the theme active when the pass began, and panels,
//! frames and separators inherit it. Switching in the middle of a pass would
//! paint egui's edges in the old theme and Octant's colors in the new one, a
//! one-frame flash of black or white outlines. So the switch happens only at
//! the end of a frame, in [`crate::ui::theme_transition`], which also
//! cross-fades the old look into the new one.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod palette;
pub(crate) mod sizing;
pub(crate) mod typography;

pub(crate) use palette::{Palette, DARK, LIGHT};
pub(crate) use sizing::{
    CONTROL_RADIUS, FIELD_MARGIN, ICON_SIZE, MIN_WINDOW_SIZE, PANEL_CONTENT_MARGIN,
    PANEL_ROW_HEIGHT, SELECTION_MAX_WIDTH, SELECTION_MIN_WIDTH, SELECTION_WIDTH, SHEET_GAP,
    SHEET_GAP_MARGIN, SHEET_RADIUS, SMALL_RADIUS, SOURCES_MAX_WIDTH, SOURCES_MIN_WIDTH,
    SOURCES_WIDTH, SWATCH_RADIUS, TIMELINE_BETWEEN_PANELS, TIMELINE_HEIGHT, TIMELINE_MAX_HEIGHT,
    TIMELINE_MIN_HEIGHT, TIMELINE_REPLAY_HEIGHT, TITLE_ROW_HEIGHT, TOP_BAR_HEIGHT,
};
pub(crate) use typography::{
    body, font_definitions, medium, small, TEXT_BODY, TEXT_CAPTION, TEXT_LABEL, TEXT_LEAD,
    TEXT_TITLE,
};

use crate::state::ColorScheme;
use eframe::egui;

/// The corners of what fills a sheet's lower part: round at the bottom, so
/// that it does not cover the sheet's own corners.
pub(crate) const SHEET_BOTTOM: egui::CornerRadius = egui::CornerRadius {
    nw: 0,
    ne: 0,
    sw: SHEET_RADIUS,
    se: SHEET_RADIUS,
};

/// Installs Octant's fonts and both styles into `context`, then shows
/// `scheme`.
pub(crate) fn install(context: &egui::Context, scheme: ColorScheme) {
    context.set_fonts(typography::font_definitions());
    context.set_style_of(egui::Theme::Dark, style(&DARK));
    context.set_style_of(egui::Theme::Light, style(&LIGHT));
    show(context, scheme);
}

/// Makes `context` show `scheme`; does nothing when it already does.
///
/// egui gives each pass's root `Ui` the style of the theme active when the
/// pass began. Call this only **between** passes, so the next pass starts in
/// the new theme; a change in the middle of a pass would mix the two themes
/// for one frame. [`install`] calls it before the first pass, and
/// [`crate::ui::theme_transition`] at the end of a frame.
pub(crate) fn show(context: &egui::Context, scheme: ColorScheme) {
    if !shows(context, scheme) {
        context.set_theme(egui_theme(scheme));
    }
}

/// Returns `true` when `context` shows `scheme`.
pub(crate) fn shows(context: &egui::Context, scheme: ColorScheme) -> bool {
    context.theme() == egui_theme(scheme)
}

/// Returns the palette of the scheme `context` is showing.
pub(crate) fn active_palette(context: &egui::Context) -> &'static Palette {
    match context.theme() {
        egui::Theme::Dark => &DARK,
        egui::Theme::Light => &LIGHT,
    }
}

/// Returns egui's theme for `scheme`.
fn egui_theme(scheme: ColorScheme) -> egui::Theme {
    match scheme {
        ColorScheme::Dark => egui::Theme::Dark,
        ColorScheme::Light => egui::Theme::Light,
    }
}

/// Builds the complete egui style for `palette`.
pub(crate) fn style(palette: &Palette) -> egui::Style {
    let mut style = egui::Style {
        visuals: visuals(palette),
        ..egui::Style::default()
    };
    style.spacing.item_spacing = egui::vec2(4.0, 2.0);
    style.spacing.interact_size.y = PANEL_ROW_HEIGHT;
    style.spacing.button_padding = egui::vec2(8.0, 3.0);
    style.text_styles = typography::text_styles();
    style
}

/// Maps `palette` onto egui's dark or light visuals.
fn visuals(palette: &Palette) -> egui::Visuals {
    let mut visuals = if palette.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.override_text_color = Some(palette.text_primary);
    visuals.panel_fill = palette.panel_background;
    visuals.window_fill = palette.panel_background;
    visuals.extreme_bg_color = palette.app_background;
    visuals.faint_bg_color = palette.panel_background_alt;
    visuals.window_stroke.color = palette.separator;
    visuals.hyperlink_color = palette.accent;
    visuals.widgets.inactive.bg_fill = palette.panel_background_alt;
    // A button at rest is its outline: no fill.
    visuals.widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
    visuals.widgets.inactive.fg_stroke.color = palette.text_secondary;
    visuals.widgets.hovered.bg_fill = palette.surface_overlay;
    visuals.widgets.hovered.weak_bg_fill = palette.surface_overlay;
    visuals.widgets.hovered.fg_stroke.color = palette.text_primary;
    visuals.widgets.active.bg_fill = palette.panel_background_alt;
    visuals.widgets.active.weak_bg_fill = palette.panel_background_alt;
    visuals.widgets.active.fg_stroke.color = palette.text_primary;
    visuals.widgets.noninteractive.fg_stroke.color = palette.text_muted;
    visuals.widgets.noninteractive.bg_stroke.color = palette.separator;
    visuals.window_corner_radius = SHEET_RADIUS.into();
    visuals.menu_corner_radius = SHEET_RADIUS.into();
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = CONTROL_RADIUS.into();
    }
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.bg_stroke = egui::Stroke::new(1.0_f32, palette.border_strong);
    }
    visuals.selection.bg_fill = palette.selection_background;
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, palette.accent);
    visuals
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_style_uses_its_palette_and_the_type_scale() {
        for palette in [&DARK, &LIGHT] {
            let style = style(palette);
            assert_eq!(style.visuals.dark_mode, palette.dark);
            assert_eq!(
                style.visuals.override_text_color,
                Some(palette.text_primary)
            );
            assert_eq!(style.visuals.panel_fill, palette.panel_background);
            assert!((style.spacing.interact_size.y - PANEL_ROW_HEIGHT).abs() < f32::EPSILON);
            assert_eq!(
                style.text_styles[&egui::TextStyle::Body],
                egui::FontId::proportional(TEXT_BODY)
            );
        }
    }

    #[test]
    fn install_shows_the_scheme_and_the_palette_follows_it() {
        let context = egui::Context::default();
        install(&context, ColorScheme::Dark);
        assert_eq!(context.theme(), egui::Theme::Dark);
        assert_eq!(active_palette(&context), &DARK);
        assert_eq!(
            context.style_of(egui::Theme::Light).visuals.panel_fill,
            LIGHT.panel_background
        );

        assert!(!shows(&context, ColorScheme::Light));
        show(&context, ColorScheme::Light);
        assert!(shows(&context, ColorScheme::Light));
        assert_eq!(context.theme(), egui::Theme::Light);
        assert_eq!(active_palette(&context), &LIGHT);
    }
}
