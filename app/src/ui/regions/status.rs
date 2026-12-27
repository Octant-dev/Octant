//! # Status
//!
//! What the top bar says about the workspace: the logo and running work at its
//! left end, the state of the live links before its buttons.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/status.rs` | UI regions | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`render`] | fn | shows both parts in the top bar; takes the frame-time readout when `--frame-time` is on |
//! | [`alerts_item`] | fn | how many alerts wait; a click opens their list |
//! | [`place`] | fn | the workspace's name and the active view's, `bench / Plot 1` |
//! | [`pairs`] | fn | the `(label, value)` pairs of the logo's hover |
//! | [`live_summary`], [`LiveSummary`] | fn, struct | with a live source: the worst state of the live sources, the highest estimated rate when receiving, the samples dropped or refused, and a line for each source for the hover |
//! | [`VERSION`] | const | `Octant 1.0.0`, from the crate version |
//!
//! ## Layout
//!
//! ```text
//! R  Opening 1 file…        ● Receiving 1.0 kHz · 12 dropped  [2 alerts]  [Mark]
//! └ hover: Octant 1.0.0, Status, Sources, Channels, Rows
//! ```
//!
//! Nothing stands beside the logo while Octant is ready. The link item is there
//! with a live source: a dot in the worst state's color, the state, the rate
//! only while receiving and the drops only when there are some, cut with an
//! ellipsis when the bar is narrow; hovering it lists each source with its
//! estimated rate and counters.
//!
//! Channels and rows appear once something is open. With `--frame-time` a
//! `UI: 2.4 ms (max 6.1)` readout follows the running work.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`logo`]; [`AppState`] (sources, openings, totals, alerts); [`alerts`]; [`chrome::status_pair`]; [`format`](mod@format); [`crate::theme`] |
//! | Used by | [`top_bar`](super::top_bar) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::find::{self, Finder};
use crate::requests::Requests;
use crate::state::{AppState, LinkState};
use crate::theme;
use crate::ui::format;
use crate::ui::views::alerts;
use crate::ui::widgets::{chrome, logo, steady};
use eframe::egui;

/// Side of the logo at the bar's left end.
const LOGO_SIDE: f32 = 20.0;
/// Space left of the logo, past the bar's own margin.
const LOGO_INSET: f32 = 6.0;
/// What a workspace with no file yet is called.
pub(crate) const UNSAVED: &str = "Unsaved workspace";
/// Width kept for the left part before the search field.
const LEFT_WIDTH: f32 = 190.0;
/// Space on each side of the search field.
const FIELD_GAP: f32 = 12.0;
/// What the pointer on the number of alerts is told.
const ALERTS_HINT: &str = "Channels were outside their limits: show the list";
/// Octant's name and version, shown on the right.
pub(crate) const VERSION: &str = concat!("Octant ", env!("CARGO_PKG_VERSION"));

/// Shows the top bar.
///
/// The search field of `finder` lies in the middle of the bar, or as near to
/// it as what is at the right end lets it; the left part is cut before it.
pub(crate) fn render(
    ui: &mut egui::Ui,
    state: &AppState,
    frame_time: Option<&str>,
    finder: Option<&mut Finder>,
) {
    let palette = theme::active_palette(ui.ctx());
    if let Some(live) = live_summary(state) {
        live_item(ui, &live);
    }
    let mut left = ui.available_rect_before_wrap();
    if let Some(finder) = finder {
        let center = egui::pos2(ui.ctx().content_rect().center().x, left.center().y);
        let from = (left.left() + LEFT_WIDTH).min(left.right());
        let free = left.with_min_x(from).with_max_x(left.right() - FIELD_GAP);
        left.set_right(find::field(ui, free, center, finder).left() - FIELD_GAP);
    }
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.scope_builder(egui::UiBuilder::new().max_rect(left).layout(layout), |ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        ui.add_space(LOGO_INSET);
        logo::show(ui, LOGO_SIDE).on_hover_ui(|ui| {
            ui.label(VERSION);
            for (label, value) in pairs(state) {
                chrome::status_pair(ui, label, &value);
            }
        });
        if !super::workspace::is_welcome(state) {
            ui.add(egui::Label::new(theme::body(place(state), palette.text_primary)).truncate());
        }
        if let Some(work) = work(state) {
            ui.add(egui::Label::new(theme::body(work, palette.text_secondary)).truncate());
        }
        if let Some(readout) = frame_time {
            chrome::status_pair(ui, "UI", readout);
        }
    });
}

