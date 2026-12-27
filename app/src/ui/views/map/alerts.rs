//! # Map Alerts
//!
//! Where on its way a vehicle was when a channel of its went past its limits, or
//! had no samples: the stretches marked on its track, and the alert that is
//! under the pointer.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/map/alerts.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`paint`] | fn | marks alerts on a trail, as stretches or as dots |
//! | [`under`] | fn | the alert that is marked near a point |
//!
//! ## Design
//!
//! A stretch that would be too short to be seen is a dot. What waits lies over
//! what was seen, and an alarm over a warning, as on the plots. Alerts of one
//! kind that overlap are one stretch, and dots that lie on one another are one
//! dot, so what is drawn is bounded by what can be told apart. While a vehicle
//! sends no place, its track goes straight on to the next one, or ends: that
//! part of it is marked.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Trail::part`], [`Trail::at`]; [`alert_marks`]; [`Alert`] |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::trail::Trail;
use crate::state::alerts::Alert;
use crate::theme::Palette;
use crate::ui::views::plot::alert_marks::{self, Mark};
use eframe::egui;

/// How wide a marked stretch is, points.
const WIDE: f32 = 4.0;
/// How far what is around a mark reaches out of it, points.
const AROUND: f32 = 1.5;
/// The radius of a dot, points.
const DOT: f32 = 4.0;
/// A stretch shorter than this on the screen is a dot, points.
const SHORT: f32 = 2.0 * DOT;
/// Dots of one kind nearer than this are one, points.
const SAME: f32 = 2.0;

