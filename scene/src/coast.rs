//! # Coast
//!
//! The outlines of the Earth's land and lakes, and how much of each point of a
//! picture they cover.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/coast.rs` | Scene | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `Coast::read` | fn | the outlines, from `scene/assets/earth/coast.bin` |
//! | `Coast::share` | fn | how much of each point of a picture is land |
//!
//! ## The file
//!
//! One outline after the other: how many points it has, then each point's
//! longitude and latitude, less those of the point before, in steps of
//! 1 / 2000 degree. A number is written seven bits to a byte, the lowest first,
//! the top bit set when more follow, with 0, -1, 1, -2 as 0, 1, 2, 3. Land has
//! its inside on the right, lakes on the left. Every outline is closed.
//!
//! ## Design
//!
//! For each row of points, each side of an outline says how much ground lies
//! east of it: added up with its sign, going north or south, that is exactly
//! how much of a point is land. So the edge is smooth without drawing it at
//! several times the size, and an outline wholly west or east of the picture
//! adds nothing and is passed over.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

/// The outlines.
const OUTLINES: &[u8] = include_bytes!("../assets/earth/coast.bin");
/// Steps of the file in a degree.
const STEPS: f64 = 2_000.0;

/// One closed outline.
struct Outline {
    /// Its corners, longitude and latitude, in steps.
    points: Vec<[i32; 2]>,
    /// The least longitude and latitude, degrees.
    low: [f64; 2],
    /// The greatest.
    high: [f64; 2],
}

/// The outlines of land and lakes.
pub(crate) struct Coast(Vec<Outline>);

/// Takes the next number off `bytes`; `None` at the end.
fn number(bytes: &mut impl Iterator<Item = u8>) -> Option<i32> {
    let mut whole = 0_u32;
    for shift in (0..32).step_by(7) {
        let byte = bytes.next()?;
        whole |= u32::from(byte & 127).checked_shl(shift)?;
        if byte < 128 {
            break;
        }
    }
    let half = i32::try_from(whole >> 1).ok()?;
    Some(if whole & 1 == 0 { half } else { -half - 1 })
}

impl Coast {
    /// Reads the outlines.
    pub(crate) fn read() -> Self {
        let mut bytes = OUTLINES.iter().copied();
        let mut outlines = Vec::new();
        while let Some(count) = number(&mut bytes) {
            let mut last = [0, 0];
            let points: Vec<[i32; 2]> = (0..count)
                .map_while(|_| {
                    last[0] += number(&mut bytes)?;
                    last[1] += number(&mut bytes)?;
                    Some(last)
                })
                .collect();
            let bound = |k: usize, pick: fn(i32, i32) -> i32| {
                let all = points.iter().map(|point| point[k]);
                f64::from(all.reduce(pick).unwrap_or(0)) / STEPS
            };
            outlines.push(Outline {
                low: [bound(0, i32::min), bound(1, i32::min)],
                high: [bound(0, i32::max), bound(1, i32::max)],
                points,
            });
        }
        Self(outlines)
    }

    /// Returns how much of each point of a picture is land, 0 to 255, the top
    /// row first. The picture shows `span` degrees up and across around
    /// `middle`, a latitude and a longitude, and is `size` across and down.
    pub(crate) fn share(&self, middle: [f64; 2], span: [f64; 2], size: [u32; 2]) -> Vec<u8> {
        let mut sums = Sums::new(size);
        let scale = [f64::from(size[0]) / span[1], f64::from(size[1]) / span[0]];
        let (west, north) = (middle[1] - span[1] / 2.0, middle[0] + span[0] / 2.0);
        let (east, south) = (west + span[1], north - span[0]);
        for outline in &self.0 {
            if outline.low[1] > north || outline.high[1] < south {
                continue;
            }
            // The same outline comes again every 360 degrees.
            let mut turn = ((west - outline.high[0]) / 360.0).ceil() * 360.0;
            while outline.low[0] + turn <= east {
                let place = |point: &[i32; 2]| {
                    [
                        (f64::from(point[0]) / STEPS + turn - west) * scale[0],
                        (north - f64::from(point[1]) / STEPS) * scale[1],
                    ]
                };
                let mut last = outline.points.last().map_or([0.0; 2], place);
                for point in &outline.points {
                    let next = place(point);
                    sums.side(last, next);
                    last = next;
                }
                turn += 360.0;
            }
        }
        sums.finish()
    }
}

/// How much each point of a picture differs from the one before it.
struct Sums {
    /// Points across.
    width: usize,
    /// Points down.
    height: usize,
    /// The differences, with one more in each row for what is past its end.
    steps: Vec<f32>,
}

