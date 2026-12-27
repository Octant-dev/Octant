//! # Alert Marks
//!
//! Marks on a plot, and on a lane of the timeline, when its channels were
//! outside their limits or had no samples: a line along the lower edge in the
//! color of the level.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/alert_marks.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`marks`] | fn | the stretches to mark and how, a rectangle each |
//! | [`draw_for`] | fn | marks the area of a plot, unless its Limit lines setting is off |
//! | [`Mark`] | struct | how a stretch is marked |
//!
//! ## Design
//!
//! Alerts are gathered by columns of pixels first, so a thousand short ones cost
//! a few rectangles, and one that is too short to be seen is still marked. Where several share a column, one that waits is shown before
//! one that was seen, and an alarm before a warning. An alert that became an
//! alarm is marked as a warning until then. A source that stopped has its last
//! sample at the right edge of what is shown: its mark lies before the edge.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Alert`]; [`TimeScale`]; [`to_view`]; [`Palette::at_level`](crate::theme::Palette::at_level); [`Prepared`], [`Frame`] |
//! | Used by | [`super::overlay`], [`super::grouped`]; [`crate::ui::regions::overview`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::frame::Frame;
use super::prepared::Prepared;
use super::scale::TimeScale;
use crate::state::alerts::Alert;
use crate::state::align::to_view;
use crate::state::views::PlotView;
use crate::theme::Palette;
use eframe::egui;
use octant_origin::{LimitLevel, Timestamp};

/// How high the line is, points.
const HEIGHT: f32 = 3.0;
/// The least width of an alert, points: one of a single sample is seen too.
const LEAST: f32 = 3.0;
/// The strength of an alert that was seen.
const SEEN: f32 = 0.45;

