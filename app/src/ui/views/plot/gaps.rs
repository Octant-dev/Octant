//! # Plot Gaps
//!
//! The stretches of a plot's area where nothing it draws has data, hatched and
//! named `no data`: found as the intersection of the gaps of every channel
//! drawn there, with work bounded by the pixels and not by the number of gaps.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/gaps.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`shade_gaps`] | fn | hatches the stretches where every channel drawn in an area has a gap |
//! | [`shared_gaps`] | fn | finds them: the intersection of the channels' gaps |
//! | [`no_data`] | fn | the hatch, which the rows use too |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Prepared`], [`Frame`]; [`align`] (a source's gaps, at the times shown); [`super::paint`] |
//! | Used by | [`super::overlay`], [`super::grouped`]; [`super::rows`] (the hatch) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::frame::Frame;
use super::legend::NO_DATA;
use super::paint::tint;
use super::prepared::Prepared;
use crate::state::align;
use crate::theme;
use eframe::egui;
use octant_origin::{TimeRange, Timestamp};

/// Returns the stretches of `visible` where every one of `gaps` (one sorted
/// list per channel) has a gap: the intersection of their interior gaps. No
/// channel, or a channel with no gap there, leaves none. Gaps that start less
/// than `pixel` nanoseconds after the one before are joined as they are
/// collected, so the work after that is bounded by the pixels, not by the
/// number of gaps in view.
pub(super) fn shared_gaps(
    gaps: &[&[(Timestamp, Timestamp)]],
    visible: &TimeRange,
    pixel: i64,
) -> Vec<(Timestamp, Timestamp)> {
    let (start, end) = (*visible.start(), *visible.end());
    let within = |list: &[(Timestamp, Timestamp)]| -> Vec<(Timestamp, Timestamp)> {
        let from = list.partition_point(|(_, to)| *to <= start);
        list[from..]
            .iter()
            .take_while(|(from, _)| *from < end)
            .map(|(from, to)| ((*from).max(start), (*to).min(end)))
            .fold(Vec::new(), |mut joined, (from, to)| {
                match joined.last_mut() {
                    Some((_, last)) if from.as_nanos().saturating_sub(last.as_nanos()) < pixel => {
                        *last = (*last).max(to);
                    }
                    _ => joined.push((from, to)),
                }
                joined
            })
    };
    let mut lists = gaps.iter().map(|list| within(list));
    let Some(mut shared) = lists.next() else {
        return Vec::new();
    };
    for next in lists {
        let mut both = Vec::new();
        let (mut a, mut b) = (0, 0);
        while a < shared.len() && b < next.len() {
            let from = shared[a].0.max(next[b].0);
            let to = shared[a].1.min(next[b].1);
            if from < to {
                both.push((from, to));
            }
            if shared[a].1 < next[b].1 {
                a += 1;
            } else {
                b += 1;
            }
        }
        shared = both;
    }
    shared
}

