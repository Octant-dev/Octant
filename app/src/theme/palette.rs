//! # Palette
//!
//! Every color Octant paints with, in a dark and a light variant.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/theme/palette.rs` | Theme | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Palette`] | struct | one color per role, and the trace colors |
//! | [`Palette::trace`] | fn | the trace color of the channel at an index |
//! | [`Palette::channel`] | fn | the color a channel draws in: the one the user picked, else its trace color |
//! | [`Palette::limit`], [`Palette::at_level`] | fn | the color of a limit, and of a value by its level |
//! | [`rgb`], [`to_rgb`] | fn | between a picked [`Rgb`] and an egui color |
//! | [`PALE_SETS`] | const | the named pale color sets the color picker offers; [`Palette::picked`] draws them deeper on white |
//! | [`DARK`], [`LIGHT`] | const | the two palettes |
//!
//! | Role | Dark RGB | Light RGB | Used for |
//! |---|---|---|---|
//! | `panel_background` | 10 10 11 | 242 242 243 | panels, rails, bars, inactive tabs |
//! | `plot_background` | 19 19 21 | 255 255 255 | plot and timeline canvases, pane bodies |
//! | `app_background` | 19 19 21 | 255 255 255 | central area, text fields |
//! | `panel_background_alt` | 30 30 32 | 255 255 255 | raised controls, tiles, framed values, the active tab |
//! | `selection_background` | 45 45 47 | 216 216 219 | selected rows |
//! | `surface_overlay` | 40 40 42 | 228 228 230 | hover feedback |
//! | `separator` | 39 39 41 | 226 226 228 | hairlines between regions |
//! | `border_strong` | 64 64 67 | 204 204 207 | emphasized divisions, ruler ticks |
//! | `text_muted` | 159 159 162 | 107 108 112 | hints, units, inactive icons |
//! | `text_secondary` | 185 185 189 | 79 80 85 | labels, secondary values |
//! | `text_primary` | 237 237 242 | 24 25 31 | primary content |
//! | `accent` | 255 255 255 | 24 25 31 | cursor, selection, active state |
//! | `warning` | 226 172 72 | 148 95 0 | values outside nominal range; a stale link |
//! | `ok` | 112 200 140 | 36 124 70 | a link that is receiving |
//! | `error` | 240 96 90 | 190 52 48 | a link that failed |
//! | `limit_warning` | 226 172 72 | 148 95 0 | a value outside its warning limits, and the line at the limit |
//! | `limit_alarm` | 240 96 90 | 190 52 48 | a value outside its alarm limits, and the line at the limit |
//! | `traces` | white, sand, grays, warm tones | black, browns, grays | plot traces and channel swatches, in channel order |
//! | `measure` | sage, rose | darker green, red | cursors A and B when both are placed |
//! | `flights` | blue, orange | darker blue, orange | the two flights compared, A and B, in every view |
//! | `event` | sand | brown | an event's line and band on a plot, and its label |
//! | `map_sea`, `map_land`, `map_coast` | near black to gray | pale grays | the Earth of a map |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Color32`] (`eframe::egui`); [`ChannelDisplay`], [`Rgb`] |
//! | Used by | [`crate::theme`] (visuals, [`crate::theme::active_palette`]), and through it every region, view and widget |
//!
//! ## Layers
//!
//! Each palette goes from the chrome to the content in steps, so depth reads
//! without borders: in the dark one the chrome is darkest and hover lightest,
//! in the light one the chrome is a pale gray around white content. Text has
//! three emphasis levels. The accent is white on dark and black on light, and
//! [`Palette::warning`] is the only strong hue, reserved for values that need
//! attention. Traces start with white and sand and go on in teal, violet and
//! earth tones, far enough apart to tell all eight from each other, also when
//! they are drawn next to one another: no blue. The values are worked out from one ink on one
//! ground: the text levels are the ink at 100, 76 and 64 %.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::flights::Side;
use crate::state::{ChannelDisplay, Rgb};
use eframe::egui::Color32;
use octant_origin::LimitLevel;

