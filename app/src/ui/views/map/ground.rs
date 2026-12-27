//! # Map Ground
//!
//! Puts the Earth under a map: asks for a picture somewhat larger than the
//! panel, and lays the last one drawn where it belongs.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/map/ground.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | paints the Earth in the area of a frame |
//! | [`colors`] | fn | the Earth's colors for a palette and a look |
//!
//! ## Design
//!
//! A picture is asked for with [`MARGIN`] around the panel, so a map that is
//! dragged has Earth at its edges before the next picture is there, and small
//! moves need no new one. Until a new one is drawn the last one is laid where
//! its latitudes and longitudes are: a zoom stretches it for a frame or two.
//!
//! At rest a point of the picture is a point of the screen, and it is laid on
//! whole ones, so that the coast is as sharp as it was drawn.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Host`], [`Ground`]; [`Frame`]; [`Palette`]; `octant_scene` (what a picture is asked with) |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::frame::Frame;
use crate::map_host::{Ground, Host};
use crate::state::views::MapLook;
use crate::state::ViewId;
use crate::theme::palette::Palette;
use eframe::egui;
use octant_scene::{MapColors, MapView};

/// How much larger than the panel a picture is, across and down.
const MARGIN: f64 = 1.25;
/// How strongly forests, deserts and ridges show in the land's color.
const RELIEF: f32 = 0.5;

/// Returns the colors of the Earth in `palette`, drawn or as photographed.
pub(crate) fn colors(palette: &Palette, look: MapLook) -> MapColors {
    let parts = |color: egui::Color32| [color.r(), color.g(), color.b()];
    MapColors {
        sea: parts(palette.map_sea),
        land: parts(palette.map_land),
        coast: parts(palette.map_coast),
        photograph: match look {
            MapLook::Drawn => 0.0,
            MapLook::Satellite => 1.0,
        },
        relief: RELIEF,
    }
}

/// Returns the picture that covers `frame` and [`MARGIN`] around it, at
/// `scale` picture points for one of the interface.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a panel's size"
)]
fn wanted(frame: &Frame, colors: MapColors, scale: f64) -> MapView {
    let points = |side: f32| (f64::from(side) * MARGIN * scale).round().max(1.0);
    let (wide, high) = (points(frame.rect.width()), points(frame.rect.height()));
    MapView {
        middle: [frame.place.latitude, frame.place.longitude],
        span: [high / (frame.up * scale), wide / (frame.across * scale)],
        size: [wide as u32, high as u32],
        colors,
    }
}

/// Whether a picture of `had` does where `new` is wanted: it is of the same
/// size and scale, and most of its margin is still outside of the panel.
fn does(had: &MapView, new: &MapView) -> bool {
    let near = |a: f64, b: f64, most: f64| (a - b).abs() <= most;
    let turned = (had.middle[1] - new.middle[1] + 180.0).rem_euclid(360.0) - 180.0;
    // Half of what is outside of the panel on one side.
    let room = |span: f64| span * (1.0 - 1.0 / MARGIN) / 4.0;
    had.size == new.size
        && had.colors == new.colors
        && (0..2).all(|k| near(had.span[k], new.span[k], new.span[k] * 1e-9))
        && near(had.middle[0], new.middle[0], room(new.span[0]))
        && near(turned, 0.0, room(new.span[1]))
}

/// Returns where the picture `had` is in `frame`: on whole points of the
/// screen, of which there are `scale` in one of the interface, when it was
/// drawn for this scale.
#[allow(clippy::cast_possible_truncation, reason = "a screen position")]
fn laid(frame: &Frame, had: &MapView, scale: f64) -> egui::Rect {
    let turns = ((frame.place.longitude - had.middle[1]) / 360.0).round() * 360.0;
    let middle = frame.point_of(had.middle[0], had.middle[1] + turns);
    let size = egui::vec2(
        (had.span[1] * frame.across) as f32,
        (had.span[0] * frame.up) as f32,
    );
    let rect = egui::Rect::from_center_size(middle, size);
    let drawn = f64::from(had.size[1]) / scale;
    if (f64::from(size.y) - drawn).abs() * scale > 0.01 {
        return rect;
    }
    let whole = |at: f32| ((f64::from(at) * scale).round() / scale) as f32;
    let corner = egui::pos2(whole(rect.min.x), whole(rect.min.y));
    egui::Rect::from_min_size(corner, size)
}

/// Paints the Earth in the area of `frame`, and asks for another picture when
/// the last does not do. Returns whether there was one to paint.
pub(crate) fn show(
    ui: &egui::Ui,
    host: &Host,
    view: ViewId,
    frame: &Frame,
    colors: MapColors,
) -> bool {
    let scale = f64::from(ui.ctx().pixels_per_point());
    let new = wanted(frame, colors, scale);
    let ground = host.ground(ui.ctx(), view);
    let had = ground.as_ref().map(|ground| &ground.view);
    if !had.is_some_and(|had| does(had, &new)) {
        host.ask(view, new);
    }
    let Some(Ground { texture, view: had }) = ground else {
        return false;
    };
    let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
    let at = laid(frame, &had, scale);
    ui.painter_at(frame.rect)
        .image(texture.id(), at, whole, egui::Color32::WHITE);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::views::MapPlace;
    use crate::theme::palette::DARK;

    /// A panel that shows `latitude`, `longitude` with 10 degrees in sight.
    fn frame(latitude: f64, longitude: f64) -> Frame {
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(800.0, 400.0));
        let place = MapPlace {
            latitude,
            longitude,
            height: 10.0,
        };
        Frame::new(rect, place)
    }

    /// The picture for `frame`.
    fn picture(frame: &Frame) -> MapView {
        wanted(frame, colors(&DARK, MapLook::Drawn), 1.5)
    }

    #[test]
    fn a_picture_does_for_small_moves_and_covers_the_panel_all_the_while() {
        let had = picture(&frame(40.0, 179.9));
        assert_eq!(had.size, [1_500, 750]);
        for east in 0..200_i32 {
            let now = frame(40.0, 179.9 + f64::from(east) * 0.01);
            let place = now.place.kept().unwrap();
            let now = Frame::new(now.rect, place);
            if does(&had, &picture(&now)) {
                let at = laid(&now, &had, 1.5);
                assert!(at.contains_rect(now.rect), "{east}: {at}");
            } else {
                assert!(east > 50, "only after a while: {east}");
                return;
            }
        }
        panic!("the panel left the picture");
    }

    #[test]
    fn another_scale_or_look_needs_another_picture() {
        let had = picture(&frame(40.0, 0.0));
        let mut near = frame(40.0, 0.0);
        near.place.height = 9.0;
        assert!(!does(&had, &picture(&Frame::new(near.rect, near.place))));
        let photograph = colors(&DARK, MapLook::Satellite);
        assert!(!does(&had, &wanted(&frame(40.0, 0.0), photograph, 1.5)));
        assert!(does(&had, &had));
    }

    #[test]
    fn at_rest_the_points_of_a_picture_are_those_of_the_screen() {
        let now = frame(40.123, -80.456);
        let at = laid(&now, &picture(&now), 1.5);
        assert!((at.width() * 1.5 - 1_500.0).abs() < 0.01);
        for side in [at.min.x, at.min.y] {
            let points = side * 1.5;
            assert!((points - points.round()).abs() < 1e-3, "{points}");
        }
    }
}
