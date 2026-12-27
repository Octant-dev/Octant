//! # Sight
//!
//! How a picture was taken, and so where on it a place on the Earth is.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/sight.rs` | Scene | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Sight::point`] | fn | where on the picture a place is; `None` behind the camera or the Earth |
//! | [`Sight::eye`] | fn | the place the picture was taken from |
//! | [`Sight::away`] | fn | how far a place is from there |
//! | [`Sight::distance`], [`Sight::pulled`] | fn | how far the camera stands from what it looks at, and how far that is on its way from the vehicle |
//! | [`Sight::fineness`] | fn | how large, for each length away, what fills one point of a picture is |
//! | `tangent` | fn | how wide the camera sees |
//!
//! ## Design
//!
//! What is written beside a place, a name or a time, must stay on it while the
//! camera moves. The pictures are drawn on another thread and arrive a little
//! later, so each comes with the sight it was drawn with, and what is written
//! over it is placed by that one. All is worked out from the Earth's middle in
//! `f64`, exact from a metre away to the other side of the Earth.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::earth::{Place, RADIUS};
use crate::math::{dot, Vec3};
use crate::pose::Pose;

/// How wide the camera sees, degrees from top to bottom.
const WIDTH: f32 = 40.0;
/// The shape, width over height, below which it sees as far to the sides as at
/// this one, so that a narrow panel does not cut the vehicle off.
const NARROW: f32 = 1.35;
/// How much wider it sees at most for that: beyond it the picture bends.
const MOST: f32 = 2.4;
/// How deep under the ground a line of sight may pass, m: a place on the ground
/// is not hidden by the ground it is on.
const GRAZES: f64 = 50.0;

/// Half of what the camera sees from top to bottom, one length away, in a
/// picture `aspect` times as wide as high.
pub(crate) fn tangent(aspect: f32) -> f32 {
    (WIDTH.to_radians() * 0.5).tan() * (NARROW / aspect).clamp(1.0, MOST)
}

/// The shape of a picture of this size, width over height.
pub(crate) fn aspect([width, height]: [u32; 2]) -> f32 {
    width.max(1) as f32 / height.max(1) as f32
}

/// How a picture was taken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sight {
    /// The place under the camera.
    place: Place,
    /// How high the camera is above it, m.
    height: f64,
    /// To the right, up and forward, in the directions east, up and south there.
    axes: [Vec3; 3],
    /// Half of what is seen to the sides and up and down, one length away.
    half: [f32; 2],
    /// How far the camera stands from what it looks at, m.
    distance: f32,
    /// How far it is pulled back from the vehicle, 0 to 1.
    pulled: f32,
}

impl Sight {
    /// That of `pose` in a picture of this size.
    pub(crate) fn of(pose: &Pose, size: [u32; 2]) -> Self {
        let aspect = aspect(size);
        let tangent = tangent(aspect);
        Self {
            place: pose.place,
            height: f64::from(pose.eye_height) * 1_000.0,
            axes: pose.axes(),
            half: [tangent * aspect, tangent],
            distance: pose.distance,
            pulled: pose.pulled,
        }
    }

    /// Returns how far the camera stands from what it looks at, m.
    #[must_use]
    pub fn distance(&self) -> f32 {
        self.distance
    }

    /// Returns how much of the wall along the path flown shows: 0 beside the
    /// vehicle, 1 once the camera is pulled back from it.
    #[must_use]
    pub fn pulled(&self) -> f32 {
        self.pulled
    }

    /// Returns how far the place `altitude` metres over this latitude and
    /// longitude is from the camera, m.
    #[must_use]
    pub fn away(&self, latitude: f64, longitude: f64, altitude: f64) -> f64 {
        let place = Place {
            latitude,
            longitude,
        };
        let (eye, to) = (self.place.raised(self.height), place.raised(altitude));
        let way: [f64; 3] = std::array::from_fn(|k| to[k] - eye[k]);
        way.iter().map(|c| c * c).sum::<f64>().sqrt()
    }

    /// Returns where the camera is: latitude and longitude in degrees, and
    /// altitude in metres.
    #[must_use]
    pub fn eye(&self) -> [f64; 3] {
        [self.place.latitude, self.place.longitude, self.height]
    }

