//! # Lanes of a Plot
//!
//! What a lane is: the channels that share it, the height it needs, and the
//! values a number lane shows from its foot to its top.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/grouped/lanes.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Lane`] | struct | what shares a lane and its channels; [`Lane::room`] of the height, [`Lane::rows`] in its band |
//! | [`lanes_of`] | fn | groups the channels of a plot into lanes |
//! | [`curves`], [`lane_ticks`] | fn | the part of a number lane that its axis spans, and the values marked on it |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::state::grouping`] (what shares a lane); [`crate::ui::views::plot::rows`] (the height of a row); [`crate::ui::views::plot::frame`] (the range that fits); [`super::space`], [`super::titles`] |
//! | Used by | [`super::plan`], [`super::number`], [`super::entries`], [`super::titles`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::space::{curve_margin, Room};
use super::titles;
use crate::state::difference::segment;
use crate::state::grouping::{lanes, lanes_by_channel, LaneKind};
use crate::state::views::PlotView;
use crate::state::ViewId;
use crate::ui::views::plot::axes::VALUE_SPACING;
use crate::ui::views::plot::frame::drawn_range;
use crate::ui::views::plot::prepared::Prepared;
use crate::ui::views::plot::role::Role;
use crate::ui::views::plot::rows;
use crate::ui::widgets::axis::Ticks;
use eframe::egui;
use octant_origin::TimeRange;

/// The least distance between two labels on the axis of a low lane.
const CLOSE_TICKS: f32 = 13.0;

/// One lane of the plot: what shares it and its channels, as indices into the
/// prepared channels.
pub(super) struct Lane {
    /// What shares the lane.
    pub(super) kind: LaneKind,
    /// What it shows, in a plot by channel; in the others its entries say so.
    pub(super) title: Option<String>,
    /// Its channels.
    pub(super) members: Vec<usize>,
    /// The height of each channel's row; empty for a number lane.
    heights: Vec<f32>,
    /// The values from the bottom to the top of a number lane.
    pub(super) range: (f64, f64),
}

impl Lane {
    /// What it needs of the plot's height.
    pub(super) fn room(&self) -> Room {
        match self.kind {
            LaneKind::Unit(_) => Room::Share,
            LaneKind::OnOff | LaneKind::State => Room::Rows(self.heights.iter().sum()),
        }
    }

    /// The rows of a lane of rows that have a place in its `band`, with `pad`
    /// above the first: each one's channel, its top and its height.
    pub(super) fn rows(&self, band: egui::Rect, pad: f32) -> Vec<(usize, f32, f32)> {
        let mut top = band.top() + pad;
        let mut rows = Vec::new();
        for (index, height) in self.members.iter().zip(&self.heights) {
            if top + height > band.bottom() + 0.01 {
                break;
            }
            rows.push((*index, top, *height));
            top += height;
        }
        rows
    }
}

/// The part of a number lane's `band` that its value axis spans.
pub(super) fn curves(band: &egui::Rect) -> egui::Rangef {
    let margin = curve_margin(band.height());
    let top = band.top() + margin;
    egui::Rangef::new(top, (band.bottom() - margin).max(top + 1.0))
}

/// Returns the ticks of a number lane showing `range` in `height` points. One
/// value alone is no scale, so in a low lane they stand closer, as close as they
/// can be read, until there are two. The one place that decides them, so the axis
/// column is sized for exactly the labels the lane draws.
pub(super) fn lane_ticks(range: (f64, f64), height: f32) -> Ticks {
    let ticks = |spacing: f32| Ticks::spaced(range, height, spacing);
    let airy = ticks(VALUE_SPACING);
    let closer = [VALUE_SPACING / 2.0, CLOSE_TICKS].map(ticks);
    let several = |ticks: &Ticks| ticks.values.len() > 1;
    let found = std::iter::once(airy.clone()).chain(closer).find(several);
    found.unwrap_or(airy)
}

