//! # Plot On/Off And State Rows
//!
//! How the on/off and state channels of a plot in lanes are drawn: a row per
//! channel that is never blank. False shows, and where the channel has no
//! samples the row is hatched and says `no data`: before its first sample,
//! after its last, and across any gap longer than five times its median
//! sample interval (`octant_origin::Channel::gaps`).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/rows.rs` | UI views | Arturo de los Rios | 2026-11-17 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`row_height`] | fn | a row's height: 22 pt as bars; as steps 34 pt (on/off) or one level per 12 pt (state) |
//! | [`highlight_of`] | fn | a channel's highlight in a plot: the saved one, else the default |
//! | [`draw_row`], [`Row`], [`Painters`], [`Over`] | fn, struct | draws one channel's row in its style: the row clipped to the lanes' area, the level names of steps to the axis column |
//! | [`level_labels`] | fn | a channel's states' labels in level order |
//!
//! | Part | What it does |
//! |---|---|
//! | [`pieces`] | what there is to draw: runs, busy stretches, no data |
//! | [`bars`], [`steps`] | the two styles |
//! | [`menu`] | the highlights and colors in the legend menu |
//!
//! **Busy stretches.** Where pixel columns each hold two or more transitions no run
//! is wide enough to draw, so adjacent such pieces merge into one stretch,
//! whatever their states: the band filled with the faint neutral tint, thin
//! vertical stripes in the channel's color every 3 pt, a 1 pt outline in the
//! channel's color and, on a pill of the plot's background when it fits, `busy ·
//! N states`. Steps draw it across the row's levels. The real states appear
//! once zoomed in far enough for runs to be a pixel wide.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`PlotView`], [`Highlight`], [`RowStyle`]; [`Prepared`]; [`TimeScale`]; [`octant_origin::Channel::gaps`]; [`crate::theme`] |
//! | Used by | [`super::grouped`], [`super::settings`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::paint::tint;
use super::prepared::Prepared;
use super::scale::TimeScale;
use crate::state::align::own_range;
use crate::state::state_levels;
use crate::state::views::{Highlight, PlotView, RowStyle};
use crate::theme;
use crate::ui::widgets::line::text_width;
use eframe::egui;
use octant_origin::{Channel, TimeRange, Timestamp, ValueType};
use pieces::{items, missing_spans};

pub(crate) mod bars;
pub(crate) mod menu;
pub(crate) mod pieces;
pub(crate) mod steps;

/// Height of a row drawn as bars.
pub(super) const BAR_ROW: f32 = 22.0;
/// Height of an on/off row drawn as steps.
const ON_OFF_STEPS: f32 = 34.0;
/// Distance between the levels of a state row drawn as steps.
const LEVEL_STEP: f32 = 12.0;
/// Space under a state row drawn as steps.
const STATE_GAP: f32 = 6.0;

/// Returns the labels of the states of `channel` in level order: `false`,
/// `true` for an on/off channel; the state labels for a state channel.
pub(super) fn level_labels(channel: &Channel) -> Vec<String> {
    state_levels::names(channel).map(str::to_owned).collect()
}

/// Returns the height of the row of `channel` drawn in `style`.
pub(super) fn row_height(channel: &Channel, style: RowStyle) -> f32 {
    match style {
        RowStyle::Bars => BAR_ROW,
        RowStyle::Steps => {
            if channel.value_type() == ValueType::Boolean {
                ON_OFF_STEPS
            } else {
                let levels = level_labels(channel).len().max(2);
                let levels = levels as f32;
                LEVEL_STEP * (levels - 1.0) + 16.0 + STATE_GAP
            }
        }
    }
}

/// Returns `channel`'s highlight in `plot`: the saved one, else the default.
pub(super) fn highlight_of(plot: &PlotView, channel: &Channel) -> Highlight {
    plot.highlight
        .get(channel.id())
        .cloned()
        .unwrap_or_else(|| Highlight::default_for(channel.value_type()))
}

/// Where and how one row is drawn.
pub(super) struct Row<'a> {
    /// The channel and its trace.
    pub(super) item: &'a Prepared<'a>,
    /// What to highlight.
    pub(super) highlight: &'a Highlight,
    /// The row's top, in screen y.
    pub(super) top: f32,
    /// Its height.
    pub(super) height: f32,
    /// Bars or steps.
    pub(super) style: RowStyle,
}

impl Row<'_> {
    /// Returns the color of its state `label`: the one the user chose for it,
    /// else the channel's.
    fn state_color(&self, label: &str, palette: &theme::Palette) -> egui::Color32 {
        let chosen = self.highlight.color_of(label);
        chosen.map_or_else(|| self.item.color(palette), |color| palette.picked(color))
    }
}

/// What a row is drawn over: the lanes' area, where the axis column ends, the
/// time scale and the visible range.
pub(super) struct Over<'a> {
    /// The lanes' area.
    pub(super) body: egui::Rect,
    /// The right edge of the axis column, where level names end.
    pub(super) axis_right: f32,
    /// Time over the area.
    pub(super) time: &'a TimeScale,
    /// The visible range.
    pub(super) visible: &'a TimeRange,
}

impl Over<'_> {
    /// Returns the x range of `from` to `to` inside the lanes' area, or `None`
    /// when nothing of it is in there.
    fn span(&self, from: Timestamp, to: Timestamp) -> Option<(f32, f32)> {
        let left = self.time.x_of(from).max(self.body.left());
        let right = self.time.x_of(to).min(self.body.right());
        (right > left).then_some((left, right))
    }
}

