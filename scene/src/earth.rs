//! # Earth
//!
//! The pictures of the Earth, and how the level place under the vehicle lies
//! on it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/earth.rs` | Scene | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Place`] | struct | a latitude and a longitude |
//! | [`Whereabouts`], [`DEFAULT_PLACE`] | enum, const | how a scene says where its vehicle is, and where it is when it does not |
//! | [`Place::axes`] | fn | east, up and south there, seen from the Earth's middle |
//! | [`Place::anchor`] | fn | where the pattern of the ground is held |
//! | [`Place::sees`], [`Place::under`] | fn | another place as seen from here; the place under a point seen from here, and how level there differs |
//! | [`land`], [`sea`], [`coast`] | fn | the pictures of the Earth, from 180° W to 180° E and from pole to pole |
//!
//! ## Design
//!
//! The Earth is a ball of 6371 km. `shaders/earth.wgsl` finds where each ray of the
//! picture meets it and looks the color up there, so distance, horizon and the
//! ground passing below come out right at any height, from a runway to an orbit.
//!
//! The pictures are part of the program. `scene/assets/earth/make.js` makes them
//! from NASA's Blue Marble and Natural Earth's coasts, both in the public domain.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::math::{frame, Mat, Vec3};

/// The land's colors, carried on over the sea.
const LAND: &[u8] = include_bytes!("../assets/earth/land.jpg");
/// The sea's colors, carried on over the land.
const SEA: &[u8] = include_bytes!("../assets/earth/sea.jpg");
/// How much of each point is land.
const COAST: &[u8] = include_bytes!("../assets/earth/coast.png");

/// The Earth's radius, km; the shader has the same.
pub(crate) const RADIUS: f32 = 6_371.0;

/// The pattern of the ground close by repeats after this many metres; the
/// shader has the same.
const PATCH: f64 = 1_024.0;

/// A place on the Earth, degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    /// North of the equator.
    pub(crate) latitude: f64,
    /// East of Greenwich.
    pub(crate) longitude: f64,
}

/// Where a vehicle is that does not say so: the middle of France, inland.
pub(crate) const DEFAULT_PLACE: Place = Place {
    latitude: 47.0,
    longitude: 2.5,
};

/// How a scene says where its vehicle is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Whereabouts {
    /// It stays near this place.
    Fixed(Place),
    /// Two of the scene's values, a latitude and a longitude.
    Values([usize; 2]),
    /// So many metres from a place.
    Metres(Place, Metres),
}

/// A place in metres from a point, by the scene's values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Metres {
    /// How far north.
    pub(crate) north: usize,
    /// How far east.
    pub(crate) east: usize,
    /// The value that says how high, and 1 if it counts up or -1 if down.
    pub(crate) up: Option<(usize, f32)>,
}

impl Place {
    /// Returns how many degrees of latitude and of longitude one metre north and
    /// one metre east are here.
    pub(crate) fn metre(self) -> [f64; 2] {
        let north = (1.0 / (f64::from(RADIUS) * 1_000.0)).to_degrees();
        [north, north / self.latitude.to_radians().cos().max(1e-6)]
    }

    /// Returns the place so many metres north and east of here. It is exact near
    /// by: 1 km away it is off by less than 20 cm up to 60 degrees of latitude.
    pub(crate) fn moved(self, north: f64, east: f64) -> Self {
        let metre = self.metre();
        Self {
            latitude: self.latitude + north * metre[0],
            longitude: self.longitude + east * metre[1],
        }
    }

    /// Returns the directions east, up and south at this place, in axes that
    /// turn with the Earth: x to 0° E on the equator, y to 90° E, z north.
    pub(crate) fn exact_axes(self) -> [[f64; 3]; 3] {
        let (sin_lat, cos_lat) = self.latitude.to_radians().sin_cos();
        let (sin_lon, cos_lon) = self.longitude.to_radians().sin_cos();
        [
            [-sin_lon, cos_lon, 0.0],
            [cos_lat * cos_lon, cos_lat * sin_lon, sin_lat],
            [sin_lat * cos_lon, sin_lat * sin_lon, -cos_lat],
        ]
    }

