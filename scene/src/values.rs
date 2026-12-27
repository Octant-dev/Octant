//! # Values
//!
//! Reads the values a picture is drawn from: numbers, switches, places and attitudes
//! at a moment between two samples.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/values.rs` | Scene | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Sample`] | struct | a value, the next one, and how far between them the moment is |
//! | `Values` | struct | the values of one picture, by their index in [`crate::Scene::wanted`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::description::{Attitude, Axes};
use crate::earth::{Metres, Place, Whereabouts, DEFAULT_PLACE};
use crate::math::{Turn, Vec3};

/// A value at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// The last value at or before the moment.
    pub now: f64,
    /// The next value; the same when there is none.
    pub next: f64,
    /// How far from `now` to `next` the moment is, 0 to 1.
    pub part: f64,
}

impl Sample {
    /// A value that stays.
    #[must_use]
    pub fn steady(value: f64) -> Self {
        Self {
            now: value,
            next: value,
            part: 0.0,
        }
    }
    /// The value between the two.
    pub(crate) fn exact(self) -> f64 {
        self.now + (self.next - self.now) * self.part
    }
    /// The same as the graphics card has it.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn between(self) -> f32 {
        self.exact() as f32
    }
}

/// Reads the values of a picture.
pub(crate) struct Values<'a>(pub(crate) &'a [Option<Sample>]);

impl Values<'_> {
    /// A value, if it has data.
    pub(crate) fn sample(&self, index: usize) -> Option<Sample> {
        self.0.get(index).copied().flatten()
    }
    /// A number.
    pub(crate) fn number(&self, index: usize) -> Option<f32> {
        self.sample(index)
            .map(Sample::between)
            .filter(|v| v.is_finite())
    }
    /// An angle in degrees, between the last and the next by the shorter way.
    pub(crate) fn angle(&self, index: usize) -> Option<f64> {
        let sample = self.sample(index)?;
        let step = (sample.next - sample.now + 180.0).rem_euclid(360.0) - 180.0;
        Some(sample.now + step * sample.part).filter(|v| v.is_finite())
    }
    /// A place on the Earth; one whose values have no data is the default.
    pub(crate) fn earth(&self, place: &Whereabouts) -> Place {
        match place {
            Whereabouts::Fixed(place) => *place,
            Whereabouts::Values([latitude, longitude]) => {
                match (self.angle(*latitude), self.angle(*longitude)) {
                    (Some(latitude), Some(longitude)) => Place {
                        latitude,
                        longitude,
                    },
                    _ => DEFAULT_PLACE,
                }
            }
            Whereabouts::Metres(origin, at) => {
                let exact = |index| self.sample(index).map(Sample::exact);
                match (exact(at.north), exact(at.east)) {
                    (Some(north), Some(east)) if north.is_finite() && east.is_finite() => {
                        origin.moved(north, east)
                    }
                    _ => *origin,
                }
            }
        }
    }
    /// Whether a value is on; a missing one is not.
    pub(crate) fn on(&self, index: usize) -> bool {
        self.sample(index).is_some_and(|sample| sample.now > 0.5)
    }
    /// A place given in metres, as east, up and south.
    pub(crate) fn place(&self, at: Metres) -> Option<Vec3> {
        let up = match at.up {
            Some((index, sign)) => self.number(index)? * sign,
            None => 0.0,
        };
        Some([self.number(at.east)?, up, -self.number(at.north)?])
    }
    /// An attitude, as the quaternion from the body (nose, right, down) to
    /// north, east and down.
    pub(crate) fn turn(&self, attitude: Attitude, axes: Axes) -> Option<Turn> {
        let turn = match attitude {
            Attitude::Level => return Some([1.0, 0.0, 0.0, 0.0]),
            Attitude::Heading(yaw) => turned_by([0.0, 0.0, self.angle(yaw)?]),
            Attitude::Angles([roll, pitch, yaw]) => {
                turned_by([self.angle(roll)?, self.angle(pitch)?, self.angle(yaw)?])
            }
            Attitude::Quaternion(index) => self.quaternion(index)?,
        };
        Some(match axes {
            Axes::NorthEastDown => turn,
            Axes::EastNorthUp => {
                // From nose, right, down to nose, left, up; the turn; and from
                // east, north, up to north, east, down.
                let half = std::f32::consts::FRAC_1_SQRT_2;
                then(then([0.0, half, half, 0.0], turn), [0.0, 1.0, 0.0, 0.0])
            }
        })
    }
    /// A quaternion, between the last and the next by the shorter way.
    #[allow(clippy::cast_possible_truncation)]
    fn quaternion(&self, index: [usize; 4]) -> Option<Turn> {
        let mut now = [0.0; 4];
        let mut next = [0.0; 4];
        let mut part = 0.0;
        for (k, i) in index.into_iter().enumerate() {
            let sample = self.sample(i)?;
            now[k] = sample.now as f32;
            next[k] = sample.next as f32;
            part = sample.part as f32;
        }
        let same: f32 = now.iter().zip(next).map(|(a, b)| a * b).sum();
        let sign = if same < 0.0 { -1.0 } else { 1.0 };
        let q: Turn = std::array::from_fn(|k| now[k] + (sign * next[k] - now[k]) * part);
        let length = q.iter().map(|c| c * c).sum::<f32>().sqrt();
        (length.is_finite() && length > 1e-3).then(|| q.map(|c| c / length))
    }
}

