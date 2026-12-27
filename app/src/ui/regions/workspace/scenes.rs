//! # Scenes
//!
//! What the welcome pictures show: for each [`WelcomePicture`], how much light
//! there is at a point of the page, and how hot it is.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/workspace/scenes.rs` | UI regions | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`light`] | fn | the [`Light`] of a picture at a point |
//! | [`Light`] | struct | strength (the size of the dot) and heat (its color, for a fire) |
//! | [`smooth`] | fn | a smooth step between two values |
//!
//! ## Coordinates
//!
//! A point is `x` to the right and `y` up from the middle of the page, both in
//! page heights; `half` is half the page's width in heights. A picture is
//! placed by `half`, so it keeps its shape and its place at any window size.
//!
//! ## The exhaust
//!
//! [`WelcomePicture::Burn`] and [`WelcomePicture::Liftoff`] are one flame seen
//! two ways. It is a glowing volume, and its light is summed along the line of
//! sight. In [`WelcomePicture::Liftoff`] it lands in smoke, a volume too: the
//! light of the landing goes through it and is lost on the way, so the smoke
//! glows from inside and sinks into the dark at its edges.
//!
//! ```mermaid
//! flowchart LR
//!     free["free jet"] --> shocks["oblique shocks<br/>close in"] --> disc["bright disc<br/>where they meet"] --> flame["flame behind it,<br/>shocks open again"]
//!     flame -- "next cell, weaker" --> shocks
//! ```
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`WelcomePicture`] |
//! | Used by | [`super::picture`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::WelcomePicture;
use std::f32::consts::{PI, TAU};

/// How many times [`strands`] draws its signal.
const STRANDS: u8 = 22;
/// How many steps [`exhaust`] takes along the line of sight.
const SIGHT_STEPS: u8 = 22;
/// How many steps [`smoke`] takes along the line of sight.
const SMOKE_STEPS: u8 = 36;
/// How far the smoke reaches before and behind the landing, in page heights.
const SMOKE_DEPTH: f32 = 0.60;
/// How many steps [`lit`] takes toward a light.
const LIGHT_STEPS: u8 = 4;
/// Which clouds the smoke is made of.
const SMOKE_SEED: i32 = 44;

/// The light at a point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Light {
    /// How much there is: 0 for none, 1 and more for a full dot.
    pub(super) strength: f32,
    /// How hot it is, from 0 to 1. Only a fire's color follows it.
    pub(super) heat: f32,
}

/// Returns the light of `picture` at `x`, `y` on a page `half` wide each side.
pub(super) fn light(picture: WelcomePicture, x: f32, y: f32, half: f32) -> Light {
    let gray = |strength| Light {
        strength,
        heat: 0.0,
    };
    match picture {
        WelcomePicture::Strands => gray(strands(x, y, half)),
        WelcomePicture::Turn => gray(turn(x, y, half)),
        WelcomePicture::Burn => {
            let (sin, cos) = 0.13_f32.sin_cos();
            let (x, y) = (x - half - 0.10, y + 0.02);
            let flame = Flame {
                radius: 0.128,
                cell: 0.315,
                length: 1.18,
                seed: 5,
                sheath: 1.0,
            };
            exhaust(&flame, -(x * cos + y * sin), y * cos - x * sin)
        }
        WelcomePicture::Liftoff => liftoff(x - half * 0.50, y + 0.27),
        WelcomePicture::Ascent => ascent(x, y, half),
    }
}

/// Returns a smooth step from 0 at `from` to 1 at `to`, which may be the
/// smaller of the two.
pub(super) fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let share = ((value - from) / (to - from)).clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

/// Returns a hill of height 1 around 0, `width` wide.
fn hill(value: f32, width: f32) -> f32 {
    let share = value / width;
    (-share * share).exp()
}

