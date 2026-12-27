//! # Elevation
//!
//! The height of the ground, read from elevation files on disk.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/elevation.rs` | Core | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Corner`] | struct | the south-west corner that names a tile, such as `N28W081` |
//! | [`Tile`] | struct | the heights of one degree by one degree |
//! | [`Tile::read`] | fn | takes the bytes of an `.hgt` file |
//! | [`Tile::height`] | fn | the height at a place, between the four points around it |
//! | [`Tile::halved`] | fn | the same ground with every second point |
//! | [`Stack`], [`Known`], [`sample`] | struct, enum, fn | a tile in ever coarser copies; the ground between and around such tiles ([`stack`]) |
//! | [`BadTile`] | enum | why bytes are not a tile |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | the standard library alone |
//! | Used by | the app's `terrain`, for the ground in the 3D view |
//!
//! ## Design
//!
//! An `.hgt` file, the format of NASA's radar survey of the Earth (SRTM), is a
//! square of heights in metres over mean sea level (EGM96), as big-endian 16-bit
//! numbers, row by row from the north-west corner. Its rows and columns include
//! both edges, so neighbouring tiles share a line of points. A side of 1,201
//! points is one each 3 arc seconds (93 m), 3,601 one each second (31 m). The file
//! does not say where it lies; its name does. −32,768 stands for a point that was
//! not measured, and a place beside one has no height, not a wrong one. A point
//! higher than any mountain or deeper than any sea counts as not measured: files
//! put together from several surveys have such points off their coasts.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub mod stack;

pub use stack::{sample, Known, Stack};

use std::fmt;

/// The points along a side that an `.hgt` file may have.
const SIDES: [usize; 2] = [1_201, 3_601];
/// The value of a point that was not measured.
const MISSING: i16 = i16::MIN;
/// The deepest and the highest a point can be, m.
const LIMITS: [i16; 2] = [-11_100, 8_900];

/// The most bytes an elevation file has.
pub const MAX_TILE_BYTES: usize = 3_601 * 3_601 * 2;

/// The south-west corner of a tile, whole degrees.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Corner {
    /// North of the equator, −90 to 89.
    latitude: i16,
    /// East of Greenwich, −180 to 179.
    longitude: i16,
}

impl Corner {
    /// Returns the corner of the tile that holds a place, or `None` for numbers
    /// that are no place.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)] // both are within their limits
    pub fn of(latitude: f64, longitude: f64) -> Option<Self> {
        if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
            return None;
        }
        // The pole lies on the edge of the last tile, and 180° E is 180° W.
        let east = if longitude >= 180.0 {
            -180.0
        } else {
            longitude
        };
        Some(Self {
            latitude: latitude.floor().min(89.0) as i16,
            longitude: east.floor() as i16,
        })
    }

    /// Returns its latitude and longitude, degrees.
    #[must_use]
    pub fn degrees(self) -> [f64; 2] {
        [self.latitude, self.longitude].map(f64::from)
    }

    /// Reads a corner from a file's name without its ending, such as `N28W081`,
    /// in capitals or not.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        let digits = |part: &str| -> Option<i16> {
            let all = part.bytes().all(|byte| byte.is_ascii_digit());
            all.then(|| part.parse().ok()).flatten()
        };
        if name.len() != 7 || !name.is_ascii() {
            return None;
        }
        let latitude = match name.as_bytes()[0].to_ascii_uppercase() {
            b'N' => digits(&name[1..3])?,
            b'S' => -digits(&name[1..3])?,
            _ => return None,
        };
        let longitude = match name.as_bytes()[3].to_ascii_uppercase() {
            b'E' => digits(&name[4..])?,
            b'W' => -digits(&name[4..])?,
            _ => return None,
        };
        let known = (-90..90).contains(&latitude) && (-180..180).contains(&longitude);
        known.then_some(Self {
            latitude,
            longitude,
        })
    }
}

impl fmt::Display for Corner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let north = if self.latitude < 0 { 'S' } else { 'N' };
        let east = if self.longitude < 0 { 'W' } else { 'E' };
        let (latitude, longitude) = (self.latitude.abs(), self.longitude.abs());
        write!(f, "{north}{latitude:02}{east}{longitude:03}")
    }
}

/// Why bytes are not an elevation tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadTile {
    /// Its length is that of neither size.
    Length(usize),
}

