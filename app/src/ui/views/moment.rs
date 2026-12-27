//! # Moment Shown
//!
//! Which moment a view that shows one moment is at, and the values then: the
//! 3D view and the map.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/moment.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Moment`] | struct | the moment shown, and up to when live data is |
//! | [`moment`] | fn | the moment a view shows |
//! | [`sample`] | fn | a channel's value at a moment |
//! | [`between`] | fn | the seconds from one time to another |
//! | [`connected`] | fn | whether a source is connected |
//! | [`number`] | fn | a value as a number |
//!
//! ## Design
//!
//! **The moment shown** is the time under a plot's pointer, else the playhead
//! of a replay, else the newest data. The newest data is shown a little late
//! ([`BEHIND`]) and at an even pace, so that there is nearly always a sample on
//! both sides of the moment and movement is smooth although samples come in
//! bursts. With no live source, it is the time cursor A marks, else the end.
//!
//! **Up to when live data is shown** is that late moment too, also while the
//! pointer is somewhere else. A line drawn on to the newest data would run
//! ahead of the vehicle, by more after each burst and by less until the next.
//!
//! **A number** is taken between its two samples when they are less than
//! [`APART`] apart; an on/off value or a state holds until the next.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`]; [`super::plot::panel`] (the time under the pointer); `octant_scene` (a value and the next one) |
//! | Used by | [`super::scene`], [`super::map`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::plot;
use crate::state::{AppState, Source, ViewId};
use eframe::egui;
use octant_origin::{Channel, Timestamp, Value};
use octant_scene::Sample;

/// How far behind the newest data the view runs, in seconds: a little more
/// than the slowest message takes to come round again.
const BEHIND: f64 = 0.15;
/// How far off its place the pace may be before it jumps there, in seconds.
const JUMP: f64 = 0.6;
/// Farthest apart two samples may be for a value between them, in seconds.
const APART: f64 = 1.0;
/// How many samples back a finite value is looked for: enough for a sensor that
/// says nothing for a while, and little work for a frame.
const HELD: usize = 10_000;
/// Nanoseconds in a second.
const SECOND: f64 = 1e9;

/// `time` and `seconds` more.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn later(time: Timestamp, seconds: f64) -> Timestamp {
    Timestamp::from_nanos(time.as_nanos().saturating_add((seconds * SECOND) as i64))
}
/// The seconds from `from` to `to`; below 0 when `to` is earlier.
pub(crate) fn between(from: Timestamp, to: Timestamp) -> f64 {
    to.as_nanos().saturating_sub(from.as_nanos()) as f64 / SECOND
}

/// The even pace a view of live data runs at.
#[derive(Clone, Copy, Debug)]
struct Pace {
    /// The moment shown.
    shown: Timestamp,
    /// When that was, in the interface's seconds.
    at: f64,
}

impl Pace {
    /// Moves on to the interface's time `now`, with the newest data at
    /// `newest`: at the clock's pace, pulled gently to [`BEHIND`].
    fn next(last: Option<Self>, newest: Timestamp, now: f64) -> Self {
        let goal = later(newest, -BEHIND);
        let shown = last.map_or(goal, |last| {
            let went = (now - last.at).clamp(0.0, 0.25);
            let moved = later(last.shown, went);
            let off = between(moved, goal);
            if off.abs() > JUMP {
                goal
            } else {
                later(moved, off * (went * 2.0).min(1.0))
            }
        });
        Self {
            shown: shown.min(newest),
            at: now,
        }
    }
}

/// Whether `source` is connected.
pub(crate) fn connected(source: &Source) -> bool {
    source.live_info().is_some_and(|info| info.connected)
}

/// A value as a number: an on/off value is 0 or 1, a state its code.
pub(crate) fn number(value: Value<'_>) -> Option<(f64, bool)> {
    match value {
        Value::Float(number) => Some((number, true)),
        Value::Integer(number) => Some((number as f64, true)),
        Value::Boolean(on) => Some((f64::from(u8::from(on)), false)),
        Value::State { code, .. } => Some((f64::from(code), false)),
        Value::Text(_) => None,
    }
}

/// The last finite value of `channel` among the [`HELD`] samples before the index
/// `next`.
pub(crate) fn held(channel: &Channel, next: usize) -> Option<f64> {
    let before = (next.saturating_sub(HELD)..next).rev();
    let mut numbers = before.filter_map(|index| number(channel.value(index)?));
    numbers.find_map(|(value, _)| value.is_finite().then_some(value))
}

/// The value of `channel` at its own time `at`: held after its last sample,
/// `None` before its first. It is held too before and after a sample that says
/// nothing (a NaN), which has nothing between it and the last.
pub(crate) fn sample(channel: &Channel, at: Timestamp) -> Option<Sample> {
    let times = channel.times();
    let next = times.partition_point(|time| *time <= at);
    let last = next.checked_sub(1)?;
    let (now, smooth) = number(channel.value(last)?)?;
    if !now.is_finite() {
        return Some(Sample::steady(held(channel, last).unwrap_or(now)));
    }
    let inside = || {
        let (from, to) = (*times.get(last)?, *times.get(next)?);
        let apart = between(from, to);
        if !smooth || apart <= 0.0 || apart > APART {
            return None;
        }
        let (next, _) = number(channel.value(next)?)?;
        next.is_finite().then(|| Sample {
            now,
            next,
            part: between(from, at) / apart,
        })
    };
    Some(inside().unwrap_or_else(|| Sample::steady(now)))
}

