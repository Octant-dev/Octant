//! # XY View Unit Tests
//!
//! The XY view's pieces without a window: the fit of the axes, the frame's two
//! directions, the cell a pair falls in, and the density of ten million pairs.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/xy/tests.rs` | UI views | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `equal_aspect_*` | test | both axes have as many values to the point, around the middle of the data |
//! | `the_frame_maps_values_to_points_and_back` | test | `point_of` and `value_at` |
//! | `a_value_past_an_edge_falls_in_the_cell_at_the_edge` | test | `cell` |
//! | `a_ten_million_pair_density_counts_every_pair` | test | the grid total, over several slices |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::frame`], [`super::pairs`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::frame::{fit_for, Frame};
use super::pairs::{cell, Fit, Loaded, Request, Work, POINT_LIMIT};
use eframe::egui;
use octant_origin::{Channel, ChannelId, Timestamp};
use std::time::Duration;

/// `channel` as a view has it whose source was not moved.
fn loaded(channel: &Channel) -> Loaded<'_> {
    Loaded {
        id: channel.id(),
        channel,
        offset: 0,
    }
}

#[test]
fn without_equal_aspect_each_axis_fills_the_area() {
    let fit = fit_for((0.0, 10.0), (0.0, 1.0), (400.0, 200.0), false);
    assert!((fit.x.0 - -0.4).abs() < 1e-9 && (fit.x.1 - 10.4).abs() < 1e-9);
    assert!((fit.y.0 - -0.04).abs() < 1e-9 && (fit.y.1 - 1.04).abs() < 1e-9);
}

#[test]
fn equal_aspect_widens_the_axis_with_fewer_values_to_the_point_around_its_middle() {
    let size = (400.0_f32, 200.0_f32);
    let fit = fit_for((0.0, 10.0), (0.0, 1.0), size, true);
    let per_point = (
        (fit.x.1 - fit.x.0) / f64::from(size.0),
        (fit.y.1 - fit.y.0) / f64::from(size.1),
    );
    assert!((per_point.0 - per_point.1).abs() < 1e-12, "{per_point:?}");
    // X was the larger and stays as it was; Y grew around 0.5.
    assert!((fit.x.0 - -0.4).abs() < 1e-9 && (fit.x.1 - 10.4).abs() < 1e-9);
    assert!((f64::midpoint(fit.y.0, fit.y.1) - 0.5).abs() < 1e-9);
    // A circle of radius r is as wide as it is high on the screen.
    let frame = Frame {
        rect: egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(size.0, size.1)),
        fit,
    };
    let (right, top) = (frame.point_of(5.0, 0.5), frame.point_of(0.0, 5.5));
    let middle = frame.point_of(0.0, 0.5);
    assert!(((right.x - middle.x) - (middle.y - top.y)).abs() < 1e-3);
}

#[test]
fn equal_aspect_widens_x_when_y_has_more_values_to_the_point() {
    let size = (200.0_f32, 400.0_f32);
    let fit = fit_for((0.0, 1.0), (0.0, 10.0), size, true);
    let (x, y) = (
        (fit.x.1 - fit.x.0) / f64::from(size.0),
        (fit.y.1 - fit.y.0) / f64::from(size.1),
    );
    assert!((x - y).abs() < 1e-12);
    assert!((f64::midpoint(fit.x.0, fit.x.1) - 0.5).abs() < 1e-9);
}

#[test]
fn a_span_of_nothing_is_made_wide_enough_to_draw() {
    let fit = fit_for((3.0, 3.0), (-2.0, -2.0), (100.0, 100.0), false);
    assert!(fit.x.0 < 3.0 && fit.x.1 > 3.0);
    assert!(fit.y.0 < -2.0 && fit.y.1 > -2.0);
}

#[test]
fn the_frame_maps_values_to_points_and_back() {
    let frame = Frame {
        rect: egui::Rect::from_min_max(egui::pos2(100.0, 20.0), egui::pos2(300.0, 120.0)),
        fit: Fit {
            x: (0.0, 10.0),
            y: (-5.0, 5.0),
        },
    };
    assert_eq!(frame.point_of(0.0, -5.0), egui::pos2(100.0, 120.0));
    assert_eq!(frame.point_of(10.0, 5.0), egui::pos2(300.0, 20.0));
    let (x, y) = frame.value_at(frame.point_of(2.5, 1.0));
    assert!((x - 2.5).abs() < 1e-5 && (y - 1.0).abs() < 1e-5);
}

