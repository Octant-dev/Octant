//! # Plot Channels Made Ready
//!
//! A plot's channels as they are drawn: each with its display, the points of
//! its trace over the visible time at the plot's width, its source's offset,
//! the alerts on it and the part it has when two flights are compared; and what
//! a legend reads of a channel: its value under the pointer, else at cursor A,
//! else at the end of what shows.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/prepared.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`prepare`] | fn | makes a plot's channels ready, and says which are not loaded |
//! | [`Prepared`] | struct | one channel, ready to draw |
//! | [`MissingChannel`] | struct | a channel of the plot that is not loaded |
//! | [`Reads`] | struct | when a legend reads: the pointer, the cursors, the end of what shows |
//! | [`legend_value`], [`legend_reading`] | fn | what a channel has at that time, as text and as a value |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`], [`PlotView`]; [`align`] (the traces, at the times shown); [`super::role`]; [`super::text`] |
//! | Used by | [`super::overlay`] and [`super::grouped`], and all they draw with; [`super::selection`] (the values) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::legend::NO_DATA;
use super::role::{Role, Roles};
use super::text;
use crate::state::alerts::Alert;
use crate::state::views::PlotView;
use crate::state::{align, AppState, ChannelDisplay, CursorId, Cursors};
use crate::theme;
use crate::ui::traces;
use eframe::egui;
use octant_origin::{lod, Channel, TimeWindow, Timestamp};

/// One channel ready to draw.
pub(super) struct Prepared<'a> {
    /// The channel.
    pub(super) channel: &'a Channel,
    /// How it is displayed.
    pub(super) display: &'a ChannelDisplay,
    /// Whether this plot hides it.
    pub(super) hidden: bool,
    /// The decimated points of the visible range, in the views' times.
    pub(super) trace: lod::VisibleTrace,
    /// How far the views show its source from its own times, in nanoseconds.
    pub(super) offset: i64,
    /// When it was outside its limits, in the range shown.
    pub(super) alerts: Vec<Alert<'a>>,
    /// What it stands for in this plot.
    pub(super) role: Role<'a>,
    /// What it is called in this plot.
    pub(super) name: String,
}

impl Prepared<'_> {
    /// Returns the color it is drawn in.
    pub(super) fn color(&self, palette: &theme::Palette) -> egui::Color32 {
        self.role.color(self.display, palette)
    }

    /// Returns the channel's limits and range: the user's, else the source's.
    pub(super) fn limits(&self) -> crate::state::limits::LimitSet {
        self.display
            .limits
            .unwrap_or_else(|| crate::state::limits::LimitSet::of_meta(self.channel.meta()))
    }

    /// Returns whether the channel has a value at `at`, a time of the views.
    pub(super) fn has_value_at(&self, at: Timestamp) -> bool {
        self.channel.has_value_at(align::to_own(at, self.offset))
    }

    /// Returns the sample at or before `at`, a time of the views, with its
    /// time in the views'.
    pub(super) fn value_at_or_before(
        &self,
        at: Timestamp,
    ) -> Option<(Timestamp, octant_origin::Value<'_>)> {
        self.channel
            .value_at_or_before(align::to_own(at, self.offset))
            .map(|(time, value)| (align::to_view(time, self.offset), value))
    }

    /// Returns the source's own time at `at`, a time of the views.
    pub(super) fn own_time(&self, at: Timestamp) -> Timestamp {
        align::to_own(at, self.offset)
    }
}

/// What a legend reads its values at: the hover time when there is one, else
/// cursor A, else the last sample in view.
#[derive(Clone, Copy)]
pub(crate) struct Reads<'a> {
    /// The hover time, if any.
    pub(crate) hover: Option<Timestamp>,
    /// The plot's cursors.
    pub(crate) cursors: &'a Cursors,
    /// The end of the visible range.
    pub(crate) visible_end: Timestamp,
}

/// Returns a channel's legend value, without its unit, and whether it is one: at
/// the hover time and at cursor A the rule is the hover box's, `no data` inside
/// a gap, before the first sample and after the last; at the end, nothing before
/// the first sample reads as an em dash.
pub(crate) fn legend_reading(
    (channel, offset_ns): (&Channel, i64),
    reads: &Reads<'_>,
) -> (String, bool) {
    let marked = reads.hover.or_else(|| reads.cursors.get(CursorId::A));
    let at = align::to_own(marked.unwrap_or(reads.visible_end), offset_ns);
    if marked.is_some() && !channel.has_value_at(at) {
        return (NO_DATA.to_owned(), false);
    }
    match channel.value_at_or_before(at) {
        Some((_, value)) => (text::value_text(value), true),
        None => ("\u{2014}".to_owned(), false),
    }
}

/// Returns a channel's legend value, as [`legend_reading`] does; a number
/// carries the channel's unit.
pub(crate) fn legend_value(channel: (&Channel, i64), reads: &Reads<'_>) -> String {
    let (mut line, measured) = legend_reading(channel, reads);
    if let Some(unit) = channel.0.unit().filter(|_| measured) {
        line.push(' ');
        line.push_str(unit);
    }
    line
}

