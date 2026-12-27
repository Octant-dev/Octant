//! # The path flown
//!
//! The way vehicles took through the air, as the graphics card draws it: a wall
//! that stands on the ground and reaches up to where the vehicle was.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/flown.rs` | Scene | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Spot`] | struct | a place on the way, when it was reached, and the wall's color from there on |
//! | [`Line`], [`Look`] | struct, enum | spots in the order of time, and how the way along them is drawn |
//! | [`Flown::new`] | fn | the wall along some lines |
//! | [`Flown::spots`] | fn | the spots with those added between them, line by line |
//! | [`Flown::side`] | fn | the heading from which the flight goes from left to right |
//! | [`Path`] | struct | a wall and how it is drawn in one picture |
//!
//! ## Design
//!
//! **Bends.** The straight line between two places far apart cuts through the
//! round Earth. So spots are added between them until no line is farther off
//! than the picture shows: few far away, more where the camera is.
//!
//! **Exactness.** A spot is given to the graphics card in whole parts of a metre
//! from the Earth's middle, and the card takes the difference to the vehicle's
//! place in whole numbers too. The parts are as fine as whole numbers go for the
//! flight, wherever on it the vehicle is: a millimetre for an ascent, 1 cm
//! around the Earth, 6 cm as high as satellites that stand still. What is left
//! of the vehicle's place is less than one part. If it were ever kilometres, an
//! `f32` would hold it to half a metre, and the path would shake beside the
//! vehicle from picture to picture. Nothing is sent again while the vehicle
//! moves along the wall.
//!
//! **Two flights.** Two walls beside each other hide what each says. So one has
//! its wall, with a top in the path's edge color, and the other is drawn by its
//! lines alone.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::earth::{Place, RADIUS};
use crate::math::{dot, Vec3};
use crate::relief::Relief;
use crate::sight::Sight;
use std::sync::Arc;

/// Most parts of a metre the graphics card is given: finer shows nowhere.
const FINE_PARTS: f64 = 1_024.0;
/// How many parts from the middle of a way its whole numbers go, to each side: the
/// difference of any two is less than an `i32` holds.
const HELD: f64 = 1e9;
/// Bytes of one spot on the card.
const SPOT: usize = 32;
/// Most of the way around the Earth that one line spans, degrees.
const LONGEST: f64 = 2.0;
/// How far off a line may always be, m.
const FINEST: f64 = 0.05;
/// How much of the picture the whole flight fills.
const FILLS: f32 = 0.8;
/// The least the camera stands from the middle of a flight, m.
const NEAREST: f32 = 5.0;
/// How near the Earth's middle that of a flight is no place to look from, m.
const DEEP: f64 = 1e5;

/// The foot of the wall has a spot at least this often where the ground is
/// known, degrees: 110 m.
const HILLS: f64 = 0.001;
/// But at most about so many are added to a line.
const MOST: f64 = 20_000.0;
/// How far over the ground the foot is, so that the line along it shows, m.
const LIFT: f64 = 6.0;

/// A place on the way a vehicle took.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// Degrees north.
    pub latitude: f64,
    /// Degrees east, which go on past 180.
    pub longitude: f64,
    /// Metres over the sea.
    pub altitude: f64,
    /// How high the foot of the wall is there, metres over the sea.
    pub foot: f64,
    /// When the vehicle was there, seconds from any one moment.
    pub seconds: f32,
    /// The color of the wall from here to the next: red, green and blue.
    pub color: [u8; 3],
}

impl Spot {
    /// Half way to `next`.
    fn half_way(&self, next: &Self) -> Self {
        Self {
            latitude: f64::midpoint(self.latitude, next.latitude),
            longitude: f64::midpoint(self.longitude, next.longitude),
            altitude: f64::midpoint(self.altitude, next.altitude),
            foot: f64::midpoint(self.foot, next.foot),
            seconds: f32::midpoint(self.seconds, next.seconds),
            color: self.color,
        }
    }