/// Returns a value from 0 to 1 that is always the same for a cell of a layer
/// and looks like chance.
fn noise(column: i32, row: i32, layer: i32) -> f32 {
    let mixed = column.wrapping_mul(374_761_393)
        ^ row.wrapping_mul(668_265_263)
        ^ layer.wrapping_add(1).wrapping_mul(1_274_126_177);
    let mixed = mixed.cast_unsigned();
    let mixed = (mixed ^ (mixed >> 13)).wrapping_mul(1_274_126_177);
    (mixed ^ (mixed >> 16)) as f32 / 4_294_967_296.0
}

/// Returns [`noise`] blended smoothly between the cells.
// The cells are small whole numbers.
#[allow(clippy::cast_possible_truncation)]
fn cloud(x: f32, y: f32, layer: i32) -> f32 {
    let (column, row) = (x.floor(), y.floor());
    let (across, up) = (smooth(0.0, 1.0, x - column), smooth(0.0, 1.0, y - row));
    let (column, row) = (column as i32, row as i32);
    let along = |row: i32| {
        noise(column, row, layer) * (1.0 - across) + noise(column + 1, row, layer) * across
    };
    along(row) * (1.0 - up) + along(row + 1) * up
}

/// Returns `octaves` layers of [`cloud`], each twice as fine and half as
/// strong as the one before; from 0 to 1.
fn fog(x: f32, y: f32, layer: i32, octaves: i32) -> f32 {
    let (mut sum, mut whole, mut fine, mut weight) = (0.0, 0.0, 1.0, 0.5);
    for octave in 0..octaves {
        sum += cloud(x * fine, y * fine, layer + octave) * weight;
        whole += weight;
        fine *= 2.0;
        weight *= 0.5;
    }
    sum / whole
}

/// One signal drawn many times, each a little later, like silk that turns.
fn strands(x: f32, y: f32, half: f32) -> f32 {
    let along = x / half;
    let open = 0.10 + 0.25 * smooth(-0.2, 1.1, along);
    let apart = 0.30 * smooth(-0.3, 1.1, along);
    let mut light = 0.0_f32;
    for strand in 0..STRANDS {
        let share = f32::from(strand) / f32::from(STRANDS - 1);
        let phase = x * 2.9 - 0.95 + share * 1.75;
        let middle =
            -0.02 + 0.05 * (x * 1.3).sin() + open * phase.sin() + 0.045 * (phase * 2.0 + 1.0).sin()
                - apart * (share - 0.5);
        // Across the strand, not up the page, so a steep one is as thin.
        let rise = open * 2.9 * phase.cos() + 0.26 * (phase * 2.0 + 1.0).cos();
        let slope = (1.0 + rise * rise).sqrt();
        let away = (y - middle).abs() / slope;
        let front = 0.5 + 0.5 * (phase * 0.9 + share * 2.2 - 0.6).cos();
        let width = 0.0040 + 0.0030 * front;
        if away < 3.0 * width {
            light = light.max(hill(away, width) * (0.20 + 0.80 * front.powf(1.6)));
        }
        light += 0.016 * (-away / 0.045).exp() * (0.4 + front);
    }
    light * (0.55 + 0.75 * smooth(0.25, 0.65, fog(x * 1.6 + 3.0, y * 1.6, 71, 4)))
}

/// A signal as what it is, a turning phase, that comes out of the light.
fn turn(x: f32, y: f32, half: f32) -> f32 {
    let x = x - half * 0.56;
    let (x, y) = (x * 0.80, (y - 0.06) * 1.18 + x * 0.24);
    let radius = x.hypot(y);
    let angle = y.atan2(x);
    let turns = angle * 3.0 / TAU - 0.20 / (radius + 0.05) + radius * 0.35;
    let part = turns - turns.floor();
    let blade = smooth(0.0, 0.22, part) * (1.0 - smooth(0.24, 0.80, part));
    let lit = 0.35 + 0.65 * (0.5 + 0.6 * (angle + 0.7).sin()).clamp(0.0, 1.0);
    let mist = 0.30 + 0.95 * smooth(0.2, 0.75, fog(x * 2.5 + 5.0, y * 2.5, 33, 4));
    (-radius / 0.035).exp() * 0.9
        + (-radius / 0.15).exp() * 0.40
        + blade * lit * mist * smooth(0.02, 0.12, radius) * (-radius / 0.95).exp() * 1.1
}