/// Returns where the user is: the workspace file's name, or [`UNSAVED`], and
/// the active view, as its tab calls it.
pub(crate) fn place(state: &AppState) -> String {
    let file = state.workspace().and_then(std::path::Path::file_stem);
    let file = file.map_or(UNSAVED.into(), |name| name.to_string_lossy());
    let view = crate::ui::views::plot::tab_title(state.views().active(), state);
    format!("{file} / {view}")
}

/// What the top bar says of the live sources: the worst state and the
/// rate, the drops, and a line for each source for the hover.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LiveSummary {
    /// The worst state among the live sources that have not ended, or Ended
    /// when all have.
    pub(crate) state: LinkState,
    /// The text after `Live:`, such as `Receiving 1.0 kHz · 12 dropped`.
    pub(crate) text: String,
    /// One line for each live source.
    pub(crate) details: Vec<String>,
}

/// Returns the live summary, or `None` with no live source: the worst state
/// of the live sources that have not ended (Ended only when all have), the highest rate among them when it is receiving, and
/// the samples dropped or refused over all of them.
pub(crate) fn live_summary(state: &AppState) -> Option<LiveSummary> {
    let live: Vec<_> = state
        .sources()
        .iter()
        .filter_map(|source| source.live_info().map(|info| (source, info)))
        .collect();
    // A connection nothing has arrived on counts as Connecting.
    let pending: Vec<_> = state.pending_connections().collect();
    // A link closed on purpose is not a problem and does not hide one that
    // works: Ended is the state only when every live source has ended.
    let states: Vec<LinkState> = live
        .iter()
        .map(|(_, info)| info.link.state.clone())
        .chain(pending.iter().map(|_| LinkState::Connecting))
        .collect();
    let worst = states
        .iter()
        .filter(|state| **state != LinkState::Ended)
        .max_by_key(|state| state.severity())
        .or_else(|| states.first())
        .cloned()?;
    let rate = live
        .iter()
        .map(|(_, info)| info.link.rate)
        .fold(0.0_f64, f64::max);
    let lost: u64 = live
        .iter()
        .map(|(_, info)| info.stats.dropped_samples + info.out_of_order())
        .sum();
    let mut text = worst.word().to_owned();
    if worst == LinkState::Receiving {
        text = format!("{text} {}", format::rate(rate));
    }
    if lost > 0 {
        text = format!("{text} \u{b7} {} dropped", format::count(lost));
    }
    let mut details: Vec<String> = pending
        .iter()
        .map(|pending| {
            format!(
                "{}: Connecting, {}, waiting for data",
                pending.name, pending.description
            )
        })
        .collect();
    details.extend(live.iter().map(|(source, info)| {
        let dropped = info.stats.dropped_samples;
        let reason = match &info.link.state {
            LinkState::Failed(reason) => format!(": {reason}"),
            _ => String::new(),
        };
        let mut too_long = match info.stats.framer.oversize {
            0 => String::new(),
            lines => format!(", {lines} lines too long"),
        };
        if info.stats.foreign_datagrams > 0 {
            too_long = format!(
                "{too_long}, {} datagrams from other senders ignored",
                info.stats.foreign_datagrams
            );
        }
        format!(
            "{}: {}{reason}, about {} (estimated), {} dropped, {} bad lines, {} out of order{too_long}",
            source.name,
            info.link.state.word(),
            format::rate(info.link.rate),
            dropped,
            info.stats.decoder.bad_lines,
            info.out_of_order(),
        )
    }));
    Some(LiveSummary {
        state: worst,
        text,
        details,
    })
}

