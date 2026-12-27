//! # Map Frame
//!
//! Lays the Earth over an area: a degree of latitude is as high everywhere,
//! and seen from near a degree of longitude is as wide as it truly is there.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/map/frame.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Frame`] | struct | a place laid over an area: `point_of`, `at`, `bounds`, `turns` |
//! | [`Frame::holding`] | fn | the place that has a point of the Earth under a point of the area |
//! | [`whole`] | fn | the place that shows all of the Earth in an area |
//! | [`around`] | fn | the place that shows some bounds, with room around them |
//!
//! ## Design
//!
//! The whole Earth is drawn with a degree as wide as it is high, twice as wide
//! as high, the shape its photographs have. Near a place that would stretch it
//! from west to east, by two at 60 degrees north, and make a circle an ellipse.
//! So from [`FAR`] to [`NEAR`] degrees in sight the map goes over to the true
//! width of a degree in its middle. Either way it is only scaled and moved:
//! straight lines stay straight, and a picture of it stays right as it is
//! moved about.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`MapPlace`]; [`Bounds`]; `egui` (points and areas) |
//! | Used by | [`super`] and its other modules |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::views::MapPlace;
use crate::ui::views::track::Bounds;
use eframe::egui;

/// With this many degrees in sight a degree is as wide as it is high.
const FAR: f64 = 100.0;
/// With this many it is as wide as it truly is.
const NEAR: f64 = 25.0;
/// How much larger the area is than what it is to show.
const ROOM: f64 = 1.45;
/// The least that is shown around a vehicle that has not gone far, degrees.
const LEAST: f64 = 0.02;

/// A place laid over an area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Frame {
    /// The area.
    pub(crate) rect: egui::Rect,
    /// The place.
    pub(crate) place: MapPlace,
    /// Points in a degree of latitude.
    pub(crate) up: f64,
    /// Points in a degree of longitude.
    pub(crate) across: f64,
}

/// How wide a degree of longitude is drawn, as a share of one of latitude, in
/// a map with `latitude` in its middle and `height` degrees in sight.
fn width_of_a_degree(latitude: f64, height: f64) -> f64 {
    let near = ((FAR - height) / (FAR - NEAR)).clamp(0.0, 1.0);
    let near = near * near * (3.0 - 2.0 * near);
    // Beside a pole it would be nothing.
    let true_width = latitude.to_radians().cos().max(0.05);
    1.0 + (true_width - 1.0) * near
}

impl Frame {
    /// Lays `place` over `rect`.
    pub(crate) fn new(rect: egui::Rect, place: MapPlace) -> Self {
        let up = f64::from(rect.height().max(1.0)) / place.height;
        Self {
            rect,
            place,
            up,
            across: up * width_of_a_degree(place.latitude, place.height),
        }
    }

    /// Returns the point of the area where a place is.
    #[allow(clippy::cast_possible_truncation, reason = "a screen position")]
    pub(crate) fn point_of(&self, latitude: f64, longitude: f64) -> egui::Pos2 {
        let middle = self.rect.center();
        egui::pos2(
            middle.x + ((longitude - self.place.longitude) * self.across) as f32,
            middle.y - ((latitude - self.place.latitude) * self.up) as f32,
        )
    }

    /// Returns the latitude and the longitude at the point `at`.
    pub(crate) fn at(&self, at: egui::Pos2) -> [f64; 2] {
        let away = at - self.rect.center();
        [
            self.place.latitude - f64::from(away.y) / self.up,
            self.place.longitude + f64::from(away.x) / self.across,
        ]
    }

    /// Returns what is in sight.
    pub(crate) fn bounds(&self) -> Bounds {
        let ([north, west], [south, east]) = (self.at(self.rect.min), self.at(self.rect.max));
        Bounds {
            low: [south, west],
            high: [north, east],
        }
    }

    /// Returns how many degrees farther east `bounds` are to be drawn, once
    /// for each time around the Earth that brings them in sight.
    pub(crate) fn turns(&self, bounds: &Bounds) -> impl Iterator<Item = f64> + use<> {
        let seen = self.bounds();
        let first = ((seen.low[1] - bounds.high[1]) / 360.0).ceil();
        let last = ((seen.high[1] - bounds.low[1]) / 360.0).floor();
        std::iter::successors(Some(first), |turn| Some(turn + 1.0))
            .take_while(move |turn| *turn <= last)
            .map(|turn| turn * 360.0)
    }

    /// Returns the place with `height` degrees in sight, at most the whole
    /// Earth, that has the latitude and longitude `held` under the point `at` of
    /// `rect`, as near as the poles allow.
    pub(crate) fn holding(
        rect: egui::Rect,
        held: [f64; 2],
        at: egui::Pos2,
        height: f64,
    ) -> MapPlace {
        let away = at - rect.center();
        // The height and the middle are kept within limits first: they say how
        // wide a degree is.
        let kept = |latitude: f64, longitude: f64, height: f64| {
            let place = MapPlace {
                latitude,
                longitude,
                height,
            };
            place.kept().unwrap_or(place)
        };
        let height = kept(0.0, 0.0, height).height.min(whole(rect).height);
        let up = f64::from(rect.height().max(1.0)) / height;
        let place = kept(held[0] + f64::from(away.y) / up, held[1], height);
        let across = Self::new(rect, place).across;
        kept(place.latitude, held[1] - f64::from(away.x) / across, height)
    }
}

