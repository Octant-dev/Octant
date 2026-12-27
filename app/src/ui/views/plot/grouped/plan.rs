//! # Plan of a Plot in Lanes
//!
//! What a plot in lanes is made of and where all of it goes, worked out before
//! anything is drawn.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/grouped/plan.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Plan`] | struct | the channels made ready, the lanes, the legend column and the bands; [`Plan::of`] works it out |
//! | [`Plan::left_out`] | fn | the channels a panel too low has no place for |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::lanes`], [`super::space`]; [`crate::ui::views::plot::prepared`]; [`super::entries`], [`super::titles`] (the room of the names) |
//! | Used by | [`super`], [`super::entries`], [`super::titles`], [`super::number`], [`super::absent`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::lanes::{curves, lane_ticks, lanes_of, Lane};
use super::space::{
    columns, geometry, legend_lines, Columns, Geometry, Room, Wants, COLUMN_SHARE, RIGHT_GUTTER,
    ROW,
};
use super::{entries, titles, LEVEL_TEXT};
use crate::state::grouping::LaneKind;
use crate::state::views::{PlotView, RowStyle};
use crate::state::{AppState, ViewId};
use crate::ui::traces;
use crate::ui::views::plot::legend::legend_fonts;
use crate::ui::views::plot::prepared::{legend_value, prepare, Prepared, Reads};
use crate::ui::views::plot::scale::TimeScale;
use crate::ui::views::plot::{axes, panel, rows};
use crate::ui::widgets::line::text_width;
use crate::ui::widgets::steady;
use eframe::egui;
use octant_origin::{ChannelId, TimeWindow};

/// What a plot in lanes is made of, and where it goes.
pub(super) struct Plan<'a> {
    /// The plot.
    pub(super) plot: &'a PlotView,
    /// The panel's area.
    pub(super) area: egui::Rect,
    /// The plot's loaded channels, with their traces.
    pub(super) prepared: Vec<Prepared<'a>>,
    /// The `id — missing` text of each channel the plot holds that is not loaded.
    pub(super) missing: Vec<String>,
    /// The lanes.
    pub(super) lanes: Vec<Lane>,
    /// Whether the plot holds channels from more than one source.
    pub(super) sources: bool,
    /// The legend column.
    pub(super) columns: Columns,
    /// The lanes' bands, and after them that of the missing channels.
    pub(super) geometry: Geometry,
}

impl<'a> Plan<'a> {
    /// Works out the plan of `plot`, which `view` shows in `area` for the time
    /// `window`. The legend reads its values at the hover, which is known only
    /// once the lanes' area is: that of the last frame (kept in egui's memory)
    /// stands in for it, so the value column is sized for what it will show.
    pub(super) fn of(
        ui: &egui::Ui,
        (area, view): (egui::Rect, ViewId),
        (plot, state): (&'a PlotView, &'a AppState),
        window: &TimeWindow,
    ) -> Self {
        let last_body = ui.id().with(("lanes_body", view));
        let own = ui
            .data(|data| data.get_temp::<egui::Rect>(last_body))
            .zip(ui.ctx().pointer_hover_pos())
            .filter(|(body, pos)| body.contains(*pos))
            .map(|(body, pos)| {
                TimeScale::new(window.visible().clone(), body.x_range()).time_of(pos.x)
            });
        let reads = Reads {
            hover: panel::peek_hover(ui, state, view, own),
            cursors: state.cursors_for(view),
            visible_end: *window.visible().end(),
        };
        let kept = traces::kept_traces(ui.ctx(), view);
        let (prepared, missing) = prepare(&kept, state, plot, window, provisional_pixels(area));
        let follows = state.plot_follows(view).then(|| window.visible().clone());
        let lanes = lanes_of(ui.ctx(), (view, plot), &prepared, follows.as_ref());
        let (rooms, deepest) = rooms(plot, &lanes, missing.len());
        let mut sources = plot.channels.iter().map(ChannelId::source);
        let first = sources.next();
        let mut plan = Self {
            plot,
            area,
            prepared,
            missing: missing.into_iter().map(|missing| missing.name).collect(),
            lanes,
            sources: sources.any(|source| Some(source) != first),
            columns: columns(area.left(), area.width(), Wants::default()),
            geometry: geometry(area, 0.0, (&rooms, deepest)),
        };
        // The heights of the bands do not depend on the column, so its labels
        // are known before it is sized.
        let wants = plan.wants(ui, &reads, value_memory(ui.id(), (view, plot)));
        plan.columns = columns(area.left(), area.width(), wants);
        plan.geometry = geometry(area, plan.columns.width, (&rooms, deepest));
        ui.data_mut(|data| data.insert_temp(last_body, plan.geometry.body));
        plan
    }