impl fmt::Display for BadTile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self::Length(bytes) = self;
        write!(
            f,
            "it has {bytes} bytes; an elevation file has 2884802 or 25934402"
        )
    }
}

impl std::error::Error for BadTile {}

/// The heights of one degree by one degree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    /// Where it lies.
    corner: Corner,
    /// Points along a side.
    side: usize,
    /// Metres over mean sea level, row by row from the north-west.
    heights: Vec<i16>,
}

impl Tile {
    /// Takes the `bytes` of the `.hgt` file whose name says `corner`.
    ///
    /// # Errors
    ///
    /// [`BadTile::Length`] when they are not a square of either size.
    pub fn read(corner: Corner, bytes: &[u8]) -> Result<Self, BadTile> {
        let side = SIDES
            .into_iter()
            .find(|side| side * side * 2 == bytes.len())
            .ok_or(BadTile::Length(bytes.len()))?;
        let (pairs, _) = bytes.as_chunks();
        let known = |height: &i16| (LIMITS[0]..=LIMITS[1]).contains(height);
        let heights = pairs.iter().map(|pair| i16::from_be_bytes(*pair));
        let heights = heights.map(|height| Some(height).filter(known).unwrap_or(MISSING));
        Ok(Self {
            corner,
            side,
            heights: heights.collect(),
        })
    }

    /// Returns where it lies.
    #[must_use]
    pub fn corner(&self) -> Corner {
        self.corner
    }

    /// Returns the points along a side.
    #[must_use]
    pub fn side(&self) -> usize {
        self.side
    }

    /// Returns the same ground with every second point, each the mean of those
    /// around it, or `None` when the side cannot be halved.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)] // a mean is within the limits of its parts
    pub fn halved(&self) -> Option<Self> {
        if self.side < 5 || !(self.side - 1).is_multiple_of(2) {
            return None;
        }
        let (last, side) = (self.side - 1, self.side.div_ceil(2));
        let near = |at: usize| [(at.saturating_sub(1), 1), (at, 2), ((at + 1).min(last), 1)];
        let mut heights = Vec::with_capacity(side * side);
        for row in (0..self.side).step_by(2) {
            for column in (0..self.side).step_by(2) {
                let (mut sum, mut shares) = (0_i32, 0_i32);
                for (r, down) in near(row) {
                    for (c, right) in near(column) {
                        let height = self.heights[r * self.side + c];
                        if height != MISSING {
                            sum += i32::from(height) * down * right;
                            shares += down * right;
                        }
                    }
                }
                let mean = (shares > 0).then(|| (f64::from(sum) / f64::from(shares)).round());
                heights.push(mean.map_or(MISSING, |mean| mean as i16));
            }
        }
        Some(Self {
            corner: self.corner,
            side,
            heights,
        })
    }

