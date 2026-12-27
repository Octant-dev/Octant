//! # Plot Events
//!
//! The one drawing of a run's events that both ways of drawing a plot share:
//! a vertical line at an event's time across the plot area (a shaded band to
//! its end for a span), its label at the top inside the plot, cut with `…` to
//! the room before the next label, and a hover that names the event, its time
//! and its note. Lines closer than 3 px stand for one mark with a count
//! (`12 events`), so a frame never draws more lines than a third of the
//! plot's width. Colors come from the theme (`Palette::event`).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/events.rs` | UI views | Arturo de los Rios | 2026-12-04 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`draw`] | fn | draws the events inside the visible range of a plot's area, with their hover |
//! | [`clusters`] | fn | groups events whose lines would be closer than [`MERGE_PX`]: each group's first and last event and its x |
//! | [`MERGE_PX`] | const | 3 points: lines closer than this merge |
//! | `drawn` | test module | counts the lines a frame draws, for the test that a frame draws at most one for each three points of width |
//! | [`add_items`] | fn | the plot menu's **Add event here**: one entry, or a submenu of the plot's sources |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::scale::TimeScale`]; [`crate::ui::widgets::line`]; [`super::paint`]; [`super::text`]; [`crate::theme`]; [`octant_origin::run::Event`] |
//! | Used by | [`super::overlay`], [`super::grouped`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::paint::{tint, vline, SMALL_TEXT};
use super::scale::TimeScale;
use super::text;
use crate::requests::{LiveCommand, Requests};
use crate::state::{AppState, Intent};
use crate::theme;
use crate::ui::widgets::line::{elided, text_width};
use eframe::egui;
use octant_origin::run::Event;
use octant_origin::Timestamp;
use std::fmt::Write;

/// Lines closer than this many points merge into one mark.
pub(crate) const MERGE_PX: f32 = 3.0;

/// The opacity of a span's band.
const BAND_OPACITY: f32 = 0.12;
/// The opacity of an event's line.
const LINE_OPACITY: f32 = 0.85;
/// The room between a line and its label.
const LABEL_GAP: f32 = 3.0;
/// The room kept between a label and the next line.
const LABEL_MARGIN: f32 = 4.0;

/// A group of events drawn as one line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cluster {
    /// The line's x, that of the group's first event.
    pub(crate) x: f32,
    /// The index of the group's first event.
    pub(crate) first: usize,
    /// How many events it stands for.
    pub(crate) count: usize,
}

/// Groups `xs` (the x of each event, in order) so that a group's events are
/// within [`MERGE_PX`] of its first: a frame draws at most one line for each
/// three points of width.
pub(crate) fn clusters(xs: &[f32]) -> Vec<Cluster> {
    let mut found: Vec<Cluster> = Vec::new();
    for (index, &x) in xs.iter().enumerate() {
        match found.last_mut() {
            Some(last) if x - last.x < MERGE_PX => last.count += 1,
            _ => found.push(Cluster {
                x,
                first: index,
                count: 1,
            }),
        }
    }
    found
}

/// Draws the events of the runs of the sources that have a channel among
/// `channels`: [`draw`] for a plot.
pub(super) fn draw_for(
    ui: &egui::Ui,
    area: egui::Rect,
    (time, origin): (&TimeScale, Timestamp),
    state: &AppState,
    channels: &[octant_origin::ChannelId],
) {
    draw(ui, area, time, origin, &state.events_among(channels));
}

/// Draws the `events` inside the visible range of `time` over `area`. The
/// events must be in time order. `origin` is where the plot's seconds start.
pub(super) fn draw(
    ui: &egui::Ui,
    area: egui::Rect,
    time: &TimeScale,
    origin: Timestamp,
    events: &[Event],
) {
    let visible = time.visible();
    let (start, end) = (*visible.start(), *visible.end());
    let shown: Vec<&Event> = events
        .iter()
        .filter(|event| event.at <= end && event.end.unwrap_or(event.at) >= start)
        .collect();
    if shown.is_empty() {
        return;
    }
    let palette = theme::active_palette(ui.ctx());
    let painter = ui.painter_at(area);
    // A span's band goes under every line.
    for event in &shown {
        if let Some(stop) = event.end {
            let left = time.x_of(event.at).max(area.left());
            let right = time.x_of(stop).min(area.right());
            if right > left {
                painter.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(left, area.top()),
                        egui::pos2(right, area.bottom()),
                    ),
                    0.0,
                    tint(palette.event, BAND_OPACITY),
                );
            }
        }
    }
    let xs: Vec<f32> = shown.iter().map(|event| time.x_of(event.at)).collect();
    let groups = clusters(&xs);
    let font = egui::FontId::new(SMALL_TEXT, theme::typography::mono_medium());
    for (position, group) in groups.iter().enumerate() {
        let (x, line) = (group.x, tint(palette.event, LINE_OPACITY));
        if x >= area.left() && x <= area.right() {
            vline(&painter, x, area.top(), area.bottom(), line);
            #[cfg(test)]
            drawn::count_line(area.width());
        }
        let label = if group.count == 1 {
            shown[group.first].label.clone()
        } else {
            format!("{} events", group.count)
        };
        let next = groups.get(position + 1).map_or(area.right(), |next| next.x);
        let room = (next - x - LABEL_GAP - LABEL_MARGIN).min(area.right() - x - LABEL_GAP);
        if room > text_width(&painter, "\u{2026}", &font) && x >= area.left() {
            let galley = elided(&painter, &label, &font, palette.event, room);
            painter.galley(
                egui::pos2(x + LABEL_GAP, area.top() + 2.0),
                galley,
                palette.event,
            );
        }
        if x >= area.left() && x <= area.right() {
            let hit = egui::Rect::from_min_max(
                egui::pos2(x - MERGE_PX, area.top()),
                egui::pos2(x + MERGE_PX, area.bottom()),
            );
            let response = ui.interact(
                hit,
                ui.id().with(("event_line", group.first)),
                egui::Sense::hover(),
            );
            if response.hovered() {
                let members = &shown[group.first..group.first + group.count];
                response.on_hover_text(hover_text(members, origin));
            }
        }
    }
}

