//! # XY View: Frame
//!
//! Where the values of an XY view are on the screen: the values at the edges of
//! its area, and the way between a pair of values and a point.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/xy/frame.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Frame`] | struct | values laid over an area: [`Frame::point_of`], [`Frame::value_at`] |
//! | [`wanted_fit`] | fn | the values at the edges for the channels over a range of time, held still while it follows live data |
//! | [`fit_for`] | fn | the values at the edges of an area, from the extent of the data; equal when asked |
//! | [`grid_side`] | fn | how many cells a density has along a side |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`octant_origin::compute::statistics`] (the extent of each channel); [`crate::ui::widgets::scale::steady`] |
//! | Used by | [`super`] and its parts |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::pairs::{Fit, Loaded, MAX_SIDE};
use crate::state::{align, ViewId};
use crate::ui::widgets::scale;
use eframe::egui;
use octant_origin::compute::statistics;
use octant_origin::TimeRange;

/// The share of the data's extent added at each edge.
const PAD: f64 = 0.04;

/// Values laid over an area: the left and the right X, the bottom and the top
/// Y.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    /// The area the values are laid over.
    pub(crate) rect: egui::Rect,
    /// The values at its edges.
    pub(crate) fit: Fit,
}

impl Frame {
    /// Returns the screen point of the pair (`x`, `y`).
    pub(crate) fn point_of(&self, x: f64, y: f64) -> egui::Pos2 {
        let across = (x - self.fit.x.0) / (self.fit.x.1 - self.fit.x.0);
        let up = (y - self.fit.y.0) / (self.fit.y.1 - self.fit.y.0);
        #[allow(clippy::cast_possible_truncation, reason = "a screen position")]
        egui::pos2(
            self.rect.left() + across as f32 * self.rect.width(),
            self.rect.bottom() - up as f32 * self.rect.height(),
        )
    }

    /// Returns the pair of values at the screen point `at`.
    pub(crate) fn value_at(&self, at: egui::Pos2) -> (f64, f64) {
        let across = f64::from((at.x - self.rect.left()) / self.rect.width());
        let up = f64::from((self.rect.bottom() - at.y) / self.rect.height());
        (
            self.fit.x.0 + across * (self.fit.x.1 - self.fit.x.0),
            self.fit.y.0 + up * (self.fit.y.1 - self.fit.y.0),
        )
    }
}

/// Returns the values at the edges of an area `size` points across: the
/// extents `x` and `y` of the data with [`PAD`] added each side, a span of
/// nothing made two wide. With `equal`, the axis that has fewer values to the
/// point is widened around its middle so that both have as many.
pub(crate) fn fit_for(x: (f64, f64), y: (f64, f64), size: (f32, f32), equal: bool) -> Fit {
    let padded = |(low, high): (f64, f64)| {
        let span = high - low;
        let pad = if span > 0.0 {
            span * PAD
        } else {
            low.abs().max(1.0) * 0.5
        };
        (low - pad, high + pad)
    };
    let (mut x, mut y) = (padded(x), padded(y));
    let (width, height) = (f64::from(size.0.max(1.0)), f64::from(size.1.max(1.0)));
    if equal {
        let per_point = ((x.1 - x.0) / width).max((y.1 - y.0) / height);
        let widen = |(low, high): (f64, f64), points: f64| {
            let middle = f64::midpoint(low, high);
            let half = per_point * points / 2.0;
            (middle - half, middle + half)
        };
        x = widen(x, width);
        y = widen(y, height);
    }
    Fit { x, y }
}

/// Returns a grid side for `points` of the area.
pub(super) fn grid_side(points: f32) -> usize {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let side = points.ceil().max(1.0) as usize;
    side.min(MAX_SIDE)
}

/// Returns the fit for the channels over `range`: from the extent of X and of
/// the Y channels each over its own times, or `None` for a range with no number
/// in it. While the view `follows` live data both extents hold still as long as
/// they can (see [`scale::steady`]).
pub(super) fn wanted_fit(
    loaded: &[Loaded<'_>],
    range: &TimeRange,
    rect: egui::Rect,
    equal: bool,
    follows: Option<(&egui::Context, ViewId)>,
) -> Option<Fit> {
    let extent = |loaded: &Loaded<'_>| {
        statistics(loaded.channel, &align::own_range(range, loaded.offset))
            .map(|stats| (stats.min, stats.max))
    };
    let x = extent(loaded.first()?)?;
    let y = loaded[1..]
        .iter()
        .filter_map(extent)
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
    let held = |axis: &str, extent: (f64, f64)| match follows {
        // One value has no size to hold.
        Some((ctx, view)) if extent.0 < extent.1 => {
            scale::steady(ctx, ("xy", view, axis), extent, range)
        }
        _ => extent,
    };
    let (x, y) = (held("x", x), held("y", y));
    Some(fit_for(x, y, (rect.width(), rect.height()), equal))
}
