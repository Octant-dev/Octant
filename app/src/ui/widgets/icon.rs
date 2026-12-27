//! # Icons
//!
//! The embedded SVG icon catalog, painted aligned to the physical pixel grid.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/widgets/icon.rs` | UI widgets | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Icon`] | enum | 17 icons, each an embedded SVG |
//! | [`Icon::show`] | fn | allocates a square in the layout and paints the icon in it |
//! | [`Icon::paint`] | fn | paints the icon centered on a point, without allocating |
//! | [`snapped_square`] | fn | the pixel-aligned square an icon is painted into |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `app/assets/icons/*.svg` (embedded with `include_bytes!`); `egui::Image`, whose SVG loader `egui_extras` installs in [`crate::app::OctantApp::new`] |
//! | Used by | [`crate::ui::widgets::button`]; the top bar, navigation rail and Sources regions; the welcome page |
//!
//! The SVG files are third-party assets (MIT OR Apache-2.0), except Octant's
//! own `theme_toggle.svg`, `settings.svg`, `previous.svg`, `next.svg`,
//! `add.svg`, `subtract.svg`, `fit.svg`, `earth.svg` and `target.svg`; see
//! `app/assets/icons/NOTICE.md`.
//!
//! ## Why icons are snapped
//!
//! egui rasterizes an SVG at the physical size it will occupy. At fractional
//! display scales such as 125%, a 14-point icon is 17.5 physical pixels and
//! usually starts mid-pixel, so the rasterized image is resampled and its
//! one-pixel strokes smear across two pixels. [`snapped_square`] rounds both
//! the size and the origin to whole physical pixels, so the image maps 1:1
//! onto the screen.
//!
//! ```mermaid
//! flowchart LR
//!     req["center + size<br/>(logical points)"] --> snap["snapped_square()<br/>round to physical pixels"]
//!     snap --> rect["pixel-aligned Rect"]
//!     rect --> raster["egui rasterizes the SVG<br/>at exactly that size"]
//!     raster --> crisp["1:1 on screen"]
//! ```
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use eframe::egui;

/// Pairs an icon's `bytes://` URI with its embedded SVG bytes.
macro_rules! icon_resource {
    ($file_name:literal) => {
        (
            concat!("bytes://octant/icons/", $file_name),
            include_bytes!(concat!("../../../assets/icons/", $file_name)).as_slice(),
        )
    };
}

/// An icon embedded in the binary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Icon {
    /// Left-panel toggle.
    LeftPanelToggle,
    /// Bottom-panel toggle.
    BottomPanelToggle,
    /// Right-panel toggle.
    RightPanelToggle,
    /// Half-filled circle: switches between the dark and light themes.
    ThemeToggle,
    /// Circled arrow: open a recording.
    OpenRecording,
    /// A recording file.
    Recording,
    /// Arrow into a tray: drop files here.
    Download,
    /// Small cross: dismiss.
    Close,
    /// Triangle with an exclamation mark: a warning or an error.
    Warning,
    /// A line chart: a channel that is a number or text.
    TimeSeries,
    /// Stacked bars: an on/off or state channel.
    StateTimeline,
    /// Three dots: a menu.
    More,
    /// A gear: the Settings dialog.
    Settings,
    /// A magnifying glass: find.
    Search,
    /// A chevron to the left: the one before.
    Previous,
    /// A chevron to the right: the one after.
    Next,
    /// A plus: a new one, or nearer.
    Add,
    /// A minus: farther.
    Subtract,
    /// The corners of a frame: all of it.
    Fit,
    /// A globe: the whole Earth.
    Earth,
    /// Cross hairs: the vehicle.
    Target,
}

impl Icon {
    /// Every icon, for exhaustive tests.
    #[cfg(test)]
    const ALL: [Self; 21] = [
        Self::LeftPanelToggle,
        Self::BottomPanelToggle,
        Self::RightPanelToggle,
        Self::ThemeToggle,
        Self::OpenRecording,
        Self::Recording,
        Self::Download,
        Self::Close,
        Self::Warning,
        Self::TimeSeries,
        Self::StateTimeline,
        Self::More,
        Self::Settings,
        Self::Search,
        Self::Previous,
        Self::Next,
        Self::Add,
        Self::Subtract,
        Self::Fit,
        Self::Earth,
        Self::Target,
    ];