    /// The spot this share of the way to `next`.
    #[allow(clippy::cast_possible_truncation)]
    fn toward(&self, next: &Self, share: f64) -> Self {
        let between = |a: f64, b: f64| a + (b - a) * share;
        Self {
            latitude: between(self.latitude, next.latitude),
            longitude: between(self.longitude, next.longitude),
            altitude: between(self.altitude, next.altitude),
            foot: between(self.foot, next.foot),
            seconds: self.seconds + (next.seconds - self.seconds) * share as f32,
            color: self.color,
        }
    }

    /// Its place on the Earth.
    fn place(&self) -> Place {
        Place {
            latitude: self.latitude,
            longitude: self.longitude,
        }
    }

    /// The foot and the top of the wall there, from the Earth's middle, m.
    fn ends(&self) -> [[f64; 3]; 2] {
        [self.foot, self.altitude].map(|up| self.place().raised(up))
    }

    /// How far around the Earth it is to `next`, degrees, rather a little too
    /// much than too little.
    fn around(&self, next: &Self) -> f64 {
        let north = next.latitude - self.latitude;
        let least = self.latitude.abs().min(next.latitude.abs());
        let east = (next.longitude - self.longitude) * least.to_radians().cos();
        north.hypot(east)
    }
}

/// How the way along a line is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    /// As a wall in the spots' colors, with a line along its top in them too.
    #[default]
    Wall,
    /// The same with its top in the path's edge color.
    Edged,
    /// By the lines at its top and on the ground alone.
    Bare,
}

impl Look {
    /// What the graphics card is told of it.
    fn bits(self) -> u8 {
        match self {
            Self::Wall => 0,
            Self::Edged => 2,
            Self::Bare => 4,
        }
    }
}

/// The way of one vehicle, or a part of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    /// Its spots, in the order of time.
    pub spots: Vec<Spot>,
    /// How it is drawn.
    pub look: Look,
}

impl From<Vec<Spot>> for Line {
    fn from(spots: Vec<Spot>) -> Self {
        Self {
            spots,
            look: Look::default(),
        }
    }
}

/// The way some vehicles took, as a wall.
#[derive(Clone, Debug, PartialEq)]
pub struct Flown {
    /// Every spot, line after line.
    spots: Vec<Spot>,
    /// Where each line begins.
    begins: Vec<usize>,
    /// The spots as the graphics card reads them.
    bytes: Vec<u8>,
    /// The middle of it all, from the Earth's middle, m.
    middle: [f64; 3],
    /// Parts of a metre those are in.
    parts: f64,
}

/// How far one goes along `b` when going `a`.
fn along(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// `a` from `b`.
fn less(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|k| a[k] - b[k])
}

/// The middle of the box around some points.
fn middle(points: impl Iterator<Item = [f64; 3]>) -> [f64; 3] {
    let none = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let (low, high) = points.fold(none, |(low, high), at| {
        (
            std::array::from_fn(|k| low[k].min(at[k])),
            std::array::from_fn(|k| high[k].max(at[k])),
        )
    });
    std::array::from_fn(|k| f64::midpoint(low[k], high[k]))
}

/// A length as the graphics card has it. Beyond what its whole numbers hold they
/// begin again, which the difference of two undoes.
#[allow(clippy::cast_possible_truncation)]
fn whole(length: f64, parts: f64) -> i32 {
    (length * parts).round() as i64 as i32
}

/// How far `at` is from the line from `a` to `b`, m.
fn from_line(at: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let way = less(b, a);
    let share = (along(less(at, a), way) / along(way, way).max(1e-9)).clamp(0.0, 1.0);
    let off: [f64; 3] = std::array::from_fn(|k| a[k] + way[k] * share - at[k]);
    along(off, off).sqrt()
}

