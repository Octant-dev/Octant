//! # Steady Scale
//!
//! The values from the bottom to the top of a graph whose data goes on. A
//! scale that fits the data of every frame moves all that is drawn, up and
//! down, with every sample that is a little higher than the others. Here it
//! holds still as long as it can, and goes smoothly where it cannot.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/widgets/scale.rs` | UI widgets | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`steady`] | fn | the scale to draw a graph of live data at |
//!
//! ## Design
//!
//! **It grows** when the values need more than it has, and by [`ROOM`] more
//! than they need: values that rise all the time, shown from their start, move
//! it now and then and not in every frame.
//!
//! **It moves along** with values that rise or fall in a time of one length that
//! moves on: the graph then stands still and only its labels move.
//!
//! **It shrinks** only once the values fill less than [`SHRINK`] of it.
//!
//! **It starts over**, at once, when another time is chosen: neither the length
//! of the time shown nor its start is what it was.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | egui's temporary memory and clock |
//! | Used by | the plots ([`crate::ui::views::plot`]) and the small traces of the Sources panel, for live data |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use eframe::egui;
use octant_origin::TimeRange;

/// The part of a scale the values must fill, or it shrinks.
const SHRINK: f64 = 0.4;
/// How much more than its values need a scale takes when it grows, as a part of
/// that.
const ROOM: f64 = 0.15;
/// How long a scale takes for most of the way to a new one, seconds.
const EASE: f64 = 0.12;

/// The scale of one graph, kept between frames.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Scale {
    /// The scale it goes to.
    goal: (f64, f64),
    /// The scale drawn.
    shown: (f64, f64),
    /// The start of the time shown and its length, ns.
    time: (i64, i64),
    /// When this was, in the interface's seconds.
    at: f64,
}

impl Scale {
    /// The scale that fits values from `low` to `high`.
    fn fit(needed: (f64, f64), time: (i64, i64), at: f64) -> Self {
        Self {
            goal: needed,
            shown: needed,
            time,
            at,
        }
    }

    /// The scale after `last` for values from `low` to `high` over `time`, at
    /// the interface's time `now`.
    fn next(last: Option<Self>, (low, high): (f64, f64), time: (i64, i64), now: f64) -> Self {
        // Following all the data, the time shown grows from one start.
        let same = |last: &Self| {
            last.time.0 == time.0 || last.time.1.abs_diff(time.1) <= time.1.unsigned_abs() / 100
        };
        let Some(last) = last.filter(same) else {
            return Self::fit((low, high), time, now);
        };
        let (bottom, top) = last.goal;
        let (needed, held) = (high - low, top - bottom);
        if !(needed.is_finite() && held.is_finite()) {
            return Self::fit((low, high), time, now);
        }
        let outside = low < bottom || high > top;
        // All of the data from one start: what was shown is shown still. And
        // rounding is no growth.
        let grows = outside && (last.time.0 == time.0 || needed > held * (1.0 + 1e-9));
        let goal = if grows {
            let room = needed * ROOM;
            // Room where the values went past it, and no more than that where
            // they did not.
            let bottom = if low < bottom {
                low - room
            } else {
                bottom.max(low - room)
            };
            let top = if high > top {
                high + room
            } else {
                top.min(high + room)
            };
            (bottom, top)
        } else if needed > 0.0 && needed < held * SHRINK {
            (low, high)
        } else {
            // As little along as holds the values.
            let bottom = bottom.max(high - held).min(low);
            (bottom, bottom + held)
        };
        let part = 1.0 - (-(now - last.at).max(0.0) / EASE).exp();
        let ease = |from: f64, to: f64| from + (to - from) * part;
        let mut scale = Self {
            goal,
            shown: (ease(last.shown.0, goal.0), ease(last.shown.1, goal.1)),
            time,
            at: now,
        };
        // It arrives, and does not come ever nearer.
        if !scale.moves() {
            scale.shown = goal;
        }
        scale
    }

    /// Whether the scale drawn is still on its way.
    fn moves(&self) -> bool {
        let off = (self.shown.0 - self.goal.0).abs() + (self.shown.1 - self.goal.1).abs();
        off > (self.goal.1 - self.goal.0) * 0.001
    }
}