    /// Returns the channels of `lane`.
    pub(super) fn members<'p>(
        &'p self,
        lane: &'p Lane,
    ) -> impl Iterator<Item = &'p Prepared<'a>> + Clone {
        lane.members.iter().map(|index| &self.prepared[*index])
    }

    /// Returns each lane that has a place, with its band.
    pub(super) fn placed(&self) -> impl Iterator<Item = (&Lane, egui::Rect)> {
        self.lanes.iter().zip(self.geometry.bands.iter().copied())
    }

    /// Returns what the parts of the legend column want. The widest value is
    /// kept in `memory`, and so is the axis.
    fn wants(&self, ui: &egui::Ui, reads: &Reads<'_>, memory: egui::Id) -> Wants {
        let painter = ui.painter();
        let legend = self.plot.legend;
        let value = if legend.values {
            // Never narrower than the widest seen in this plot, so the column
            // does not twitch under the hover.
            let now = self.widest_value(painter, reads);
            ui.data_mut(|data| {
                let seen = data.get_temp_mut_or(memory, 0.0_f32);
                *seen = seen.max(now);
                seen.ceil()
            })
        } else {
            0.0
        };
        let axis = self.widest_label(painter).ceil();
        Wants {
            name: self.widest_name(painter, value).ceil(),
            value,
            axis: steady::settled(ui.ctx(), memory.with("axis"), axis),
            unmarked: self.plot.stacking.by_channel(),
        }
    }

    /// Returns how wide the widest value of the legend is now.
    fn widest_value(&self, painter: &egui::Painter, reads: &Reads<'_>) -> f32 {
        let (_, font) = legend_fonts();
        let by_channel = self.plot.stacking.by_channel();
        let widths = self.lanes.iter().flat_map(|lane| {
            let (alone, numbers) = (lane.members.len() == 1, lane.room() == Room::Share);
            self.members(lane).map(move |item| {
                if by_channel && numbers {
                    titles::reading(item, alone, reads)
                } else {
                    legend_value((item.channel, item.offset), reads)
                }
            })
        });
        widths
            .map(|text| text_width(painter, &text, &font))
            .fold(0.0, f32::max)
    }

    /// Returns the room the names take, beside values `value` wide.
    fn widest_name(&self, painter: &egui::Painter, value: f32) -> f32 {
        let legend = self.plot.legend;
        // The values of a lane by channel stand under its title, in the names'
        // room.
        let name = if self.plot.stacking.by_channel() && (legend.names || legend.values) {
            titles::room(painter, self, value)
        } else if legend.names {
            entries::room(painter, self)
        } else {
            0.0
        };
        if !legend.names {
            return name;
        }
        let (font, _) = legend_fonts();
        let missing = self.missing.iter();
        missing
            .map(|text| text_width(painter, text, &font))
            .fold(name, f32::max)
    }

    /// Returns how wide the widest label of the axes is: a tick of a number lane
    /// at the height it has, or a level of a steps row.
    fn widest_label(&self, painter: &egui::Painter) -> f32 {
        let font = egui::FontId::monospace(LEVEL_TEXT);
        let widths = self.placed().map(|(lane, band)| match lane.kind {
            LaneKind::Unit(_) => {
                let ticks = lane_ticks(lane.range, curves(&band).span());
                axes::widest_value(painter, &ticks)
            }
            LaneKind::OnOff | LaneKind::State if self.plot.rows == RowStyle::Steps => self
                .members(lane)
                .flat_map(|item| rows::level_labels(item.channel))
                .map(|label| text_width(painter, &label, &font))
                .fold(0.0, f32::max),
            LaneKind::OnOff | LaneKind::State => 0.0,
        });
        widths.fold(0.0, f32::max)
    }

    /// Returns the names of the channels that a panel too low has no row, no lane
    /// and no line of a legend for: of the missing ones, those after the first
    /// `shown`.
    pub(super) fn left_out(&self, shown: usize) -> Vec<&str> {
        let bands = self.geometry.bands.iter().map(Some);
        let bands = bands.chain(std::iter::repeat(None));
        let hidden = self.lanes.iter().zip(bands).flat_map(|(lane, band)| {
            let shown = match (band, &lane.kind) {
                (None, _) => 0,
                (Some(_), LaneKind::Unit(_)) if lane.title.is_some() => lane.members.len(),
                // A lane with a second line counts there what it leaves out.
                (Some(band), LaneKind::Unit(_)) => {
                    match legend_lines(band.height(), lane.members.len()) {
                        (_, _, 1) => 1,
                        _ => lane.members.len(),
                    }
                }
                (Some(band), LaneKind::OnOff | LaneKind::State) => {
                    lane.rows(*band, self.geometry.pad).len()
                }
            };
            self.members(lane).skip(shown)
        });
        let missing = self.missing.iter().skip(shown).map(String::as_str);
        hidden
            .map(|item| item.channel.label())
            .chain(missing)
            .collect()
    }
}

