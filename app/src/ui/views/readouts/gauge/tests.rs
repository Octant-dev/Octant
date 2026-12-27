//! # Gauge Tests
//!
//! The arc's points, the fill of a value, the ticks and the colour of a level, without a window.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/readouts/gauge/tests.rs` | Tests | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | the tests | `#[test]` fns | named for what they show, each traced by an LLR in `requirements/` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`] (the gauge and the bar) |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use octant_origin::Limits;

#[allow(clippy::unnecessary_wraps, reason = "the sets take an Option")]
fn limits(low: Option<f64>, high: Option<f64>) -> Option<Limits> {
    Some(Limits::new(low, high).unwrap())
}

fn set() -> LimitSet {
    LimitSet {
        warning: limits(Some(20.0), Some(80.0)),
        alarm: limits(Some(10.0), Some(90.0)),
        range: None,
        ..LimitSet::default()
    }
}

#[test]
fn a_value_fills_its_share_of_the_range_clamped() {
    let gauge = Gauge::new((0.0, 100.0), Some(25.0), &set());
    assert_eq!(gauge.filled(), Some(0.25));
    assert_eq!(
        Gauge::new((0.0, 100.0), Some(-5.0), &set()).filled(),
        Some(0.0)
    );
    assert_eq!(
        Gauge::new((0.0, 100.0), Some(500.0), &set()).filled(),
        Some(1.0)
    );
    assert_eq!(Gauge::new((0.0, 100.0), None, &set()).filled(), None);
    assert_eq!(
        Gauge::new((0.0, 100.0), Some(f64::NAN), &set()).filled(),
        None
    );
    assert_eq!(
        Gauge::new((-50.0, 50.0), Some(0.0), &set()).filled(),
        Some(0.5)
    );
}

#[test]
fn each_limit_inside_the_range_is_a_tick_in_its_level() {
    let gauge = Gauge::new((0.0, 100.0), Some(50.0), &set());
    assert_eq!(
        gauge.ticks,
        vec![
            (0.1, LimitLevel::Alarm),
            (0.2, LimitLevel::Warning),
            (0.8, LimitLevel::Warning),
            (0.9, LimitLevel::Alarm),
        ]
    );
    // A range that ends inside the limits leaves the outer ones off.
    let narrow = Gauge::new((15.0, 85.0), Some(50.0), &set());
    assert_eq!(narrow.ticks.len(), 2);
    assert!(narrow
        .ticks
        .iter()
        .all(|(_, level)| *level == LimitLevel::Warning));
}

#[test]
fn the_arc_runs_from_the_lower_left_over_the_top_to_the_lower_right() {
    let center = egui::pos2(100.0, 100.0);
    let start = arc_point(center, 50.0, 0.0);
    let middle = arc_point(center, 50.0, 0.5);
    let end = arc_point(center, 50.0, 1.0);
    assert!(start.x < center.x && start.y > center.y, "{start:?}");
    assert!(
        (middle.x - center.x).abs() < 1e-3 && middle.y < center.y,
        "{middle:?}"
    );
    assert!(end.x > center.x && end.y > center.y, "{end:?}");
    // Every point of it is the radius from the center.
    for point in arc_points(center, 50.0, (0.0, 1.0)) {
        assert!(((point - center).length() - 50.0).abs() < 1e-3);
    }
}

#[test]
fn a_part_of_the_arc_starts_and_ends_where_asked() {
    let center = egui::pos2(0.0, 0.0);
    let points = arc_points(center, 10.0, (0.25, 0.75));
    assert!(points.len() >= 3);
    assert!((points[0] - arc_point(center, 10.0, 0.25)).length() < 1e-4);
    assert!((*points.last().unwrap() - arc_point(center, 10.0, 0.75)).length() < 1e-4);
    // Out-of-order or out-of-range asks are clamped, never reversed or past the sweep.
    let clamped = arc_points(center, 10.0, (-1.0, 2.0));
    assert!((clamped[0] - arc_point(center, 10.0, 0.0)).length() < 1e-4);
    assert!((*clamped.last().unwrap() - arc_point(center, 10.0, 1.0)).length() < 1e-4);
    assert!(arc_points(center, 10.0, (0.8, 0.2)).len() >= 2);
}