/// Returns what the hover of a mark says: for one event its label, time and
/// note; for a group the count and each one's label and time.
fn hover_text(members: &[&Event], origin: Timestamp) -> String {
    let when = |at: Timestamp| text::header_seconds(at.duration_since(origin), 3);
    if let [event] = members {
        let mut text = format!("{}\n{}", event.label, when(event.at));
        if let Some(stop) = event.end {
            let _ = write!(text, " to {}", when(stop));
        }
        if let Some(note) = &event.note {
            text.push('\n');
            text.push_str(note);
        }
        return text;
    }
    let mut text = format!("{} events", members.len());
    for event in members.iter().take(8) {
        let _ = write!(
            text,
            "
{}  {}",
            when(event.at),
            event.label
        );
    }
    if members.len() > 8 {
        text.push_str("\n\u{2026}");
    }
    text
}

/// Adds **Add event here** to a plot's menu: one entry for a plot with one
/// source, a submenu with an entry for each for several. A source that is
/// recording gets the event through its recorder; any other keeps it in its
/// run. Nothing is added for a plot with no source or no time under the
/// click.
pub(super) fn add_items(
    ui: &mut egui::Ui,
    state: &AppState,
    channels: &[octant_origin::ChannelId],
    at: Option<Timestamp>,
    requests: &mut Requests,
) {
    let sources = state.sources_of(channels);
    let Some(at) = at.filter(|_| !sources.is_empty()) else {
        return;
    };
    let mut add = |source: &crate::state::Source, ui: &mut egui::Ui| {
        let count = source
            .run
            .as_ref()
            .map_or(0, crate::state::Run::event_count);
        // The click is a time of the views; the event is kept in the source's own.
        let own = crate::state::align::to_own(at, source.offset_ns);
        let Ok(event) = Event::new(own, format!("Mark {}", count + 1)) else {
            return;
        };
        let recording = source.live_info().filter(|info| info.recording.is_some());
        match recording {
            Some(info) => requests.run(LiveCommand::MarkRecording(info.id, event)),
            None => requests.intents.push(Intent::AddEvent {
                source: source.name.clone(),
                event,
            }),
        }
        ui.close();
    };
    if let [only] = sources.as_slice() {
        if ui.button(ADD_EVENT_HERE).clicked() {
            add(only, ui);
        }
    } else {
        ui.menu_button(ADD_EVENT_HERE, |ui| {
            for source in &sources {
                if ui.button(&source.name).clicked() {
                    add(source, ui);
                }
            }
        });
    }
}

/// The plot menu's entry that adds an event at the clicked time.
pub(crate) const ADD_EVENT_HERE: &str = "Add event here";

/// What a test reads of the lines a frame drew.
#[cfg(test)]
pub(crate) mod drawn {
    use std::cell::Cell;

    thread_local! {
        /// The lines drawn since the last reset, and the widest area drawn in.
        static DRAWN: Cell<(usize, f32)> = const { Cell::new((0, 0.0)) };
    }

    /// Counts one line drawn in an area `width` points wide.
    pub(super) fn count_line(width: f32) {
        DRAWN.with(|drawn| {
            let (lines, widest) = drawn.get();
            drawn.set((lines + 1, widest.max(width)));
        });
    }

    /// Returns the lines drawn and the widest area since the last call, and
    /// starts again from nothing.
    pub(crate) fn take() -> (usize, f32) {
        DRAWN.with(|drawn| drawn.replace((0, 0.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_within_three_points_of_the_first_merge_into_one_mark() {
        let found = clusters(&[10.0, 11.0, 12.9, 13.0, 40.0, 41.0]);
        assert_eq!(
            found,
            vec![
                Cluster {
                    x: 10.0,
                    first: 0,
                    count: 3
                },
                Cluster {
                    x: 13.0,
                    first: 3,
                    count: 1
                },
                Cluster {
                    x: 40.0,
                    first: 4,
                    count: 2
                },
            ]
        );
    }

    #[test]
    fn a_frame_never_draws_more_lines_than_a_third_of_the_width() {
        let xs: Vec<f32> = (0..2_000).map(|index| index as f32 * 0.1).collect();
        let found = clusters(&xs);
        assert!(found.len() <= 70, "{}", found.len());
        assert_eq!(found.iter().map(|group| group.count).sum::<usize>(), 2_000);
    }

    #[test]
    fn nothing_makes_no_marks() {
        assert!(clusters(&[]).is_empty());
    }
}