/// Returns how many columns the traces are made for: the width the lanes will
/// have, near enough before the legend column is known.
fn provisional_pixels(area: egui::Rect) -> usize {
    let left = area.left() + area.width() * COLUMN_SHARE / 2.0;
    let right = (area.right() - RIGHT_GUTTER).max(area.left() + 1.0);
    // A plot is at most a few thousand points wide.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let pixels = (right - left).ceil().max(1.0) as usize;
    pixels
}

/// Returns what each of `lanes` needs of the height, and last the `missing`
/// channels; and how many lines the legend of a number lane does.
fn rooms(plot: &PlotView, lanes: &[Lane], missing: usize) -> (Vec<Room>, usize) {
    let mut rooms: Vec<Room> = lanes.iter().map(Lane::room).collect();
    if missing > 0 {
        rooms.push(Room::Rows(missing as f32 * ROW));
    }
    // An entry, and where several channels share a lane the count of the others;
    // by channel, a title and the values under it.
    let numbers = lanes.iter().filter(|lane| lane.room() == Room::Share);
    let deepest = numbers.map(|lane| match lane.title {
        Some(_) => 1 + usize::from(plot.legend.names),
        None => lane.members.len().min(2),
    });
    (rooms, deepest.max().unwrap_or(1))
}

/// Returns where the widest legend value of a plot is remembered: keyed by its
/// channels, in order, and by whether it is by channel, which writes them
/// otherwise; so swapping one for another starts over.
fn value_memory(base: egui::Id, (view, plot): (ViewId, &PlotView)) -> egui::Id {
    let by_channel = plot.stacking.by_channel();
    base.with(("legend_values", view, by_channel, &plot.channels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::views::Stacking;

    #[test]
    fn the_value_memory_is_keyed_by_the_channels_not_their_count() {
        let ids = |names: &[&str]| -> Vec<ChannelId> {
            names.iter().map(|n| ChannelId::parse(n).unwrap()).collect()
        };
        let base = egui::Id::new("plot");
        let plot = |names: &[&str], stacking| PlotView {
            channels: ids(names),
            stacking,
            ..PlotView::default()
        };
        let (one, other) = (["s/x", "s/y"], ["s/x", "s/z"]);
        let lanes = |names: &[&str]| plot(names, Stacking::Lanes);
        let a = value_memory(base, (ViewId(1), &lanes(&one)));
        let b = value_memory(base, (ViewId(1), &lanes(&other)));
        assert_ne!(a, b, "the same count, another channel");
        assert_eq!(a, value_memory(base, (ViewId(1), &lanes(&one))));
        assert_ne!(a, value_memory(base, (ViewId(2), &lanes(&one))));
        let by_channel = plot(&one, Stacking::Channels);
        assert_ne!(a, value_memory(base, (ViewId(1), &by_channel)));
    }
}