    /// Allocates a `size` square in the layout and paints the icon in it.
    pub(crate) fn show(self, ui: &mut egui::Ui, size: f32, tint: egui::Color32) -> egui::Response {
        let (rect, response) =
            ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::hover());
        self.paint(ui, rect.center(), size, tint);
        response
    }

    /// Paints the icon centered on `center` without allocating layout space,
    /// snapped to whole physical pixels.
    pub(crate) fn paint(self, ui: &egui::Ui, center: egui::Pos2, size: f32, tint: egui::Color32) {
        let rect = snapped_square(center, size, ui.ctx().pixels_per_point());
        let (uri, bytes) = self.resource();
        egui::Image::from_bytes(uri, bytes)
            .tint(tint)
            .paint_at(ui, rect);
    }

    /// Returns the icon's URI and SVG bytes.
    fn resource(self) -> (&'static str, &'static [u8]) {
        match self {
            Self::LeftPanelToggle => icon_resource!("left_panel_toggle.svg"),
            Self::BottomPanelToggle => icon_resource!("bottom_panel_toggle.svg"),
            Self::RightPanelToggle => icon_resource!("right_panel_toggle.svg"),
            Self::ThemeToggle => icon_resource!("theme_toggle.svg"),
            Self::OpenRecording => icon_resource!("open_recording.svg"),
            Self::Recording => icon_resource!("recording.svg"),
            Self::Download => icon_resource!("download.svg"),
            Self::Close => icon_resource!("close_small.svg"),
            Self::Warning => icon_resource!("warn.svg"),
            Self::TimeSeries => icon_resource!("view_timeseries.svg"),
            Self::StateTimeline => icon_resource!("view_state_timeline.svg"),
            Self::More => icon_resource!("more.svg"),
            Self::Settings => icon_resource!("settings.svg"),
            Self::Search => icon_resource!("search.svg"),
            Self::Previous => icon_resource!("previous.svg"),
            Self::Next => icon_resource!("next.svg"),
            Self::Add => icon_resource!("add.svg"),
            Self::Subtract => icon_resource!("subtract.svg"),
            Self::Fit => icon_resource!("fit.svg"),
            Self::Earth => icon_resource!("earth.svg"),
            Self::Target => icon_resource!("target.svg"),
        }
    }
}

/// Returns the square of side `size` centered on `center`, with its side and
/// origin rounded to whole physical pixels at `pixels_per_point`.
///
/// The side never rounds below one physical pixel.
pub(crate) fn snapped_square(center: egui::Pos2, size: f32, pixels_per_point: f32) -> egui::Rect {
    let snap = |points: f32| (points * pixels_per_point).round() / pixels_per_point;
    let snapped_side = snap(size).max(1.0 / pixels_per_point);
    let min = egui::pos2(
        snap(center.x - snapped_side / 2.0),
        snap(center.y - snapped_side / 2.0),
    );
    egui::Rect::from_min_size(min, egui::Vec2::splat(snapped_side))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns `true` when `points` lands on a whole physical pixel.
    fn on_pixel_grid(points: f32, pixels_per_point: f32) -> bool {
        let pixels = points * pixels_per_point;
        (pixels - pixels.round()).abs() < 1e-3
    }

    #[test]
    fn every_icon_is_a_unique_embedded_svg() {
        let mut uris = std::collections::BTreeSet::new();
        for icon in Icon::ALL {
            let (uri, bytes) = icon.resource();
            assert!(uris.insert(uri), "{icon:?} reuses {uri}");
            let text = std::str::from_utf8(bytes).unwrap();
            assert!(text.contains("<svg"), "{icon:?} is not an SVG");
        }
    }

    #[test]
    fn snapped_square_is_pixel_aligned_at_common_scales() {
        for pixels_per_point in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for (x, y) in [(10.0, 10.0), (13.3, 7.9), (101.45, 33.33)] {
                let rect = snapped_square(egui::pos2(x, y), 14.0, pixels_per_point);
                assert!(
                    on_pixel_grid(rect.min.x, pixels_per_point),
                    "x at {pixels_per_point}"
                );
                assert!(
                    on_pixel_grid(rect.min.y, pixels_per_point),
                    "y at {pixels_per_point}"
                );
                assert!(
                    on_pixel_grid(rect.width(), pixels_per_point),
                    "w at {pixels_per_point}"
                );
                assert!(
                    (rect.width() - rect.height()).abs() < 1e-3,
                    "square at {pixels_per_point}"
                );
            }
        }
    }

    #[test]
    fn snapped_square_stays_centered_within_half_a_pixel() {
        let pixels_per_point = 1.25;
        let center = egui::pos2(40.3, 12.7);
        let rect = snapped_square(center, 14.0, pixels_per_point);
        let tolerance = 1.0 / pixels_per_point;
        assert!((rect.center().x - center.x).abs() <= tolerance);
        assert!((rect.center().y - center.y).abs() <= tolerance);
    }

    #[test]
    fn snapped_square_is_never_smaller_than_one_pixel() {
        let rect = snapped_square(egui::pos2(0.0, 0.0), 0.1, 1.0);
        assert!((rect.width() - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn snapping_is_exact_at_whole_pixel_scale() {
        let rect = snapped_square(egui::pos2(20.0, 20.0), 14.0, 1.0);
        assert_eq!(
            rect,
            egui::Rect::from_min_size(egui::pos2(13.0, 13.0), egui::vec2(14.0, 14.0))
        );
    }
}