/// One color per role. Regions and widgets read the active one through
/// [`crate::theme::active_palette`]; nothing paints with a literal color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Palette {
    /// `true` for the dark palette; selects egui's dark or light base visuals.
    pub(crate) dark: bool,
    /// Central area and text-field background.
    pub(crate) app_background: Color32,
    /// Panel, rail and bar background.
    pub(crate) panel_background: Color32,
    /// Raised controls, tiles, framed values and the active tab.
    pub(crate) panel_background_alt: Color32,
    /// Hover feedback over rows, tiles and buttons.
    pub(crate) surface_overlay: Color32,
    /// Hairlines between regions and cells.
    pub(crate) separator: Color32,
    /// Emphasized divisions such as timeline ruler ticks.
    pub(crate) border_strong: Color32,
    /// Primary content text.
    pub(crate) text_primary: Color32,
    /// Labels and secondary values.
    pub(crate) text_secondary: Color32,
    /// Hints, units and inactive icons.
    pub(crate) text_muted: Color32,
    /// Cursor, selection and active-state accent.
    pub(crate) accent: Color32,
    /// Selected-row background.
    pub(crate) selection_background: Color32,
    /// Plot and timeline canvas background.
    pub(crate) plot_background: Color32,
    /// Values outside their nominal range; a stale link.
    pub(crate) warning: Color32,
    /// A link that is receiving.
    pub(crate) ok: Color32,
    /// A link that failed.
    pub(crate) error: Color32,
    /// A value outside its warning limits, and a limit line at warning: a
    /// number, arc, bar or line, so it holds 3:1 on every surface it is drawn on.
    pub(crate) limit_warning: Color32,
    /// A value outside its alarm limits, and a limit line at alarm.
    pub(crate) limit_alarm: Color32,
    /// Trace colors, assigned to channels in order and repeated after the last.
    pub(crate) traces: [Color32; 8],
    /// The colors of measurement cursors A and B when both are placed.
    pub(crate) measure: [Color32; 2],
    /// The colors of the two flights compared, A and B.
    pub(crate) flights: [Color32; 2],
    /// The line, band and label of an event of a run.
    pub(crate) event: Color32,
    /// The sea of a map.
    pub(crate) map_sea: Color32,
    /// The land of a map, before its forests and deserts show in it.
    pub(crate) map_land: Color32,
    /// The coast of a map.
    pub(crate) map_coast: Color32,
}

impl Palette {
    /// Returns the trace color of the channel at `index` in its set.
    pub(crate) fn trace(&self, index: usize) -> Color32 {
        self.traces[index % self.traces.len()]
    }

    /// Returns the color a channel draws in: the one the user picked, else
    /// its trace color. Every view asks here, so a pick shows everywhere.
    pub(crate) fn channel(&self, display: &ChannelDisplay) -> Color32 {
        display
            .color
            .map_or_else(|| self.trace(display.trace), |color| self.picked(color))
    }

    /// Returns the color of one of two flights compared.
    pub(crate) fn flight(&self, side: Side) -> Color32 {
        let [a, b] = self.flights;
        match side {
            Side::A => a,
            Side::B => b,
        }
    }

    /// Returns the color of a limit at `level`, and of what is past it.
    pub(crate) fn limit(&self, level: LimitLevel) -> Color32 {
        match level {
            LimitLevel::Alarm => self.limit_alarm,
            LimitLevel::Warning | LimitLevel::Normal => self.limit_warning,
        }
    }

    /// Returns the color a value at `level` is drawn in: `normal` within its
    /// limits, amber at a warning and red at an alarm.
    pub(crate) fn at_level(&self, level: LimitLevel, normal: Color32) -> Color32 {
        match level {
            LimitLevel::Normal => normal,
            LimitLevel::Warning | LimitLevel::Alarm => self.limit(level),
        }
    }