/// Shades, under the traces, the stretches where every channel of `items`
/// (those not hidden) has a gap, with the `no data` hatch the rows use. A
/// stretch narrower than a point is left out; where only some channels have
/// a gap, their lines break and nothing is shaded.
pub(super) fn shade_gaps(painter: &egui::Painter, frame: &Frame<'_>, items: &[&Prepared<'_>]) {
    let visible = frame.time.visible();
    // The channels of one source have the same gaps, thousands of them when a
    // device sends in clumps: each list is walked once.
    let mut different: Vec<(&Prepared<'_>, &[(Timestamp, Timestamp)])> = Vec::new();
    for item in items.iter().filter(|item| !item.hidden) {
        let gaps = align::own_gaps_in(item.channel, item.offset, visible);
        if gaps.is_empty() {
            // One channel without a gap: nothing is shared.
            return;
        }
        let known =
            |(other, list): &(&Prepared<'_>, &[_])| other.offset == item.offset && *list == gaps;
        if !different.iter().any(known) {
            different.push((item, gaps));
        }
    }
    let owned: Vec<Vec<(Timestamp, Timestamp)>> = different
        .iter()
        .map(|(item, _)| align::gaps_in(item.channel, item.offset, visible))
        .collect();
    let lists: Vec<&[(Timestamp, Timestamp)]> = owned.iter().map(Vec::as_slice).collect();
    for (from, to) in shared_gaps(&lists, frame.time.visible(), frame.time.nanos_per_point()) {
        let (left, right) = (frame.time.x_of(from), frame.time.x_of(to));
        if right - left < 1.0 {
            continue;
        }
        let rect = egui::Rect::from_x_y_ranges(
            egui::Rangef::new(left, right).intersection(frame.rect.x_range()),
            frame.rect.y_range(),
        );
        no_data(painter, rect, true);
    }
}

/// Draws a hatched `no data` stretch in `rect`, so it never reads as false.
pub(super) fn no_data(painter: &egui::Painter, rect: egui::Rect, label: bool) {
    let palette = theme::active_palette(painter.ctx());
    let faint = egui::Stroke::new(1.0_f32, tint(palette.text_primary, 0.10));
    let clipped = painter.with_clip_rect(rect);
    let mut x = rect.left() - rect.height();
    while x < rect.right() {
        clipped.line_segment(
            [
                egui::pos2(x, rect.bottom()),
                egui::pos2(x + rect.height(), rect.top()),
            ],
            faint,
        );
        x += 6.0;
    }
    painter.rect_stroke(rect, theme::SMALL_RADIUS, faint, egui::StrokeKind::Inside);
    if label {
        let font = egui::FontId::monospace(9.0);
        let width = painter
            .layout_no_wrap(NO_DATA.to_owned(), font.clone(), palette.text_muted)
            .size()
            .x;
        if rect.width() > width + 8.0 {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                NO_DATA,
                font,
                palette.text_muted,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ChannelDisplay;
    use crate::ui::views::plot::testing::{self, at, prepared, with_holes};
    use crate::ui::views::plot::trace::draw_traces;
    use octant_origin::{lod, Channel, ChannelId};

    /// Paints `channels` over 0 to 99 s (see [`painted_in`]).
    fn painted(channels: &[&Channel]) -> (usize, usize) {
        painted_in(channels, &(at(0)..=at(99)))
    }

    /// Paints `channels` in one area over `range`, the shading, then each trace,
    /// and returns how many lines and rectangles that is: a piece of a trace is a
    /// line, and a shaded stretch has a rectangle around it.
    fn painted_in(channels: &[&Channel], range: &TimeRange) -> (usize, usize) {
        let displays: Vec<ChannelDisplay> = (0..channels.len()).map(ChannelDisplay::new).collect();
        let ready = |(channel, display)| prepared(channel, display, 0, range);
        let items: Vec<Prepared<'_>> = channels.iter().copied().zip(&displays).map(ready).collect();
        let items: Vec<&Prepared<'_>> = items.iter().collect();
        let shapes = testing::painted(range, |painter, frame| {
            shade_gaps(painter, frame, &items);
            draw_traces(painter, frame, &items, &theme::DARK, false);
        });
        let colors: Vec<egui::Color32> = displays
            .iter()
            .map(|display| theme::DARK.channel(display))
            .collect();
        // The hatch is also paths, but in a faint neutral: a piece of a trace is a
        // path in a channel's color.
        let line = |shape: &&egui::Shape| {
            matches!(shape, egui::Shape::Path(path)
                if matches!(path.stroke.color, egui::epaint::ColorMode::Solid(color) if colors.contains(&color)))
        };
        let rectangle = |shape: &&egui::Shape| matches!(shape, egui::Shape::Rect(_));
        (
            shapes.iter().filter(line).count(),
            shapes.iter().filter(rectangle).count(),
        )
    }

    #[test]
    fn a_gap_both_channels_share_breaks_both_lines_and_is_shaded() {
        let a = with_holes("a/x", &[(40, 60)]);
        let b = with_holes("a/y", &[(40, 60)]);
        assert_eq!(
            painted(&[&a, &b]),
            (4, 1),
            "two pieces each; one shaded stretch"
        );
    }

    #[test]
    fn a_gap_of_one_channel_breaks_its_line_and_shades_nothing() {
        let a = with_holes("a/x", &[(40, 60)]);
        let b = with_holes("a/y", &[]);
        assert_eq!(
            painted(&[&a, &b]),
            (3, 0),
            "a breaks in two, b is whole; no shading"
        );
    }

    #[test]
    fn a_channel_without_a_gap_is_one_line_and_nothing_is_shaded() {
        let a = with_holes("a/x", &[]);
        assert_eq!(painted(&[&a]), (1, 0));
    }

    #[test]
    fn shared_gaps_are_the_intersection_of_every_channels_gaps() {
        let range = at(0)..=at(100);
        let a = [(at(10), at(30)), (at(50), at(70))];
        let b = [(at(20), at(60))];
        let c = [(at(25), at(55)), (at(65), at(90))];
        assert_eq!(shared_gaps(&[&a], &range, 0), a.to_vec());
        assert_eq!(
            shared_gaps(&[&a, &b], &range, 0),
            [(at(20), at(30)), (at(50), at(60))]
        );
        assert_eq!(
            shared_gaps(&[&a, &b, &c], &range, 0),
            [(at(25), at(30)), (at(50), at(55))]
        );
        assert!(
            shared_gaps(&[&a, &[]], &range, 0).is_empty(),
            "a channel with no gap"
        );
        assert!(shared_gaps(&[], &range, 0).is_empty());
        // Gaps closer than a pixel are one stretch: the work is bounded by
        // the pixels, however many gaps are in view.
        let crowded: Vec<(Timestamp, Timestamp)> = (0..10_000)
            .map(|n| {
                (
                    Timestamp::from_nanos(n * 100),
                    Timestamp::from_nanos(n * 100 + 50),
                )
            })
            .collect();
        let whole = Timestamp::from_nanos(0)..=Timestamp::from_nanos(1_000_000);
        assert_eq!(shared_gaps(&[&crowded], &whole, 0).len(), 10_000);
        assert_eq!(
            shared_gaps(&[&crowded], &whole, 100),
            [(Timestamp::from_nanos(0), Timestamp::from_nanos(999_950))]
        );
        // Clipped to the visible range.
        assert_eq!(
            shared_gaps(&[&a], &(at(15)..=at(55)), 0),
            [(at(15), at(30)), (at(50), at(55))]
        );
    }

    #[test]
    fn lanes_shade_per_lane_from_the_channels_of_that_lane() {
        // The lane of a and b shares its gap; the lane of c, which has none,
        // is not shaded however the other lane's channels look.
        let a = with_holes("a/x", &[(40, 60)]);
        let b = with_holes("a/y", &[(45, 70)]);
        let c = with_holes("a/z", &[]);
        assert_eq!(painted(&[&a, &b]).1, 1);
        assert_eq!(painted(&[&c]).1, 0);
    }

    #[test]
    fn clumped_live_data_spread_by_the_reader_is_one_unbroken_line() {
        // Five lines per read every 50 ms, as a serial port delivers them,
        // given their times as the reader does.
        let mut spread = octant_origin::ingest::ArrivalSpread::default();
        let mut times = Vec::new();
        for read in 0..100_i64 {
            spread.times(Timestamp::from_nanos(read * 50_000_000), 5, &mut times);
        }
        let channel = Channel::float(
            ChannelId::parse("a/x").unwrap(),
            times.iter().enumerate().map(|(n, time)| (*time, n as f64)),
        );
        let range = Timestamp::from_nanos(0)..=Timestamp::from_nanos(4_950_000_000);
        let trace = lod::visible_points(&channel, &range, 800);
        assert!(trace.breaks.is_empty(), "{:?}", trace.breaks);
        assert_eq!(
            painted_in(&[&channel], &range),
            (1, 0),
            "one line, nothing hatched"
        );
        assert!(channel.gaps().is_empty());
    }
}