    /// Returns how large, for each length away, what fills one point is in a
    /// picture `height` points high.
    #[must_use]
    pub fn fineness(&self, height: f32) -> f64 {
        f64::from(2.0 * self.half[1] / height.max(1.0))
    }

    /// Returns where the place `altitude` metres over this latitude and longitude
    /// is, as shares of the picture from its left and its top, which may be
    /// outside of it; `None` when it is behind the camera or hidden by the Earth.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn point(&self, latitude: f64, longitude: f64, altitude: f64) -> Option<[f32; 2]> {
        let place = Place {
            latitude,
            longitude,
        };
        let (eye, to) = (self.place.raised(self.height), place.raised(altitude));
        let way: [f64; 3] = std::array::from_fn(|k| to[k] - eye[k]);
        let along = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        // The point of the line of sight that is nearest to the Earth's middle.
        let share = -along(eye, way) / along(way, way).max(1e-9);
        if share > 0.0 && share < 1.0 {
            let nearest: [f64; 3] = std::array::from_fn(|k| eye[k] + way[k] * share);
            let deepest = f64::from(RADIUS) * 1_000.0 - GRAZES;
            if along(nearest, nearest) < deepest * deepest {
                return None;
            }
        }
        let seen: Vec3 = self.place.exact_axes().map(|axis| along(axis, way) as f32);
        let [right, up, ahead] = self.axes.map(|axis| dot(axis, seen));
        (ahead > 0.0).then(|| {
            [
                0.5 + right / (ahead * self.half[0]) * 0.5,
                0.5 - up / (ahead * self.half[1]) * 0.5,
            ]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// From 1 000 km above 0° N 0° E, straight down, north on top.
    fn down() -> Sight {
        Sight {
            place: Place {
                latitude: 0.0,
                longitude: 0.0,
            },
            height: 1e6,
            axes: [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, -1.0, 0.0]],
            half: [0.8, 0.4],
            distance: 1e6,
            pulled: 1.0,
        }
    }

    #[test]
    fn a_narrow_picture_shows_as_much_to_the_sides_as_a_wide_one() {
        let sides = |aspect: f32| tangent(aspect) * aspect;
        assert!((sides(0.7) - sides(NARROW)).abs() < 1e-6);
        assert!((tangent(1.8) - tangent(NARROW)).abs() < 1e-6, "a wide one");
        assert!(tangent(0.01) <= tangent(1.8) * MOST + 1e-6);
    }

    #[test]
    fn a_place_is_where_the_picture_has_it() {
        let sight = down();
        let at = |latitude, longitude, altitude| sight.point(latitude, longitude, altitude);
        let [x, y] = at(0.0, 0.0, 0.0).unwrap();
        assert!((x - 0.5).abs() < 1e-6 && (y - 0.5).abs() < 1e-6);
        let [x, y] = at(1.0, 2.0, 0.0).unwrap();
        assert!(x > 0.5 && y < 0.5, "to the right and up: {x} {y}");
        // 222.4 km east of below, 1 000 km away: 0.2224 of 0.8, less the bend.
        assert!((x - 0.638).abs() < 0.002, "{x}");
        assert!((sight.fineness(400.0) - 0.002).abs() < 1e-9);
        assert!((sight.away(0.0, 0.0, 4e5) - 6e5).abs() < 1e-3);
        let [latitude, longitude, height] = sight.eye();
        assert!(latitude.abs() < 1e-9 && longitude.abs() < 1e-9 && (height - 1e6).abs() < 1e-6);
    }

    #[test]
    fn what_is_behind_the_camera_or_the_earth_is_nowhere() {
        let sight = down();
        assert_eq!(sight.point(0.0, 0.0, 2e6), None, "above the camera");
        assert_eq!(sight.point(0.0, 180.0, 0.0), None, "the other side");
        // The horizon is 30.2 degrees away; 400 km up one sees farther.
        assert!(sight.point(0.0, 29.0, 0.0).is_some());
        assert_eq!(sight.point(0.0, 33.0, 0.0), None);
        assert!(sight.point(0.0, 33.0, 400_000.0).is_some());
    }
}