// How many marks the plots of the last frames drew, for a test to see.
#[cfg(test)]
thread_local! {
    pub(crate) static DRAWN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How a stretch is marked. The greater one is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Mark {
    /// Whether an alert there waits.
    waits: bool,
    /// The most severe level.
    level: LimitLevel,
}

/// Returns how each part of `alert` is marked, and from when until when: a
/// warning until it became an alarm, if it did, then its level.
pub(crate) fn parts(
    alert: &Alert<'_>,
) -> impl Iterator<Item = (Mark, Timestamp, Timestamp)> + use<> {
    let (from, reached, until) = (alert.from(), alert.reached(), alert.until());
    let whole = Mark::of(alert);
    let first = Mark {
        level: LimitLevel::Warning,
        ..whole
    };
    let before = (reached > from).then_some((first, from, reached));
    before.into_iter().chain([(whole, reached, until)])
}

impl Mark {
    /// Returns how `alert` is marked where it is worst.
    pub(crate) fn of(alert: &Alert<'_>) -> Self {
        Self {
            waits: !alert.acknowledged,
            level: alert.level(),
        }
    }

    /// Returns the most severe level there.
    pub(crate) fn level(self) -> LimitLevel {
        self.level
    }

    /// Returns its color.
    pub(crate) fn color(self, palette: &Palette) -> egui::Color32 {
        let color = palette.at_level(self.level, palette.text_primary);
        color.gamma_multiply(if self.waits { 1.0 } else { SEEN })
    }
}

/// Returns a rectangle along the lower edge of `band` for each stretch that
/// `alerts` mark, each alert with how far its source is moved.
pub(crate) fn marks<'a>(
    alerts: impl Iterator<Item = (Alert<'a>, i64)>,
    scale: &TimeScale,
    band: egui::Rect,
) -> Vec<(egui::Rect, Mark)> {
    // The width of a plot in columns: a few thousand at most.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let columns = band.width().ceil().max(0.0) as usize;
    let mut cells: Vec<Option<Mark>> = Vec::new();
    for (alert, offset_ns) in alerts {
        let x = |time| scale.x_of(to_view(time, offset_ns)) - band.left();
        for (mark, from, until) in parts(&alert) {
            let from = x(from);
            // Half a column, so that rounding does not leave out the edge.
            if from > band.width() + 0.5 {
                continue;
            }
            let from = from.min(band.width() - LEAST);
            let until = x(until).max(from + LEAST - 1.0);
            if until < 0.0 {
                continue;
            }
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let [from, until] = [from, until].map(|x| (x.max(0.0) as usize).min(columns - 1));
            cells.resize(columns, None);
            for cell in &mut cells[from..=until] {
                *cell = (*cell).max(Some(mark));
            }
        }
    }
    let lower = egui::Rangef::new(band.bottom() - HEIGHT, band.bottom());
    let edge = |column: usize| (band.left() + column as f32).min(band.right());
    let mut start = 0;
    let runs = cells.chunk_by(|a, b| a == b).map(|run| {
        let from = edge(start);
        start += run.len();
        let part = egui::Rangef::new(from, edge(start));
        Some((egui::Rect::from_x_y_ranges(part, lower), run[0]?))
    });
    runs.flatten().collect()
}

/// Marks in `frame`, an area of `plot`, when the channels `items` that are not
/// hidden were outside their limits. The plot's Limit lines setting turns it
/// off with the lines.
pub(super) fn draw_for<'a, 'b: 'a>(
    painter: &egui::Painter,
    frame: &Frame<'_>,
    plot: &PlotView,
    items: impl IntoIterator<Item = &'a Prepared<'b>>,
    palette: &Palette,
) {
    if plot.hide_limit_lines {
        return;
    }
    let shown = items.into_iter().filter(|item| !item.hidden);
    let alerts = shown.flat_map(|item| item.alerts.iter().map(|alert| (*alert, item.offset)));
    for (line, mark) in marks(alerts, frame.time, frame.rect) {
        #[cfg(test)]
        DRAWN.with(|drawn| drawn.set(drawn.get() + 1));
        painter.rect_filled(line, 0.0, mark.color(palette));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::alerts::Cause;
    use octant_origin::watch::Excursion;
    use octant_origin::{ChannelId, Timestamp};
    use std::ops::Range;

    /// An alert from one second to another.
    fn alert(channel: &ChannelId, seconds: Range<i64>, level: LimitLevel, seen: bool) -> Alert<'_> {
        let at = |second: i64| Timestamp::from_nanos(second * 1_000_000_000);
        let excursion = Excursion {
            from: at(seconds.start),
            until: at(seconds.end),
            level,
            reached: at(seconds.start),
            worst: 1.0,
            worst_at: at(seconds.start),
            over: true,
        };
        Alert {
            cause: Cause::Limits(channel, excursion),
            acknowledged: seen,
        }
    }

    #[test]
    fn a_lane_shows_what_waits_before_what_was_seen_and_alarms_before_warnings() {
        let id = ChannelId::parse("rig/temp").unwrap();
        let extent = Timestamp::from_nanos(0)..=Timestamp::from_nanos(100_000_000_000);
        // A second is a point.
        let band = egui::Rect::from_min_max(egui::pos2(50.0, 10.0), egui::pos2(150.0, 40.0));
        let scale = TimeScale::new(extent, band.x_range());
        let (warning, alarm) = (LimitLevel::Warning, LimitLevel::Alarm);
        let found = |alerts: &[Alert<'_>], offset_ns: i64| {
            let alerts = alerts.iter().map(|alert| (*alert, offset_ns));
            let marks = marks(alerts, &scale, band).into_iter();
            let marks = marks.map(|(line, mark)| {
                assert_eq!((line.bottom(), line.height()), (40.0, HEIGHT));
                (line.left() - 50.0, line.right() - 50.0, mark)
            });
            marks.collect::<Vec<_>>()
        };
        let alerts = [
            alert(&id, 10..20, warning, false),
            alert(&id, 15..17, alarm, false),
            alert(&id, 30..30, warning, false),
            alert(&id, 40..45, alarm, true),
            alert(&id, 44..50, warning, false),
        ];
        let mark = |level, waits| Mark { waits, level };
        let expected = [
            (10.0, 15.0, mark(warning, true)),
            (15.0, 18.0, mark(alarm, true)),
            (18.0, 21.0, mark(warning, true)),
            (30.0, 33.0, mark(warning, true)),
            (40.0, 44.0, mark(alarm, false)),
            (44.0, 51.0, mark(warning, true)),
        ];
        assert_eq!(found(&alerts, 0), expected);
        // One that was a warning before it was an alarm.
        let mut worse = alert(&id, 60..70, alarm, false);
        if let Cause::Limits(_, excursion) = &mut worse.cause {
            excursion.reached = Timestamp::from_nanos(65_000_000_000);
        }
        let expected = [
            (60.0, 65.0, mark(warning, true)),
            (65.0, 71.0, mark(alarm, true)),
        ];
        assert_eq!(found(&[worse], 0), expected);
        // A source that was moved, and an alert that goes past the edge: it is
        // as wide as any.
        let one = [alert(&id, 96..99, alarm, false)];
        let moved = found(&one, 2_000_000_000);
        assert_eq!(moved, [(97.0, 100.0, mark(alarm, true))]);
        // A source that stopped: from its last sample, at the right edge, on.
        let stopped = [alert(&id, 100..130, warning, false)];
        let expected = [(97.0, 100.0, mark(warning, true))];
        assert_eq!(found(&stopped, 0), expected);
        // Before what is shown, and after it.
        assert!(found(&one, -100_000_000_000).is_empty());
        assert!(found(&one, 100_000_000_000).is_empty());
    }
}
