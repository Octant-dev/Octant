//! # The air
//!
//! The standard atmosphere, for the vehicles that fly in it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/src/air.rs` | Flight simulator | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`sky`], [`Sky`] | fn, struct | the air at a height |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

/// The air at a height.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sky {
    /// Density, kg/m3.
    pub density: f64,
    /// Pressure, Pa.
    pub pressure: f64,
    /// Speed of sound, m/s.
    pub sound: f64,
    /// Temperature, K.
    pub heat: f64,
}

/// The standard atmosphere up to 32 km; above that the air thins out by the same
/// share for each kilometre, at the temperature it has there.
#[must_use]
pub fn sky(height: f64) -> Sky {
    let h = height.clamp(0.0, 32_000.0);
    let (heat, pressure) = if h < 11_000.0 {
        let heat = 288.15 - 0.006_5 * h;
        (heat, 101_325.0 * (heat / 288.15).powf(5.255_88))
    } else if h < 20_000.0 {
        (216.65, 22_632.0 * (-(h - 11_000.0) / 6_341.62).exp())
    } else {
        let heat = 216.65 + 0.001 * (h - 20_000.0);
        (heat, 5_474.9 * (heat / 216.65).powf(-34.163_2))
    };
    let pressure = pressure * (-(height - 32_000.0).max(0.0) / 7_300.0).exp();
    Sky {
        density: pressure / (287.053 * heat),
        pressure,
        sound: (401.874 * heat).sqrt(),
        heat,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_air_is_that_of_the_standard_atmosphere() {
        for (height, density, sound) in [
            (0.0, 1.225, 340.3),
            (11_000.0, 0.3639, 295.1),
            (20_000.0, 0.0880, 295.1),
        ] {
            let air = sky(height);
            assert!((air.density / density - 1.0).abs() < 0.005, "{air:?}");
            assert!((air.sound - sound).abs() < 0.5, "{air:?}");
        }
        let [low, high] = [31_999.0, 32_001.0].map(|height| sky(height).density);
        assert!((low / high - 1.0).abs() < 0.001, "no step at the join");
        assert!(sky(80_000.0).density < 5e-5);
    }
}
