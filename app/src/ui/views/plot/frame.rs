//! # Plot Frame
//!
//! Where a value is in a plot's area: the area, time over it and the values
//! from its bottom to its top; and which values those are: the plot's manual
//! range, or one that fits what shows with a margin, held still as long as it
//! can while the plot follows live data.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/frame.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Frame`] | struct | an area with its two axes; a value's height in it, and the value at a height |
//! | [`value_range`] | fn | the range to show: the manual one, or the data's with padding |
//! | [`drawn_range`] | fn | the range drawn: that one, held still while the plot follows live data |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`TimeScale`]; [`scale::steady`]; [`lod::VisibleTrace`] |
//! | Used by | [`super::overlay`], [`super::grouped`] and what they draw in an area: [`super::trace`], [`super::gaps`], [`super::area`], [`super::limits`], [`super::alert_marks`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::scale::TimeScale;
use crate::state::views::ValueRange;
use crate::state::ViewId;
use crate::ui::widgets::scale;
use eframe::egui;
use octant_origin::{lod, TimeRange};

/// Share of the value range added above and below an automatic axis.
const AUTO_PADDING: f64 = 0.06;

/// The plot area and the two scales laid over it.
pub(super) struct Frame<'a> {
    /// The plot area, inside the gutters.
    pub(super) rect: egui::Rect,
    /// Time over the area's width.
    pub(super) time: &'a TimeScale,
    /// The value range shown, low to high.
    pub(super) y: (f64, f64),
}

impl Frame<'_> {
    /// Screen y of a value.
    pub(super) fn y_of(&self, value: f64) -> f32 {
        let share = (value - self.y.0) / (self.y.1 - self.y.0).max(f64::MIN_POSITIVE);
        // A share of the area's height: screen precision is plenty.
        #[allow(clippy::cast_possible_truncation)]
        let share = share as f32;
        self.rect.bottom() - share * self.rect.height()
    }

    /// Value at a screen y.
    pub(super) fn value_at(&self, y: f32) -> f64 {
        let share = f64::from((self.rect.bottom() - y) / self.rect.height().max(1.0));
        self.y.0 + share * (self.y.1 - self.y.0)
    }
}

/// Returns the value range to show: the manual one, or the visible data's
/// with padding, widened around a flat line.
pub(crate) fn value_range(manual: Option<ValueRange>, shown: &[&lod::VisibleTrace]) -> (f64, f64) {
    if let Some(range) = manual {
        return (range.low, range.high);
    }
    let (low, high) = shown
        .iter()
        .flat_map(|trace| trace.points.iter())
        .filter(|point| point.min.is_finite() && point.max.is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), point| {
            (lo.min(point.min), hi.max(point.max))
        });
    if low > high {
        return (0.0, 1.0);
    }
    if (high - low).abs() < f64::EPSILON * high.abs().max(1.0) {
        return (low - 1.0, high + 1.0);
    }
    let pad = (high - low) * AUTO_PADDING;
    (low - pad, high + pad)
}

/// Returns the value range at which `view` draws the graph `name` of it: the
/// manual one, or the one that fits, which holds still as long as it can while
/// the view `follows` live data (see [`scale::steady`]). Where the areas `down`
/// to zero are filled, a range that fits has zero in it.
pub(super) fn drawn_range(
    ctx: &egui::Context,
    (view, name): (ViewId, &str),
    manual: Option<ValueRange>,
    (shown, down): (&[&lod::VisibleTrace], bool),
    follows: Option<&TimeRange>,
) -> (f64, f64) {
    let mut fits = value_range(manual, shown);
    if down && manual.is_none() {
        fits = (fits.0.min(0.0), fits.1.max(0.0));
    }
    let nothing = shown.iter().all(|trace| trace.points.is_empty());
    match follows {
        Some(visible) if manual.is_none() && !nothing => {
            scale::steady(ctx, ("plot", view, name), fits, visible)
        }
        _ => fits,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::views::plot::testing::{at, pressure};
    use octant_origin::{Channel, ChannelId};

    #[test]
    fn the_automatic_range_pads_the_data_and_handles_flat_lines_and_none() {
        assert_eq!(value_range(None, &[]), (0.0, 1.0), "nothing to fit");
        let manual = ValueRange::new(-2.0, 3.0);
        assert_eq!(value_range(manual, &[]), (-2.0, 3.0));
        let channel = pressure();
        let trace = lod::visible_points(&channel, &(at(0)..=at(2)), 100);
        let (low, high) = value_range(None, &[&trace]);
        assert!(low < 1.0 && high > 4.0, "padded: {low} {high}");
        let flat = Channel::float(
            ChannelId::parse("a/f").unwrap(),
            [(at(0), 5.0), (at(1), 5.0)],
        );
        let trace = lod::visible_points(&flat, &(at(0)..=at(1)), 100);
        assert_eq!(value_range(None, &[&trace]), (4.0, 6.0), "a flat line");
    }
}