    /// Returns what the picked `color` is drawn as: one of [`PALE_SETS`] is
    /// drawn deeper on white, in its own hue; any other color is the user's
    /// own and stays as it is in both themes.
    pub(crate) fn picked(&self, color: Rgb) -> Color32 {
        let deeper = || {
            PALE_SETS
                .iter()
                .zip(&DEEP_SETS)
                .find_map(|((_, pale), deep)| {
                    let index = pale.iter().position(|one| *one == color)?;
                    Some(deep[index])
                })
        };
        rgb(if self.dark { None } else { deeper() }.unwrap_or(color))
    }
}

/// Returns a picked color as egui draws it.
pub(crate) fn rgb(color: Rgb) -> Color32 {
    let [r, g, b] = color.0;
    Color32::from_rgb(r, g, b)
}

/// Returns an egui color as a picked one, dropping its opacity.
pub(crate) fn to_rgb(color: Color32) -> Rgb {
    Rgb([color.r(), color.g(), color.b()])
}

/// The pale color sets the color picker offers, by name: muted tones that sit
/// with the plot's quiet palette and stay readable at 30 % on the plot
/// background. Each reads well for states that mean opposite things (a pale
/// green and a pale red are in the first set).
pub(crate) const PALE_SETS: [(&str, [Rgb; 8]); 3] = [
    (
        "Pastel",
        [
            Rgb([0x9f, 0xc8, 0x9a]),
            Rgb([0xe0, 0x9a, 0x93]),
            Rgb([0x9d, 0xb8, 0xd9]),
            Rgb([0xe3, 0xc5, 0x86]),
            Rgb([0xbf, 0xa6, 0xd8]),
            Rgb([0x8f, 0xc9, 0xc3]),
            Rgb([0xe0, 0xa8, 0xc4]),
            Rgb([0xc4, 0xd4, 0x8c]),
        ],
    ),
    (
        "Stone",
        [
            Rgb([0xe8, 0xea, 0xe9]),
            Rgb([0xd6, 0xb6, 0x8c]),
            Rgb([0x9a, 0x9f, 0x9c]),
            Rgb([0xc7, 0xa1, 0x96]),
            Rgb([0xb9, 0xb2, 0xa3]),
            Rgb([0x7d, 0x83, 0x80]),
            Rgb([0xa8, 0x9a, 0x86]),
            Rgb([0xcf, 0xca, 0xc0]),
        ],
    ),
    (
        "Mist",
        [
            Rgb([0xb7, 0xd3, 0xc6]),
            Rgb([0xd8, 0xb9, 0xb4]),
            Rgb([0xb3, 0xc4, 0xd6]),
            Rgb([0xd9, 0xcf, 0xb0]),
            Rgb([0xc8, 0xbf, 0xd6]),
            Rgb([0xa9, 0xc7, 0xd0]),
            Rgb([0xd4, 0xc0, 0xcb]),
            Rgb([0xc5, 0xcc, 0xb2]),
        ],
    ),
];

/// What the colors of [`PALE_SETS`] are drawn as on the light palette's white,
/// where the pale ones would hardly show: the same hues, deeper.
const DEEP_SETS: [[Rgb; 8]; 3] = [
    // Pastel.
    [
        Rgb([0x45, 0x7f, 0x3f]),
        Rgb([0xb2, 0x54, 0x4e]),
        Rgb([0x4f, 0x74, 0xa0]),
        Rgb([0x82, 0x61, 0x00]),
        Rgb([0x84, 0x61, 0xa5]),
        Rgb([0x18, 0x7e, 0x77]),
        Rgb([0x9b, 0x52, 0x7a]),
        Rgb([0x5f, 0x6f, 0x02]),
    ],
    // Stone.
    [
        Rgb([0x28, 0x2a, 0x29]),
        Rgb([0x67, 0x44, 0x08]),
        Rgb([0x61, 0x67, 0x63]),
        Rgb([0x77, 0x4e, 0x42]),
        Rgb([0x5a, 0x53, 0x42]),
        Rgb([0x7a, 0x81, 0x7d]),
        Rgb([0x74, 0x64, 0x4c]),
        Rgb([0x45, 0x40, 0x35]),
    ],
    // Mist.
    [
        Rgb([0x3e, 0x6c, 0x59]),
        Rgb([0x89, 0x5b, 0x54]),
        Rgb([0x51, 0x6b, 0x86]),
        Rgb([0x6d, 0x5d, 0x29]),
        Rgb([0x6d, 0x5f, 0x82]),
        Rgb([0x3f, 0x72, 0x80]),
        Rgb([0x78, 0x5a, 0x6b]),
        Rgb([0x5f, 0x69, 0x40]),
    ],
];

