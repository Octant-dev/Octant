//! # Typography
//!
//! The type scale, the font families, and the bundled fonts.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/theme/typography.rs` | Theme | Arturo de los Rios | 2026-10-30 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`TEXT_CAPTION`] (10), [`TEXT_LABEL`] (11), [`TEXT_BODY`] (12), [`TEXT_DISPLAY`] (30) | const | the type scale, in points |
//! | [`small`], [`body`] | fn | words of the label size, and of the body size, in a color |
//! | [`medium`] | fn | Inter Medium family, for headings and emphasis |
//! | [`mono_medium`] | fn | JetBrains Mono Medium family, for headline numbers |
//! | [`text_styles`] | fn (`pub(super)`) | egui text styles mapped onto the scale |
//! | [`font_definitions`] | fn (`pub(super)`) | bundled fonts installed first in each family, egui's as fallbacks |
//!
//! | Token | Size | Used for |
//! |---|---|---|
//! | [`TEXT_CAPTION`] | 10 | uppercase commands, ruler ticks, timestamps |
//! | [`TEXT_LABEL`] | 11 | headings, tab titles, secondary rows |
//! | [`TEXT_BODY`] | 12 | tree rows, inspector values, status text |
//! | [`TEXT_LEAD`] | 14 | the line of text under a page title |
//! | [`TEXT_TITLE`] | 48 | page titles, such as "Welcome to Octant" |
//! | [`TEXT_DISPLAY`] | 30 | headline metric values |
//!
//! A compile-time assertion keeps the scale strictly increasing.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `app/assets/fonts/*.ttf` (embedded with `include_bytes!`); `eframe::egui` |
//! | Used by | [`crate::theme`] ([`text_styles`], [`font_definitions`], re-exports); [`medium`] by the panel titles; [`mono_medium`] is installed, ready for headline numbers |
//!
//! ## Fonts
//!
//! Octant bundles Inter (interface) and JetBrains Mono (numbers, timestamps),
//! both under the SIL Open Font License; the licenses are in
//! `app/assets/fonts/`. egui's own fonts stay installed as fallbacks, so
//! symbols the bundled fonts lack still render.
//!
//! Inter's digits are of different widths, which makes a line with a changing
//! number twitch. `tools/tabular-digits.js` pointed the digits of both files at
//! the font's own set of equally wide ones; nothing else in them differs from
//! the published fonts.
//!
//! ```mermaid
//! flowchart LR
//!     proportional["Proportional"] --> inter_r["Inter Regular"] --> fallback["egui fallbacks"]
//!     medium["medium()"] --> inter_m["Inter Medium"] --> fallback
//!     monospace["Monospace"] --> mono_r["JetBrains Mono Regular"] --> fallback
//!     mono_medium["mono_medium()"] --> mono_m["JetBrains Mono Medium"] --> fallback
//! ```
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use eframe::egui;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Caption size: uppercase command labels, ruler ticks and timestamps.
pub(crate) const TEXT_CAPTION: f32 = 10.0;
/// Label size: panel headings, tab titles and secondary rows.
pub(crate) const TEXT_LABEL: f32 = 11.0;
/// Body size: tree rows, inspector values and status text.
pub(crate) const TEXT_BODY: f32 = 12.0;
/// Lead size: the line of text under a page title.
pub(crate) const TEXT_LEAD: f32 = 14.0;
/// Heading size, for egui's [`egui::TextStyle::Heading`].
const TEXT_HEADING: f32 = 15.0;
/// Title size: page titles.
pub(crate) const TEXT_TITLE: f32 = 48.0;
/// Display size: headline metric values.
pub(crate) const TEXT_DISPLAY: f32 = 30.0;

/// Returns `text` as words of the label size: a hint, a unit, a count.
pub(crate) fn small(text: impl Into<String>, color: egui::Color32) -> egui::RichText {
    egui::RichText::new(text).size(TEXT_LABEL).color(color)
}

/// Returns `text` as words of the body size: a name, a value, a sentence.
pub(crate) fn body(text: impl Into<String>, color: egui::Color32) -> egui::RichText {
    egui::RichText::new(text).size(TEXT_BODY).color(color)
}

/// Font-data key of Inter Regular.
const INTER_REGULAR: &str = "Inter-Regular";
/// Font-data key of Inter Medium.
const INTER_MEDIUM: &str = "Inter-Medium";
/// Font-data key of JetBrains Mono Regular.
const MONO_REGULAR: &str = "JetBrainsMono-Regular";
/// Font-data key of JetBrains Mono Medium.
const MONO_MEDIUM: &str = "JetBrainsMono-Medium";

/// The bundled font files, by font-data key.
const BUNDLED_FONTS: [(&str, &[u8]); 4] = [
    (
        INTER_REGULAR,
        include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
    ),
    (
        INTER_MEDIUM,
        include_bytes!("../../assets/fonts/Inter-Medium.ttf"),
    ),
    (
        MONO_REGULAR,
        include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf"),
    ),
    (
        MONO_MEDIUM,
        include_bytes!("../../assets/fonts/JetBrainsMono-Medium.ttf"),
    ),
];