impl Flown {
    /// Returns the wall along `lines`, exact enough
    /// for a picture `height` points high that is `seen` so. `None` without a
    /// line: those of fewer than two spots are left out. Its foot follows the
    /// ground `relief`; without one it is where the spots have it.
    #[must_use]
    pub fn new(
        lines: &[Line],
        seen: Option<(&Sight, f32)>,
        relief: Option<&Relief>,
    ) -> Option<Self> {
        let eye = seen.map(|(sight, height)| {
            let [latitude, longitude, altitude] = sight.eye();
            let place = Place {
                latitude,
                longitude,
            };
            (place.raised(altitude), sight.fineness(height) * 0.5)
        });
        let (mut spots, mut begins) = (Vec::new(), Vec::new());
        let mut looks = Vec::new();
        for Line { spots: line, look } in lines.iter().filter(|line| line.spots.len() > 1) {
            let begin = spots.len();
            begins.push(begin);
            looks.push(*look);
            spots.push(line[0]);
            for two in line.windows(2) {
                bend(&two[0], &two[1], eye, &mut spots);
            }
            if let Some(relief) = relief {
                let bent = spots.split_off(begin);
                spots.extend(draped(&bent, relief));
            }
        }
        if spots.is_empty() {
            return None;
        }
        let (middle, parts) = middle_and_parts(&spots);
        let ends = begins.iter().skip(1).copied().chain([spots.len()]);
        let mut bytes = Vec::with_capacity(spots.len() * SPOT);
        for ((begin, end), look) in begins.iter().zip(ends).zip(looks) {
            for (index, spot) in (*begin..end).zip(&spots[*begin..end]) {
                let [foot, top] = spot
                    .ends()
                    .map(|end| end.map(|c| whole(c, parts).to_le_bytes()));
                let [red, green, blue] = spot.color;
                let joined = u8::from(index + 1 < end) + look.bits();
                bytes.extend(top.into_iter().flatten());
                bytes.extend(spot.seconds.to_le_bytes());
                bytes.extend(foot.into_iter().flatten());
                bytes.extend([red, green, blue, joined]);
            }
        }
        Some(Self {
            spots,
            begins,
            bytes,
            middle,
            parts,
        })
    }

    /// Returns the spots of each line, with those that were added so that it
    /// follows the round Earth.
    pub fn spots(&self) -> impl Iterator<Item = &[Spot]> {
        let ends = self.begins.iter().skip(1).copied();
        let ends = ends.chain(std::iter::once(self.spots.len()));
        self.begins
            .iter()
            .zip(ends)
            .map(|(begin, end)| &self.spots[*begin..end])
    }

    /// How high its highest spot is, m.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn highest(&self) -> f32 {
        let heights = self.spots.iter().map(|spot| spot.altitude);
        heights.fold(0.0, f64::max) as f32
    }

    /// How many spots the graphics card is given.
    pub(crate) fn count(&self) -> u32 {
        u32::try_from(self.spots.len()).unwrap_or(u32::MAX)
    }

    /// The spots as the graphics card reads them.
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The place `at` from the Earth's middle as the graphics card has it: in
    /// whole parts like the spots, and what is left of it, m.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn origin(&self, at: [f64; 3]) -> ([i32; 3], Vec3) {
        // The parts are chosen so that all of the way is within. Only a camera
        // that is far from it all is not, and nothing is near it to shake.
        let near: [f64; 3] = std::array::from_fn(|k| {
            let away = (at[k] - self.middle[k]).clamp(-HELD / self.parts, HELD / self.parts);
            ((self.middle[k] + away) * self.parts).round() / self.parts
        });
        let rest = std::array::from_fn(|k| (at[k] - near[k]) as f32);
        (near.map(|c| whole(c, self.parts)), rest)
    }

    /// How long one of its parts is, m.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn part(&self) -> f32 {
        (1.0 / self.parts) as f32
    }

    /// The place its middle is over or under, and how high it is there, m.
    pub(crate) fn middle(&self) -> (Place, f64) {
        let [x, y, z] = self.middle;
        let far = x.hypot(y).hypot(z);
        // The middle of a flight around the Earth is near the Earth's: look
        // from over where it began.
        let place = if far < DEEP {
            self.spots[0].place()
        } else {
            Place {
                latitude: (z / far).clamp(-1.0, 1.0).asin().to_degrees(),
                longitude: y.atan2(x).to_degrees(),
            }
        };
        let height = along(place.exact_axes()[1], self.middle);
        (place, height - f64::from(RADIUS) * 1_000.0)
    }

    /// Returns the heading, degrees from north, in which the camera has the
    /// flight before it from left to right.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn side(&self) -> f32 {
        let first = self.spots[0].place().raised(0.0);
        let way = |spot: &Spot| less(spot.place().raised(0.0), first);
        let line = self.spots().next().unwrap_or_default().iter().map(way);
        let farthest = line.max_by(|a, b| along(*a, *a).total_cmp(&along(*b, *b)));
        let way = farthest.unwrap_or_default();
        let [east, _, south] = self.middle().0.exact_axes();
        let bearing = along(east, way).atan2(-along(south, way)).to_degrees();
        (bearing - 90.0).rem_euclid(360.0) as f32
    }

    /// How far from the middle the camera stands to have all of it in sight
    /// when it looks so, m. The directions to its right, up and forward are those
    /// at the middle, and `half` is what it sees one length away, to the sides
    /// and up and down.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn fits(&self, [right, up, forward]: [Vec3; 3], half: [f32; 2]) -> f32 {
        let axes = self.middle().0.exact_axes();
        let needs = |end: [f64; 3]| {
            let way = less(end, self.middle);
            let at: Vec3 = axes.map(|axis| along(axis, way) as f32);
            let aside = dot(right, at).abs() / (half[0] * FILLS);
            let above = dot(up, at).abs() / (half[1] * FILLS);
            aside.max(above) - dot(forward, at)
        };
        let ends = self.spots.iter().flat_map(Spot::ends);
        ends.map(needs).fold(NEAREST, f32::max)
    }
}