impl Sums {
    /// An empty picture.
    fn new(size: [u32; 2]) -> Self {
        let [width, height] = size.map(|side| side as usize);
        Self {
            width,
            height,
            steps: vec![0.0; (width + 1) * height],
        }
    }

    /// Adds the ground east of the side from `a` to `b`, less it when the side
    /// goes down.
    // Places in the picture are small and not negative where they are cast.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn side(&mut self, a: [f64; 2], b: [f64; 2]) {
        let (sign, top, bottom) = if a[1] < b[1] {
            (-1.0, a, b)
        } else {
            (1.0, b, a)
        };
        let end = self.width as f64;
        let (first, last) = (top[1].max(0.0), bottom[1].min(self.height as f64));
        if first >= last || (a[0] >= end && b[0] >= end) {
            return;
        }
        let lean = (bottom[0] - top[0]) / (bottom[1] - top[1]);
        let across = |y: f64| (top[0] + (y - top[1]) * lean).clamp(0.0, end);
        let mut from = across(first);
        for row in first as usize..(last.ceil() as usize) {
            let (above, below) = (first.max(row as f64), last.min(row as f64 + 1.0));
            let to = across(below);
            self.add(row, from.min(to), from.max(to), sign * (below - above));
            from = to;
        }
    }

    /// Adds `share` of the ground east of a side that crosses the row between
    /// `low` and `high`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn add(&mut self, row: usize, low: f64, high: f64, share: f64) {
        // The ground between the side and `x`, for a row one high.
        let ground = |x: f64| {
            if x <= low {
                0.0
            } else if x >= high {
                x - f64::midpoint(low, high)
            } else {
                (x - low).powi(2) / (2.0 * (high - low))
            }
        };
        let start = row * (self.width + 1);
        let row = &mut self.steps[start..=start + self.width];
        let (first, last) = (low as usize, high as usize + 1);
        let (mut before, mut known) = (0.0, ground(first as f64));
        for column in first..=last.min(row.len() - 1) {
            let next = ground(column as f64 + 1.0);
            let covered = next - known;
            row[column] += ((covered - before) * share) as f32;
            (before, known) = (covered, next);
        }
    }

    /// Returns the picture.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn finish(self) -> Vec<u8> {
        let mut picture = Vec::with_capacity(self.width * self.height);
        for row in self.steps.chunks(self.width + 1) {
            let mut sum = 0.0;
            picture.extend(row[..self.width].iter().map(|step| {
                sum += step;
                (sum.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
            }));
        }
        picture
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The land's share at a place, from a picture of the ground around it.
    fn at(coast: &Coast, latitude: f64, longitude: f64) -> u8 {
        coast.share([latitude, longitude], [0.002, 0.002], [1, 1])[0]
    }

    #[test]
    fn narrow_land_and_water_are_where_they_should_be() {
        let coast = Coast::read();
        for (name, latitude, longitude) in [
            ("pad 39A at Cape Canaveral", 28.608, -80.604),
            ("Montreal", 45.50, -73.60),
            ("Montreal, once around", 45.50, 286.40),
            ("Taveuni in Fiji, by the 180th", -16.85, 180.03),
            ("the South Pole", -89.9, 10.0),
            ("an island in a lake", 45.80, -82.20),
        ] {
            assert!(at(&coast, latitude, longitude) > 250, "{name}");
        }
        for (name, latitude, longitude) in [
            ("off the Cape", 28.45, -80.45),
            ("Lake Ontario", 43.6, -78.0),
            ("the Caspian", 41.0, 51.0),
            ("the North Pole", 89.9, 0.0),
            ("the Pacific, twice around", 0.0, -860.0),
        ] {
            assert!(at(&coast, latitude, longitude) < 5, "{name}");
        }
    }

    #[test]
    fn a_leaning_side_covers_exactly_what_lies_east_of_it() {
        // A triangle over a picture of 4 by 4, half of it, land on the right.
        let mut sums = Sums::new([4, 4]);
        for (a, b) in [([0.0, 4.0], [0.0, 0.0]), ([0.0, 0.0], [4.0, 4.0])] {
            sums.side(a, b);
        }
        let picture = sums.finish();
        for (i, share) in picture.iter().enumerate() {
            let expected = match (i % 4).cmp(&(i / 4)) {
                std::cmp::Ordering::Less => 255,
                std::cmp::Ordering::Equal => 128,
                std::cmp::Ordering::Greater => 0,
            };
            assert_eq!(*share, expected, "point {i}");
        }
    }

    #[test]
    fn no_seam_shows_where_the_map_begins_again() {
        // Antarctica, over the 180th meridian.
        let across = Coast::read().share([-88.0, 180.0], [2.0, 2.0], [64, 64]);
        let least = across.iter().min();
        assert!(least >= Some(&254), "{least:?}");
    }
}