/// Draws the live item: a dot in the worst state's color, `Live:` and the
/// text, cut with an ellipsis when it does not fit; hovering lists each
/// source's counters.
fn live_item(ui: &mut egui::Ui, live: &LiveSummary) {
    let palette = theme::active_palette(ui.ctx());
    let color = super::source_explorer::header::link_color(palette, &live.state);
    let item = ui
        .scope(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            // The rate changes all the time: the dot must not move with it.
            steady::label(
                ui,
                ("live_item", live.state.word()),
                theme::body(&live.text, palette.text_primary),
            );
            // The bar goes from right to left: the dot is before the text.
            let (rect, dot) = ui.allocate_exact_size(egui::Vec2::splat(7.0), egui::Sense::hover());
            dot.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, "Live:"));
            ui.painter().circle_filled(rect.center(), 3.5, color);
        })
        .response;
    item.on_hover_ui(|ui| {
        for line in &live.details {
            ui.label(line);
        }
    });
}

/// Shows how many alerts wait, in the color of the worst of them: a click opens
/// their list. Nothing is there while none waits.
pub(crate) fn alerts_item(ui: &mut egui::Ui, state: &AppState, requests: &mut Requests) {
    let waiting = state.alerts().waiting();
    if waiting.count == 0 {
        return;
    }
    let palette = theme::active_palette(ui.ctx());
    let color = palette.at_level(waiting.level, palette.text_primary);
    let text = alerts::count_text(waiting.count);
    let words = theme::body(&text, color);
    let item = ui.add(egui::Button::new(words).stroke(egui::Stroke::new(1.0_f32, color)));
    item.widget_info(|| {
        let name = format!("{text} waiting");
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name)
    });
    if item.on_hover_text(ALERTS_HINT).clicked() {
        requests.intents.push(alerts::open(state));
    }
}

/// Returns the status of a running export: `Exporting a.csv 42 %`.
fn exporting_text(export: &crate::state::ExportStatus) -> String {
    match export.done.saturating_mul(100).checked_div(export.total) {
        Some(percent) => format!("Exporting {} {percent} %", export.file),
        None => format!("Exporting {}…", export.file),
    }
}

/// Returns what Octant is busy with, opening or exporting; `None` when it is
/// ready.
fn work(state: &AppState) -> Option<String> {
    match (state.opening().len(), state.exports().first()) {
        (_, _) if state.pending_workspace().is_some() => {
            Some("Opening workspace\u{2026}".to_owned())
        }
        (0, None) => None,
        (0, Some(export)) => Some(exporting_text(export)),
        (loads, _) => Some(format!(
            "Opening {}…",
            format::counted(loads, "file", "files")
        )),
    }
}