/// The painters a row draws with, each clipped to its part of the lane: the
/// lanes' area, and the axis column for the level names of steps.
pub(super) struct Painters {
    /// Clipped to the lanes' area.
    pub(super) plot: egui::Painter,
    /// Clipped to the axis column.
    pub(super) axis: egui::Painter,
}

/// Draws one row: the bars or steps in the lanes' area, the level names of
/// steps in the axis column.
pub(super) fn draw_row(painters: &Painters, row: &Row<'_>, over: &Over<'_>) {
    // The row is read and drawn in its source's own times, over a scale that
    // puts each of them where the views show it.
    let time = over.time.aligned(row.item.offset);
    let visible = own_range(over.visible, row.item.offset);
    let over = &Over {
        body: over.body,
        axis_right: over.axis_right,
        time: &time,
        visible: &visible,
    };
    let channel = row.item.channel;
    let (Some(first), Some(last)) = (
        channel.times().first().copied(),
        channel.times().last().copied(),
    ) else {
        return;
    };
    let runs = if row.item.hidden {
        Vec::new()
    } else {
        // A pixel column is the most a row can tell apart.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let pixels = over.body.width().ceil().max(1.0) as usize;
        items(channel, over.visible, pixels)
    };
    let missing = missing_spans(
        first,
        last,
        channel.gaps(),
        over.visible,
        over.time.nanos_per_point(),
    );
    match row.style {
        RowStyle::Bars => bars::draw(&painters.plot, row, over, &runs, &missing),
        RowStyle::Steps => steps::draw(painters, row, over, &runs, &missing),
    }
}

/// The label of the state with `code`, read from the channel.
fn label_of(channel: &Channel, code: u32) -> &str {
    state_levels::name_of(channel, code)
}

/// Draws a busy stretch in `rect`: the faint neutral tint, stripes in
/// `color` every 3 pt, a 1 pt outline in `color` and, on a pill of the plot's
/// background when it fits, `busy · N states`.
fn busy(painter: &egui::Painter, rect: egui::Rect, states: usize, color: egui::Color32) {
    let palette = theme::active_palette(painter.ctx());
    painter.rect_filled(rect, theme::SMALL_RADIUS, tint(palette.text_primary, 0.08));
    let stripes = painter.with_clip_rect(rect);
    let mut x = rect.left() + 1.5;
    while x < rect.right() {
        stripes.line_segment(
            [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
            egui::Stroke::new(1.0_f32, color.gamma_multiply(0.5)),
        );
        x += 3.0;
    }
    painter.rect_stroke(
        rect,
        theme::SMALL_RADIUS,
        egui::Stroke::new(1.0_f32, color),
        egui::StrokeKind::Inside,
    );
    let label = if states == 1 {
        "busy \u{b7} 1 state".to_owned()
    } else {
        format!("busy \u{b7} {states} states")
    };
    let font = egui::FontId::monospace(9.0);
    let width = text_width(painter, &label, &font);
    if rect.width() > width + 16.0 {
        let pill = egui::Rect::from_center_size(rect.center(), egui::vec2(width + 10.0, 12.0));
        painter.rect_filled(pill, theme::SMALL_RADIUS, palette.plot_background);
        painter.text(
            pill.center(),
            egui::Align2::CENTER_CENTER,
            label,
            font,
            palette.text_secondary,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use octant_origin::ChannelId;

    #[test]
    fn a_row_is_22_pt_as_bars_and_taller_as_steps() {
        let id = |name: &str| ChannelId::parse(name).unwrap();
        let flag = Channel::boolean(id("a/v"), [(Timestamp::UNIX_EPOCH, true)]);
        let state = Channel::state(
            id("a/m"),
            ["A", "B", "C", "D", "E"].map(String::from).to_vec(),
            [(Timestamp::UNIX_EPOCH, 0)],
        )
        .unwrap();
        assert!((row_height(&flag, RowStyle::Bars) - 22.0).abs() < 1e-3);
        assert!((row_height(&flag, RowStyle::Steps) - 34.0).abs() < 1e-3);
        assert!((row_height(&state, RowStyle::Bars) - 22.0).abs() < 1e-3);
        // Five levels 12 pt apart, 16 pt of margin, 6 pt of gap.
        assert!((row_height(&state, RowStyle::Steps) - (48.0 + 16.0 + 6.0)).abs() < 1e-3);
        assert_eq!(level_labels(&flag), ["false", "true"]);
    }

    #[test]
    fn an_on_off_channel_highlights_true_until_told_otherwise() {
        let id = ChannelId::parse("a/v").unwrap();
        let flag = Channel::boolean(id.clone(), [(Timestamp::UNIX_EPOCH, true)]);
        let mut plot = PlotView::default();
        assert!(plot.highlight.is_empty(), "nothing stored, so no chip");
        assert!(highlight_of(&plot, &flag).states.contains("true"));
        plot.highlight.insert(
            id,
            Highlight {
                states: ["false".to_owned()].into(),
                only: true,
                ..Highlight::default()
            },
        );
        assert_eq!(
            highlight_of(&plot, &flag).chip().as_deref(),
            Some("false only")
        );
    }
}