/// The turn `b` and then the turn `a`.
fn then([aw, ax, ay, az]: Turn, [bw, bx, by, bz]: Turn) -> Turn {
    [
        aw * bw - ax * bx - ay * by - az * bz,
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
    ]
}

/// The turn by a roll, a pitch and a yaw, degrees: about the third axis by the
/// yaw, then about the new second by the pitch, then about the new first by the
/// roll.
#[allow(clippy::cast_possible_truncation)]
fn turned_by(angles: [f64; 3]) -> Turn {
    let [roll, pitch, yaw] = angles.map(|degrees| {
        let (sin, cos) = (degrees.to_radians() / 2.0).sin_cos();
        [cos as f32, sin as f32]
    });
    let about_first = [roll[0], roll[1], 0.0, 0.0];
    let about_second = [pitch[0], 0.0, pitch[1], 0.0];
    let about_third = [yaw[0], 0.0, 0.0, yaw[1]];
    then(then(about_third, about_second), about_first)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether `turn` takes the body's nose and right side to these directions,
    /// north, east and down.
    fn points(turn: Option<Turn>, nose: [f32; 3], right: [f32; 3]) -> bool {
        let [w, x, y, z] = turn.unwrap();
        let back = [w, -x, -y, -z];
        let there = |[a, b, c]: [f32; 3]| then(then([w, x, y, z], [0.0, a, b, c]), back);
        let near = |found: Turn, asked: [f32; 3]| {
            found[1..]
                .iter()
                .zip(asked)
                .all(|(a, b)| (a - b).abs() < 1e-5)
        };
        near(there([1.0, 0.0, 0.0]), nose) && near(there([0.0, 1.0, 0.0]), right)
    }

    #[test]
    fn angles_turn_a_vehicle_as_its_axes_say() {
        let (north, east, down) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        let less = |v: [f32; 3]| v.map(|c| -c);
        let turn = |angles: [f64; 3], axes| {
            let values = angles.map(|angle| Some(Sample::steady(angle)));
            Values(&values).turn(Attitude::Angles([0, 1, 2]), axes)
        };
        let ned = |angles| turn(angles, Axes::NorthEastDown);
        assert!(points(ned([0.0; 3]), north, east));
        assert!(
            points(ned([0.0, 0.0, 90.0]), east, less(north)),
            "a compass"
        );
        assert!(points(ned([0.0, 90.0, 0.0]), less(down), east), "nose up");
        assert!(
            points(ned([90.0, 0.0, 0.0]), north, down),
            "right side down"
        );
        // The yaw comes first: it still faces east when it then pitches up.
        assert!(points(ned([0.0, 90.0, 90.0]), less(down), less(north)));
        let enu = |angles| turn(angles, Axes::EastNorthUp);
        assert!(points(enu([0.0; 3]), east, less(north)));
        assert!(points(enu([0.0, 0.0, 90.0]), north, east), "to the left");
        assert!(
            points(enu([0.0, 90.0, 0.0]), down, less(north)),
            "nose down"
        );
        assert!(points(enu([90.0, 0.0, 0.0]), east, down), "right side down");
        // A heading alone is the yaw, by the shorter way.
        let half = Sample {
            now: 350.0,
            next: 190.0 - 180.0,
            part: 0.5,
        };
        let heading = Values(&[Some(half)]).turn(Attitude::Heading(0), Axes::NorthEastDown);
        assert!(points(heading, north, east));
        assert_eq!(
            Values(&[None]).turn(Attitude::Heading(0), Axes::NorthEastDown),
            None
        );
    }

    #[test]
    fn a_place_is_between_its_samples_by_the_shorter_way() {
        let place = |now: f64, next: f64| {
            let samples = [
                Some(Sample::steady(10.0)),
                Some(Sample {
                    now,
                    next,
                    part: 0.5,
                }),
            ];
            Values(&samples).earth(&Whereabouts::Values([0, 1]))
        };
        assert!((place(10.0, 20.0).longitude - 15.0).abs() < 1e-9);
        // Across the date line, not once round the Earth.
        for (now, next) in [(179.0, -179.0), (-179.0, 179.0)] {
            assert!((place(now, next).longitude.abs() - 180.0).abs() < 1e-9);
        }
        let missing = Values(&[None, None]).earth(&Whereabouts::Values([0, 1]));
        assert_eq!(missing, DEFAULT_PLACE);
    }

    #[test]
    fn a_value_between_two_samples_is_between_them_and_a_turn_takes_the_short_way() {
        let half = |now, next| {
            Some(Sample {
                now,
                next,
                part: 0.5,
            })
        };
        let still = half(0.0, 0.0);
        let values = [half(1.0, -1.0), still, still, still, half(2.0, 4.0)];
        let values = Values(&values);
        assert_eq!(values.quaternion([0, 1, 2, 3]), Some([1.0, 0.0, 0.0, 0.0]));
        assert_eq!(values.number(4), Some(3.0));
    }
}