/// A channel a plot holds that is not loaded, with the name its legend and
/// its row show: the id, a dash and `missing`, with the reason when one is
/// known.
pub(super) struct MissingChannel {
    /// What the legend and the rows say of it.
    pub(super) name: String,
}

/// Returns the plot's loaded channels ready to draw (each with its decimated
/// points for `pixels` columns of `window`) and the ids of those it holds but
/// that are not loaded, once the recordings have finished loading (before that
/// they may only be on their way).
pub(super) fn prepare<'a>(
    kept: &traces::KeptTraces,
    state: &'a AppState,
    plot: &'a PlotView,
    window: &TimeWindow,
    pixels: usize,
) -> (Vec<Prepared<'a>>, Vec<MissingChannel>) {
    let mut found = Vec::new();
    let mut missing: Vec<MissingChannel> = Vec::new();
    let roles = Roles::new(state, plot);
    let names = state.names_among(&plot.channels);
    let loading = !state.opening().is_empty();
    for id in &plot.channels {
        match (state.channel(id), state.display(id)) {
            (Some(channel), Some(display)) if channel.is_numeric() => {
                found.push((
                    channel,
                    display,
                    plot.hidden.contains(id),
                    state.offset_of(id),
                ));
            }
            (None, _) if !loading => missing.push(MissingChannel {
                name: format!("{} \u{2014} {}", id.as_str(), state.missing_text(id)),
            }),
            _ => {}
        }
    }
    let channels: Vec<traces::Asked<'_>> = found
        .iter()
        .map(|(channel, _, _, offset)| traces::Asked {
            channel,
            offset_ns: *offset,
            live: state.live_id_of(channel.id()),
        })
        .collect();
    let traces = kept.visible_points(&channels, window.visible(), pixels);
    let prepared = found
        .into_iter()
        .zip(traces)
        .map(|((channel, display, hidden, offset), trace)| Prepared {
            channel,
            display,
            hidden,
            trace,
            offset,
            alerts: state
                .alerts()
                .within(channel.id(), &align::own_range(window.visible(), offset))
                .collect(),
            role: roles.of(channel.id()),
            name: roles.name(channel, &names),
        })
        .collect();
    (prepared, missing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::views::plot::scale::TimeScale;
    use crate::ui::views::plot::testing::{at, prepared, pressure, with_holes};

    /// What a legend reads at `hover`, at the cursors or at `visible_end`.
    fn reads(hover: Option<Timestamp>, cursors: &Cursors, visible_end: Timestamp) -> Reads<'_> {
        Reads {
            hover,
            cursors,
            visible_end,
        }
    }

    #[test]
    fn the_legend_value_is_at_the_hover_then_at_a_then_the_last_visible_sample() {
        let extent = at(-10)..=at(10);
        let mut cursors = Cursors::default();
        let channel = pressure();
        assert_eq!(
            legend_value((&channel, 0), &reads(None, &cursors, at(2))),
            "4.000 bar",
            "the last visible sample"
        );
        cursors.set(CursorId::A, at(1), &extent);
        assert_eq!(
            legend_value((&channel, 0), &reads(None, &cursors, at(2))),
            "2.500 bar"
        );
        assert_eq!(
            legend_value((&channel, 0), &reads(Some(at(0)), &cursors, at(2))),
            "1.000 bar",
            "the hover wins"
        );
        assert_eq!(
            legend_value((&channel, 0), &reads(Some(at(-5)), &cursors, at(2))),
            "no data",
            "before the first sample, at the hover"
        );
        cursors.set(CursorId::A, at(-5), &extent);
        assert_eq!(
            legend_value((&channel, 0), &reads(None, &cursors, at(2))),
            "no data",
            "before the first sample, at a cursor"
        );
        cursors.set(CursorId::A, at(7), &extent);
        assert_eq!(
            legend_value((&channel, 0), &reads(None, &cursors, at(2))),
            "no data",
            "after the last sample, at a cursor"
        );
        let gapped = with_holes("a/g", &[(20, 60)]);
        let whole = at(0)..=at(100);
        cursors.set(CursorId::A, at(5), &whole);
        assert_eq!(
            legend_value((&gapped, 0), &reads(None, &cursors, at(99))),
            "5.000"
        );
        cursors.set(CursorId::A, at(40), &whole);
        assert_eq!(
            legend_value((&gapped, 0), &reads(None, &cursors, at(99))),
            "no data",
            "inside a gap, at a cursor"
        );
    }

    #[test]
    fn a_source_with_an_offset_draws_its_first_sample_that_much_to_the_right() {
        let channel = pressure();
        let display = ChannelDisplay::new(0);
        let range = at(-50)..=at(150);
        let (plain, moved) = (
            prepared(&channel, &display, 0, &range),
            prepared(&channel, &display, 5, &range),
        );
        let time = TimeScale::new(at(0)..=at(20), egui::Rangef::new(0.0, 400.0));
        let first = |item: &Prepared<'_>| time.x_of(item.trace.points[0].time);
        assert!(
            (first(&moved) - first(&plain) - (time.x_of(at(5)) - time.x_of(at(0)))).abs() < 1e-3
        );
        assert_eq!(moved.trace.points[0].time, at(5));
        assert_eq!(
            moved.trace.points[0].first.to_bits(),
            plain.trace.points[0].first.to_bits()
        );
    }
}
