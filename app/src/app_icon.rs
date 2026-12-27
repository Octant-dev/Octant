//! # App Icon
//!
//! Octant's icon for the native window and the taskbar: on a white rounded
//! square, Octant's mark in black with two bands fading in behind its arm (the
//! full form of the mark of [`crate::ui::widgets::logo`]); transparent outside the rounded
//! corners.
//! The Windows executable carries the same image as `octant-app-icon.ico`,
//! embedded by `app/build.rs`.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/app_icon.rs` | Entry | Arturo de los Rios | 2026-11-21 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`icon`] | fn | the icon decoded for the windows, once: every call returns the same shared image, so a window description built every frame does not change the window's icon each frame; `None`, with a warning logged, if the embedded image cannot be read |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `app/assets/app-icon/octant-app-icon-256.png` (embedded with `include_bytes!`); `eframe::icon_data`; `std::sync`; `tracing` |
//! | Used by | [`crate::app::run`] (sets it on the main window), [`crate::ui::views::terminal`] (on the terminal's window) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use eframe::egui;

/// The icon as a 256 × 256 PNG with an alpha channel.
const PNG: &[u8] = include_bytes!("../assets/app-icon/octant-app-icon-256.png");

/// The icon decoded for the windows, decoded once.
///
/// Every call returns the same shared image. egui tells a window's icon has
/// changed by whether it is the same image in memory, not by its pixels, so a
/// window whose description is built every frame (the terminal's) would
/// otherwise have its icon set again every frame; on Windows that redraws the
/// window's taskbar button each time, and switching between apps then left the
/// desktop black (seen 2026-11-30).
///
/// Returns `None`, and logs a warning once, if the embedded PNG cannot be
/// decoded; the window then keeps eframe's default icon rather than failing to
/// open.
pub(crate) fn icon() -> Option<std::sync::Arc<egui::IconData>> {
    static ICON: std::sync::OnceLock<Option<std::sync::Arc<egui::IconData>>> =
        std::sync::OnceLock::new();
    ICON.get_or_init(|| match eframe::icon_data::from_png_bytes(PNG) {
        Ok(icon) => Some(std::sync::Arc::new(icon)),
        Err(error) => {
            tracing::warn!(%error, "the app icon could not be decoded");
            None
        }
    })
    .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The alpha of the pixel at `(x, y)`.
    fn alpha(icon: &egui::IconData, x: u32, y: u32) -> u8 {
        icon.rgba[((y * icon.width + x) * 4 + 3) as usize]
    }

    #[test]
    fn every_call_returns_the_same_image() {
        let first = icon().unwrap();
        let second = icon().unwrap();
        assert!(std::sync::Arc::ptr_eq(&first, &second));
    }

    #[test]
    fn the_icon_is_a_square_256_pixel_image() {
        let icon = icon().expect("the embedded icon decodes");
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
    }

    #[test]
    fn the_icon_is_transparent_outside_the_rounded_square_and_opaque_inside() {
        let icon = icon().expect("the embedded icon decodes");
        for (x, y) in [(0, 0), (255, 0), (0, 255), (255, 255)] {
            assert_eq!(alpha(&icon, x, y), 0, "corner ({x}, {y})");
        }
        // The tile's top and bottom middles (white tile) and its centre.
        for (x, y) in [(128, 12), (128, 243), (128, 128)] {
            assert_eq!(alpha(&icon, x, y), 255, "inside ({x}, {y})");
        }
    }
}