/// How high `rect` is for its width.
fn shape(rect: egui::Rect) -> f64 {
    f64::from(rect.height().max(1.0)) / f64::from(rect.width().max(1.0))
}

/// Returns the place that shows all of the Earth in `rect`.
pub(crate) fn whole(rect: egui::Rect) -> MapPlace {
    MapPlace {
        latitude: 0.0,
        longitude: 0.0,
        height: (360.0 * shape(rect)).max(180.0),
    }
}

/// Returns the place that shows `bounds` in `rect` with room around them, or
/// all of the Earth when they go around it.
pub(crate) fn around(bounds: &Bounds, rect: egui::Rect) -> MapPlace {
    let wide = bounds.high[1] - bounds.low[1];
    let high = bounds.high[0] - bounds.low[0];
    let latitude = f64::midpoint(bounds.low[0], bounds.high[0]);
    let mut height = (high * ROOM).max(LEAST);
    // A degree is the wider the more is in sight, so a few rounds settle it.
    for _ in 0..12 {
        let needed = wide * ROOM * width_of_a_degree(latitude, height) * shape(rect);
        height = height.max(needed);
    }
    let all = whole(rect);
    if height >= all.height || wide >= 300.0 {
        return all;
    }
    let place = MapPlace {
        latitude,
        longitude: f64::midpoint(bounds.low[1], bounds.high[1]),
        height,
    };
    place.kept().unwrap_or(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An area twice as wide as high.
    fn area() -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(40.0, 30.0), egui::vec2(800.0, 400.0))
    }

    /// A place.
    fn place(latitude: f64, longitude: f64, height: f64) -> MapPlace {
        MapPlace {
            latitude,
            longitude,
            height,
        }
    }

    #[test]
    fn a_point_and_its_place_are_each_others() {
        for shown in [place(0.0, 0.0, 180.0), place(60.0, -80.0, 0.5)] {
            let frame = Frame::new(area(), shown);
            let at = egui::pos2(300.0, 111.0);
            let [latitude, longitude] = frame.at(at);
            assert!(frame.point_of(latitude, longitude).distance(at) < 1e-2);
        }
    }

    #[test]
    fn the_whole_earth_fits_and_near_a_place_shapes_are_true() {
        let all = Frame::new(area(), whole(area()));
        assert!(all.point_of(90.0, -180.0).distance(area().min) < 1e-2);
        assert!(all.point_of(-90.0, 180.0).distance(area().max) < 1e-2);
        let tall = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 600.0));
        let all = Frame::new(tall, whole(tall));
        assert!(all.point_of(0.0, 180.0).x < 300.1, "its sides are in sight");
        // At 60 degrees north a degree of longitude is half as wide.
        let near = Frame::new(area(), place(60.0, 0.0, 1.0));
        assert!((near.across / near.up - 0.5).abs() < 1e-9);
    }

    #[test]
    fn what_is_held_stays_under_the_pointer() {
        let before = Frame::new(area(), place(40.0, 10.0, 60.0));
        let at = egui::pos2(640.0, 170.0);
        let held = before.at(at);
        for height in [30.0, 5.0, 0.01] {
            let after = Frame::new(area(), Frame::holding(area(), held, at, height));
            let there = after.at(at);
            let off = (there[0] - held[0]).hypot(there[1] - held[1]);
            assert!(off < height * 1e-6, "{off} at {height}");
        }
        // Dragged past a pole, it stays at the edge.
        let far = Frame::holding(area(), [80.0, 0.0], egui::pos2(440.0, 430.0), 60.0);
        assert!((far.latitude - 60.0).abs() < 1e-9);
    }

    #[test]
    fn what_goes_around_is_drawn_for_each_time_in_sight() {
        let frame = Frame::new(area(), place(0.0, 170.0, 60.0));
        let turns = |low: f64, high: f64| {
            let bounds = Bounds {
                low: [-10.0, low],
                high: [10.0, high],
            };
            frame.turns(&bounds).collect::<Vec<f64>>()
        };
        assert_eq!(turns(160.0, 200.0), [0.0]);
        assert_eq!(turns(-190.0, -180.0), [360.0]);
        assert!(turns(0.0, 20.0).is_empty());
        assert_eq!(turns(150.0, 900.0), [-720.0, -360.0, 0.0]);
    }

    #[test]
    fn a_flight_is_shown_whole_with_room_around_it() {
        let bounds = Bounds {
            low: [28.0, -81.0],
            high: [29.0, -70.0],
        };
        let frame = Frame::new(area(), around(&bounds, area()));
        let inner = area().shrink(40.0);
        assert!(inner.contains(frame.point_of(28.0, -81.0)));
        assert!(inner.contains(frame.point_of(29.0, -70.0)));
        assert!(frame.place.height < 12.0, "{}", frame.place.height);
        let orbit = Bounds {
            low: [-51.6, -80.0],
            high: [51.6, 700.0],
        };
        assert_eq!(around(&orbit, area()), whole(area()));
        let still = Bounds {
            low: [28.6, -80.6],
            high: [28.6, -80.6],
        };
        assert!((around(&still, area()).height - LEAST).abs() < 1e-9);
    }
}
