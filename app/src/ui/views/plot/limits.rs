//! # Limit lines
//!
//! The dashed horizontal lines a plot draws at the warning and alarm limits of
//! its number channels, in the colour of their level, in lanes and in an
//! overlay. A plot setting turns them off ([`crate::state::views::PlotView::hide_limit_lines`]).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/limits.rs` | UI views | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`lines_of`] | fn | the distinct lines of some channels: each set bound of a shown number channel, with its level |
//! | [`draw`] | fn | paints the lines that fall inside a plot area |
//! | [`draw_for`] | fn | the same for a plot, unless its Limit lines setting is off |
//! | [`LIMIT_LINES_LABEL`] | const | the setting's name |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Prepared`], [`Frame`], [`LimitSet`](crate::state::limits::LimitSet) (a channel's own set, or the user's), [`Palette`] |
//! | Used by | [`super::overlay`], [`super::grouped`], [`super::selection`] (the setting) |
//!
//! ## Which channels
//!
//! A lane draws the lines of its own channels, and an overlay the lines of its
//! channels that are shown, which all share its one value axis (plots hold one
//! unit each). A hidden channel has none, and neither does an on/off or state
//! channel. Lines two channels share are drawn once.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::frame::Frame;
use super::prepared::Prepared;
use crate::state::views::PlotView;
use crate::theme::Palette;
use eframe::egui;
use octant_origin::{LimitLevel, ValueType};

/// The name of the plot setting that shows the lines.
pub(crate) const LIMIT_LINES_LABEL: &str = "Limit lines";
/// Length of a dash and of the gap after it, in points.
const DASH: f32 = 7.0;
/// The gap after a dash.
const DASH_GAP: f32 = 4.0;

// What a test sees of the lines drawn: each with its level, in the order
// they were painted.
#[cfg(test)]
thread_local! {
    pub(crate) static DRAWN: std::cell::RefCell<Vec<(f64, LimitLevel)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Returns the lines of `items`: each set bound of the warning and alarm limits
/// of every shown number channel, with its level, once each.
pub(super) fn lines_of<'a, 'b: 'a>(
    items: impl IntoIterator<Item = &'a Prepared<'b>>,
) -> Vec<(f64, LimitLevel)> {
    let mut lines: Vec<(f64, LimitLevel)> = Vec::new();
    for item in items {
        let numeric = matches!(
            item.channel.value_type(),
            ValueType::Float | ValueType::Integer
        );
        if item.hidden || !numeric {
            continue;
        }
        for line in item.limits().bounds() {
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
    }
    lines
}

/// Paints the lines of the channels `items` of `plot`, unless the plot's
/// Limit lines setting is off.
pub(super) fn draw_for(
    painter: &egui::Painter,
    frame: &Frame<'_>,
    plot: &PlotView,
    items: &[Prepared<'_>],
    palette: &Palette,
) {
    if !plot.hide_limit_lines {
        draw(painter, frame, &lines_of(items), palette);
    }
}

/// Paints `lines` across `frame`'s area, dashed, those that fall inside it.
pub(super) fn draw(
    painter: &egui::Painter,
    frame: &Frame<'_>,
    lines: &[(f64, LimitLevel)],
    palette: &Palette,
) {
    for (value, level) in lines {
        if *value < frame.y.0.min(frame.y.1) || *value > frame.y.0.max(frame.y.1) {
            continue;
        }
        #[cfg(test)]
        DRAWN.with(|drawn| drawn.borrow_mut().push((*value, *level)));
        let y = frame.y_of(*value);
        let ends = [frame.rect.left(), frame.rect.right()].map(|x| egui::pos2(x, y));
        dash(painter, ends, *level, palette);
    }
}

/// Paints the dashed line of a limit at `level` between `ends`.
pub(crate) fn dash(
    painter: &egui::Painter,
    ends: [egui::Pos2; 2],
    level: LimitLevel,
    palette: &Palette,
) {
    let line = egui::Stroke::new(1.0, palette.limit(level));
    painter.extend(egui::Shape::dashed_line(&ends, line, DASH, DASH_GAP));
}