/// What one engine's exhaust is like, in page heights.
struct Flame {
    /// The jet's radius at the nozzle.
    radius: f32,
    /// The length of a shock cell.
    cell: f32,
    /// How far the flame reaches.
    length: f32,
    /// Which clouds its edge is torn by.
    seed: u8,
    /// How strong the torn edge is.
    sheath: f32,
}

/// Returns the light of `flame`, `along` the jet from its nozzle and `across`
/// it.
fn exhaust(flame: &Flame, along: f32, across: f32) -> Light {
    let Flame { radius, cell, .. } = *flame;
    let wider = 1.0 + 0.105 * along / cell;
    let reach = radius * wider * 1.2;
    if along < -0.02 || across.abs() > reach * 3.4 + 0.12 * along {
        return Light::default();
    }
    let number = (along / cell).floor();
    let part = along / cell - number;
    let later = number > 0.0;
    let weaker = (-number * 0.085).exp();
    let fading = hill(along, flame.length);
    let edge = radius * (1.0 + 0.16 * (PI * part).sin() * weaker) * wider;
    let torn = streaks(flame, along, across);
    let blur = radius * 0.10 + 0.045 * along;

    // The shocks that close in, then open again behind the disc.
    let closing = 1.0 - 0.80 * smooth(0.0, 0.80, part);
    let closing_light = smooth(0.0, 0.12, part) * (0.30 + 0.55 * part) * smooth(1.0, 0.86, part);
    let opening = 0.20 + 0.80 * smooth(0.0, 1.0, part * 1.05);
    let opening_light = smooth(0.95, 0.2, part) * if later { 0.42 } else { 0.05 };
    // The disc of this cell, and what is left of the one before: how wide and
    // how bright.
    let disc = |since: f32| {
        let wide = 0.20 + 0.34 * smooth(0.0, 0.30, since) * smooth(0.95, 0.25, since);
        let bright = 2.7 * smooth(-0.05, 0.025, since) * (-since.max(0.0) / 0.30).exp();
        (wide, bright)
    };
    let this = (part > 0.74).then(|| disc(part - 0.80));
    let before = later.then(|| disc(part + 0.20));

    let deep = reach * 1.5;
    let (mut core, mut sheath) = (0.0, 0.0);
    for step in 0..SIGHT_STEPS {
        let depth = (f32::from(step) + 0.5) / f32::from(SIGHT_STEPS) * deep;
        let away = (across * across + depth * depth).sqrt();
        let share = away / edge;
        core += hill(share - closing, 0.085) * closing_light
            + hill(share - opening, 0.10) * opening_light
            + 0.13 * smooth(1.05, 0.75, share);
        for (wide, bright) in [this, before].into_iter().flatten() {
            core += bright * hill(share, wide);
        }
        sheath += hill(away - edge * 1.03, blur);
    }
    let thick = deep / f32::from(SIGHT_STEPS) / radius * fading;
    core *= thick * weaker;
    sheath *= thick * torn * 0.62 * flame.sheath * smooth(-0.02, 0.10, along);
    let near = (-across.abs() / (radius * 0.9)).exp();
    let far = (-across.abs() / (radius * 3.2)).exp();
    let halo = (0.17 * near + 0.10 * far) * fading * smooth(-0.05, 0.12, along);
    Light {
        strength: core * 0.92 + sheath * 0.78 + halo,
        heat: ((core * 1.05 + sheath * 0.40 + halo * 0.35) * 0.80).clamp(0.0, 1.0),
    }
}