    /// Returns [`Self::exact_axes`] as the graphics card has them.
    // `f32` places a point of the ground within half a metre.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn axes(self) -> [Vec3; 3] {
        self.exact_axes().map(|axis| axis.map(|c| c as f32))
    }

    /// Returns this place from the Earth's middle, m, less the whole patches on
    /// the way: small enough for the graphics card to tell centimetres apart.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn anchor(self) -> Vec3 {
        let [_, up, _] = self.exact_axes();
        up.map(|c| (c * f64::from(RADIUS) * 1_000.0).rem_euclid(PATCH) as f32)
    }

    /// Returns the point `above` metres over this place from the Earth's middle, m,
    /// in the axes of [`Self::exact_axes`].
    pub(crate) fn raised(self, above: f64) -> [f64; 3] {
        let [_, up, _] = self.exact_axes();
        up.map(|c| c * (f64::from(RADIUS) * 1_000.0 + above))
    }

    /// Returns the place under the point `at` (east, up, south, m), as it is
    /// seen from here, `height` metres up; how high the point is above it, m;
    /// and the matrix that turns directions from what is level here to what is
    /// level there.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn under(self, height: f64, at: Vec3) -> (Self, f64, Mat) {
        let radius = f64::from(RADIUS) * 1_000.0;
        let here = self.exact_axes();
        let at = at.map(f64::from);
        let from_middle: [f64; 3] = std::array::from_fn(|k| {
            here[0][k] * at[0] + here[1][k] * (radius + height + at[1]) + here[2][k] * at[2]
        });
        let far = from_middle.iter().map(|c| c * c).sum::<f64>().sqrt();
        let place = Self {
            latitude: (from_middle[2] / far).clamp(-1.0, 1.0).asin().to_degrees(),
            longitude: from_middle[1].atan2(from_middle[0]).to_degrees(),
        };
        let there = place.exact_axes();
        let turned = here.map(|axis| {
            there.map(|other| axis.iter().zip(other).map(|(a, b)| a * b).sum::<f64>() as f32)
        });
        (place, far - radius, frame(turned, [0.0; 3]))
    }

    /// Returns where the place `other`, `above` metres over the ground, is seen
    /// from here, `height` metres up: a matrix whose z points along `heading`
    /// (degrees from north) and whose y points up.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn sees(self, height: f64, other: Self, above: f64, heading: f64) -> Mat {
        let radius = f64::from(RADIUS) * 1_000.0;
        let here = self.exact_axes();
        let [east, up, south] = other.exact_axes();
        let (sin, cos) = heading.to_radians().sin_cos();
        let seen = |v: [f64; 3]| {
            here.map(|axis| axis.iter().zip(v).map(|(a, b)| a * b).sum::<f64>() as f32)
        };
        let between =
            std::array::from_fn(|k| up[k] * (radius + above) - here[1][k] * (radius + height));
        frame(
            [
                seen(std::array::from_fn(|k| -east[k] * cos - south[k] * sin)),
                seen(up),
                seen(std::array::from_fn(|k| east[k] * sin - south[k] * cos)),
            ],
            seen(between),
        )
    }
}

/// Reads a picture the program carries. It fails when that is damaged, which a
/// test rules out.
fn read(bytes: &[u8]) -> Result<image::DynamicImage, String> {
    image::load_from_memory(bytes).map_err(|error| format!("a map of the Earth: {error}"))
}

/// Returns the picture of the land.
pub(crate) fn land() -> Result<image::RgbaImage, String> {
    read(LAND).map(image::DynamicImage::into_rgba8)
}

/// Returns the picture of the sea.
pub(crate) fn sea() -> Result<image::RgbaImage, String> {
    read(SEA).map(image::DynamicImage::into_rgba8)
}