/// Medium-weight proportional family for headings and emphasized labels.
pub(crate) fn medium() -> egui::FontFamily {
    egui::FontFamily::Name(INTER_MEDIUM.into())
}

/// Medium-weight monospace family for headline numeric values.
pub(crate) fn mono_medium() -> egui::FontFamily {
    egui::FontFamily::Name(MONO_MEDIUM.into())
}

/// Maps egui's text styles onto the type scale.
pub(super) fn text_styles() -> BTreeMap<egui::TextStyle, egui::FontId> {
    [
        (
            egui::TextStyle::Small,
            egui::FontId::proportional(TEXT_CAPTION),
        ),
        (egui::TextStyle::Body, egui::FontId::proportional(TEXT_BODY)),
        (
            egui::TextStyle::Button,
            egui::FontId::proportional(TEXT_LABEL),
        ),
        (
            egui::TextStyle::Monospace,
            egui::FontId::monospace(TEXT_LABEL),
        ),
        (
            egui::TextStyle::Heading,
            egui::FontId::new(TEXT_HEADING, medium()),
        ),
    ]
    .into()
}

/// Builds egui's font definitions: the bundled fonts first in each family,
/// egui's defaults after them as fallbacks.
pub(crate) fn font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in BUNDLED_FONTS {
        fonts.font_data.insert(
            name.to_owned(),
            Arc::new(egui::FontData::from_static(bytes)),
        );
    }

    let fallbacks =
        |family: &egui::FontFamily| fonts.families.get(family).cloned().unwrap_or_default();
    let proportional = fallbacks(&egui::FontFamily::Proportional);
    let monospace = fallbacks(&egui::FontFamily::Monospace);
    let family = |primary: &str, fallbacks: &[String]| {
        std::iter::once(primary.to_owned())
            .chain(fallbacks.iter().cloned())
            .collect::<Vec<_>>()
    };
    fonts.families.insert(
        egui::FontFamily::Proportional,
        family(INTER_REGULAR, &proportional),
    );
    fonts.families.insert(
        egui::FontFamily::Monospace,
        family(MONO_REGULAR, &monospace),
    );
    fonts
        .families
        .insert(medium(), family(INTER_MEDIUM, &proportional));
    fonts
        .families
        .insert(mono_medium(), family(MONO_MEDIUM, &monospace));
    fonts
}

// The scale must strictly increase from caption to display. Checked at
// compile time, so a token edit that breaks the hierarchy does not build.
const _: () = assert!(
    TEXT_CAPTION < TEXT_LABEL
        && TEXT_LABEL < TEXT_BODY
        && TEXT_BODY < TEXT_LEAD
        && TEXT_LEAD < TEXT_HEADING
        && TEXT_HEADING < TEXT_DISPLAY
        && TEXT_DISPLAY < TEXT_TITLE
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_font_is_installed_and_non_empty() {
        let fonts = font_definitions();
        for (name, bytes) in BUNDLED_FONTS {
            assert!(!bytes.is_empty(), "{name} is empty");
            assert!(
                fonts.font_data.contains_key(name),
                "{name} is not installed"
            );
        }
    }

    #[test]
    fn every_digit_is_as_wide_as_every_other() {
        // `tools/tabular-digits.js` makes Inter so; a new copy of the font
        // needs it again. Without it every changing number moves its line.
        let ctx = egui::Context::default();
        ctx.set_fonts(font_definitions());
        let families = [
            egui::FontFamily::Proportional,
            egui::FontFamily::Monospace,
            medium(),
            mono_medium(),
        ];
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            for family in &families {
                let width = |text: &str| {
                    let font = egui::FontId::new(TEXT_LABEL, family.clone());
                    ui.painter()
                        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
                        .size()
                        .x
                };
                let zeros = width("00\u{202f}000 Hz");
                for text in [
                    "11\u{202f}111 Hz",
                    "72\u{202f}500 Hz",
                    "47\u{202f}174 Hz",
                    "38\u{202f}969 Hz",
                ] {
                    assert!((width(text) - zeros).abs() < 0.01, "{family:?} {text}");
                }
            }
        });
        output.textures_delta.clear();
    }

    #[test]
    fn each_family_puts_its_bundled_font_first_and_keeps_fallbacks() {
        let fonts = font_definitions();
        for (family, primary) in [
            (egui::FontFamily::Proportional, INTER_REGULAR),
            (egui::FontFamily::Monospace, MONO_REGULAR),
            (medium(), INTER_MEDIUM),
            (mono_medium(), MONO_MEDIUM),
        ] {
            let names = &fonts.families[&family];
            assert_eq!(names.first().map(String::as_str), Some(primary));
            assert!(names.len() > 1, "{family:?} has no fallbacks");
        }
    }

    #[test]
    fn text_styles_cover_every_style_the_shell_uses() {
        let styles = text_styles();
        for style in [
            egui::TextStyle::Small,
            egui::TextStyle::Body,
            egui::TextStyle::Button,
            egui::TextStyle::Monospace,
            egui::TextStyle::Heading,
        ] {
            assert!(styles.contains_key(&style), "{style:?} missing");
        }
    }
}
