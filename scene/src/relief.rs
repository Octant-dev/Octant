//! # Relief
//!
//! The real ground around the camera, as grids of heights that get coarser the
//! farther out they lie.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/relief.rs` | Scene | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Relief`] | struct | the grids around a place; `new` asks for each height |
//! | [`Relief::height`] | fn | how high the drawn ground is at a place |
//! | [`Relief::serves`] | fn | whether it is still good for a camera elsewhere |
//! | `Terrain` | struct | the grids on the graphics card |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `shaders/relief.wgsl`, `Pipes::land`, `Pose` |
//! | Used by | [`crate::Renderer`], and `Pose`, which keeps the camera above it |
//!
//! ## Design
//!
//! Eight grids of 257 points a side lie inside each other. The finest has a point
//! each second of arc (31 m) and is 8 km wide, the next is twice as wide with
//! points twice as far apart, and the last reaches 500 km out, as far as one sees
//! from an aircraft. Points lie on whole multiples of their distance, so the ground
//! does not shift as the grids move with the camera, and a grid begins on a point of
//! the next, so that the two can meet without a gap. From high up the finest grids
//! are left out: their points would be finer than those of the picture.
//!
//! Elevation files that go on under water hold the depth of the sea there. The sea
//! is drawn at its own height, so a depth counts as 0; land below the sea, such as
//! Death Valley, is kept.
//!
//! Towards the poles degrees of longitude shrink, so points lie twice or more as
//! many of them apart there.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::card::store;
use crate::earth::{self, Place};
use crate::math::sub;
use crate::pose::Pose;
use crate::programs::{group, Pipes};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use wgpu::BufferUsages;

/// Points along a side of a grid; the shader has the same.
const SIDE: i32 = 257;
/// Squares along a side.
const SQUARES: i32 = SIDE - 1;
/// Grids; the shader has the same.
const GRIDS: usize = 8;
/// The model's own grounds that the land is made level for.
const FLATS: usize = 4;
/// Steps of the finest grid in a degree.
const STEPS: f64 = 3_600.0;
/// Points of a grid are at least this share of the camera's height apart.
const FINE: f64 = 1.0 / 400.0;
/// The camera's height from which the ground is a smooth ball, km.
const SMOOTH: f32 = 220.0;
/// Bytes of the shader's `Relief`.
const BYTES: usize = (GRIDS * 2 + 1 + FLATS + 1) * 16;

/// The real ground around a place.
pub struct Relief {
    /// Tells it from every other.
    id: u64,
    /// The place it was made for: latitude and longitude, degrees.
    middle: [f64; 2],
    /// How many times as far apart its points are to the east as to the north.
    wide: i32,
    /// Every grid's first point, column and row, in its own steps.
    first: [[i32; 2]; GRIDS],
    /// The heights over the sea, m, row by row from the south-west, grid by grid.
    heights: Vec<f32>,
}

impl PartialEq for Relief {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl std::fmt::Debug for Relief {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Relief")
            .field("middle", &self.middle)
            .finish_non_exhaustive()
    }
}

/// Whether a place is land rather than sea, as the picture of the coasts has it.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn is_land(latitude: f64, longitude: f64) -> bool {
    /// A quarter of the picture: it is only asked near coasts and in hollows.
    static COAST: OnceLock<Option<image::GrayImage>> = OnceLock::new();
    let read = || {
        let map = earth::coast().ok()?;
        let (wide, high) = (map.width() / 2, map.height() / 2);
        Some(image::imageops::thumbnail(&map, wide, high))
    };
    COAST.get_or_init(read).as_ref().is_some_and(|map| {
        let (wide, high) = (map.width(), map.height());
        let x = ((longitude + 180.0) / 360.0 * f64::from(wide)) as u32;
        let y = ((90.0 - latitude) / 180.0 * f64::from(high)) as u32;
        map.get_pixel(x.min(wide - 1), y.min(high - 1))[0] > 127
    })
}

/// How many steps apart the points of a grid are to the north.
fn step(grid: usize) -> i32 {
    1 << grid
}

/// Which grid is the first that a camera `height` metres over the ground needs.
fn finest(height: f64) -> usize {
    let metres = |grid: usize| f64::from(step(grid)) / STEPS * 111_195.0;
    let fine = |grid: &usize| metres(*grid) >= height * FINE;
    (0..GRIDS - 1).find(fine).unwrap_or(GRIDS - 1)
}