/// The middle of `spots`, and into how many parts of a metre they are taken: as
/// many as whole numbers have room for, a power of two, which an `f32` holds.
fn middle_and_parts(spots: &[Spot]) -> ([f64; 3], f64) {
    let ends = || spots.iter().flat_map(Spot::ends);
    let middle = middle(ends());
    let away = ends().flat_map(|end| less(end, middle));
    let farthest = away.fold(1.0, |far: f64, c| far.max(c.abs()));
    let parts = (HELD / farthest).log2().floor().exp2();
    (middle, parts.min(FINE_PARTS))
}

/// The spots of `line` with their feet on the ground `relief`, and more of them so
/// that these follow its hills.
fn draped(line: &[Spot], relief: &Relief) -> Vec<Spot> {
    let long: f64 = line.windows(2).map(|two| two[0].around(&two[1])).sum();
    let step = (long / MOST).max(HILLS);
    let mut out = Vec::with_capacity(line.len());
    let mut put = |spot: Spot| {
        let foot = relief.height(spot.latitude, spot.longitude) + LIFT;
        out.push(Spot { foot, ..spot });
    };
    for two in line.windows(2) {
        let (a, b) = (two[0], two[1]);
        put(a);
        let parts = (a.around(&b) / step).ceil().max(1.0);
        let between = std::iter::successors(Some(1.0), |part| Some(part + 1.0));
        for part in between.take_while(|part| *part < parts) {
            put(a.toward(&b, part / parts));
        }
    }
    if let Some(last) = line.last() {
        put(*last);
    }
    out
}

/// Adds the way from `a` to `b` to `spots`, without `a`: straight where that is
/// exact enough, seen from the `eye` with so much for each length away.
fn bend(a: &Spot, b: &Spot, eye: Option<([f64; 3], f64)>, spots: &mut Vec<Spot>) {
    let around = a.around(b);
    // How deep the straight line cuts under the round one.
    let cuts = f64::from(RADIUS) * 1_000.0 * around.to_radians().powi(2) / 8.0;
    let exact = || {
        eye.is_none_or(|(eye, share)| {
            let away = from_line(eye, a.ends()[1], b.ends()[1]);
            cuts <= (away - cuts).max(0.0) * share
        })
    };
    if around <= LONGEST && (cuts <= FINEST || exact()) {
        spots.push(*b);
        return;
    }
    let middle = a.half_way(b);
    bend(a, &middle, eye, spots);
    bend(&middle, b, eye, spots);
}

/// The path flown, as one picture shows it.
#[derive(Clone, Debug)]
pub struct Path {
    /// The way.
    pub flown: Arc<Flown>,
    /// The moment shown, in the spots' seconds: what comes after it is dim.
    pub now: f32,
    /// Seconds from one upright line on the wall to the next; 0 for none.
    pub every: f32,
    /// The color along the top of an [edged](Look::Edged) wall: red, green and
    /// blue.
    pub edge: [u8; 3],
    /// Points of the picture that a line one thick has.
    pub scale: f32,
}