/// Returns the share of land; the coast is at one half.
pub(crate) fn coast() -> Result<image::GrayImage, String> {
    read(COAST).map(image::DynamicImage::into_luma8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{cross, direction, dot, point};

    #[test]
    fn the_axes_of_a_place_are_square_and_point_the_right_way() {
        let near = |a: Vec3, b: Vec3| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
        let origin = Place {
            latitude: 0.0,
            longitude: 0.0,
        };
        let [east, up, south] = origin.axes();
        assert!(near(up, [1.0, 0.0, 0.0]) && near(east, [0.0, 1.0, 0.0]));
        assert!(near(south, [0.0, 0.0, -1.0]));
        let cape = Place {
            latitude: 28.6,
            longitude: -80.6,
        };
        let [east, up, south] = cape.axes();
        assert!(dot(east, up).abs() < 1e-6 && near(cross(east, up), south));
        assert!(up[1] < 0.0 && up[2] > 0.0, "west and north");
    }

    #[test]
    fn the_pattern_of_the_ground_stays_where_it_is_as_one_moves() {
        let here = Place {
            latitude: 45.5,
            longitude: -73.6,
        };
        // About 7.8 m east.
        let there = Place {
            longitude: -73.5999,
            ..here
        };
        let (a, b) = (here.anchor(), there.anchor());
        let moved: Vec3 = std::array::from_fn(|k| {
            let d = b[k] - a[k];
            d - (d / 1_024.0).round() * 1_024.0
        });
        let [east, up, _] = here.axes();
        assert!((dot(moved, east) - 7.794).abs() < 0.01, "{moved:?}");
        assert!(dot(moved, up).abs() < 0.01);
    }

    #[test]
    fn a_place_is_seen_from_another_where_it_is() {
        let at = |latitude, longitude| Place {
            latitude,
            longitude,
        };
        let near = |a: Vec3, b: Vec3| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.05);
        // 0.01 degree is 1,111.95 m; the Earth falls 0.1 m away on that way.
        let m = at(0.0, 10.0).sees(100.0, at(0.01, 10.0), 0.0, 0.0);
        assert!(near(point(&m, [0.0; 3]), [0.0, -100.1, -1_111.95]));
        // Heading north its nose points north, and its left side west.
        assert!(near(direction(&m, [0.0, 0.0, 1.0]), [0.0, 0.0, -1.0]));
        assert!(near(direction(&m, [1.0, 0.0, 0.0]), [-1.0, 0.0, 0.0]));
        let m = at(0.0, 10.0).sees(0.0, at(0.0, 10.0), 0.0, 90.0);
        assert!(near(direction(&m, [0.0, 0.0, 1.0]), [1.0, 0.0, 0.0]));
        assert!(near(direction(&m, [1.0, 0.0, 0.0]), [0.0, 0.0, -1.0]));
    }

    #[test]
    fn level_is_another_direction_where_one_looks_from() {
        let here = Place {
            latitude: 0.0,
            longitude: 10.0,
        };
        // As far up as the Earth is wide to its middle, and as far north.
        let radius = RADIUS * 1_000.0;
        let (place, height, turn) = here.under(0.0, [0.0, 0.0, -radius]);
        assert!((place.latitude - 45.0).abs() < 1e-6 && (place.longitude - 10.0).abs() < 1e-6);
        assert!((height - f64::from(radius) * (2.0_f64.sqrt() - 1.0)).abs() < 1.0);
        // What is up here points up and south there.
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let up = direction(&turn, [0.0, 1.0, 0.0]);
        assert!(up
            .iter()
            .zip([0.0, half, half])
            .all(|(a, b)| (a - b).abs() < 1e-6));
        let (same, height, _) = here.under(100.0, [0.0, 35.0, 0.0]);
        assert!((same.latitude - here.latitude).abs() < 1e-9 && (height - 135.0).abs() < 1e-6);
    }

    #[test]
    fn the_coasts_are_where_they_are() {
        let coast = coast().unwrap();
        let land = |latitude: f64, longitude: f64| {
            let (w, h) = (f64::from(coast.width()), f64::from(coast.height()));
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let at = [
                ((longitude + 180.0) / 360.0 * w) as u32,
                ((90.0 - latitude) / 180.0 * h) as u32,
            ];
            coast.get_pixel(at[0], at[1])[0] > 127
        };
        for (name, latitude, longitude, is_land) in [
            ("Orlando", 28.5, -81.4, true),
            ("the Atlantic", 28.5, -75.0, false),
            ("Paris", 48.9, 2.35, true),
            ("Lake Victoria", -1.0, 33.0, false),
            ("Alice Springs", -23.7, 133.9, true),
        ] {
            assert_eq!(land(latitude, longitude), is_land, "{name}");
        }
    }
}