/// The marks of alerts: how each is shown, and from when until when in the
/// source's own time, nanoseconds. Those of a kind that overlap are one.
fn stretches(alerts: &[Alert<'_>]) -> Vec<(Mark, i64, i64)> {
    let mut parts: Vec<(Mark, i64, i64)> = alerts
        .iter()
        .flat_map(alert_marks::parts)
        .map(|(mark, from, until)| (mark, from.as_nanos(), until.as_nanos()))
        .collect();
    parts.sort_unstable();
    parts.dedup_by(|next, last| {
        let one = next.0 == last.0 && next.1 <= last.2;
        if one {
            last.2 = last.2.max(next.2);
        }
        one
    });
    parts
}

/// Returns how long the line through `points` is.
fn length(points: &[egui::Pos2]) -> f32 {
    points.windows(2).map(|two| two[0].distance(two[1])).sum()
}

/// Marks `alerts` on `trail`, the track of the vehicle they are of, with
/// `around` between a mark and the ground.
pub(super) fn paint(
    painter: &egui::Painter,
    trail: &Trail,
    alerts: &[Alert<'_>],
    palette: &Palette,
    around: egui::Color32,
) {
    let mut last: Option<(Mark, egui::Pos2)> = None;
    for (mark, from, until) in stretches(alerts) {
        let color = mark.color(palette);
        for points in trail.part(from, until) {
            if length(&points) >= SHORT {
                let under = egui::Stroke::new(WIDE + 2.0 * AROUND, around);
                painter.add(egui::Shape::line(points.clone(), under));
                painter.add(egui::Shape::line(points, egui::Stroke::new(WIDE, color)));
                continue;
            }
            let Some(point) = points.first().copied() else {
                continue;
            };
            let same = |(kind, at): (Mark, egui::Pos2)| kind == mark && at.distance(point) < SAME;
            if !last.is_some_and(same) {
                painter.circle_filled(point, DOT + AROUND, around);
                painter.circle_filled(point, DOT, color);
                last = Some((mark, point));
            }
        }
    }
}

/// Returns the alert of `alerts` whose mark on `trail` is within `reach` of
/// `point`, where `time` is the moment of the trail that is nearest to it: the
/// one that lies on top, of several the nearest.
pub(super) fn under<'a>(
    trail: &Trail,
    alerts: &[Alert<'a>],
    (point, time): (egui::Pos2, i64),
    reach: f32,
) -> Option<Alert<'a>> {
    let near = alerts.iter().filter_map(|alert| {
        let nearest = time.clamp(alert.from().as_nanos(), alert.until().as_nanos());
        let far = trail.at(nearest)?.distance(point);
        (far <= reach).then_some((alert, far))
    });
    let top = near.max_by(|(a, far_a), (b, far_b)| {
        let kinds = Mark::of(a).cmp(&Mark::of(b));
        kinds.then(far_b.total_cmp(far_a))
    });
    top.map(|(alert, _)| *alert)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::alerts::Cause;
    use octant_origin::watch::Excursion;
    use octant_origin::{ChannelId, LimitLevel, Timestamp};

    /// An alert from the second `from` until `until`, at its worst from
    /// `reached` on.
    fn alert(
        channel: &ChannelId,
        [from, reached, until]: [i64; 3],
        level: LimitLevel,
        acknowledged: bool,
    ) -> Alert<'_> {
        let at = |second: i64| Timestamp::from_nanos(second * 1_000_000_000);
        let excursion = Excursion {
            from: at(from),
            until: at(until),
            level,
            reached: at(reached),
            worst: 1.0,
            worst_at: at(reached),
            over: true,
        };
        Alert {
            cause: Cause::Limits(channel, excursion),
            acknowledged,
        }
    }

    #[test]
    fn alerts_of_a_kind_that_overlap_are_one_stretch_and_alarms_lie_on_top() {
        let id = ChannelId::parse("a/b").unwrap();
        let (warning, alarm) = (LimitLevel::Warning, LimitLevel::Alarm);
        let alerts = [
            alert(&id, [40, 50, 60], alarm, false),
            alert(&id, [0, 0, 10], warning, false),
            alert(&id, [5, 5, 20], warning, false),
            alert(&id, [6, 6, 8], warning, true),
        ];
        let seconds: Vec<_> = stretches(&alerts)
            .into_iter()
            .map(|(_, from, until)| (from / 1_000_000_000, until / 1_000_000_000))
            .collect();
        // The one that was seen, the two that are one, then the warning that
        // became an alarm, in its two parts.
        assert_eq!(seconds, [(6, 8), (0, 20), (40, 50), (50, 60)]);
        assert!(stretches(&[]).is_empty());
    }

    #[test]
    fn the_alert_under_the_pointer_is_the_one_on_top() {
        let id = ChannelId::parse("a/b").unwrap();
        let (warning, alarm) = (LimitLevel::Warning, LimitLevel::Alarm);
        let alerts = [
            alert(&id, [10, 10, 30], warning, false),
            alert(&id, [20, 20, 20], alarm, false),
            alert(&id, [60, 60, 60], alarm, true),
        ];
        // One second is one point across.
        let trail = Trail::straight(100);
        let at = |x: f32| {
            #[allow(clippy::cast_possible_truncation, reason = "a few seconds")]
            let time = (x * 1e9) as i64;
            under(&trail, &alerts, (egui::pos2(x, 0.0), time), 6.0)
        };
        assert_eq!(at(20.0), Some(alerts[1]), "over the warning");
        assert_eq!(at(25.0), Some(alerts[1]), "still within reach");
        assert_eq!(at(28.0), Some(alerts[0]));
        assert_eq!(at(63.0), Some(alerts[2]));
        assert_eq!(at(45.0), None);
        // After the last place that is known, it is still there.
        let later = [alert(&id, [120, 120, 180], warning, false)];
        let last = (egui::pos2(98.0, 0.0), 98_000_000_000);
        assert_eq!(under(&trail, &later, last, 6.0), Some(later[0]));
        let marked: Vec<_> = trail.part(120_000_000_000, 180_000_000_000).collect();
        assert_eq!(marked, [[egui::pos2(100.0, 0.0); 2]]);
    }
}
