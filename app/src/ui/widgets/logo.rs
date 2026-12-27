//! # Logo
//!
//! Octant's mark: the frame of the instrument, an arm and its arc, with the
//! index arm swung across them. It is drawn from embedded SVG
//! (`app/assets/logo/`), so egui rasterizes it crisply at any size, in black on
//! the light theme and in white on the dark one. This is the small form: heavier
//! strokes and no bands, so it stays clear at the size of the top bar. The app
//! icon carries the full form.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/widgets/logo.rs` | UI widgets | Arturo de los Rios | 2026-11-14 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | allocates a square of a given side and draws the mark in it; returns the response |
//!
//! ```text
//!      ▟▌▜▙      the frame and its arc,
//!     ▟█ ▝█▙     the index arm across them,
//!    ▟█   ▝█▙    in the ink of the theme
//!   ▟█▄▄▄▄▄▝█▙
//! ```
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `app/assets/logo/octant-logo-{black,white}.svg` (embedded with `include_bytes!`); [`crate::theme`] (the active palette); [`super::icon::snapped_square`] |
//! | Used by | the welcome page in [`crate::ui::regions::workspace`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::theme;
use eframe::egui;

/// The mark in black, for light palettes.
const BLACK: (&str, &[u8]) = (
    "bytes://octant/logo/octant-logo-black.svg",
    include_bytes!("../../../assets/logo/octant-logo-black.svg"),
);
/// The mark in white, for dark palettes.
const WHITE: (&str, &[u8]) = (
    "bytes://octant/logo/octant-logo-white.svg",
    include_bytes!("../../../assets/logo/octant-logo-white.svg"),
);
/// Accessible name of the mark.
const LABEL: &str = "Octant logo";

/// Allocates a `side` square and draws the mark in it, in the ink of the
/// active palette. The response carries the accessible name "Octant logo".
pub(crate) fn show(ui: &mut egui::Ui, side: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, LABEL));
    let (uri, bytes) = source(theme::active_palette(ui.ctx()));
    let square = super::icon::snapped_square(rect.center(), side, ui.ctx().pixels_per_point());
    egui::Image::from_bytes(uri, bytes).paint_at(ui, square);
    response
}

/// The mark to draw on `palette`: white on a dark palette, black on a light one.
fn source(palette: &theme::Palette) -> (&'static str, &'static [u8]) {
    if palette.dark {
        WHITE
    } else {
        BLACK
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_takes_the_ink_of_each_palette() {
        assert_eq!(source(&theme::DARK).0, WHITE.0);
        assert_eq!(source(&theme::LIGHT).0, BLACK.0);
    }

    #[test]
    fn both_marks_are_square_svg_in_their_ink() {
        for ((_, bytes), ink) in [(BLACK, "#0a0a0a"), (WHITE, "#ffffff")] {
            let text = std::str::from_utf8(bytes).expect("the mark is UTF-8 SVG");
            assert!(text.starts_with("<svg"), "not an SVG");
            assert!(
                text.contains(r#"viewBox="24.0 6.1 477.7 477.7""#),
                "not cropped to the square"
            );
            assert!(
                text.contains(&format!(r#"fill="{ink}""#)),
                "the body is not {ink}"
            );
        }
    }
}