/// How strongly the edge of `flame` burns at a point: it is torn into streaks
/// that wander more the farther out.
fn streaks(flame: &Flame, along: f32, across: f32) -> f32 {
    let Flame { radius, cell, .. } = *flame;
    let layer = i32::from(flame.seed);
    let seed = f32::from(flame.seed);
    let wander = fog(along * 3.2, across * 5.0 + seed, layer + 3, 3) - 0.5;
    let bent = across + 0.11 * wander * (along / cell).min(2.0) * (radius / 0.1);
    let coarse = fog(
        along * 2.6 + seed * 7.0,
        bent * (1.55 / radius),
        layer + 7,
        4,
    );
    let bent = across + 0.05 * wander;
    let fine = fog(along * 9.0 + seed, bent * (3.4 / radius), layer + 17, 3);
    0.42 + 1.25 * smooth(0.33, 0.66, 0.62 * coarse + 0.38 * fine)
}

/// The exhaust comes from above the page, lands, and lights the smoke it
/// throws up. `across` is from the middle of the exhaust, `up` from the ground.
fn liftoff(across: f32, up: f32) -> Light {
    let flame = Flame {
        radius: 0.072,
        cell: 0.215,
        length: 1.35,
        seed: 12,
        sheath: 0.50,
    };
    let jet = exhaust(&flame, 0.95 - up, across).strength * smooth(-0.03, 0.07, up);
    let landing = 1.1 * (-(across / 1.8).hypot((up - 0.03) / 0.8) / 0.055).exp();
    let haze = 0.18 * (-(across * 0.72).hypot(up * 0.8) / 0.30).exp();
    let (glow, shows) = smoke(across, up);
    let light = (jet + landing) * (0.10 + 0.90 * shows) + haze + glow * 1.5;
    // As film does: the brighter it is, the less more light adds.
    Light {
        strength: 1.0 - (-light * 1.2).exp(),
        heat: ((1.0 - (-light * 1.05).exp()) * 0.95).clamp(0.0, 1.0),
    }
}

/// Returns the light that reaches us from the smoke, and how much of the
/// exhaust, which stands in the middle of it, still shows through.
fn smoke(across: f32, up: f32) -> (f32, f32) {
    // Nothing of it is higher than this.
    if up > 0.75 {
        return (0.0, 1.0);
    }
    let step = 2.0 * SMOKE_DEPTH / f32::from(SMOKE_STEPS);
    let (mut clear, mut glow, mut shows) = (1.0_f32, 0.0, 1.0);
    for number in 0..SMOKE_STEPS {
        let depth = (f32::from(number) + 0.5) * step - SMOKE_DEPTH;
        // We look down a little: what is nearer lies lower on the page.
        let height = up - depth * 0.20;
        if depth < 0.0 {
            shows = clear;
        }
        let there = thickness(across, height, depth, 4);
        if there <= 0.004 {
            continue;
        }
        let light =
            lit(across, height, depth, 0.06, 0.026) + lit(across, height, depth, 0.30, 0.010);
        let caught = 1.0 - (-there * 32.0 * step).exp();
        glow += clear * caught * light;
        clear *= 1.0 - caught;
        if clear < 0.01 {
            if depth < 0.0 {
                shows = clear;
            }
            break;
        }
    }
    (glow, shows)
}

/// Returns the light at a point of the smoke that comes from `power` at
/// `from` over the ground, in the middle of the exhaust.
fn lit(across: f32, height: f32, depth: f32, from: f32, power: f32) -> f32 {
    let rise = height - from;
    let away = (across * across + rise * rise + depth * depth).sqrt();
    let far = away.min(0.26);
    let mut lost = 0.0;
    for number in 0..LIGHT_STEPS {
        let share = (f32::from(number) + 0.5) / f32::from(LIGHT_STEPS) * far / away.max(1e-6);
        let left = 1.0 - share;
        lost += thickness(across * left, height - rise * share, depth * left, 2);
    }
    lost *= far / f32::from(LIGHT_STEPS) * 17.0;
    // Some light finds its way round.
    ((-lost).exp() * 0.86 + 0.14 * (-lost * 0.18).exp())
        * power
        * (1.0 / (away * away + 0.020) + 3.0 / (away + 0.10))
}