    /// Returns the ground's height over mean sea level at a place, m, or `None`
    /// outside the tile and where a point around it was not measured.
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )] // a side is at most 3,601 points
    pub fn height(&self, latitude: f64, longitude: f64) -> Option<f64> {
        let last = (self.side - 1) as f64;
        let south = (f64::from(self.corner.latitude) + 1.0 - latitude) * last;
        let east = (longitude - f64::from(self.corner.longitude)) * last;
        if !(0.0..=last).contains(&south) || !(0.0..=last).contains(&east) {
            return None;
        }
        // The far edge belongs to the last square.
        let square = |along: f64| (along as usize).min(self.side - 2);
        let (row, column) = (square(south), square(east));
        let (down, right) = (south - row as f64, east - column as f64);
        let mut sum = 0.0;
        for (r, c, share) in [
            (row, column, (1.0 - down) * (1.0 - right)),
            (row, column + 1, (1.0 - down) * right),
            (row + 1, column, down * (1.0 - right)),
            (row + 1, column + 1, down * right),
        ] {
            // A point that has no share in the height may be missing.
            if share > 0.0 {
                let height = self.heights[r * self.side + c];
                if height == MISSING {
                    return None;
                }
                sum += f64::from(height) * share;
            }
        }
        Some(sum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tile at `N28W081` whose point at a row and column is as high as `height` says.
    fn tile(height: impl Fn(usize, usize) -> i16) -> Tile {
        let points = (0..1_201 * 1_201).map(|at| height(at / 1_201, at % 1_201));
        let bytes: Vec<u8> = points.flat_map(i16::to_be_bytes).collect();
        Tile::read(Corner::parse("N28W081").unwrap(), &bytes).unwrap()
    }

    #[test]
    fn a_tile_is_named_by_its_south_west_corner() {
        for (latitude, longitude, name) in [
            (28.6, -80.6, "N28W081"),
            (-33.9, 18.4, "S34E018"),
            (0.0, 0.0, "N00E000"),
            (-0.1, -0.1, "S01W001"),
            (90.0, 180.0, "N89W180"),
        ] {
            let corner = Corner::of(latitude, longitude).unwrap();
            assert_eq!(corner.to_string(), name);
            let [south, west] = corner.degrees();
            assert!((south - latitude.floor()).abs() < 1.5 && west <= longitude);
            assert_eq!(Corner::parse(&name.to_lowercase()), Some(corner));
        }
        for (latitude, longitude) in [(91.0, 0.0), (0.0, -180.5), (f64::NAN, 0.0)] {
            assert_eq!(Corner::of(latitude, longitude), None);
        }
        for name in [
            "", "N28W81", "X28W081", "N28Q081", "N+8W081", "N90E000", "N00E180", "Né8W081",
        ] {
            assert_eq!(Corner::parse(name), None, "{name}");
        }
    }

    #[test]
    fn a_height_lies_between_the_points_around_it() {
        // One metre higher for each row to the south, two for each column to the east.
        let tile = tile(|row, column| i16::try_from(row + 2 * column).unwrap());
        let near = |latitude, longitude, height: f64| {
            let found = tile.height(latitude, longitude).unwrap();
            assert!((found - height).abs() < 1e-6, "{found} is not {height}");
        };
        near(29.0, -81.0, 0.0);
        near(28.0, -80.0, 3_600.0);
        near(28.5, -80.5, 1_800.0);
        near(29.0 - 0.25 / 1_200.0, -81.0 + 0.5 / 1_200.0, 1.25);
        assert_eq!(tile.height(27.99, -80.5), None);
        assert_eq!(tile.height(28.5, -79.99), None);
        assert_eq!(tile.height(f64::NAN, -80.5), None);
    }

    #[test]
    fn beside_a_point_that_was_not_measured_there_is_no_height() {
        let tile = tile(|row, column| {
            if (row, column) == (600, 600) {
                MISSING
            } else {
                -3
            }
        });
        assert_eq!(tile.height(28.5, -80.5), None);
        assert_eq!(tile.height(28.5 + 0.5 / 1_200.0, -80.5), None);
        let beside = tile.height(28.5 + 1.5 / 1_200.0, -80.5).unwrap();
        assert!((beside + 3.0).abs() < 1e-9, "land below the sea is kept");
    }

    #[test]
    fn a_height_no_ground_has_counts_as_not_measured() {
        let tile = tile(|row, _| match row {
            0..=599 => i16::MAX,
            600..=1_000 => 8_848,
            _ => -12_000,
        });
        assert_eq!(tile.height(28.9, -80.5), None);
        assert_eq!(tile.height(28.3, -80.5), Some(8_848.0));
        assert_eq!(tile.height(28.1, -80.5), None);
    }

    #[test]
    fn half_the_points_show_the_same_ground() {
        let tile = tile(|row, column| match (row, column) {
            (600, 600) => MISSING,
            _ => i16::try_from(row + 2 * column).unwrap(),
        });
        let half = tile.halved().unwrap();
        assert_eq!((half.side(), half.corner()), (601, tile.corner()));
        for (latitude, longitude) in [(28.25, -80.75), (28.7, -80.1), (28.5, -80.5)] {
            let height = (29.0 - latitude) * 1_200.0 + (longitude + 81.0) * 2_400.0;
            let found = half.height(latitude, longitude).unwrap();
            assert!((found - height).abs() < 1.0, "{found} is not {height}");
        }
        let sides = std::iter::successors(Some(half), Tile::halved).map(|tile| tile.side());
        assert_eq!(sides.collect::<Vec<_>>(), [601, 301, 151, 76]);
    }

    #[test]
    fn bytes_that_are_no_square_of_either_size_are_refused() {
        let corner = Corner::parse("N28W081").unwrap();
        for length in [0, 1, 2_884_801, 2_884_804] {
            assert_eq!(
                Tile::read(corner, &vec![0; length]),
                Err(BadTile::Length(length))
            );
        }
        assert_eq!(MAX_TILE_BYTES, 25_934_402);
    }
}