impl Relief {
    /// Makes the ground around a place, degrees. `height` is asked for the height
    /// over the sea at a latitude and a longitude, from points at most so many
    /// degrees apart; where it knows none the sea is. `None` when it knows none at
    /// all.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn new(middle: [f64; 2], height: impl Fn(f64, f64, f64) -> Option<f64>) -> Option<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        if !middle.iter().all(|degrees| degrees.is_finite()) {
            return None;
        }
        let shrinks = middle[0].to_radians().cos().max(1.0 / 64.0);
        let wide = 1 << (1.0 / shrinks).log2().floor() as i32;
        let mut heights = Vec::with_capacity(GRIDS * (SIDE * SIDE) as usize);
        let mut any = false;
        let first = std::array::from_fn(|grid| {
            let begin = |degrees: f64, step: i32| {
                let pairs = (degrees * STEPS / f64::from(2 * step)).floor() as i32;
                2 * pairs - SQUARES / 2
            };
            let (up, across) = (step(grid), step(grid) * wide);
            let from = [begin(middle[1], across), begin(middle[0], up)];
            let apart = f64::from(up) / STEPS;
            for row in 0..SIDE {
                let latitude = f64::from((from[1] + row) * up) / STEPS;
                for column in 0..SIDE {
                    let longitude = f64::from((from[0] + column) * across) / STEPS;
                    let longitude = (longitude + 180.0).rem_euclid(360.0) - 180.0;
                    let found = height(latitude, longitude, apart);
                    any |= found.is_some();
                    let dry = |height: &f64| *height >= 0.0 || is_land(latitude, longitude);
                    heights.push(found.filter(dry).unwrap_or(0.0) as f32);
                }
            }
            from
        });
        any.then(|| Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            middle,
            wide,
            first,
            heights,
        })
    }

    /// Returns whether it is still good for a camera at this place, `above`
    /// metres over the ground: not too far from the middle of the finest grid the
    /// camera needs.
    #[must_use]
    pub fn serves(&self, [latitude, longitude]: [f64; 2], above: f64) -> bool {
        let reach = f64::from(step(finest(above)) * SQUARES / 2) / STEPS;
        let east = (longitude - self.middle[1] + 180.0).rem_euclid(360.0) - 180.0;
        let away = (latitude - self.middle[0])
            .abs()
            .max(east.abs() / f64::from(self.wide));
        away < reach * 0.2
    }

    /// The height at a point of a grid.
    #[allow(clippy::cast_sign_loss)]
    fn post(&self, grid: usize, column: i32, row: i32) -> f64 {
        let at = grid * (SIDE * SIDE) as usize + (row * SIDE + column) as usize;
        f64::from(self.heights[at])
    }

    /// Returns how high the ground is over the sea at a place, m, from the finest
    /// grid that has it; 0 beyond the last.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn height(&self, latitude: f64, longitude: f64) -> f64 {
        let east = (longitude - self.middle[1] + 180.0).rem_euclid(360.0) - 180.0;
        for (grid, first) in self.first.iter().enumerate() {
            let steps = STEPS / f64::from(step(grid));
            let x = (self.middle[1] + east) * steps / f64::from(self.wide) - f64::from(first[0]);
            let y = latitude * steps - f64::from(first[1]);
            let inside = 0.0..f64::from(SQUARES);
            if !inside.contains(&x) || !inside.contains(&y) {
                continue;
            }
            let (column, row) = (x as i32, y as i32);
            let (right, up) = (x.fract(), y.fract());
            let low = self.post(grid, column, row) * (1.0 - right)
                + self.post(grid, column + 1, row) * right;
            let high = self.post(grid, column, row + 1) * (1.0 - right)
                + self.post(grid, column + 1, row + 1) * right;
            return low * (1.0 - up) + high * up;
        }
        0.0
    }

    /// Where the first point of a grid is in the next: 64 or 65 points in.
    fn within(&self, grid: usize) -> [i32; 2] {
        let next = self.first.get(grid + 1);
        next.map_or([0; 2], |next| {
            std::array::from_fn(|k| self.first[grid][k] / 2 - next[k])
        })
    }

    /// The shader's `Relief` for the picture `pose`.
    #[allow(clippy::cast_possible_truncation)]
    fn numbers(&self, pose: &Pose) -> Vec<u8> {
        let Place {
            latitude,
            longitude,
        } = pose.place;
        let turned = (longitude - self.middle[1] + 180.0).rem_euclid(360.0) - 180.0;
        let longitude = self.middle[1] + turned;
        let mut out = Vec::with_capacity(BYTES);
        let mut put = |numbers: [f32; 4]| out.extend(numbers.iter().flat_map(|n| n.to_le_bytes()));
        for (grid, first) in self.first.iter().enumerate() {
            let up = f64::from(step(grid)) / STEPS;
            let across = up * f64::from(self.wide);
            let north = f64::from(first[1]) * up - latitude;
            let east = f64::from(first[0]) * across - longitude;
            put([north, east, up, across].map(|degrees| degrees.to_radians() as f32));
        }
        for grid in 0..GRIDS {
            let [column, row] = self.within(grid);
            put([column, row, 0, 0].map(|whole| f32::from_bits(whole.cast_unsigned())));
        }
        let (sin, cos) = latitude.to_radians().sin_cos();
        put([sin as f32, cos as f32, 0.0, 0.0]);
        let mut levels = [0.0; FLATS];
        for (k, level) in levels.iter_mut().enumerate() {
            let own = pose.grounds.get(k).map(|(at, reach)| {
                let at = sub(*at, pose.eye);
                let height = f64::from(pose.eye_height) * 1_000.0;
                *level = pose.place.under(height, at).1 as f32;
                [at[0], at[1], at[2], *reach]
            });
            put(own.unwrap_or_default());
        }
        put(levels);
        debug_assert_eq!(out.len(), BYTES);
        out
    }
}

