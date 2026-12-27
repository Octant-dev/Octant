//! # Traces
//!
//! The points of the channels a drawing shows, chosen together: a live channel
//! keeps the columns its points are read from between the frames, and many
//! channels are read on several threads.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/traces.rs` | UI | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Asked`] | struct | a channel to draw: its offset, and its connection while it is live |
//! | [`KeptTraces`] | struct | the columns of the live channels one view draws, kept from one frame to the next ([`octant_origin::kept`]); [`KeptTraces::visible_points`]: the points of several channels over one range, on several threads when there is much to read |
//! | [`trace_extent`], [`small_trace`] | fn | the least and the greatest value of a trace, and its lines in a box: the small traces of the Sources panel and of the overview |
//! | [`kept_traces`] | fn | the kept columns of one drawing, in egui's memory |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::state::align`] (one channel's points at its offset); [`crate::parallel`]; `octant_origin::kept` |
//! | Used by | the plots ([`crate::ui::views::plot`]), the overview, the small traces of the Sources panel |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

#[cfg(test)]
use crate::state::align;
use crate::state::align::{in_view_times, own_range, visible_points};
use crate::state::LiveId;
use eframe::egui;
use octant_origin::kept::KeptColumns;
use octant_origin::lod::VisibleTrace;
use octant_origin::{Channel, ChannelId, TimeRange, Timestamp};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// The fewest columns to read, of all channels together, that are read on
/// several threads. One thread reads them in two to three milliseconds, which
/// is about what it takes to start the others once the system has put the
/// processor's idle cores to rest, as it does under a window that draws sixty
/// frames a second.
const PARALLEL_COLUMNS: usize = 8_000;

/// A channel to draw.
#[derive(Clone, Copy)]
pub(crate) struct Asked<'a> {
    /// The channel.
    pub(crate) channel: &'a Channel,
    /// The offset of its source.
    pub(crate) offset_ns: i64,
    /// The connection that feeds it, for a live source's channel. Its columns
    /// are kept: under one connection a channel only grows and is only
    /// trimmed, while a file's or a difference's may be replaced whole.
    pub(crate) live: Option<LiveId>,
}

/// The columns kept for one channel, with the connection they came from.
type Kept = (Option<LiveId>, KeptColumns);

/// The columns of the live channels one view draws, kept between its frames.
#[derive(Debug, Default)]
pub(crate) struct KeptTraces(Mutex<HashMap<ChannelId, Kept>>);