/// Returns the left-hand pairs: the workspace status and the sources; the
/// channel and row totals once something is open.
pub(crate) fn pairs(state: &AppState) -> Vec<(&'static str, String)> {
    let status = work(state).unwrap_or_else(|| "Ready".to_owned());
    let sources = match state.sources().len() {
        0 => "none".to_owned(),
        count => format::count(count),
    };
    let mut pairs = vec![("Status", status), ("Sources", sources)];
    if !state.sources().is_empty() {
        pairs.push(("Channels", format::count(state.channel_count())));
        pairs.push(("Rows", format::count(state.row_count())));
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::app_state::testing::live::layout_of;
    use crate::state::source::tests::source;
    use crate::state::{LoadEvent, LoadId};
    use std::path::PathBuf;

    #[test]
    fn an_empty_workspace_is_ready_with_no_sources() {
        assert_eq!(
            pairs(&AppState::default()),
            vec![
                ("Status", "Ready".to_owned()),
                ("Sources", "none".to_owned())
            ]
        );
    }

    #[test]
    fn loads_and_totals_are_shown() {
        let mut state = AppState::default();
        state.receive(LoadEvent::Started {
            id: LoadId(1),
            name: "a".to_owned(),
            file: "a.csv".to_owned(),
            path: PathBuf::from("/a.csv"),
        });
        state.receive(LoadEvent::Started {
            id: LoadId(2),
            name: "b".to_owned(),
            file: "b.csv".to_owned(),
            path: PathBuf::from("/b.csv"),
        });
        state.receive(LoadEvent::Finished {
            id: LoadId(1),
            result: Ok(Box::new(source("a", "time,x,y\n0,1,2\n1,3,4\n"))),
        });
        assert_eq!(
            pairs(&state),
            vec![
                ("Status", "Opening 1 file…".to_owned()),
                ("Sources", "1".to_owned()),
                ("Channels", "2".to_owned()),
                ("Rows", "2".to_owned()),
            ]
        );
    }

    #[test]
    fn a_workspace_being_read_shows_as_the_status() {
        let mut state = AppState::default();
        state.receive(LoadEvent::WorkspacePending(Some(
            crate::state::PendingWorkspace {
                file: "day.octant".to_owned(),
                waiting: Vec::new(),
            },
        )));
        assert_eq!(
            pairs(&state)[0],
            ("Status", "Opening workspace…".to_owned())
        );
        state.receive(LoadEvent::WorkspacePending(None));
        assert_eq!(pairs(&state)[0], ("Status", "Ready".to_owned()));
    }

    fn live(state: &mut AppState, id: u64, link: crate::state::LinkState, rate: f64) {
        use crate::state::{LinkHealth, LiveEvent, LiveId, LiveKind};
        use octant_origin::ingest::ChannelSamples;
        use octant_origin::Timestamp;
        let id = LiveId(id);
        let _ = state.receive_live(LiveEvent::Started {
            id,
            name: "sim".to_owned(),
            kind: LiveKind::Simulator,
            description: "the simulator".to_owned(),
        });
        let _ = state.receive_live(LiveEvent::Layout {
            id,
            layout: layout_of(&["a"]),
        });
        let _ = state.receive_live(LiveEvent::Samples {
            id,
            batches: vec![ChannelSamples {
                channel: 0,
                times: vec![Timestamp::from_nanos(1)],
                values: vec![1.0],
            }],
        });
        let _ = state.receive_live(LiveEvent::Link {
            id,
            health: LinkHealth { state: link, rate },
        });
    }

    #[test]
    fn there_is_no_live_item_without_a_live_source() {
        assert_eq!(live_summary(&AppState::default()), None);
    }

    #[test]
    fn the_live_item_shows_the_worst_state_the_rate_when_receiving_and_the_drops() {
        let mut state = AppState::default();
        live(&mut state, 0, LinkState::Receiving, 1_000.0);
        let summary = live_summary(&state).unwrap();
        assert_eq!(summary.text, "Receiving 1.0 kHz");
        live(&mut state, 1, LinkState::Stale, 40.0);
        live(&mut state, 2, LinkState::Connecting, 0.0);
        let summary = live_summary(&state).unwrap();
        assert_eq!(summary.state, LinkState::Stale);
        assert_eq!(summary.text, "Stale", "no rate unless receiving");
        assert_eq!(summary.details.len(), 3);
        assert!(summary.details[1].contains("Stale") && summary.details[1].contains("estimated"));
        let _ = state.receive_live(crate::state::LiveEvent::Ended {
            id: crate::state::LiveId(1),
            end: octant_origin::ingest::LiveEnd::Failed("gone".to_owned()),
        });
        let summary = live_summary(&state).unwrap();
        assert_eq!(summary.text, "Failed");
        assert!(summary.details[1].contains("Failed: gone"));
    }

    #[test]
    fn an_ended_source_does_not_hide_a_link_that_works() {
        use crate::state::{LiveEvent, LiveId};
        let end = |state: &mut AppState, id: u64, end| {
            let _ = state.receive_live(LiveEvent::Ended {
                id: LiveId(id),
                end,
            });
        };
        let mut state = AppState::default();
        live(&mut state, 0, LinkState::Receiving, 1_000.0);
        live(&mut state, 1, LinkState::Receiving, 500.0);
        end(&mut state, 0, octant_origin::ingest::LiveEnd::Stopped);
        let summary = live_summary(&state).unwrap();
        assert_eq!(summary.text, "Receiving 500 Hz", "one ended, one receiving");
        assert_eq!(
            summary.details.len(),
            2,
            "the hover lists the ended one too"
        );
        assert!(summary.details[0].contains("Ended"));
        end(&mut state, 1, octant_origin::ingest::LiveEnd::Stopped);
        let summary = live_summary(&state).unwrap();
        assert_eq!(summary.state, LinkState::Ended);
        assert!(summary.text.starts_with("Ended"), "{}", summary.text);
        let mut state = AppState::default();
        live(&mut state, 0, LinkState::Receiving, 1_000.0);
        live(&mut state, 1, LinkState::Receiving, 500.0);
        end(
            &mut state,
            1,
            octant_origin::ingest::LiveEnd::Failed("gone".to_owned()),
        );
        assert_eq!(live_summary(&state).unwrap().text, "Failed");
    }

    #[test]
    fn a_live_details_line_says_lines_too_long_only_when_there_are_some() {
        use crate::state::{LiveEvent, LiveId};
        let mut state = AppState::default();
        live(&mut state, 0, LinkState::Receiving, 100.0);
        let summary = live_summary(&state).unwrap();
        assert!(
            !summary.details[0].contains("too long"),
            "{}",
            summary.details[0]
        );
        let mut counters = octant_origin::ingest::LiveStats::default();
        counters.framer.oversize = 3;
        let _ = state.receive_live(LiveEvent::Health {
            id: LiveId(0),
            stats: counters,
        });
        let summary = live_summary(&state).unwrap();
        assert!(
            summary.details[0].ends_with(", 3 lines too long"),
            "{}",
            summary.details[0]
        );
    }

    #[test]
    fn a_live_details_line_says_the_ignored_datagrams_only_when_there_are_some() {
        use crate::state::{LiveEvent, LiveId};
        let mut state = AppState::default();
        live(&mut state, 0, LinkState::Receiving, 100.0);
        assert!(!live_summary(&state).unwrap().details[0].contains("other senders"));
        let counters = octant_origin::ingest::LiveStats {
            foreign_datagrams: 5,
            ..octant_origin::ingest::LiveStats::default()
        };
        let _ = state.receive_live(LiveEvent::Health {
            id: LiveId(0),
            stats: counters,
        });
        let details = live_summary(&state).unwrap().details.remove(0);
        assert!(
            details.ends_with(", 5 datagrams from other senders ignored"),
            "{details}"
        );
    }

    #[test]
    fn a_connection_with_no_source_counts_as_connecting() {
        use crate::state::{LiveEvent, LiveId, LiveKind};
        let mut state = AppState::default();
        let _ = state.receive_live(LiveEvent::Started {
            id: LiveId(0),
            name: "udp_5000".to_owned(),
            kind: LiveKind::Udp,
            description: "UDP port 5000".to_owned(),
        });
        let summary = live_summary(&state).unwrap();
        assert_eq!(summary.state, LinkState::Connecting);
        assert_eq!(summary.text, "Connecting");
        assert_eq!(
            summary.details,
            ["udp_5000: Connecting, UDP port 5000, waiting for data"]
        );
        // A receiving source beside it: the worst is still Connecting.
        live(&mut state, 1, LinkState::Receiving, 100.0);
        assert_eq!(live_summary(&state).unwrap().text, "Connecting");
    }

    #[test]
    fn the_live_item_counts_every_drop_and_refusal() {
        let mut state = AppState::default();
        live(&mut state, 0, LinkState::Receiving, 100.0);
        let counters = octant_origin::ingest::LiveStats {
            dropped_samples: 10,
            out_of_order: 2,
            ..octant_origin::ingest::LiveStats::default()
        };
        let _ = state.receive_live(crate::state::LiveEvent::Health {
            id: crate::state::LiveId(0),
            stats: counters,
        });
        assert_eq!(
            live_summary(&state).unwrap().text,
            "Receiving 100 Hz \u{b7} 12 dropped"
        );
    }

    #[test]
    fn the_place_is_the_workspace_and_the_active_view() {
        let mut state = AppState::default();
        let view = crate::ui::views::plot::tab_title(state.views().active(), &state);
        assert_eq!(place(&state), format!("{UNSAVED} / {view}"));
        state.receive(crate::state::LoadEvent::WorkspaceSaved {
            path: "/data/bench.octant".into(),
        });
        assert_eq!(place(&state), format!("bench / {view}"));
    }

    #[test]
    fn the_version_comes_from_the_crate() {
        assert_eq!(VERSION, format!("Octant {}", env!("CARGO_PKG_VERSION")));
    }
}