/// Returns the range a number lane of `view` shows, whose channels are
/// `members` of `prepared` and which is known by `name`: the manual one stored on
/// its channels, else the fit of its visible values, held still while the plot
/// `follows` live data.
fn lane_range(
    ctx: &egui::Context,
    (view, name): (ViewId, &str),
    (members, prepared): (&[usize], &[Prepared<'_>]),
    plot: &PlotView,
    follows: Option<&TimeRange>,
) -> (f64, f64) {
    let members = || members.iter().map(|index| &prepared[*index]);
    let manual = members()
        .find_map(|item| plot.ranges.get(item.channel.id()))
        .copied();
    let shown: Vec<&octant_origin::lod::VisibleTrace> = members()
        .filter(|item| !item.hidden)
        .map(|item| &item.trace)
        .collect();
    let down = plot.fill || members().any(|item| matches!(item.role, Role::Apart(..)));
    drawn_range(ctx, (view, name), manual, (&shown, down), follows)
}

/// Groups the channels `prepared` of `plot` in `view` into lanes: by unit and
/// kind, or one for each channel; with the values each number lane shows, held
/// still while the plot `follows` live data.
pub(super) fn lanes_of(
    ctx: &egui::Context,
    (view, plot): (ViewId, &PlotView),
    prepared: &[Prepared<'_>],
    follows: Option<&TimeRange>,
) -> Vec<Lane> {
    let kinds = prepared
        .iter()
        .filter_map(|item| LaneKind::of(item.channel));
    let by_channel = plot.stacking.by_channel();
    let grouped = if by_channel {
        let names = prepared.iter().map(|item| segment(item.channel.id()));
        lanes_by_channel(&kinds.zip(names).collect::<Vec<_>>())
    } else {
        lanes(&kinds.collect::<Vec<_>>())
    };
    let lane = |(kind, members): (LaneKind, Vec<usize>)| {
        let first = members.first().map(|index| &prepared[*index]);
        let (heights, range) = match &kind {
            LaneKind::Unit(unit) => {
                let unit = unit.as_deref().unwrap_or_default();
                // What the lane's range is remembered by while the data moves.
                let name = match first.filter(|_| by_channel) {
                    Some(first) => format!("{}\n{unit}", segment(first.channel.id())),
                    None => unit.to_owned(),
                };
                let of = (&members[..], prepared);
                (
                    Vec::new(),
                    lane_range(ctx, (view, &name), of, plot, follows),
                )
            }
            LaneKind::OnOff | LaneKind::State => {
                let members = members.iter().map(|index| prepared[*index].channel);
                let heights = members.map(|channel| rows::row_height(channel, plot.rows));
                (heights.collect(), (0.0, 1.0))
            }
        };
        Lane {
            title: first.filter(|_| by_channel).map(titles::title),
            kind,
            members,
            heights,
            range,
        }
    };
    grouped.into_iter().map(lane).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_low_lane_has_two_values_on_its_axis_when_they_have_room() {
        for range in [
            (-28_800.0, 508_800.0),
            (-6.0, 106.0),
            (0.35, 0.45),
            (0.0, 7.5),
        ] {
            for height in 13_u16..400 {
                let height = f32::from(height);
                let Ticks { step, values } = lane_ticks(range, height);
                #[allow(clippy::cast_possible_truncation)]
                let apart = (step / (range.1 - range.0)) as f32 * height;
                let what = format!("{range:?} in {height}: {values:?}, {apart} apart");
                assert!(values.len() < 2 || apart >= CLOSE_TICKS - 0.01, "{what}");
                assert!(values.len() > 1 || height < 2.5 * CLOSE_TICKS, "{what}");
            }
        }
        // With room they stand as far apart as they always did.
        let tall = Ticks::of((0.0, 100.0), 4);
        assert_eq!(lane_ticks((0.0, 100.0), 4.5 * VALUE_SPACING), tall);
    }
}
