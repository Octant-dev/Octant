//! # Stack
//!
//! A tile of the ground in ever coarser copies, and the ground between and
//! around such tiles.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/elevation/stack.rs` | Core | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Stack`] | struct | a tile and its coarser copies |
//! | [`Stack::without_the_finest`] | fn | the same for ground that is only seen from afar |
//! | [`sample`] | fn | the height at a place, as fine as asked for |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Tile`], [`Corner`] |
//! | Used by | the app's `terrain` |
//!
//! ## Design
//!
//! Ground seen from afar is drawn with few points. Taking single points out of a
//! fine tile for that would make mountains jump about as one moves, so each copy
//! holds means. All copies but the finest are a third of its size together.
//!
//! Where a file ends and there is none beside it, the ground would end in a
//! cliff. It runs down to the sea within a quarter of a degree instead. That
//! ground is made up, and [`Known`] says so: it is drawn, and never measured from.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{Corner, Tile};
use std::sync::Arc;

/// How far the ground beside the last tile runs down to the sea, degrees.
const RUNS_OUT: f64 = 0.25;

/// A tile and its coarser copies, the finest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stack(Vec<Arc<Tile>>);

/// A height, and whether a file says it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Known {
    /// Measured, m over mean sea level.
    Measured(f64),
    /// Made up, so that the ground beside the last tile has no cliff.
    RunsOut(f64),
}

impl Known {
    /// Returns the height, measured or not.
    #[must_use]
    pub fn height(self) -> f64 {
        let (Self::Measured(height) | Self::RunsOut(height)) = self;
        height
    }
}

impl Stack {
    /// Makes the coarser copies of `tile`.
    #[must_use]
    pub fn new(tile: Tile) -> Self {
        let tiles = std::iter::successors(Some(tile), Tile::halved);
        Self(tiles.map(Arc::new).collect())
    }

    /// Returns it without its two finest copies, a sixteenth of the size.
    #[must_use]
    pub fn without_the_finest(&self) -> Self {
        Self(self.0[2.min(self.0.len() - 1)..].to_vec())
    }

    /// Returns the height at a place in the copy whose points are at most
    /// `apart` degrees from each other, or in a coarser one where that has none.
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // a side is at most 3,601 points
    pub fn height(&self, latitude: f64, longitude: f64, apart: f64) -> Option<f64> {
        let fits = |tile: &Arc<Tile>| 1.0 / (tile.side() - 1) as f64 <= apart * 1.000_001;
        let first = self.0.iter().rposition(fits).unwrap_or(0);
        let copies = self.0[first..].iter();
        copies
            .into_iter()
            .find_map(|tile| tile.height(latitude, longitude))
    }
}

/// Returns the height of the ground at a place, taken from points at most
/// `apart` degrees from each other where there are such; `tile` finds the tile at
/// a corner. `None` where no file is near, and where none was measured.
#[must_use]
pub fn sample<'a>(
    tile: impl Fn(Corner) -> Option<&'a Stack>,
    latitude: f64,
    longitude: f64,
    apart: f64,
) -> Option<Known> {
    let corner = Corner::of(latitude, longitude)?;
    if let Some(stack) = tile(corner) {
        // 180° E is on the west side of its tile.
        let longitude = if longitude >= 180.0 {
            -180.0
        } else {
            longitude
        };
        return stack
            .height(latitude, longitude, apart)
            .map(Known::Measured);
    }
    let shrinks = latitude.to_radians().cos();
    let (south, west) = (latitude.floor(), longitude.floor());
    let mut nearest: Option<(f64, f64)> = None;
    for (up, right) in [
        (0, -1),
        (0, 1),
        (-1, 0),
        (1, 0),
        (-1, -1),
        (-1, 1),
        (1, -1),
        (1, 1),
    ] {
        let (low, left) = (south + f64::from(up), west + f64::from(right));
        // The nearest place of the tile there.
        let at = [
            latitude.clamp(low, low + 1.0),
            longitude.clamp(left, left + 1.0),
        ];
        let away = (latitude - at[0]).hypot((longitude - at[1]) * shrinks);
        if away >= nearest.map_or(RUNS_OUT, |(least, _)| least) {
            continue;
        }
        let turned = (left + 180.0).rem_euclid(360.0) - 180.0;
        let found = Corner::of(low + 0.5, turned + 0.5).and_then(&tile);
        let height = found.and_then(|stack| stack.height(at[0], at[1] - left + turned, apart));
        if let Some(height) = height {
            nearest = Some((away, height));
        }
    }
    nearest.map(|(away, height)| {
        let left = 1.0 - away / RUNS_OUT;
        Known::RunsOut(height * left * left * (3.0 - 2.0 * left))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tile at `name` whose points at a row and column are as high as `height` says.
    fn stack(name: &str, height: impl Fn(usize, usize) -> i16) -> Stack {
        let points = (0..1_201 * 1_201).map(|at| height(at / 1_201, at % 1_201));
        let bytes: Vec<u8> = points.flat_map(i16::to_be_bytes).collect();
        Stack::new(Tile::read(Corner::parse(name).unwrap(), &bytes).unwrap())
    }

    #[test]
    fn ground_seen_from_afar_is_a_mean_and_not_a_single_point() {
        // Every second point is a spike.
        let spikes = stack("N10E020", |row, column| {
            i16::from((row + column) % 2 == 0) * 100
        });
        let fine = |latitude| spikes.height(latitude, 20.5, 1.0 / 1_200.0).unwrap();
        assert!((fine(10.5) - 100.0).abs() < 1e-9);
        assert!(fine(10.5 + 1.0 / 1_200.0).abs() < 1e-6);
        let far = spikes.height(10.5, 20.5, 1.0 / 300.0).unwrap();
        assert!((far - 50.0).abs() <= 1.0, "{far}");
        let light = spikes.without_the_finest();
        assert_eq!(light.height(10.5, 20.5, 1.0 / 300.0), Some(far));
        assert_eq!(light.height(10.5, 20.5, 0.0), Some(far), "the best it has");
    }

    #[test]
    fn a_point_that_was_not_measured_is_filled_from_those_around_it() {
        let hole = stack("N10E020", |row, column| match (row, column) {
            (600, 600) => i16::MIN,
            _ => 700,
        });
        assert_eq!(hole.height(10.5, 20.5, 0.0), Some(700.0));
        let sea = stack("N10E020", |_, _| i16::MIN);
        assert_eq!(sea.height(10.5, 20.5, 0.0), None);
    }

    #[test]
    fn the_ground_beside_the_last_tile_runs_out_without_a_cliff() {
        let flat = stack("N00E179", |_, _| 1_000);
        let corner = Corner::parse("N00E179").unwrap();
        let find = |at: Corner| (at == corner).then_some(&flat);
        let at = |latitude, longitude| sample(find, latitude, longitude, 0.0);
        assert_eq!(at(0.5, 179.5), Some(Known::Measured(1_000.0)));
        let beside = at(0.5, 178.99).unwrap();
        assert!(matches!(beside, Known::RunsOut(height) if height > 990.0 && height < 1_000.0));
        assert!(at(0.5, 178.875).unwrap().height() < 501.0);
        assert!(at(-0.01, 178.99).unwrap().height() > 990.0, "past a corner");
        assert!(at(0.5, -179.99).unwrap().height() > 990.0, "past 180° E");
        assert_eq!(at(0.5, 178.7), None);
        assert_eq!(at(0.5, 0.0), None);
        assert_eq!(at(f64::NAN, 0.0), None);
    }
}