/// Returns how thick the smoke is at a point, from 0 to 1. The exhaust pushes
/// it out: it is low at the landing and high around it, and lower before us.
fn thickness(across: f32, height: f32, depth: f32, octaves: i32) -> f32 {
    let out = (across * across + depth * depth).sqrt();
    let uneven = cloud(across * 2.1 + 44.0, depth * 2.1 + 5.0, SMOKE_SEED + 9);
    let top = (-0.02 + 0.34 * smooth(0.06, 0.75, out))
        * (1.0 - 0.80 * smooth(0.05, -0.45, depth))
        * (0.62 + 0.76 * uneven);
    if height > top + 0.13 {
        return 0.0;
    }
    let under = (top - height) / 0.085;
    // Deep inside, no lump makes a hole.
    if under > 2.9 {
        return 1.0;
    }
    let lumps = billows(
        [
            across * 4.6 + 44.0,
            height * 4.83 - out * 1.2,
            depth * 4.6 + 3.0,
        ],
        octaves,
    );
    (under + (lumps - 0.42) * 4.5).clamp(0.0, 1.0)
}

/// Returns round lumps with creases between them, on each of them smaller
/// ones, as smoke that is pushed has; from 0 to 1.
fn billows([x, y, z]: [f32; 3], octaves: i32) -> f32 {
    let (mut sum, mut whole, mut fine, mut weight) = (0.0, 0.0, 1.0, 1.0);
    let mut shift = 0.0;
    for octave in 0..octaves {
        let at = [
            x * fine + shift * 3.1,
            y * fine + shift * 1.7,
            z * fine + shift * 5.3,
        ];
        sum += (waves(at, SMOKE_SEED + octave).abs() * 1.9).min(1.0) * weight;
        whole += weight;
        weight *= 0.5;
        fine *= 2.1;
        shift += 1.0;
    }
    sum / whole
}

/// Returns smooth noise in three dimensions, about -1 to 1.
// The cells are small whole numbers.
#[allow(clippy::cast_possible_truncation)]
fn waves(at: [f32; 3], layer: i32) -> f32 {
    let cell = at.map(f32::floor);
    let part = [at[0] - cell[0], at[1] - cell[1], at[2] - cell[2]];
    let [column, row, deep] = cell.map(|cell| cell as i32);
    let [across, up, far] = part.map(|t| t * t * t * (t * (t * 6.0 - 15.0) + 10.0));
    let corner = |i: u8, j: u8, k: u8| {
        let mixed = (column + i32::from(i)).wrapping_mul(374_761_393)
            ^ (row + i32::from(j)).wrapping_mul(668_265_263)
            ^ (deep + i32::from(k)).wrapping_mul(506_952_121)
            ^ layer.wrapping_add(1).wrapping_mul(1_274_126_177);
        let mixed = mixed.cast_unsigned();
        let mixed = (mixed ^ (mixed >> 13)).wrapping_mul(1_274_126_177);
        let mixed = mixed ^ (mixed >> 16);
        let [x, y, z] = [
            part[0] - f32::from(i),
            part[1] - f32::from(j),
            part[2] - f32::from(k),
        ];
        // One of the directions to the edges of a cube.
        let (one, other) = if mixed & 8 == 0 { (x, y) } else { (y, x) };
        let other = if mixed & 4 == 0 { other } else { z };
        (if mixed & 1 == 0 { one } else { -one }) + (if mixed & 2 == 0 { other } else { -other })
    };
    let mix = |from: f32, to: f32, share: f32| from + (to - from) * share;
    let face = |k: u8| {
        let low = mix(corner(0, 0, k), corner(1, 0, k), across);
        let high = mix(corner(0, 1, k), corner(1, 1, k), across);
        mix(low, high, up)
    };
    mix(face(0), face(1), far)
}