impl KeptTraces {
    /// Returns [`visible_points`] of each channel of `channels`, in their
    /// order; those of live channels on columns that stay in place while the
    /// range moves. Columns of channels not asked for are forgotten.
    pub(crate) fn visible_points(
        &self,
        channels: &[Asked<'_>],
        visible: &TimeRange,
        pixels: usize,
    ) -> Vec<VisibleTrace> {
        let mut store = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let work: Vec<(Asked<'_>, Mutex<Kept>)> = channels
            .iter()
            .map(|asked| {
                let kept = store
                    .remove(asked.channel.id())
                    .filter(|(live, _)| *live == asked.live)
                    .unwrap_or_else(|| (asked.live, KeptColumns::default()));
                (*asked, Mutex::new(kept))
            })
            .collect();
        let traces = visible_points_of_all(&work, visible, pixels);
        store.clear();
        for (asked, kept) in work {
            if asked.live.is_some() {
                let kept = kept.into_inner().unwrap_or_else(PoisonError::into_inner);
                store.insert(asked.channel.id().clone(), kept);
            }
        }
        traces
    }
}

/// Returns the columns kept for the drawing called `name`. They are only a
/// quicker way to the same points, so they live in egui's memory, not in the
/// state.
pub(crate) fn kept_traces(
    ctx: &egui::Context,
    name: impl std::hash::Hash + std::fmt::Debug,
) -> Arc<KeptTraces> {
    let id = egui::Id::new("kept_traces").with(name);
    ctx.data_mut(|data| data.get_temp_mut_or_default::<Arc<KeptTraces>>(id).clone())
}

/// Returns the points of one channel to draw, from its kept columns when it is
/// live.
fn points_of(
    (asked, kept): &(Asked<'_>, Mutex<Kept>),
    visible: &TimeRange,
    pixels: usize,
) -> VisibleTrace {
    let Asked {
        channel, offset_ns, ..
    } = *asked;
    if asked.live.is_none() {
        return visible_points(channel, offset_ns, visible, pixels);
    }
    #[cfg(test)]
    let begun = std::time::Instant::now();
    let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
    let trace = kept
        .1
        .visible_points(channel, &own_range(visible, offset_ns), pixels);
    let trace = in_view_times(trace, offset_ns);
    #[cfg(test)]
    align::counting::add(trace.points.len(), begun.elapsed());
    trace
}

/// Returns how many columns [`points_of`] would read of all of `work`.
fn columns_to_read(work: &[(Asked<'_>, Mutex<Kept>)], visible: &TimeRange, pixels: usize) -> usize {
    let of_one = |(asked, kept): &(Asked<'_>, Mutex<Kept>)| {
        let range = own_range(visible, asked.offset_ns);
        let kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.1.columns_to_read(asked.channel, &range, pixels)
    };
    work.iter().map(of_one).sum()
}

/// Returns [`points_of`] each of `work`, in their order.
fn visible_points_of_all(
    work: &[(Asked<'_>, Mutex<Kept>)],
    visible: &TimeRange,
    pixels: usize,
) -> Vec<VisibleTrace> {
    if work.len() < 2 || columns_to_read(work, visible, pixels) < PARALLEL_COLUMNS {
        return work
            .iter()
            .map(|one| points_of(one, visible, pixels))
            .collect();
    }
    #[cfg(test)]
    let (begun, earlier) = (std::time::Instant::now(), align::counting::counted());
    let traces = crate::parallel::map(work, |one| points_of(one, visible, pixels));
    // The other threads counted for themselves: what this one waited, and
    // every point, is what the frame paid.
    #[cfg(test)]
    {
        let _ = align::counting::counted();
        let points: usize = traces.iter().map(|trace| trace.points.len()).sum();
        align::counting::restore(earlier);
        align::counting::add(points, begun.elapsed());
    }
    traces
}

/// The smallest and the largest value of `trace`; `None` when it has none.
pub(crate) fn trace_extent(trace: &VisibleTrace) -> Option<(f64, f64)> {
    let points = trace.points.iter();
    points
        .filter(|point| point.min.is_finite() && point.max.is_finite())
        .map(|point| (point.min, point.max))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// Returns the lines of `trace` over the time from `start` to `end` in
/// `rect`, one for each stretch without a gap: with `low` at the bottom and
/// `high` at the top; when they are the same, it lies in the middle.
pub(crate) fn small_trace(
    trace: &VisibleTrace,
    rect: egui::Rect,
    (start, end): (Timestamp, Timestamp),
    (low, high): (f64, f64),
) -> Vec<Vec<egui::Pos2>> {
    let length = (end.as_nanos() as f64 - start.as_nanos() as f64).max(1.0);
    // Shares from 0 to 1: `f32` places them within a pixel.
    #[allow(clippy::cast_possible_truncation)]
    let at = |time: Timestamp, value: f64| {
        let along = (time.as_nanos() as f64 - start.as_nanos() as f64) / length;
        let up = if high > low {
            ((value - low) / (high - low)).clamp(0.0, 1.0)
        } else {
            0.5
        };
        egui::pos2(
            rect.left() + along.clamp(0.0, 1.0) as f32 * rect.width(),
            rect.bottom() - up as f32 * rect.height(),
        )
    };
    let mut lines = Vec::new();
    let mut line: Vec<egui::Pos2> = Vec::with_capacity(trace.points.len() * 2);
    let mut breaks = trace.breaks.iter().peekable();
    for (index, point) in trace.points.iter().enumerate() {
        if breaks.next_if(|at| **at <= index).is_some() {
            lines.push(std::mem::take(&mut line));
        }
        if !(point.min.is_finite() && point.max.is_finite()) {
            continue;
        }
        let (low, high) = (at(point.time, point.min), at(point.time, point.max));
        // The nearer extreme first, so that a slope is not drawn as a zigzag.
        let from = line.last().map_or(low.y, |last: &egui::Pos2| last.y);
        let (near, far) = if (from - low.y).abs() <= (from - high.y).abs() {
            (low, high)
        } else {
            (high, low)
        };
        line.push(near);
        if point.max > point.min {
            line.push(far);
        }
    }
    lines.push(line);
    lines.retain(|line| line.len() > 1);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use octant_origin::Timestamp;

    fn at(nanos: i64) -> Timestamp {
        Timestamp::from_nanos(nanos)
    }

    #[test]
    fn the_points_of_many_channels_are_those_of_each_in_their_order() {
        let channels: Vec<Channel> = (0..6_i32)
            .map(|c| {
                let id = octant_origin::ChannelId::parse(&format!("a/c{c}")).unwrap();
                let samples = (0..60_000_i64)
                    .map(|n| (at(n * 1_000), f64::from(c) + (n as f64 / 500.0).sin()));
                Channel::float(id, samples)
            })
            .collect();
        let visible = at(5_000_000)..=at(50_000_000);
        for shown in [1, 3, 6] {
            let asked: Vec<Asked<'_>> = (channels.iter().take(shown).zip(0..))
                .map(|(channel, offset_ns)| Asked {
                    channel,
                    offset_ns,
                    live: None,
                })
                .collect();
            let expected: Vec<VisibleTrace> = asked
                .iter()
                .map(|asked| visible_points(asked.channel, asked.offset_ns, &visible, 300))
                .collect();
            let _ = align::counting::counted();
            let kept = KeptTraces::default();
            assert_eq!(kept.visible_points(&asked, &visible, 300), expected);
            let points: usize = expected.iter().map(|trace| trace.points.len()).sum();
            assert_eq!(
                align::counting::counted().points,
                points as u64,
                "{shown} channels"
            );
        }
    }

    #[test]
    fn live_channels_already_drawn_are_little_to_read() {
        let samples = (0..200_000_i64).map(|n| (at(n * 1_000), n as f64));
        let channel = Channel::float(ChannelId::parse("a/c").unwrap(), samples);
        let work = |live| {
            let asked = Asked {
                channel: &channel,
                offset_ns: 0,
                live,
            };
            let one = |_| (asked, Mutex::new((live, KeptColumns::default())));
            (0..8).map(one).collect::<Vec<_>>()
        };
        let live = work(Some(LiveId(1)));
        let visible = at(0)..=at(100_000_000);
        assert!(columns_to_read(&live, &visible, 1_000) >= PARALLEL_COLUMNS);
        let _ = visible_points_of_all(&live, &visible, 1_000);
        let on = at(1_000_000)..=at(101_000_000);
        let to_read = columns_to_read(&live, &on, 1_000);
        assert!(to_read < 200, "{to_read} columns of a range moved by 1 %");

        let of_files = work(None);
        let _ = visible_points_of_all(&of_files, &visible, 1_000);
        assert!(columns_to_read(&of_files, &on, 1_000) >= PARALLEL_COLUMNS);
    }

    #[test]
    fn the_columns_of_another_connection_are_not_used() {
        let channel = |bent: f64| {
            let samples = (0..60_000_i64).map(|n| (at(n * 1_000), (n as f64 / bent).sin()));
            Channel::float(ChannelId::parse("a/c").unwrap(), samples)
        };
        let (before, after) = (channel(500.0), channel(90.0));
        let visible = at(5_000_000)..=at(50_000_000);
        let ask = |channel, id| {
            [Asked {
                channel,
                offset_ns: 0,
                live: Some(LiveId(id)),
            }]
        };
        let kept = KeptTraces::default();
        let first = kept.visible_points(&ask(&before, 1), &visible, 300);
        assert_eq!(
            kept.visible_points(&ask(&before, 1), &visible, 300),
            first,
            "the same, from the kept columns"
        );
        let new = KeptTraces::default().visible_points(&ask(&after, 2), &visible, 300);
        assert_ne!(first, new);
        assert_eq!(kept.visible_points(&ask(&after, 2), &visible, 300), new);
    }

    #[test]
    fn a_small_trace_fills_its_box_and_a_constant_one_lies_in_the_middle() {
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(40.0, 10.0));
        let range = (at(0), at(100));
        let line = |values: [f64; 3]| {
            let id = ChannelId::parse("a/b").unwrap();
            let times = [0, 50, 100].map(at);
            let channel = Channel::float(id, times.into_iter().zip(values));
            let trace = visible_points(&channel, 0, &(range.0..=range.1), 44);
            let extent = trace_extent(&trace).unwrap();
            small_trace(&trace, rect, range, extent).concat()
        };
        let rising = line([1.0, 2.0, 3.0]);
        assert_eq!(rising.first(), Some(&rect.left_bottom()));
        assert_eq!(rising.last(), Some(&rect.right_top()));
        assert!(line([4.0, 4.0, 4.0])
            .iter()
            .all(|point| (point.y - 25.0).abs() < 1e-4));
        assert_eq!(line([1.0, f64::NAN, 3.0]).len(), 2, "no value, no point");
    }
}