/// The dark palette: near-black neutral surfaces, a white accent.
pub(crate) const DARK: Palette = Palette {
    dark: true,
    app_background: Color32::from_rgb(19, 19, 21),
    panel_background: Color32::from_rgb(10, 10, 11),
    panel_background_alt: Color32::from_rgb(30, 30, 32),
    surface_overlay: Color32::from_rgb(40, 40, 42),
    separator: Color32::from_rgb(39, 39, 41),
    border_strong: Color32::from_rgb(64, 64, 67),
    text_primary: Color32::from_rgb(237, 237, 242),
    text_secondary: Color32::from_rgb(185, 185, 189),
    text_muted: Color32::from_rgb(159, 159, 162),
    accent: Color32::from_rgb(255, 255, 255),
    selection_background: Color32::from_rgb(45, 45, 47),
    plot_background: Color32::from_rgb(19, 19, 21),
    warning: Color32::from_rgb(226, 172, 72),
    ok: Color32::from_rgb(112, 200, 140),
    error: Color32::from_rgb(240, 96, 90),
    limit_warning: Color32::from_rgb(226, 172, 72),
    limit_alarm: Color32::from_rgb(240, 96, 90),
    traces: [
        Color32::from_rgb(237, 237, 242),
        Color32::from_rgb(224, 184, 136),
        Color32::from_rgb(125, 213, 210),
        Color32::from_rgb(185, 159, 235),
        Color32::from_rgb(66, 170, 164),
        Color32::from_rgb(156, 94, 56),
        Color32::from_rgb(136, 109, 152),
        Color32::from_rgb(165, 144, 69),
    ],
    measure: [
        Color32::from_rgb(159, 191, 154),
        Color32::from_rgb(214, 154, 144),
    ],
    flights: [
        Color32::from_rgb(122, 178, 250),
        Color32::from_rgb(246, 166, 84),
    ],
    event: Color32::from_rgb(214, 190, 140),
    map_sea: Color32::from_rgb(13, 14, 17),
    map_land: Color32::from_rgb(37, 38, 41),
    map_coast: Color32::from_rgb(100, 105, 111),
};

/// The light palette: the same roles on white content inside pale-gray
/// chrome, a black accent.
pub(crate) const LIGHT: Palette = Palette {
    dark: false,
    app_background: Color32::from_rgb(255, 255, 255),
    panel_background: Color32::from_rgb(242, 242, 243),
    panel_background_alt: Color32::from_rgb(255, 255, 255),
    surface_overlay: Color32::from_rgb(228, 228, 230),
    separator: Color32::from_rgb(226, 226, 228),
    border_strong: Color32::from_rgb(204, 204, 207),
    text_primary: Color32::from_rgb(24, 25, 31),
    text_secondary: Color32::from_rgb(79, 80, 85),
    text_muted: Color32::from_rgb(107, 108, 112),
    accent: Color32::from_rgb(24, 25, 31),
    selection_background: Color32::from_rgb(216, 216, 219),
    plot_background: Color32::from_rgb(255, 255, 255),
    warning: Color32::from_rgb(148, 95, 0),
    ok: Color32::from_rgb(36, 124, 70),
    error: Color32::from_rgb(190, 52, 48),
    limit_warning: Color32::from_rgb(148, 95, 0),
    limit_alarm: Color32::from_rgb(190, 52, 48),
    traces: [
        Color32::from_rgb(24, 25, 31),
        Color32::from_rgb(148, 98, 42),
        Color32::from_rgb(3, 95, 90),
        Color32::from_rgb(122, 87, 150),
        Color32::from_rgb(82, 147, 147),
        Color32::from_rgb(98, 58, 6),
        Color32::from_rgb(74, 48, 111),
        Color32::from_rgb(181, 140, 11),
    ],
    measure: [
        Color32::from_rgb(60, 110, 56),
        Color32::from_rgb(150, 66, 56),
    ],
    flights: [
        Color32::from_rgb(28, 96, 186),
        Color32::from_rgb(168, 82, 4),
    ],
    event: Color32::from_rgb(138, 98, 40),
    map_sea: Color32::from_rgb(232, 235, 238),
    map_land: Color32::from_rgb(250, 250, 249),
    map_coast: Color32::from_rgb(142, 149, 156),
};