/// High up the exhaust opens wide into shells of thin light, with the engine
/// as a star at its tip.
fn ascent(x: f32, y: f32, half: f32) -> Light {
    let (x, y) = (x - half * 0.70, y - 0.27);
    let (sin, cos) = (-2.40_f32).sin_cos();
    let (along, across) = (x * cos + y * sin, y * cos - x * sin);
    let radius = x.hypot(y);
    // The same on a whole shell: 0 on the jet's line, more outside.
    let shell = (radius - along) / 2.0;
    let fading = hill(radius, 1.05);
    let bend = 0.5 * fog(along * 3.0, across * 3.0, 8, 4);
    let mist = fog(along * 2.4 + 3.0, across * 3.4 + bend, 61, 4);
    let rays = fog(across.atan2(along + 0.12) * 9.0, along * 1.2, 17, 3);
    let front = smooth(-0.16, 0.16, along);
    // A shell is soft inside and sharp outside.
    let rim = |at: f32, inside: f32, outside: f32| {
        hill(shell - at, if shell < at { inside } else { outside })
    };
    let shells = rim(0.150, 0.055, 0.020) * 0.40
        + rim(0.078, 0.034, 0.014) * 0.50
        + rim(0.030, 0.016, 0.008) * 0.50;
    let misty = 0.30 + 0.95 * smooth(0.22, 0.75, mist);
    let jet = shells * misty * fading * front * (-radius * 0.35).exp()
        + 0.10 * (-shell / 0.12).exp() * fading * front
        + (-shell / 0.0085).exp() * 0.95 * (-radius / 0.62).exp() * (0.45 + 0.8 * rays)
        + (-shell / 0.035).exp() * 0.30 * fading * (0.4 + rays);
    let star = (-radius / 0.016).exp() * 1.5
        + (-radius / 0.055).exp() * 0.55
        + (-radius / 0.22).exp() * 0.22
        + hill(y, 0.0035) * (-x.abs() / 0.10).exp() * 0.6;
    Light {
        strength: jet + star,
        heat: (jet * 0.62 + star * 0.95 - radius * 0.10).clamp(0.0, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chance_is_the_same_each_time_and_stays_between_nothing_and_one() {
        for (column, row) in [(0, 0), (-3, 7), (i32::MAX, i32::MIN)] {
            let value = noise(column, row, 5);
            assert!((0.0..=1.0).contains(&value), "{value}");
            assert_eq!(value.to_bits(), noise(column, row, 5).to_bits());
        }
        assert!((0.0..=1.0).contains(&fog(-2.5, 9.75, 3, 4)));
    }

    #[test]
    fn smoke_glows_at_the_landing_and_sinks_into_the_dark_away_from_it() {
        let (near, _) = smoke(0.12, 0.05);
        let (far, _) = smoke(0.85, 0.05);
        assert!(near > 4.0 * far, "{near} {far}");
        assert_eq!(smoke(0.0, 0.8), (0.0, 1.0), "none high above");
        let (_, shows) = smoke(0.0, 0.5);
        assert!(shows > 0.9, "the exhaust shows over the smoke: {shows}");
    }

    #[test]
    fn an_exhaust_has_a_bright_disc_in_each_cell_and_nothing_before_its_nozzle() {
        let flame = Flame {
            radius: 0.112,
            cell: 0.3,
            length: 1.3,
            seed: 12,
            sheath: 0.62,
        };
        let at = |cells: f32| exhaust(&flame, cells * 0.3, 0.0);
        for number in [0.0, 1.0, 2.0] {
            assert!(at(number + 0.84).strength > 1.4 * at(number + 0.60).strength);
        }
        assert!(at(0.84).heat >= at(3.84).heat, "it cools on the way");
        assert_eq!(at(-0.5), Light::default());
    }
}