/// Returns the scale to draw the graph `key` at, whose values go from the first
/// to the second of `needed` in the time `visible`. Asks for another frame
/// while it is on its way.
pub(crate) fn steady(
    ctx: &egui::Context,
    key: impl egui::AsId,
    needed: (f64, f64),
    visible: &TimeRange,
) -> (f64, f64) {
    let id = egui::Id::new(("steady_scale", egui::Id::new(key)));
    let now = ctx.input(|input| input.time);
    let start = visible.start().as_nanos();
    let time = (start, visible.end().as_nanos().saturating_sub(start));
    let last = ctx.data(|data| data.get_temp(id));
    let scale = Scale::next(last, needed, time, now);
    ctx.data_mut(|data| data.insert_temp(id, scale));
    if scale.moves() {
        ctx.request_repaint();
    }
    scale.shown
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ten seconds from the start `start`, in ns.
    const LENGTH: i64 = 10_000_000_000;

    /// The scales drawn over `frames`, 60 a second, for the values and the time
    /// that `at` gives for each.
    fn drawn(frames: u32, at: impl Fn(u32) -> ((f64, f64), (i64, i64))) -> Vec<Scale> {
        let mut last = None;
        let next = |frame| {
            let (needed, time) = at(frame);
            last = Some(Scale::next(last, needed, time, f64::from(frame) / 60.0));
            last.unwrap()
        };
        (0..frames).map(next).collect()
    }

    /// How often the scale it goes to is another one.
    fn changes(scales: &[Scale]) -> usize {
        let other = |two: &&[Scale]| two[0].goal != two[1].goal;
        scales.windows(2).filter(other).count()
    }

    #[test]
    fn a_scale_holds_still_for_noise_and_moves_with_a_slope() {
        // The extremes of noise wander from frame to frame.
        let noise = drawn(600, |frame| {
            let wander = f64::from(frame % 7) * 0.05;
            ((-1.0 + wander, 1.0 - wander), (i64::from(frame), LENGTH))
        });
        assert_eq!(changes(&noise), 0);
        // A slope that runs through fills it all the time.
        let slope = drawn(600, |frame| {
            let low = f64::from(frame);
            ((low, low + 600.0), (i64::from(frame), LENGTH))
        });
        for (low, scale) in (0..600).map(f64::from).zip(slope) {
            assert!((scale.goal.0 - low).abs() < 1e-6 && (scale.goal.1 - low - 600.0).abs() < 1e-6);
            assert!((scale.shown.0 - low).abs() < 600.0 * 0.02, "{scale:?}");
        }
    }

    #[test]
    fn values_that_rise_from_one_start_move_the_scale_now_and_then() {
        // A climb of ten minutes, all of it shown.
        let climb = drawn(36_000, |frame| {
            let high = f64::from(frame);
            (
                (-0.05 * high, 1.05 * high),
                (0, i64::from(frame) * LENGTH / 600),
            )
        });
        let last_minutes = &climb[3_600..];
        assert!(changes(last_minutes) <= 18, "{}", changes(last_minutes));
        for (high, scale) in (0..36_000).map(f64::from).zip(&climb).skip(600) {
            let (low, top) = scale.shown;
            assert!(low <= 0.0 && top >= high, "{high} is out of {scale:?}");
            assert!(top - low <= high * 1.5, "{scale:?} for {high}");
        }
    }

    #[test]
    fn a_scale_goes_smoothly_over_a_spike_and_another_time_has_its_own_at_once() {
        let spike = drawn(600, |frame| {
            let high = if (100..300).contains(&frame) {
                50.0
            } else {
                1.0
            };
            ((0.0, high), (i64::from(frame), LENGTH))
        });
        let step = |two: &[Scale]| (two[1].shown.1 - two[0].shown.1).abs();
        let most = spike.windows(2).map(step).fold(0.0, f64::max);
        assert!(most < 60.0 * 0.15, "a step of {most}");
        let end = *spike.last().unwrap();
        assert!((end.shown.1 - 1.0).abs() < 1e-3 && !end.moves());
        let other = Scale::next(Some(end), (3.0, 9.0), (7, 2 * LENGTH), 20.0);
        assert_eq!(other.shown, (3.0, 9.0), "another length from another start");
        let vast = Scale::next(Some(end), (f64::MIN, f64::MAX), (7, LENGTH), 20.0);
        assert_eq!(vast.shown, (f64::MIN, f64::MAX), "no scale without end");
    }
}
