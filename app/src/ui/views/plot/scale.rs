//! # Plot Scales
//!
//! The plot's time mapping, as a small value type: [`TimeScale`] maps time to
//! screen x (and back) for the visible range, and says where the time ticks go.
//! Pure: no drawing, no state. (The value axis's ticks are in
//! [`crate::ui::widgets::axis`].)
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/scale.rs` | UI views | Arturo de los Rios | 2026-11-14 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`TimeScale`] | struct | the visible range over an x range: `visible`, `aligned` (the scale of a source's own times), `x_of`, `time_of`, `shift_for` (a drag as nanoseconds), `ticks` (from an origin) |
//!
//! Ticks land on steps of 1, 2 or 5 × 10ⁿ from the time origin the axis
//! labels count from, at least [`TICK_SPACING`] apart, so every label is a
//! round number.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`TimeRange`], [`Timestamp`] from `octant_origin`; `egui::Rangef` |
//! | Used by | [`super::panel`], [`super::overlay`], [`super::grouped`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use eframe::egui;
use octant_origin::{TimeRange, Timestamp};

/// Fewest points between two time ticks.
const TICK_SPACING: f32 = 90.0;
/// Most time ticks, whatever the range.
const MAX_TIME_TICKS: usize = 1_000;

/// The visible time range laid over a horizontal span of the screen.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TimeScale {
    /// The time shown.
    visible: TimeRange,
    /// The screen x it is shown over.
    x: egui::Rangef,
}

impl TimeScale {
    /// Lays `visible` over `x`.
    pub(crate) fn new(visible: TimeRange, x: egui::Rangef) -> Self {
        Self { visible, x }
    }

    /// Returns this scale for the own times of a source shown `offset_ns`
    /// nanoseconds from them: the same screen x for each time, read in the
    /// source's times.
    pub(crate) fn aligned(&self, offset_ns: i64) -> Self {
        Self {
            visible: crate::state::align::own_range(&self.visible, offset_ns),
            x: self.x,
        }
    }

    /// Returns the time range shown.
    pub(crate) fn visible(&self) -> &TimeRange {
        &self.visible
    }

    /// Returns the screen x of `time`. The offset from the visible start is
    /// taken in whole nanoseconds before it becomes a float, so wall-clock
    /// times (about 1.7e18 ns, past where `f64` is exact) lose nothing.
    pub(crate) fn x_of(&self, time: Timestamp) -> f32 {
        let offset = i128::from(time.as_nanos()) - i128::from(self.visible.start().as_nanos());
        let share = offset as f64 / span_nanos(&self.visible);
        // A share of the plot's width: screen precision is plenty.
        #[allow(clippy::cast_possible_truncation)]
        let share = share as f32;
        self.x.min + share * self.x.span()
    }

    /// Returns the time at screen `x`, to the nearest nanosecond.
    pub(crate) fn time_of(&self, x: f32) -> Timestamp {
        let share = f64::from((x - self.x.min) / self.x.span().max(1.0));
        // A float above `i128::MAX` saturates, and `timestamp` saturates again.
        #[allow(clippy::cast_possible_truncation)]
        let offset = (share * span_nanos(&self.visible)).round() as i128;
        Timestamp::saturating_from_nanos(i128::from(self.visible.start().as_nanos()) + offset)
    }

    /// Returns how far, in nanoseconds, dragging by `dx` points moves the
    /// visible range: content follows the pointer, so a drag to the left
    /// shows later times.
    pub(crate) fn shift_for(&self, dx: f32) -> f64 {
        -f64::from(dx) / f64::from(self.x.span()) * span_nanos(&self.visible)
    }

    /// Returns how many nanoseconds one point of the area spans, at least 1.
    pub(crate) fn nanos_per_point(&self) -> i64 {
        // A span of at most 2^64 nanoseconds over at least one point.
        #[allow(clippy::cast_possible_truncation)]
        let nanos = (span_nanos(&self.visible) / f64::from(self.x.span().max(1.0))) as i64;
        nanos.max(1)
    }

    /// Returns the time axis ticks: steps of 1, 2 or 5 × 10ⁿ seconds, at
    /// least [`TICK_SPACING`] apart on screen. Ticks lie a whole number of
    /// steps from `origin`, the time the axis labels count from, so each
    /// label is a round number; computed in integers.
    pub(crate) fn ticks(&self, origin: Timestamp) -> Vec<Timestamp> {
        let wanted = (f64::from(self.x.span()) / f64::from(TICK_SPACING)).max(1.0);
        // At least one nanosecond; a float above `i128::MAX` saturates.
        #[allow(clippy::cast_possible_truncation)]
        let step = (nice_step(span_nanos(&self.visible) / wanted) as i128).max(1);
        let origin = i128::from(origin.as_nanos());
        let start = i128::from(self.visible.start().as_nanos());
        let end = i128::from(self.visible.end().as_nanos());
        // The first whole step from `origin` at or after the start;
        // `div_euclid` rounds down for times before the origin too.
        let mut tick = origin + (start - origin).div_euclid(step) * step;
        if tick < start {
            tick += step;
        }
        let mut ticks = Vec::new();
        while tick <= end && ticks.len() < MAX_TIME_TICKS {
            ticks.push(Timestamp::saturating_from_nanos(tick));
            tick += step;
        }
        ticks
    }
}

/// Returns the smallest 1, 2 or 5 × 10ⁿ at least `raw`.
fn nice_step(raw: f64) -> f64 {
    if raw.is_nan() || raw <= 0.0 {
        return 1.0;
    }
    let magnitude = 10_f64.powf(raw.log10().floor());
    for multiple in [1.0, 2.0, 5.0, 10.0] {
        if multiple * magnitude >= raw {
            return multiple * magnitude;
        }
    }
    10.0 * magnitude
}

/// Returns the length of `range` in nanoseconds, at least one. Taken in
/// `i128` first: a range over the whole `i64` span does not fit in an `i64`.
fn span_nanos(range: &TimeRange) -> f64 {
    let span = i128::from(range.end().as_nanos()) - i128::from(range.start().as_nanos());
    let span = span as f64;
    span.max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(millis: u64) -> Timestamp {
        Timestamp::UNIX_EPOCH + Duration::from_millis(millis)
    }

    fn time_scale(visible: TimeRange, width: f32) -> TimeScale {
        TimeScale::new(visible, egui::Rangef::new(100.0, 100.0 + width))
    }

    #[test]
    fn a_source_shown_250_ms_later_has_its_first_sample_250_ms_to_the_right() {
        let scale = time_scale(at(0)..=at(1_000), 1_000.0);
        let first = at(100);
        let moved = scale.aligned(250_000_000);
        // The same own time is drawn 250 ms (250 points) further right.
        assert!((moved.x_of(first) - scale.x_of(first) - 250.0).abs() < 1e-3);
        // And a position of the screen reads as 250 ms earlier of its own.
        assert_eq!(
            moved.visible().start().as_nanos(),
            at(0).as_nanos() - 250_000_000
        );
    }

    #[test]
    fn time_ticks_land_on_round_seconds_and_keep_their_spacing() {
        let ticks = time_scale(at(0)..=at(60_000), 900.0).ticks(at(0));
        assert!(ticks.len() <= 10 && ticks.len() >= 5, "{}", ticks.len());
        assert!(ticks
            .iter()
            .all(|tick| tick.as_nanos() % 1_000_000_000 == 0));
        let fine = time_scale(at(1_000)..=at(1_050), 900.0).ticks(at(0));
        assert!(fine
            .windows(2)
            .all(|pair| pair[1].duration_since(pair[0]) == Duration::from_millis(5)));
    }

    #[test]
    fn screen_and_time_map_back_and_forth() {
        let scale = time_scale(at(0)..=at(10_000), 1000.0);
        assert!((scale.x_of(at(5_000)) - 600.0).abs() < 1e-3);
        assert_eq!(scale.time_of(600.0), at(5_000));
    }

    /// 2026-01-01T00:00:00Z in epoch nanoseconds, far past where `f64` is
    /// exact.
    const TODAY: i64 = 1_767_225_600 * 1_000_000_000;

    fn nanos_at(offset: i64) -> Timestamp {
        Timestamp::from_nanos(TODAY + offset)
    }

    #[test]
    fn a_microsecond_view_of_wall_clock_time_maps_exactly() {
        let scale = time_scale(nanos_at(0)..=nanos_at(1_000), 1000.0);
        let middle = scale.x_of(nanos_at(500));
        assert!((middle - 600.0).abs() < 0.01, "x of the middle: {middle}");
        assert_eq!(scale.time_of(600.0), nanos_at(500));
        assert_eq!(scale.time_of(100.0), nanos_at(0));
        assert_eq!(scale.time_of(1100.0), nanos_at(1_000));
        // Neighbouring nanoseconds sit a thousandth of a point apart.
        let step = scale.x_of(nanos_at(501)) - scale.x_of(nanos_at(500));
        assert!((step - 1.0).abs() < 0.01, "one nanosecond: {step}");

        let ticks = scale.ticks(Timestamp::UNIX_EPOCH);
        assert!(ticks.len() >= 5, "{ticks:?}");
        let step = ticks[1].as_nanos() - ticks[0].as_nanos();
        assert!(ticks.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(
            ticks.iter().all(|tick| tick.as_nanos() % step == 0),
            "every tick is a whole multiple of {step}: {ticks:?}"
        );
    }

    #[test]
    fn ticks_are_round_steps_from_an_origin_that_is_not_round() {
        // A live source's origin: a wall-clock time 0.863241 s past a second.
        let origin = nanos_at(863_241_000);
        let visible = nanos_at(863_241_000 + 500_000_000)..=nanos_at(863_241_000 + 10_000_000_000);
        let ticks = time_scale(visible, 900.0).ticks(origin);
        assert!(ticks.len() >= 5, "{ticks:?}");
        let labels: Vec<String> = ticks
            .iter()
            .map(|tick| super::super::text::axis_seconds(tick.duration_since(origin)))
            .collect();
        assert!(
            ticks
                .iter()
                .all(|tick| tick.duration_since(origin).subsec_nanos() == 0),
            "every tick is a whole second from the origin: {labels:?}"
        );
        assert_eq!(
            labels.first().map(String::as_str),
            Some("1 s"),
            "{labels:?}"
        );
    }

    #[test]
    fn ticks_before_the_epoch_are_round_too() {
        let scale = time_scale(
            Timestamp::from_nanos(-1_003)..=Timestamp::from_nanos(-3),
            1000.0,
        );
        let ticks = scale.ticks(Timestamp::UNIX_EPOCH);
        assert!(!ticks.is_empty());
        assert!(ticks.iter().all(|tick| tick.as_nanos() % 100 == 0));
        assert!(ticks
            .iter()
            .all(|tick| (-1_003..=-3).contains(&tick.as_nanos())));
    }

    /// A small deterministic generator (xorshift64), so the property test
    /// below needs no dependency and fails reproducibly.
    struct Random(u64);

    impl Random {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn any_i64(&mut self) -> i64 {
            i64::from_ne_bytes(self.next().to_ne_bytes())
        }
    }

    /// Any visible range and width: the mapping round-trips to within a
    /// pixel and ticks stay inside the range, in order and few.
    #[test]
    fn mapping_and_ticks_hold_over_the_full_range() {
        let mut random = Random(0x9E37_79B9_7F4A_7C15);
        for case in 0..5_000 {
            let (a, b) = (random.any_i64(), random.any_i64());
            // A third of the cases are narrow ranges, where precision matters.
            let (a, b) = if case % 3 == 0 {
                (
                    a,
                    a.saturating_add(i64::try_from(random.next() % 100_000).unwrap_or(0)),
                )
            } else {
                (a, b)
            };
            let (start, end) = (a.min(b), a.max(b));
            let width = 1.0 + (random.next() % 3_999) as f32;
            let scale = time_scale(
                Timestamp::from_nanos(start)..=Timestamp::from_nanos(end),
                width,
            );
            let span = i128::from(end) - i128::from(start);
            let offset = span * i128::from(random.next() % 1_001) / 1_000;
            let time = Timestamp::from_nanos(i64::try_from(i128::from(start) + offset).unwrap());

            let back = scale.time_of(scale.x_of(time));
            let pixel = (span as f64 / f64::from(width)).max(1.0);
            let error = (i128::from(back.as_nanos()) - i128::from(time.as_nanos())).abs() as f64;
            // One pixel of time, plus what the `f32` screen position loses.
            assert!(
                error <= pixel * 2.0 + span as f64 * 1e-6,
                "case {case}: {start}..={end} over {width} px: error {error}, pixel {pixel}"
            );

            // Any origin: the plot's own, or one far from the range.
            let origin = Timestamp::from_nanos(random.any_i64());
            let ticks = scale.ticks(origin);
            assert!(ticks.len() <= MAX_TIME_TICKS, "case {case}");
            assert!(
                ticks.windows(2).all(|pair| pair[0] < pair[1]),
                "case {case}"
            );
            assert!(
                ticks
                    .iter()
                    .all(|tick| (start..=end).contains(&tick.as_nanos())),
                "case {case}: {start}..={end}"
            );
        }
    }

    #[test]
    fn dragging_left_shows_later_times() {
        let scale = time_scale(at(0)..=at(10_000), 1000.0);
        assert!((scale.shift_for(-100.0) - 1e9).abs() < 1.0);
    }

    #[test]
    fn nice_steps_are_one_two_or_five() {
        assert!((nice_step(0.7) - 1.0).abs() < 1e-9);
        assert!((nice_step(1.3) - 2.0).abs() < 1e-9);
        assert!((nice_step(3.0) - 5.0).abs() < 1e-9);
        assert!((nice_step(7.0) - 10.0).abs() < 1e-9);
        assert!((nice_step(0.0) - 1.0).abs() < 1e-9);
    }
}
