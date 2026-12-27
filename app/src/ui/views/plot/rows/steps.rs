//! # Plot Rows: Steps
//!
//! Draws an on/off or state row as a line stepping between the levels of its
//! states.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/rows/steps.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`draw`] | fn | the levels with their names, the line, the busy stretches and those with no data |
//!
//! **Steps.** A line of 1.25 pt in the trace color between the states' levels,
//! each level named on the axis (a highlighted state's name in the trace
//! color): `true` over `false` for an on/off row 34 pt tall, every state of a
//! state row 12 pt apart.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Row`], [`Over`], [`Painters`]; [`Item`]; [`super::busy`]; [`no_data`] |
//! | Used by | [`super::draw_row`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::pieces::Item;
use super::{busy, label_of, level_labels, Over, Painters, Row, LEVEL_STEP, STATE_GAP};
use crate::theme;
use crate::ui::views::plot::gaps::no_data;
use crate::ui::views::plot::paint::{hline, tint};
use eframe::egui;
use octant_origin::{Timestamp, ValueType};

/// Height of a row's levels, and where each is.
#[derive(Clone, Copy)]
struct Levels {
    /// The row's top, in screen y.
    top: f32,
    /// How high they are together, with their margins.
    height: f32,
    /// Whether they are the two of an on/off channel.
    on_off: bool,
}

impl Levels {
    /// Returns the screen y of level `k`; 0 is the lowest.
    fn y(self, k: usize) -> f32 {
        // A channel has a few states.
        let k = k as f32;
        if self.on_off {
            // `true` and `false`, 7 pt in from the row's edges.
            self.top + self.height - 7.0 - k * (self.height - 14.0)
        } else {
            self.top + self.height - 8.0 - k * LEVEL_STEP
        }
    }
}

/// Draws a row as a line stepping between the states' levels, each level
/// named in the axis column. A run is drawn in its state's color (the
/// channel's unless the user chose one), joined to the next by a riser in
/// the channel's color.
pub(super) fn draw(
    painters: &Painters,
    row: &Row<'_>,
    over: &Over<'_>,
    runs: &[Item],
    missing: &[(Timestamp, Timestamp)],
) {
    let painter = &painters.plot;
    let palette = theme::active_palette(painter.ctx());
    let on_off = row.item.channel.value_type() == ValueType::Boolean;
    let levels = Levels {
        top: row.top,
        height: row.height - if on_off { 0.0 } else { STATE_GAP },
        on_off,
    };
    let labels = level_labels(row.item.channel);
    name_levels(painters, row, over, levels, &labels);
    let color = row.item.color(palette);
    let width = row.item.display.width.points();
    let mut previous: Option<(Timestamp, f32)> = None;
    for item in runs {
        let run = match item {
            Item::Run(run) => run,
            Item::Busy { from, to, states } => {
                if let Some((left, right)) = over.span(*from, *to) {
                    // Across the levels, 5 pt beyond the highest and lowest.
                    let rect = egui::Rect::from_min_max(
                        egui::pos2(left, levels.y(labels.len().saturating_sub(1)) - 5.0),
                        egui::pos2(right, levels.y(0) + 5.0),
                    );
                    busy(painter, rect, *states, color);
                }
                previous = None;
                continue;
            }
        };
        let y = levels.y(usize::try_from(run.code).unwrap_or(0));
        let (from, to) = (over.time.x_of(run.from), over.time.x_of(run.to));
        if let Some((_, last_y)) = previous.filter(|(ends, _)| *ends == run.from) {
            painter.line_segment(
                [egui::pos2(from, last_y), egui::pos2(from, y)],
                egui::Stroke::new(width, color),
            );
        }
        let label = label_of(row.item.channel, run.code);
        painter.line_segment(
            [egui::pos2(from, y), egui::pos2(to, y)],
            egui::Stroke::new(width, row.state_color(label, palette)),
        );
        previous = Some((run.to, y));
    }
    for (left, right) in missing
        .iter()
        .filter_map(|(from, to)| over.span(*from, *to))
    {
        let rect = egui::Rect::from_min_max(
            egui::pos2(left, levels.top + 2.0),
            egui::pos2(right, levels.top + levels.height - 2.0),
        );
        no_data(painter, rect, true);
    }
}

/// Draws a faint line at each of the `levels` with its name of `labels` in the
/// axis column: in the state's color where it is highlighted or has one.
fn name_levels(
    painters: &Painters,
    row: &Row<'_>,
    over: &Over<'_>,
    levels: Levels,
    labels: &[String],
) {
    let palette = theme::active_palette(painters.plot.ctx());
    let faint = tint(
        palette.text_primary,
        if levels.on_off { 0.05 } else { 0.04 },
    );
    for (k, label) in labels.iter().enumerate() {
        let y = levels.y(k);
        hline(
            &painters.plot,
            y,
            over.body.left(),
            over.body.right(),
            faint,
        );
        let named = row.highlight.states.contains(label) || row.highlight.color_of(label).is_some();
        let color = if named {
            row.state_color(label, palette)
        } else {
            palette.text_muted
        };
        painters.axis.text(
            egui::pos2(over.axis_right, y),
            egui::Align2::RIGHT_CENTER,
            label,
            egui::FontId::monospace(9.5),
            color,
        );
    }
}