impl PartialEq for Path {
    fn eq(&self, other: &Self) -> bool {
        let same = |a: f32, b: f32| a.to_bits() == b.to_bits();
        Arc::ptr_eq(&self.flown, &other.flown)
            && same(self.now, other.now)
            && same(self.every, other.every)
            && self.edge == other.edge
            && same(self.scale, other.scale)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A spot at this place and time.
    pub(crate) fn spot(latitude: f64, longitude: f64, altitude: f64, seconds: f32) -> Spot {
        Spot {
            latitude,
            longitude,
            altitude,
            foot: 0.0,
            seconds,
            color: [88, 196, 120],
        }
    }

    #[test]
    fn the_foot_follows_the_ground_between_two_spots() {
        let hill = |latitude: f64, _, _| Some(if latitude > 47.02 { 800.0 } else { 0.0 });
        let relief = Relief::new([47.02, 2.5], hill).unwrap();
        let at = |latitude: f64, seconds: f32| Spot {
            latitude,
            longitude: 2.5,
            altitude: 5_000.0,
            foot: 0.0,
            seconds,
            color: [0; 3],
        };
        let line = vec![at(47.0, 0.0), at(47.04, 4.0)];
        let flown = Flown::new(&[line.into()], None, Some(&relief)).unwrap();
        let spots = flown.spots().next().unwrap();
        assert!((40..=42).contains(&spots.len()), "{}", spots.len());
        for spot in spots {
            let ground = if spot.latitude > 47.02 { 800.0 } else { 0.0 };
            let edge = (spot.latitude - 47.02).abs() < 0.0011;
            assert!(edge || (spot.foot - ground - LIFT).abs() < 1e-3, "{spot:?}");
            assert!((f64::from(spot.seconds) - (spot.latitude - 47.0) * 100.0).abs() < 1e-3);
        }
        let last = spots.last().unwrap();
        assert!((last.latitude - 47.04).abs() < 1e-12);
    }

    #[test]
    fn a_line_far_around_the_earth_does_not_cut_through_it() {
        let line = vec![spot(0.0, 0.0, 4e5, 0.0), spot(0.0, 90.0, 4e5, 900.0)];
        let flown = Flown::new(&[line.into()], None, None).unwrap();
        let spots = flown.spots().next().unwrap();
        assert!(spots.len() > 45 && spots.len() < 100, "{}", spots.len());
        for two in spots.windows(2) {
            let deep = 6_771_000.0 - from_line([0.0; 3], two[0].ends()[1], two[1].ends()[1]);
            assert!(deep < 1_100.0, "{deep}");
        }
        assert!((spots[spots.len() - 1].seconds - 900.0).abs() < 1e-3);
        assert_eq!(flown.bytes().len(), spots.len() * SPOT);
    }

    #[test]
    fn a_place_is_exact_to_centimetres_beside_the_vehicle() {
        let here = spot(28.5, -80.5, 471_766.0, 0.0);
        let there = spot(28.5001, -80.5, 471_766.0, 1.0);
        // How far off the card has `there`, seen from `vehicle`, m.
        let off = |flown: &Flown, there: Spot, vehicle: [f64; 3]| {
            let (parts, rest) = flown.origin(vehicle);
            let off = |k: usize| {
                let first = SPOT + k * 4;
                let bytes = flown.bytes()[first..first + 4].try_into().unwrap();
                let apart = i32::from_le_bytes(bytes).wrapping_sub(parts[k]);
                let seen = f64::from(apart) * f64::from(flown.part()) - f64::from(rest[k]);
                (seen - (there.ends()[1][k] - vehicle[k])).abs()
            };
            [0, 1, 2].map(off).into_iter().fold(0.0, f64::max)
        };
        let vehicle = here.place().raised(471_770.0);
        let far = spot(40.0, -80.5, 0.0, 2.0);
        let long = Flown::new(&[vec![here, there, far].into()], None, None).unwrap();
        assert!(off(&long, there, vehicle) < 0.04);
        // A way that stays near is exact to a millimeter, and true from afar.
        let [here, there] = [here, there].map(|spot| Spot {
            altitude: 4.0,
            ..spot
        });
        let vehicle = here.place().raised(5.0);
        let flown = Flown::new(&[vec![here, there].into()], None, None).unwrap();
        assert!(off(&flown, there, vehicle) < 0.001);
        let moon = here.place().raised(3.8e8);
        assert!(off(&flown, there, moon) < 40.0);
        // The last spot is joined to nothing.
        assert_eq!((flown.bytes()[31], flown.bytes()[63]), (1, 0));
        let looks = [(Look::Edged, 3), (Look::Bare, 5)];
        for (look, bits) in looks {
            let spots = vec![here, there];
            let flown = Flown::new(&[Line { spots, look }], None, None).unwrap();
            assert_eq!(flown.bytes()[31], bits, "{look:?}");
        }
    }

    /// How far off the card has the wall's top at each place of `line`, seen from a
    /// vehicle there, m: the most of all.
    fn farthest_off(line: Vec<Spot>) -> f64 {
        let flown = Flown::new(&[line.into()], None, None).unwrap();
        let spots = flown.spots().next().unwrap();
        let off = |(index, spot): (usize, &Spot)| {
            let vehicle = spot.ends()[1];
            let (parts, rest) = flown.origin(vehicle);
            let off = |k: usize| {
                let first = index * SPOT + k * 4;
                let bytes = flown.bytes()[first..first + 4].try_into().unwrap();
                // As the shader does it, in its own numbers.
                #[allow(clippy::cast_precision_loss)]
                let apart = i32::from_le_bytes(bytes).wrapping_sub(parts[k]) as f32;
                f64::from((apart * flown.part() - rest[k]).abs())
            };
            [0, 1, 2].map(off).into_iter().fold(0.0, f64::max)
        };
        spots.iter().enumerate().map(off).fold(0.0, f64::max)
    }

    #[test]
    fn the_path_does_not_shake_however_far_the_vehicle_has_flown() {
        // A flight `around` degrees far and `up` metres high, in 0.7 degree steps.
        let flight = |around: f64, up: f64| -> Vec<Spot> {
            let step = |k: i32| f64::from(k) * 0.7;
            let steps = (0..).map(step).take_while(|east| *east <= around);
            let place = |east: f64| spot(28.5 * (east / 57.0).cos(), east - 80.5, up, 0.0);
            steps.map(place).collect()
        };
        // An ascent, one that comes down half around the Earth, two orbits, and
        // one as high as satellites that stand still over a place.
        for (around, up, most) in [
            (8.0, 2e5, 0.002),
            (30.0, 2e5, 0.01),
            (180.0, 7e4, 0.01),
            (720.0, 4e5, 0.01),
            (360.0, 3.6e7, 0.04),
        ] {
            let off = farthest_off(flight(around, up));
            assert!(off < most, "{around} degrees at {up} m: {off} m off");
        }
    }

    #[test]
    fn the_whole_flight_is_seen_from_its_side() {
        // Due north: seen looking west, it goes from left to right.
        let line = vec![spot(10.0, 20.0, 0.0, 0.0), spot(14.0, 20.0, 2e5, 300.0)];
        let flown = Flown::new(&[line.into()], None, None).unwrap();
        assert!((flown.side() - 270.0).abs() < 0.5, "{}", flown.side());
        let (place, height) = flown.middle();
        assert!((place.latitude - 12.0).abs() < 0.2 && height > 0.0 && height < 2e5);
        // Looking level to the west, 0.5 high and 1 wide one length away.
        let axes = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]];
        let far = flown.fits(axes, [1.0, 0.5]);
        // The top at its end, 145 km over the middle, is 80 % of the way up.
        assert!((far / 1_000.0 - 363.0).abs() < 5.0, "{far}");
    }

    #[test]
    fn nothing_flown_is_no_wall() {
        assert!(Flown::new(&[], None, None).is_none());
        assert!(Flown::new(&[vec![spot(0.0, 0.0, 0.0, 0.0)].into()], None, None).is_none());
    }
}
