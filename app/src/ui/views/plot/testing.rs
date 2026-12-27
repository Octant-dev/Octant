//! # Plot Test Channels
//!
//! What the tests of a plot's parts share: small channels with and without
//! gaps, a channel made ready as a plot has it, and what is painted in an area.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/testing.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`at`] | fn | a time in whole seconds |
//! | [`pressure`], [`with_holes`] | fn | three samples in bar; a sample a second over 100 s, without the holes |
//! | [`prepared`] | fn | a channel ready to draw, with its source shown some seconds late |
//! | [`painted`] | fn | the shapes painted in an area of 800 x 200 points |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Prepared`], [`Frame`] |
//! | Used by | the tests of [`super::prepared`], [`super::frame`], [`super::gaps`], [`super::trace`], [`super::legend`] and [`super::overlay`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::frame::Frame;
use super::prepared::Prepared;
use super::role::Role;
use super::scale::TimeScale;
use crate::state::{align, ChannelDisplay};
use eframe::egui;
use octant_origin::{Channel, ChannelId, TimeRange, Timestamp};

/// The time `seconds` after the start.
pub(super) fn at(seconds: i64) -> Timestamp {
    Timestamp::from_nanos(seconds * 1_000_000_000)
}

/// Three samples of a pressure, at 0, 1 and 2 s.
pub(super) fn pressure() -> Channel {
    Channel::float(
        ChannelId::parse("a/p").unwrap(),
        [(at(0), 1.0), (at(1), 2.5), (at(2), 4.0)],
    )
    .with_unit("bar")
}

/// A channel sampled every second over `0..100` s except the `holes`.
pub(super) fn with_holes(name: &str, holes: &[(i64, i64)]) -> Channel {
    Channel::float(
        ChannelId::parse(name).unwrap(),
        (0..100_i64)
            .filter(|s| !holes.iter().any(|(from, to)| (*from..*to).contains(s)))
            .map(|s| (at(s), s as f64)),
    )
}

/// `channel` as a plot 800 points wide has it over `range`, its source shown
/// `late` seconds after its own times.
pub(super) fn prepared<'a>(
    channel: &'a Channel,
    display: &'a ChannelDisplay,
    late: i64,
    range: &TimeRange,
) -> Prepared<'a> {
    let offset = at(late).as_nanos();
    Prepared {
        channel,
        display,
        hidden: false,
        trace: align::visible_points(channel, offset, range, 800),
        offset,
        alerts: Vec::new(),
        role: Role::Own,
        name: channel.label().to_owned(),
    }
}

/// The shapes `paint` leaves in an area 800 points wide and 200 high that
/// shows `range` and the values from 0 to 100.
pub(super) fn painted(
    range: &TimeRange,
    paint: impl Fn(&egui::Painter, &Frame<'_>),
) -> Vec<egui::Shape> {
    let shapes = painted_clipped(range, paint);
    shapes.into_iter().map(|clipped| clipped.shape).collect()
}

/// The same, each shape with the area it is cut to.
pub(super) fn painted_clipped(
    range: &TimeRange,
    paint: impl Fn(&egui::Painter, &Frame<'_>),
) -> Vec<egui::epaint::ClippedShape> {
    let time = TimeScale::new(range.clone(), egui::Rangef::new(0.0, 800.0));
    let frame = Frame {
        rect: egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(800.0, 200.0)),
        time: &time,
        y: (0.0, 100.0),
    };
    let context = egui::Context::default();
    let mut output = context.run_ui(egui::RawInput::default(), |ui| paint(ui.painter(), &frame));
    output.textures_delta.clear();
    output.shapes
}
