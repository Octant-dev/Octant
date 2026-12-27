//! # Link Block
//!
//! How the link of one live source is doing, always in view at the foot of
//! the Sources panel; the source's hover tells the rest.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/source_explorer/link_block.rs` | UI regions | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`render`] | fn | shows the block at the bottom of the panel, when there is a connected live source and room for it |
//! | [`shown`] | fn | the live source it tells about: the active view's, else the first one connected |
//! | [`lines`], [`Line`] | fn, struct | what it says, a name and a value a row, and which of them are problems |
//!
//! ## Layout
//!
//! ```text
//! Link                     stand-a      its name with several live sources
//! Rate                    20.0 kHz
//! Jitter                    0.2 ms      once it is measured
//! Dropped                        0      amber when not 0
//! Bad lines                      0      amber when not 0
//! Clock                35 ppm fast      with a device clock
//! Window kept                156 s      once the oldest samples are let go
//! ```
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`] (sources, views, the live window); [`LiveInfo`]; [`format`](mod@format); [`crate::theme`] |
//! | Used by | [`super::render`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::{AppState, LinkState, LiveInfo, Source};
use crate::theme;
use crate::ui::format;
use eframe::egui;

/// The panel height from which the block shows, so that a low panel keeps its
/// room for the channels.
const SHOWN_FROM: f32 = 360.0;
/// Height of a row.
const ROW: f32 = 22.0;
/// Room left and right of the rows, as the panel's content has.
const INSET: f32 = 12.0;

/// One row of the block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Line {
    /// What it is.
    pub(super) name: &'static str,
    /// Its value now.
    pub(super) value: String,
    /// Whether the value needs attention.
    pub(super) problem: bool,
}

/// Returns the live source the block tells about: a connected one the active
/// view shows a channel of, else the first connected one.
pub(super) fn shown(state: &AppState) -> Option<(&Source, &LiveInfo)> {
    let connected = || {
        state.sources().iter().filter_map(|source| {
            let info = source.live_info().filter(|info| info.connected)?;
            Some((source, info))
        })
    };
    let view = state.views().data_view().kind.channels();
    view.unwrap_or_default()
        .iter()
        .find_map(|id| connected().find(|(source, _)| source.name == id.source()))
        .or_else(|| connected().next())
}

/// Returns the rows for `info`, whose channels keep `window` samples each.
pub(super) fn lines(info: &LiveInfo, window: usize) -> Vec<Line> {
    let line = |name, value, problem| Line {
        name,
        value,
        problem,
    };
    let receiving = info.link.state == LinkState::Receiving;
    let rate = if receiving {
        format::rate(info.link.rate)
    } else {
        info.link.state.word().to_owned()
    };
    let mut lines = vec![line("Rate", rate, !receiving)];
    let clock = &info.stats.clock;
    if let Some(jitter) = clock.jitter_p99_ns {
        lines.push(line("Jitter", super::details::milliseconds(jitter), false));
    }
    let dropped = info.stats.dropped_samples;
    lines.push(line("Dropped", format::count(dropped), dropped > 0));
    let bad = info.stats.decoder.bad_lines;
    lines.push(line("Bad lines", format::count(bad), bad > 0));
    let late = info.out_of_order();
    if late > 0 {
        lines.push(line("Out of order", format::count(late), true));
    }
    if clock.device_clock {
        let value = clock.drift_ppb.map_or_else(
            || "measuring\u{2026}".to_owned(),
            |drift| {
                let ppm = drift.abs() as f64 / 1_000.0;
                let side = if drift >= 0 { "fast" } else { "slow" };
                format!("{ppm:.0} ppm {side}")
            },
        );
        let problem = info.clock_off_ppm().is_some() || info.time_runs_ahead();
        lines.push(line("Clock", value, problem));
    }
    if info.trimmed && receiving && info.link.rate > 0.0 {
        let kept = std::time::Duration::from_secs_f64(window as f64 / info.link.rate);
        lines.push(line("Window kept", format::rounded_duration(kept), false));
    }
    lines
}

/// Shows the block at the bottom of what is left of the panel `ui`.
pub(super) fn render(ui: &mut egui::Ui, state: &AppState) {
    if ui.available_height() < SHOWN_FROM {
        return;
    }
    let Some((source, info)) = shown(state) else {
        return;
    };
    let palette = theme::active_palette(ui.ctx());
    let live = state.sources().iter().filter_map(Source::live_info);
    // With one live source there is no doubt whose link it is.
    let whose = if live.filter(|info| info.connected).count() > 1 {
        source.name.as_str()
    } else {
        ""
    };
    let margin = egui::Margin {
        left: 0,
        right: 0,
        top: 8,
        bottom: 4,
    };
    egui::Panel::bottom("sources_link")
        .show_separator_line(false)
        .resizable(false)
        .frame(egui::Frame::NONE.inner_margin(margin))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            row(
                ui,
                theme::small("Link", palette.text_primary).family(theme::medium()),
                theme::small(whose, palette.text_muted),
            );
            for line in lines(info, state.live_window()) {
                let color = if line.problem {
                    palette.warning
                } else {
                    palette.text_primary
                };
                row(
                    ui,
                    theme::small(line.name, palette.text_muted),
                    egui::RichText::new(line.value)
                        .monospace()
                        .size(theme::TEXT_LABEL)
                        .color(color),
                );
            }
        });
}

/// Shows one row: `name` at the left, `value` at the right, cut when it is too
/// long.
fn row(ui: &mut egui::Ui, name: egui::RichText, value: egui::RichText) {
    let size = egui::vec2(ui.available_width(), ROW);
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.add_space(INSET);
        ui.label(name);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(INSET);
            ui.add(egui::Label::new(value).truncate());
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::live::tests::info;

    /// Returns the rows as `name value`, a problem with `!` after it.
    fn said(info: &LiveInfo) -> Vec<String> {
        lines(info, 1_000)
            .into_iter()
            .map(|line| {
                let mark = if line.problem { "!" } else { "" };
                format!("{} {}{mark}", line.name, line.value)
            })
            .collect()
    }

    #[test]
    fn a_good_link_says_its_rate_and_no_problem() {
        assert_eq!(
            said(&info(LinkState::Receiving, 100.0)),
            ["Rate 100 Hz", "Dropped 0", "Bad lines 0"]
        );
    }

    #[test]
    fn what_was_lost_a_stale_link_and_the_clock_are_told() {
        let mut live = info(LinkState::Stale, 100.0);
        live.stats.dropped_samples = 12;
        live.stats.decoder.bad_lines = 3;
        live.stats.clock.device_clock = true;
        live.stats.clock.jitter_p99_ns = Some(4_100_000);
        assert_eq!(
            said(&live),
            [
                "Rate Stale!",
                "Jitter 4.1 ms",
                "Dropped 12!",
                "Bad lines 3!",
                "Clock measuring\u{2026}"
            ]
        );
        live.stats.clock.drift_ppb = Some(-35_000);
        assert_eq!(said(&live)[4], "Clock 35 ppm slow");
    }

    #[test]
    fn the_window_kept_shows_once_samples_are_let_go() {
        let mut live = info(LinkState::Receiving, 100.0);
        live.trimmed = true;
        assert_eq!(said(&live)[3], "Window kept 10 s");
    }
}
