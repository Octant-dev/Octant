//! # Thruster ports
//!
//! The place and push of the spaceplane's 26 thrusters, the same table as `flight/computer/craft/ports.c` (a test compares them).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/src/ports.rs` | Flight simulator | Arturo de los Rios | 2026-12-22 |
//!
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::math::{v3, Vec3};

/// Place from the centre of mass, metres, body axes.
pub const AT: [Vec3; 26] = [
    v3(6.1607, -0.1421, -0.6297),
    v3(6.1607, 0.0, -0.6354),
    v3(6.1607, 0.1421, -0.6297),
    v3(5.6484, -0.1421, -0.6804),
    v3(5.6484, 0.0, -0.6872),
    v3(5.6484, 0.1421, -0.6805),
    v3(5.812, 0.6799, -0.3873),
    v3(5.812, 0.8277, -0.172),
    v3(5.6398, 0.7079, -0.3873),
    v3(5.6398, 0.85, -0.172),
    v3(5.812, -0.6797, -0.3873),
    v3(5.812, -0.8277, -0.172),
    v3(5.6398, -0.7079, -0.3873),
    v3(5.6398, -0.85, -0.172),
    v3(-1.3302, 1.8641, -0.2977),
    v3(-1.5153, 1.8641, -0.3407),
    v3(-1.3302, 2.0846, 0.1078),
    v3(-1.3302, 2.0841, 0.3962),
    v3(-1.5153, 2.0875, 0.1078),
    v3(-1.5153, 2.0864, 0.3962),
    v3(-1.3302, -1.8641, -0.2977),
    v3(-1.5153, -1.8641, -0.3407),
    v3(-1.3302, -2.0846, 0.1078),
    v3(-1.3302, -2.0841, 0.3962),
    v3(-1.5153, -2.0875, 0.1078),
    v3(-1.5153, -2.0864, 0.3962),
];

/// The direction each one pushes the spaceplane.
pub const PUSH: [Vec3; 26] = [
    v3(-0.1658, 0.0674, 0.9838),
    v3(-0.1684, 0.0182, 0.9855),
    v3(-0.1658, -0.0674, 0.9838),
    v3(-0.0336, 0.0778, 0.9964),
    v3(-0.0392, 0.0138, 0.9991),
    v3(-0.0336, -0.0778, 0.9964),
    v3(-0.1367, -0.7716, 0.6213),
    v3(-0.1219, -0.8678, 0.4818),
    v3(-0.0927, -0.8075, 0.5826),
    v3(-0.0783, -0.8666, 0.4928),
    v3(-0.1367, 0.7716, 0.6213),
    v3(-0.1219, 0.8678, 0.4818),
    v3(-0.0927, 0.8075, 0.5826),
    v3(-0.0783, 0.8666, 0.4928),
    v3(-0.2064, -0.2236, 0.9526),
    v3(-0.2259, -0.2242, 0.948),
    v3(-0.0181, -0.9998, 0.0),
    v3(-0.0153, -0.9986, -0.0509),
    v3(-0.0134, -0.9999, 0.0),
    v3(-0.0113, -0.9989, -0.0452),
    v3(-0.2064, 0.2236, 0.9526),
    v3(-0.2259, 0.2242, 0.948),
    v3(-0.0181, 0.9998, 0.0),
    v3(-0.0153, 0.9986, -0.0509),
    v3(-0.0134, 0.9999, 0.0),
    v3(-0.0113, 0.9989, -0.0452),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flight_computer_has_the_same_table() {
        let text = include_str!("../../../flight/computer/craft/ports.c");
        let numbers: Vec<f64> = text
            .lines()
            .filter(|line| line.starts_with("    {"))
            .flat_map(|line| line.split([',', '{', '}']))
            .filter_map(|word| word.trim().trim_end_matches('F').parse().ok())
            .collect();
        let ours: Vec<f64> = AT
            .iter()
            .chain(&PUSH)
            .flat_map(|v| [v.x, v.y, v.z])
            .collect();
        assert_eq!(numbers, ours);
    }
}
