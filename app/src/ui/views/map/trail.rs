//! # Map Trail
//!
//! A track on the screen: its lines in sight, the part that was bright and the
//! part to come dim, and the moment that is nearest to the pointer.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/map/trail.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Trail::of`] | fn | the lines of a track in a frame |
//! | [`Trail::paint`] | fn | paints them, split at a moment |
//! | [`Trail::nearest`] | fn | the moment nearest to a point, and how far that is |
//! | [`Trail::part`], [`Trail::at`] | fn | the lines between two times, and where a time is |
//! | [`Ink`] | struct | the color of a track and what is around it |
//!
//! ## Design
//!
//! Lines are asked of the track no more than [`EXACT`] of a point off, which
//! is less than can be seen. A track that goes around the Earth is there once
//! for each time it is in sight.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Track`], [`Fix`], [`Seen`]; [`Frame`]; `egui` (painting) |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::frame::Frame;
use crate::ui::views::track::{Exact, Fix, Seen, Track};
use eframe::egui;

/// How far off a line may be, points of the interface.
const EXACT: f64 = 0.35;
/// How wide a track is, points.
const WIDE: f32 = 2.0;
/// How wide what is around it is, points.
const AROUND: f32 = 4.5;
/// How strong the part to come is.
const TO_COME: f32 = 0.35;

/// The color of a track and what is around it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ink {
    /// The track's.
    pub(crate) color: egui::Color32,
    /// Around it, so that it stands out from the ground and from others.
    pub(crate) around: egui::Color32,
}

/// The lines of a track in sight, each point with its place and time.
#[derive(Default)]
pub(crate) struct Trail {
    /// The lines.
    lines: Vec<Vec<(egui::Pos2, Fix)>>,
    /// The time of the last place of the track, in sight or not.
    end: i64,
}

impl Trail {
    /// Returns the lines of `track` in `frame`, from the time `since` on, and to
    /// the place `until` when it is still flown.
    pub(crate) fn of(track: &Track, frame: &Frame, (since, until): (i64, Option<Fix>)) -> Self {
        let Some(bounds) = track.bounds() else {
            return Self::default();
        };
        let lines = frame.turns(&bounds).flat_map(|turn| {
            let seen = Seen {
                bounds: frame.bounds().moved(-turn),
                exact: Exact::Even(EXACT / frame.up.max(frame.across)),
                since,
                until,
            };
            let put = move |fix: Fix| (frame.point_of(fix.latitude, fix.longitude + turn), fix);
            let lines = track.lines(&seen).into_iter();
            lines.map(move |line| line.into_iter().map(put).collect())
        });
        Self {
            lines: lines.collect(),
            end: until
                .or(track.newest().copied())
                .map_or(i64::MAX, |last| last.time),
        }
    }

    /// Paints the lines: up to the time `now` in full, the rest dim. Without a
    /// `now` all is painted in full.
    pub(crate) fn paint(&self, painter: &egui::Painter, now: Option<i64>, ink: Ink) {
        let line = |points: Vec<egui::Pos2>, wide: f32, color: egui::Color32| {
            if points.len() > 1 {
                painter.add(egui::Shape::line(points, egui::Stroke::new(wide, color)));
            }
        };
        let parts: Vec<[Vec<egui::Pos2>; 2]> =
            self.lines.iter().map(|points| split(points, now)).collect();
        // Those to come first: what was goes over them where they cross.
        for [_, after] in &parts {
            line(after.clone(), AROUND, ink.around.gamma_multiply(TO_COME));
        }
        for [_, after] in &parts {
            line(after.clone(), WIDE, ink.color.gamma_multiply(TO_COME));
        }
        for [before, _] in &parts {
            line(before.clone(), AROUND, ink.around);
        }
        for [before, _] in parts {
            line(before, WIDE, ink.color);
        }
    }

    /// Returns the lines from the time `from` until `until`, each in its place
    /// on the screen: one point where both are the same. After the last place of
    /// the track that is still where it is, as far as is known.
    pub(crate) fn part(&self, from: i64, until: i64) -> impl Iterator<Item = Vec<egui::Pos2>> + '_ {
        let from = from.min(self.end);
        self.lines.iter().filter_map(move |line| {
            let (first, last) = (line.first()?.1.time, line.last()?.1.time);
            if until < first || from > last {
                return None;
            }
            let start = line.partition_point(|(_, fix)| fix.time <= from);
            let end = line.partition_point(|(_, fix)| fix.time < until);
            let mut points: Vec<egui::Pos2> = point_at(line, from.max(first)).into_iter().collect();
            points.extend(
                line.get(start..end)
                    .into_iter()
                    .flatten()
                    .map(|(at, _)| *at),
            );
            if until > from {
                points.extend(point_at(line, until.min(last)));
            }
            Some(points)
        })
    }

    /// Returns where the time `time` is on the lines: one after the last place of
    /// the track is there.
    pub(crate) fn at(&self, time: i64) -> Option<egui::Pos2> {
        let time = time.min(self.end);
        self.lines.iter().find_map(|line| point_at(line, time))
    }

    /// A line along the top edge, one point across for each of `seconds`.
    #[cfg(test)]
    pub(super) fn straight(seconds: u16) -> Self {
        let point = |second: u16| {
            let fix = Fix {
                time: i64::from(second) * 1_000_000_000,
                latitude: 0.0,
                longitude: 0.0,
                altitude: 0.0,
            };
            (egui::pos2(f32::from(second), 0.0), fix)
        };
        // Few points, as a track has where it goes straight on.
        Self {
            lines: vec![(0..=seconds).step_by(10).map(point).collect()],
            end: i64::from(seconds) * 1_000_000_000,
        }
    }

    /// Returns the time on the lines that is nearest to the point `to`, and how
    /// far it is from there.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a share of a stretch of time"
    )]
    pub(crate) fn nearest(&self, to: egui::Pos2) -> Option<(f32, i64)> {
        let mut best: Option<(f32, i64)> = None;
        for two in self.lines.iter().flat_map(|line| line.windows(2)) {
            let [(a, from), (b, until)] = two else {
                continue;
            };
            let way = *b - *a;
            let long = way.length_sq();
            let part = if long > 0.0 {
                ((to - *a).dot(way) / long).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let far = (*a + way * part).distance(to);
            if best.is_none_or(|(least, _)| far < least) {
                let whole = until.time.saturating_sub(from.time) as f64;
                let time = from.time + (whole * f64::from(part)) as i64;
                best = Some((far, time));
            }
        }
        best
    }
}