#[test]
fn a_value_past_an_edge_falls_in_the_cell_at_the_edge() {
    let fit = Fit {
        x: (0.0, 10.0),
        y: (0.0, 10.0),
    };
    assert_eq!(cell(&fit, (10, 10), 0.0, 0.0), Some((0, 9)));
    assert_eq!(cell(&fit, (10, 10), 10.0, 10.0), Some((9, 0)));
    assert_eq!(cell(&fit, (10, 10), -50.0, 99.0), Some((0, 0)));
    assert_eq!(cell(&fit, (10, 10), f64::NAN, 1.0), None);
    assert_eq!(cell(&fit, (10, 10), 1.0, f64::INFINITY), None);
}

#[test]
fn a_ten_million_pair_density_counts_every_pair() {
    const PAIRS: usize = 10_000_000;
    let channel = |name: &str, scale: f64| {
        Channel::float(
            ChannelId::parse(name).unwrap(),
            (0..PAIRS).map(move |n| {
                (
                    Timestamp::from_nanos(i64::try_from(n).unwrap() * 1_000),
                    ((n % 1_009) as f64 * scale).sin() * 100.0,
                )
            }),
        )
    };
    let (x, y) = (channel("a/x", 0.01), channel("a/y", 0.013));
    let range = Timestamp::from_nanos(0)..=Timestamp::from_nanos(i64::MAX);
    let ys = [loaded(&y)];
    let request = Request {
        x: loaded(&x),
        ys: &ys,
        range,
        fit: Fit {
            x: (-100.0, 100.0),
            y: (-100.0, 100.0),
        },
        grid: (300, 200),
    };
    let mut work = Work::default();
    let mut slices = 0;
    while work.advance(&request, Duration::from_millis(4)) {
        slices += 1;
    }
    assert!(slices > 1, "the walk was done a slice at a time: {slices}");
    let column = &work.result().expect("an answer").columns[0];
    assert_eq!(column.pairs, PAIRS as u64);
    assert!(
        column.points.is_none(),
        "more than {POINT_LIMIT} pairs: no points"
    );
    assert_eq!(column.counted() + column.off_grid, column.pairs);
    assert_eq!(column.density.counts.len(), 300 * 200);
}

#[test]
fn a_walk_comes_to_its_end_while_newer_samples_keep_coming() {
    let channel = |name: &str, samples: std::ops::Range<i64>| {
        Channel::float(
            ChannelId::parse(name).unwrap(),
            samples.map(|n| (Timestamp::from_nanos(n * 1_000), 0.5)),
        )
    };
    let range = Timestamp::from_nanos(0)..=Timestamp::from_nanos(i64::MAX);
    let mut work = Work::default();
    // Does one frame's work, with no time for more than one part of the walk,
    // for the samples given; returns the pairs of the last answer.
    let mut frame = |samples: std::ops::Range<i64>| {
        let (x, y) = (channel("a/x", samples.clone()), channel("a/y", samples));
        let ys = [loaded(&y)];
        let request = Request {
            x: loaded(&x),
            ys: &ys,
            range: range.clone(),
            fit: Fit {
                x: (0.0, 1.0),
                y: (0.0, 1.0),
            },
            grid: (10, 10),
        };
        work.advance(&request, Duration::ZERO);
        work.result().map(|result| result.columns[0].pairs)
    };
    // Three parts of 8 192 samples, and ten new samples in every frame.
    let answers = [20_000, 20_010, 20_020, 20_030].map(|end| frame(0..end));
    assert_eq!(answers, [None, None, Some(20_000), Some(20_000)]);
    // The oldest samples are gone: the walk in hand is of another channel.
    let answers = [20_040, 20_050, 20_060].map(|end| frame(100..end));
    assert_eq!(answers, [Some(20_000), Some(20_000), Some(19_940)]);
}