/// What a view shows of the time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Moment {
    /// The moment shown.
    pub(crate) at: Timestamp,
    /// Up to when live data is shown: what is newer waits its turn. `None` when
    /// the data is not live, and all of it is known.
    pub(crate) until: Option<Timestamp>,
}

/// The moment the view `view` shows, or `None` with nothing open: the one the
/// pointer is at in another view, else as [`running`] says. `own` is the one the
/// view shared itself: were it to take that, what it shows would move away under
/// the pointer.
pub(crate) fn moment<'a>(
    ui: &egui::Ui,
    view: ViewId,
    state: &AppState,
    sources: impl Iterator<Item = &'a Source>,
    own: Option<Timestamp>,
) -> Option<Moment> {
    let elsewhere = plot::panel::hover_now(ui.ctx()).filter(|time| Some(*time) != own);
    // Live data goes on while the pointer is somewhere else.
    let running = running(ui, view, state, sources);
    let until = running.and_then(|running| running.until);
    let elsewhere = elsewhere.map(|at| Moment { at, until });
    elsewhere.or(running)
}

/// The moment the view `view` shows wherever the pointer is. Live data is that
/// of the connected ones of `sources`.
fn running<'a>(
    ui: &egui::Ui,
    view: ViewId,
    state: &AppState,
    sources: impl Iterator<Item = &'a Source>,
) -> Option<Moment> {
    let known = |at: Timestamp| Moment { at, until: None };
    if state.replaying() {
        return state.playhead().map(|playhead| known(playhead.time));
    }
    let end = |source: &Source| source.aligned_span().map(|span| *span.end());
    let live = |source: &&Source| connected(source);
    let Some(newest) = sources.filter(live).filter_map(end).max() else {
        let marked = state.table_time();
        let marked = marked.or_else(|| state.time().map(|time| *time.extent().end()));
        return marked.map(known);
    };
    let key = ui.id().with(("pace", view));
    let now = ui.input(|input| input.time);
    let pace = Pace::next(ui.data(|data| data.get_temp(key)), newest, now);
    ui.data_mut(|data| data.insert_temp(key, pace));
    if pace.shown < newest {
        ui.ctx().request_repaint();
    }
    Some(Moment {
        at: pace.shown,
        until: Some(pace.shown),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use octant_origin::ChannelId;

    /// `ms` milliseconds after the epoch.
    fn at(ms: i64) -> Timestamp {
        Timestamp::from_nanos(ms * 1_000_000)
    }

    #[test]
    fn a_number_is_taken_between_its_samples_and_a_switch_is_held() {
        let id = |name: &str| ChannelId::parse(name).unwrap();
        let speed = Channel::float(
            id("a/v"),
            [(at(0), 10.0), (at(100), 20.0), (at(5_000), 0.0)],
        );
        let read = |ms| sample(&speed, at(ms));
        let half = Sample {
            now: 10.0,
            next: 20.0,
            part: 0.5,
        };
        assert_eq!(read(50), Some(half));
        assert_eq!(read(-1), None, "before the first");
        assert_eq!(read(3_000), Some(Sample::steady(20.0)), "in a gap");
        assert_eq!(read(9_000), Some(Sample::steady(0.0)), "after the last");
        let on = Channel::boolean(id("a/on"), [(at(0), false), (at(100), true)]);
        assert_eq!(sample(&on, at(99)), Some(Sample::steady(0.0)));
    }

    #[test]
    fn a_number_before_one_that_says_nothing_is_held() {
        let id = ChannelId::parse("a/v").unwrap();
        for nothing in [f64::NAN, f64::INFINITY] {
            let speed = Channel::float(id.clone(), [(at(0), 10.0), (at(100), nothing)]);
            assert_eq!(sample(&speed, at(50)), Some(Sample::steady(10.0)));
            assert_eq!(sample(&speed, at(100)), Some(Sample::steady(10.0)));
            assert_eq!(sample(&speed, at(9_000)), Some(Sample::steady(10.0)));
        }
    }

    #[test]
    fn live_data_is_shown_a_little_late_and_at_an_even_pace() {
        // Samples come in bursts, every 100 ms; frames every 10 ms.
        let mut pace = None;
        let mut steps = Vec::new();
        for frame in 0..400_i32 {
            let newest = at(i64::from(frame / 10 * 100));
            let next = Pace::next(pace, newest, f64::from(frame) * 0.01);
            if let (Some(last), true) = (pace, frame > 100) {
                let last: Pace = last;
                steps.push(next.shown.as_nanos() - last.shown.as_nanos());
            }
            assert!(next.shown <= newest);
            pace = Some(next);
        }
        let (least, most) = (steps.iter().min().unwrap(), steps.iter().max().unwrap());
        assert!(
            *least > 7_000_000 && *most < 13_000_000,
            "{least} to {most}"
        );
        // A jump of the data is followed at once.
        let far = Pace::next(pace, at(90_000), 4.0);
        assert_eq!(far.shown, at(89_850));
    }
}