/// Takes a line apart at the time `now`: what was, and what is to come. Both
/// have the point between.
fn split(line: &[(egui::Pos2, Fix)], now: Option<i64>) -> [Vec<egui::Pos2>; 2] {
    let points = |part: &[(egui::Pos2, Fix)]| part.iter().map(|(at, _)| *at).collect();
    let Some(now) = now else {
        return [points(line), Vec::new()];
    };
    let next = line.partition_point(|(_, fix)| fix.time <= now);
    let (before, after) = line.split_at(next);
    let [mut was, mut comes]: [Vec<egui::Pos2>; 2] = [points(before), points(after)];
    if let (Some((a, from)), Some((b, until))) = (before.last(), after.first()) {
        let between = *a + (*b - *a) * share(from.time, until.time, now);
        was.push(between);
        comes.insert(0, between);
    }
    [was, comes]
}

/// Returns where `line` is at the time `time`, if it is there then.
fn point_at(line: &[(egui::Pos2, Fix)], time: i64) -> Option<egui::Pos2> {
    let next = line.partition_point(|(_, fix)| fix.time <= time);
    let (a, from) = line.get(next.checked_sub(1)?)?;
    let Some((b, until)) = line.get(next) else {
        return (from.time == time).then_some(*a);
    };
    Some(*a + (*b - *a) * share(from.time, until.time, time))
}

/// How much of the time from `from` to `until` is over at `now`.
#[allow(
    clippy::cast_possible_truncation,
    reason = "a share of a stretch of time"
)]
fn share(from: i64, until: i64, now: i64) -> f32 {
    let whole = until.saturating_sub(from).max(1) as f64;
    (now.saturating_sub(from) as f64 / whole) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::views::MapPlace;

    /// A second in nanoseconds.
    const SECOND: i64 = 1_000_000_000;

    /// 10 degrees in sight around where the equator meets `longitude`.
    fn frame(longitude: f64) -> Frame {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 400.0));
        let place = MapPlace {
            latitude: 0.0,
            longitude,
            height: 10.0,
        };
        Frame::new(rect, place)
    }

    /// Two degrees east along the equator from 179 on, one in 100 seconds.
    fn eastward() -> Track {
        let mut track = Track::default();
        for step in 0..=200_i32 {
            let east = 179.0 + f64::from(step) / 100.0;
            track.push(Fix {
                time: i64::from(step) * SECOND,
                latitude: 0.0,
                longitude: east,
                altitude: 0.0,
            });
        }
        track
    }

    #[test]
    fn a_trail_is_split_where_the_vehicle_is() {
        let trail = Trail::of(&eastward(), &frame(180.0), (0, None));
        assert_eq!(trail.lines.len(), 1);
        let [was, comes] = split(&trail.lines[0], Some(50 * SECOND));
        let there = frame(180.0).point_of(0.0, 179.5);
        assert!(was[was.len() - 1].distance(there) < 0.5);
        assert_eq!(was.last(), comes.first());
        let [was, comes] = split(&trail.lines[0], Some(-1));
        assert!(was.is_empty() && comes.len() > 1);
        let [was, comes] = split(&trail.lines[0], None);
        assert!(was.len() > 1 && comes.is_empty());
    }

    #[test]
    fn the_moment_nearest_to_the_pointer_is_found_on_every_time_around() {
        for middle in [180.0, -180.0, 540.0] {
            let frame = frame(middle);
            let trail = Trail::of(&eastward(), &frame, (0, None));
            let at = frame.point_of(0.0, middle + 0.25) + egui::vec2(0.0, 7.0);
            let (far, time) = trail.nearest(at).unwrap();
            assert!((far - 7.0).abs() < 0.01, "{far}");
            assert!((time - 125 * SECOND).abs() < SECOND, "{time}");
        }
        assert!(Trail::of(&eastward(), &frame(0.0), (0, None))
            .nearest(egui::Pos2::ZERO)
            .is_none());
    }
}
