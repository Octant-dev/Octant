//! # Vectors, attitudes and noise
//!
//! The small amount of mathematics the simulator needs, written apart from the flight computer's own so neither can hide the other's mistake.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/src/math.rs` | Flight simulator | Arturo de los Rios | 2026-12-22 |
//!
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::ops::{Add, AddAssign, Mul, Neg, Sub};

/// A vector.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    /// First component.
    pub x: f64,
    /// Second component.
    pub y: f64,
    /// Third component.
    pub z: f64,
}

/// Makes a vector.
#[must_use]
pub const fn v3(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3 { x, y, z }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl AddAssign for Vec3 {
    fn add_assign(&mut self, o: Self) {
        *self = *self + o;
    }
}
impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f64> for Vec3 {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        v3(self.x * k, self.y * k, self.z * k)
    }
}
impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        self * -1.0
    }
}

impl Vec3 {
    /// The dot product.
    #[must_use]
    pub fn dot(self, o: Self) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    /// The cross product.
    #[must_use]
    pub fn cross(self, o: Self) -> Self {
        v3(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    /// The length.
    #[must_use]
    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }
    /// The direction; zero stays zero.
    #[must_use]
    pub fn unit(self) -> Self {
        let length = self.length();
        if length > 0.0 {
            self * (1.0 / length)
        } else {
            self
        }
    }
    /// Turned by `angle` radians about the z axis.
    #[must_use]
    pub fn about_z(self, angle: f64) -> Self {
        let (s, c) = angle.sin_cos();
        v3(c * self.x - s * self.y, s * self.x + c * self.y, self.z)
    }
}

/// An attitude as the three body axes seen from the inertial frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attitude {
    /// Nose.
    pub x: Vec3,
    /// Right side.
    pub y: Vec3,
    /// Belly.
    pub z: Vec3,
}

impl Attitude {
    /// The attitude whose nose is `nose` and whose right side is nearest to `right`.
    #[must_use]
    pub fn facing(nose: Vec3, right: Vec3) -> Self {
        let x = nose.unit();
        let y = (right - x * right.dot(x)).unit();
        Self {
            x,
            y,
            z: x.cross(y),
        }
    }
    /// A body vector in the inertial frame.
    #[must_use]
    pub fn out(&self, v: Vec3) -> Vec3 {
        self.x * v.x + self.y * v.y + self.z * v.z
    }
    /// An inertial vector in body axes.
    #[must_use]
    pub fn into_body(&self, v: Vec3) -> Vec3 {
        v3(self.x.dot(v), self.y.dot(v), self.z.dot(v))
    }
    /// As a unit quaternion from the body to the inertial frame: w, x, y, z.
    #[must_use]
    pub fn quaternion(&self) -> [f64; 4] {
        let Self { x, y, z } = *self;
        let half = |a: f64| (a.max(0.0)).sqrt() * 0.5;
        let w = half(1.0 + x.x + y.y + z.z);
        let i = half(1.0 + x.x - y.y - z.z).copysign(y.z - z.y);
        let j = half(1.0 - x.x + y.y - z.z).copysign(z.x - x.z);
        let k = half(1.0 - x.x - y.y + z.z).copysign(x.y - y.x);
        [w, i, j, k]
    }
    /// Turned by the body angles `turn`, kept square.
    #[must_use]
    pub fn turned(&self, turn: Vec3) -> Self {
        let angle = turn.length();
        if angle < 1e-15 {
            return *self;
        }
        let axis = self.out(turn * (1.0 / angle));
        let (s, c) = angle.sin_cos();
        let spin = |v: Vec3| v * c + axis.cross(v) * s + axis * (axis.dot(v) * (1.0 - c));
        Self::facing(spin(self.x), spin(self.y))
    }
}

/// A repeatable source of noise.
#[derive(Clone, Debug)]
pub struct Noise(u64);

impl Noise {
    /// A source that always gives the same numbers for the same seed.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }
    /// An even number from 0 to 1.
    fn even(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }
    /// A normal number of spread `sigma`.
    pub fn normal(&mut self, sigma: f64) -> f64 {
        let radius = (-2.0 * (1.0 - self.even()).ln()).sqrt();
        sigma * radius * (std::f64::consts::TAU * self.even()).cos()
    }
    /// Three normal numbers.
    pub fn vector(&mut self, sigma: f64) -> Vec3 {
        v3(self.normal(sigma), self.normal(sigma), self.normal(sigma))
    }
}