/// The corners of a grid's triangles: four times without the squares the finer
/// one covers, which begin 64 or 65 points in to each side, and once whole.
fn corners() -> Vec<u32> {
    let mut out = Vec::new();
    let half = SQUARES / 2;
    for hole in [Some((0, 0)), Some((1, 0)), Some((0, 1)), Some((1, 1)), None] {
        for row in 0..SQUARES {
            for column in 0..SQUARES {
                let inside =
                    |at: i32, from: i32| (half / 2 + from..half / 2 + from + half).contains(&at);
                if hole.is_some_and(|(x, y)| inside(column, x) && inside(row, y)) {
                    continue;
                }
                let at = row * SIDE + column;
                let square = [at, at + 1, at + SIDE, at + SIDE, at + 1, at + SIDE + 1];
                out.extend(square.map(i32::cast_unsigned));
            }
        }
    }
    out
}

/// The ground on the graphics card.
pub(crate) struct Terrain {
    /// The shader's `Relief`.
    numbers: wgpu::Buffer,
    /// The heights.
    heights: wgpu::Buffer,
    /// The triangles' corners.
    corners: wgpu::Buffer,
    /// What the program reads.
    group: wgpu::BindGroup,
    /// The ground whose heights the card has.
    held: Arc<Relief>,
    /// The first grid the next picture shows.
    from: usize,
}