#[cfg(test)]
mod tests {
    use super::*;

    /// Relative luminance of a color, 0 (black) to 1 (white), per WCAG 2.
    fn luminance(color: Color32) -> f64 {
        let channel = |value: u8| {
            let value = f64::from(value) / 255.0;
            if value <= 0.039_28 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
    }

    /// WCAG contrast ratio between two colors, 1 to 21.
    fn contrast(a: Color32, b: Color32) -> f64 {
        let (light, dark) = {
            let (a, b) = (luminance(a), luminance(b));
            (a.max(b), a.min(b))
        };
        (light + 0.05) / (dark + 0.05)
    }

    #[test]
    fn the_state_knows_how_many_trace_colors_there_are() {
        for palette in [DARK, LIGHT] {
            assert_eq!(palette.traces.len(), crate::state::display::TRACE_COLORS);
        }
    }

    #[test]
    fn trace_colors_repeat_after_the_last() {
        for palette in [DARK, LIGHT] {
            assert_eq!(palette.trace(0), palette.trace(palette.traces.len()));
        }
    }

    #[test]
    fn body_text_is_readable_on_every_surface_in_both_palettes() {
        for palette in [DARK, LIGHT] {
            for surface in [
                palette.panel_background,
                palette.plot_background,
                palette.panel_background_alt,
                palette.selection_background,
            ] {
                // WCAG AA for normal text.
                assert!(
                    contrast(palette.text_primary, surface) >= 4.5,
                    "{palette:?}"
                );
                assert!(
                    contrast(palette.text_secondary, surface) >= 4.5,
                    "{palette:?}"
                );
            }
        }
    }

    #[test]
    fn hints_and_units_are_readable_on_the_surfaces_they_are_on() {
        for palette in [DARK, LIGHT] {
            for surface in [
                palette.panel_background,
                palette.plot_background,
                palette.panel_background_alt,
            ] {
                let ratio = contrast(palette.text_muted, surface);
                assert!(ratio >= 4.5, "{ratio:.2} on {surface:?}");
            }
        }
    }

    /// A color's lightness and two hue axes in the `OKLab` color space.
    fn oklab(color: Color32) -> [f64; 3] {
        let linear = |value: u8| {
            let value = f64::from(value) / 255.0;
            if value <= 0.040_45 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        let (red, green, blue) = (linear(color.r()), linear(color.g()), linear(color.b()));
        let l = (0.412_221 * red + 0.536_333 * green + 0.051_446 * blue).cbrt();
        let m = (0.211_903 * red + 0.680_700 * green + 0.107_397 * blue).cbrt();
        let s = (0.088_302 * red + 0.281_719 * green + 0.629_979 * blue).cbrt();
        [
            0.210_454 * l + 0.793_618 * m - 0.004_072 * s,
            1.977_998 * l - 2.428_592 * m + 0.450_594 * s,
            0.025_904 * l + 0.782_772 * m - 0.808_676 * s,
        ]
    }

    /// The angle between the hues of two colors, in degrees.
    fn hue_apart(one: Color32, other: Color32) -> f64 {
        let hue = |color| {
            let [_, a, b] = oklab(color);
            b.atan2(a).to_degrees()
        };
        let apart = (hue(one) - hue(other)).rem_euclid(360.0);
        apart.min(360.0 - apart)
    }

    #[test]
    fn a_channel_keeps_its_hue_when_the_theme_changes() {
        // The first is the text's own: white on black, black on white.
        for index in 1..DARK.traces.len() {
            let apart = hue_apart(DARK.trace(index), LIGHT.trace(index));
            assert!(apart <= 20.0, "color {index}: {apart} degrees");
        }
    }

    #[test]
    fn a_color_from_the_sets_is_drawn_deeper_on_white_in_the_same_hue() {
        for (set, colors) in PALE_SETS {
            for color in colors {
                let (dark, light) = (DARK.picked(color), LIGHT.picked(color));
                assert_eq!(dark, rgb(color), "{set}: as it is on the dark palette");
                for (shown, palette) in [(dark, DARK), (light, LIGHT)] {
                    let ratio = contrast(shown, palette.plot_background);
                    assert!(ratio >= 3.0, "{set} {shown:?}: {ratio}");
                }
                // A gray has no hue to keep.
                let [_, a, b] = oklab(dark);
                if a.hypot(b) > 0.02 {
                    let apart = hue_apart(dark, light);
                    assert!(apart <= 20.0, "{set} {dark:?} {light:?}: {apart} degrees");
                }
            }
        }
    }

    #[test]
    fn a_color_of_the_users_own_is_the_same_in_both_themes() {
        for own in [
            Rgb([0xe0, 0x20, 0x90]),
            Rgb([0, 0, 0]),
            Rgb([255, 255, 255]),
        ] {
            assert_eq!(DARK.picked(own), rgb(own));
            assert_eq!(LIGHT.picked(own), rgb(own));
        }
    }

    #[test]
    fn any_two_trace_colors_can_be_told_apart_and_all_show_on_the_plot() {
        for palette in [DARK, LIGHT] {
            for (index, one) in palette.traces.iter().enumerate() {
                assert!(contrast(*one, palette.plot_background) >= 3.0, "{one:?}");
                for other in &palette.traces[index + 1..] {
                    let (a, b) = (oklab(*one), oklab(*other));
                    let apart = a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f64>();
                    assert!(apart.sqrt() >= 0.12, "{one:?} and {other:?}");
                }
            }
        }
    }

    #[test]
    fn the_limit_colors_show_on_the_card_and_the_plot_in_both_palettes() {
        // Amber for a warning and red for an alarm are drawn as big numbers,
        // arcs, bars and lines: graphics and large text, WCAG 3:1.
        for palette in [DARK, LIGHT] {
            for surface in [
                palette.panel_background_alt,
                palette.surface_overlay,
                palette.plot_background,
            ] {
                for color in [palette.limit_warning, palette.limit_alarm] {
                    assert!(contrast(color, surface) >= 3.0, "{color:?} on {surface:?}");
                }
            }
            assert_ne!(palette.limit_warning, palette.limit_alarm);
            // Neither reads as the primary text it replaces.
            assert_ne!(palette.limit_warning, palette.text_primary);
            assert_ne!(palette.limit_alarm, palette.text_primary);
        }
    }

    #[test]
    fn the_two_flights_are_told_apart_and_stand_out_in_both_palettes() {
        for palette in [DARK, LIGHT] {
            let [a, b] = palette.flights;
            assert!(hue_apart(a, b) > 120.0, "{a:?} and {b:?}");
            for surface in [palette.panel_background, palette.plot_background] {
                for color in [a, b] {
                    // Their values are written in them.
                    assert!(contrast(color, surface) >= 4.5, "{color:?}");
                }
            }
        }
    }

    #[test]
    fn the_first_trace_stands_out_from_the_plot() {
        for palette in [DARK, LIGHT] {
            assert!(contrast(palette.trace(0), palette.plot_background) >= 7.0);
        }
    }

    #[test]
    fn a_level_is_its_own_color_and_normal_is_the_one_given() {
        for palette in [DARK, LIGHT] {
            let normal = palette.text_primary;
            assert_eq!(palette.at_level(LimitLevel::Normal, normal), normal);
            assert_eq!(
                palette.at_level(LimitLevel::Warning, normal),
                palette.limit_warning
            );
            assert_eq!(
                palette.at_level(LimitLevel::Alarm, normal),
                palette.limit_alarm
            );
        }
    }
}