impl Terrain {
    /// Puts `relief` on the card; `others` is what else its program reads.
    pub(crate) fn new(
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        pipes: &Pipes,
        others: &[(u32, wgpu::BindingResource<'_>)],
        relief: &Arc<Relief>,
    ) -> Self {
        let bytes: Vec<u8> = corners().iter().flat_map(|at| at.to_le_bytes()).collect();
        let numbers = store(device, queue, &[0; BYTES], BufferUsages::UNIFORM);
        let heights = store(device, queue, &floats(relief), BufferUsages::STORAGE);
        let mut bound = others.to_vec();
        bound.push((26, numbers.as_entire_binding()));
        bound.push((27, heights.as_entire_binding()));
        Self {
            group: group(device, &pipes.land, &bound),
            corners: store(device, queue, &bytes, BufferUsages::INDEX),
            numbers,
            heights,
            held: Arc::clone(relief),
            from: 0,
        }
    }

    /// Takes the ground for the picture `pose`.
    pub(crate) fn set(&mut self, queue: &wgpu::Queue, relief: &Arc<Relief>, pose: &Pose) {
        if self.held != *relief {
            queue.write_buffer(&self.heights, 0, &floats(relief));
            self.held = Arc::clone(relief);
        }
        queue.write_buffer(&self.numbers, 0, &relief.numbers(pose));
        let Place {
            latitude,
            longitude,
        } = pose.place;
        let above = f64::from(pose.eye_height) * 1_000.0 - relief.height(latitude, longitude);
        self.from = finest(above);
    }

    /// Draws it.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, pipes: &Pipes) {
        /// Corners of a grid with a hole, and of a whole one.
        const RING: u32 = (SQUARES * SQUARES * 6 / 4 * 3).cast_unsigned();
        const WHOLE: u32 = (SQUARES * SQUARES * 6).cast_unsigned();
        pass.set_pipeline(&pipes.land);
        pass.set_bind_group(0, &self.group, &[]);
        pass.set_index_buffer(self.corners.slice(..), wgpu::IndexFormat::Uint32);
        for (grid, instance) in (0..GRIDS).zip(0..).skip(self.from) {
            let corners = if grid == self.from {
                4 * RING..4 * RING + WHOLE
            } else {
                let [x, y] = self.held.within(grid - 1).map(|at| at - SQUARES / 4);
                let which = (x + 2 * y).clamp(0, 3).cast_unsigned();
                which * RING..(which + 1) * RING
            };
            pass.draw_indexed(corners, 0, instance..instance + 1);
        }
    }
}

/// The heights as the card reads them.
fn floats(relief: &Relief) -> Vec<u8> {
    let heights = relief.heights.iter();
    heights.flat_map(|height| height.to_le_bytes()).collect()
}

/// The ground a picture of `pose` shows, of what there is: none from so high
/// up that it is a smooth ball, and none under a vehicle that does not say how
/// high it is.
pub(crate) fn shown<'a>(relief: Option<&'a Arc<Relief>>, pose: &Pose) -> Option<&'a Arc<Relief>> {
    relief.filter(|_| pose.grounded && pose.eye_height < SMOOTH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grid_begins_on_a_point_of_the_next_and_inside_it() {
        for middle in [
            [28.615, -80.694],
            [36.6, -118.3],
            [-0.001, 179.999],
            [70.2, 20.0],
        ] {
            let relief = Relief::new(middle, |_, _, _| Some(1.0)).unwrap();
            for grid in 0..GRIDS - 1 {
                assert!(relief.first[grid].iter().all(|at| at % 2 == 0));
                let within = relief.within(grid);
                assert!(within.iter().all(|at| [64, 65].contains(at)), "{within:?}");
            }
        }
        let corners = corners();
        assert_eq!(corners.len(), 4 * 65_536 * 6 * 3 / 4 + 65_536 * 6);
        assert_eq!(corners.iter().max(), Some(&(257 * 257 - 1)));
    }

    #[test]
    fn the_height_drawn_is_the_height_asked_for() {
        // 100 m higher for each hundredth of a degree to the north, 50 to the east.
        let slope =
            |latitude: f64, longitude: f64| (latitude * 10_000.0 + longitude * 5_000.0) - 200_000.0;
        let relief = Relief::new([36.0, -20.0], |latitude, longitude, _| {
            Some(slope(latitude, longitude))
        });
        let relief = relief.unwrap();
        for (latitude, longitude) in [
            (36.0, -20.0),
            (36.01, -20.013),
            (35.2, -19.1),
            (33.0, -23.5),
        ] {
            let (found, meant) = (
                relief.height(latitude, longitude),
                slope(latitude, longitude),
            );
            assert!((found - meant).abs() < 0.1, "{found} is not {meant}");
        }
        assert!(
            relief.height(50.0, -20.0).abs() < 1e-9,
            "beyond the last grid"
        );
        assert!(Relief::new([36.0, -20.0], |_, _, _| None).is_none());
        assert!(Relief::new([f64::NAN, 0.0], |_, _, _| Some(1.0)).is_none());
    }

    #[test]
    fn the_depth_of_the_sea_is_not_its_height_but_low_land_is() {
        let deep = |middle| Relief::new(middle, |_, _, _| Some(-60.0)).unwrap();
        assert!(deep([28.5, -75.0]).height(28.5, -75.0).abs() < 1e-9);
        let valley = deep([36.23, -116.8]).height(36.23, -116.8);
        assert!((valley + 60.0).abs() < 1e-6, "Death Valley: {valley}");
    }

    #[test]
    fn it_serves_a_camera_until_that_is_too_far_from_its_middle() {
        let relief = Relief::new([36.0, -20.0], |_, _, _| Some(1.0)).unwrap();
        assert!(relief.serves([36.0, -20.0], 2.0));
        assert!(
            !relief.serves([36.01, -20.0], 2.0),
            "1.1 km away on the ground"
        );
        assert!(
            relief.serves([36.01, -20.0], 20_000.0),
            "but not from high up"
        );
        assert!(!relief.serves([37.0, -20.0], 20_000.0));
        assert_eq!(
            (finest(0.0), finest(20_000.0), finest(1e9)),
            (0, 1, GRIDS - 1)
        );
    }
}
