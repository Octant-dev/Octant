//! # Timeline
//!
//! The Timeline panel along the bottom, spanning under both side panels:
//! where time navigation lives. Its title row shows the visible time range,
//! its length, the cursors' time difference and a Show all command; the Live
//! selector follows the newest data of live sources; and, while a recording
//! is open, the replay transport (Play or Pause, the speed, the scrub bar and
//! the playhead's time) sits in that row, or under it when it does not fit. Resizable; hidden and shown from the
//! top bar.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/timeline.rs` | UI regions | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`render`] | fn | shows the panel, with the visible range, `Δt` and Show all in its title row; Show all pushes [`Intent::ShowAll`]; while a live source exists, a Live selector (Off, 10 s, 1 min, 10 min, All, and after 10 min the length a zoom made, selected, while there is one) pushes [`Intent::SetFollow`] or [`Intent::FollowAll`] and, while following is paused, Resume pushes [`Intent::ResumeFollow`] |
//! | [`LIVE_PREFIX`], [`LIVE_LABEL`], [`FOLLOW_OFF`], [`FOLLOW_ALL`], [`RESUME_LABEL`] | const | the Live selector's accessible names (`Live: 10 s`), its word, its off and all choices and the Resume button |
//! | [`PLAY_LABEL`], [`PAUSE_LABEL`], [`SPEED_PREFIX`], [`SCRUB_LABEL`] | const | the replay transport's accessible names (Play, Pause, `Speed: 4x`, Playhead); it pushes [`Intent::TogglePlay`], [`Intent::SetSpeed`], [`Intent::Scrub`], [`Intent::EndScrub`] (Space and the arrow keys are the app's, in `app.rs`) |
//! | [`speed_label`] | fn | a replay speed as the choices write it: `0.25x`, `1x`, `16x` |
//! | [`length_label`] | fn | a follow length in the selector's words: `250 ms`, `37 s`, `2.5 min` |
//! | [`SHOW_ALL_LABEL`], [`DELTA_LABEL`] | const | the command's and the `Δt` readout's accessible names |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`sheet_frame`]; [`chrome::panel_title_bar`]; [`crate::theme`] (the timeline height and its range, the active palette) |
//! | Used by | [`crate::app::OctantApp`], while [`PanelVisibility::timeline`](crate::ui::PanelVisibility::timeline) is set |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::sheet_frame;
use crate::requests::Requests;
use crate::state::{AppState, Follow, Intent, FOLLOW_LENGTHS};
use crate::theme;
use crate::ui::views::plot::text;
use crate::ui::widgets::{button, chrome, steady};
use eframe::egui;
use std::time::Duration;

/// The "Show all" command's accessible name.
pub(crate) const SHOW_ALL_LABEL: &str = "Show all";
/// The prefix of the cursors' time difference in the title row, and of its
/// accessible name.
pub(crate) const DELTA_LABEL: &str = "\u{394}t";
/// The title row's range separator, spaced like its dots.
const DASH: &str = "  \u{2013}  ";
/// The title row's dot separator.
const DOT: &str = "  \u{b7}  ";
/// Gap between the title and the visible range.
const TITLE_GAP: f32 = 24.0;
/// Gap between the Live selector and Show all.
const FOLLOW_GAP: f32 = 14.0;

/// Shows the Timeline panel: the title row with the visible range, its
/// length, the cursors' time difference when both are placed, and the "Show
/// all" command.
pub(crate) fn render(ui: &mut egui::Ui, state: &AppState, requests: &mut Requests) {
    let row_of_its_own = state.has_recording() && !replay_in_title(ui.available_width(), state);
    let least = if row_of_its_own {
        theme::TIMELINE_REPLAY_HEIGHT
    } else {
        theme::TIMELINE_MIN_HEIGHT
    };
    egui::Panel::bottom("timeline")
        .show_separator_line(false)
        .default_size(theme::TIMELINE_HEIGHT)
        .min_size(least)
        .max_size(theme::TIMELINE_MAX_HEIGHT)
        .resizable(true)
        .frame(
            sheet_frame(theme::active_palette(ui.ctx())).outer_margin(egui::Margin {
                top: theme::SHEET_GAP_MARGIN,
                ..egui::Margin::ZERO
            }),
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let in_title = replay_in_title(ui.available_width(), state);
            title_row(ui, state, in_title, requests);
            if state.has_recording() && !in_title {
                replay_row(ui, state, requests);
            }
            super::overview::show(ui, state, requests);
            // A resizable panel takes its content's height; claim the rest
            // so the empty panel keeps its default (or dragged) height.
            ui.allocate_space(ui.available_size());
        });
}

/// Least width of the title row that also holds the replay controls.
const REPLAY_IN_TITLE: f32 = 1000.0;

/// Returns whether the replay controls go in the title row of a panel `width`
/// points wide: when they fit and no Live selector is there.
fn replay_in_title(width: f32, state: &AppState) -> bool {
    state.has_recording() && !state.has_live_source() && width >= REPLAY_IN_TITLE
}

/// The follow lengths the Live selector offers, with their words.
const FOLLOW_CHOICES: [(Duration, &str); 3] = [
    (FOLLOW_LENGTHS[0], "10 s"),
    (FOLLOW_LENGTHS[1], "1 min"),
    (FOLLOW_LENGTHS[2], "10 min"),
];
/// The prefix of the Live selector's accessible names: `Live: 10 s`.
pub(crate) const LIVE_PREFIX: &str = "Live: ";
/// The word beside the Live selector.
pub(crate) const LIVE_LABEL: &str = "Live";
/// The off choice of the Live selector.
pub(crate) const FOLLOW_OFF: &str = "Off";
/// The choice that follows all the data.
pub(crate) const FOLLOW_ALL: &str = "All";
/// The button that goes back to the newest data after a pause.
pub(crate) const RESUME_LABEL: &str = "Resume";

/// Returns a follow length in the words of the selector: `250 ms`, `37 s`,
/// `2.5 min`, `1 h`. A whole number is written without a decimal.
pub(crate) fn length_label(length: Duration) -> String {
    let seconds = length.as_secs_f64();
    let number = |value: f64| {
        if (value - value.round()).abs() < 0.05 {
            format!("{value:.0}")
        } else {
            format!("{value:.1}")
        }
    };
    if seconds < 1.0 {
        format!("{} ms", length.as_millis())
    } else if seconds < 60.0 {
        format!("{} s", number(seconds))
    } else if seconds < 3_600.0 {
        format!("{} min", number(seconds / 60.0))
    } else {
        format!("{} h", number(seconds / 3_600.0))
    }
}

/// Draws the Live selector (right to left, so the last drawn is the
/// leftmost) and, while following is paused, the Resume button.
fn follow_controls(ui: &mut egui::Ui, state: &AppState, requests: &mut Requests) {
    let palette = theme::active_palette(ui.ctx());
    ui.add_space(FOLLOW_GAP);
    let replaying = matches!(state.follow(), Follow::Playhead(_));
    if (state.follow_paused() || replaying) && small_button(ui, RESUME_LABEL).clicked() {
        requests.intents.push(Intent::ResumeFollow);
    }
    button::segments(ui, |ui| follow_choices(ui, state, requests));
    ui.add_space(6.0);
    ui.label(theme::body(LIVE_LABEL, palette.text_muted));
}

/// Shows an outlined button of the title row.
fn small_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(
        egui::RichText::new(text).size(theme::TEXT_LABEL),
    ))
}

/// Draws the choices of the Live selector, right to left.
fn follow_choices(ui: &mut egui::Ui, state: &AppState, requests: &mut Requests) {
    let choice = |ui: &mut egui::Ui, text: &str, selected: bool| {
        button::segment(ui, selected, text, &format!("{LIVE_PREFIX}{text}")).clicked()
    };
    let follow = state.follow();
    let all = follow == Follow::All;
    if choice(ui, FOLLOW_ALL, all) {
        requests.intents.push(Intent::FollowAll);
    }
    // A length a zoom made is one more choice, selected, after the presets;
    // it goes when another choice is made.
    if let Follow::On(length) = follow {
        if !FOLLOW_LENGTHS.contains(&length) {
            let text = length_label(length);
            if choice(ui, &text, true) {
                requests.intents.push(Intent::SetFollow(Some(length)));
            }
        }
    }
    for (length, text) in FOLLOW_CHOICES.iter().rev() {
        if choice(ui, text, follow == Follow::On(*length)) {
            requests.intents.push(Intent::SetFollow(Some(*length)));
        }
    }
    let off = follow == Follow::Off;
    if choice(ui, FOLLOW_OFF, off) {
        requests.intents.push(Intent::SetFollow(None));
    }
}

/// The button that plays a replay, also its accessible name.
pub(crate) const PLAY_LABEL: &str = "Play";
/// The button that pauses a replay, also its accessible name.
pub(crate) const PAUSE_LABEL: &str = "Pause";
/// The prefix of the speed choices' accessible names: `Speed: 4x`.
pub(crate) const SPEED_PREFIX: &str = "Speed: ";
/// The accessible name of the scrub bar.
pub(crate) const SCRUB_LABEL: &str = "Playhead";
/// Room left of the scrub bar.
const SCRUB_ROOM: f32 = 16.0;
/// The height of the scrub bar.
const SCRUB_HEIGHT: f32 = 14.0;

/// Returns a speed as the choices write it: `0.25x`, `1x`, `16x`.
pub(crate) fn speed_label(speed: f64) -> String {
    if (speed - speed.round()).abs() < 1e-9 {
        format!("{speed:.0}x")
    } else {
        format!("{speed}x")
    }
}

/// Draws the replay controls on a row of their own.
fn replay_row(ui: &mut egui::Ui, state: &AppState, requests: &mut Requests) {
    chrome::panel_content(ui, |ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), theme::TITLE_ROW_HEIGHT),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| transport(ui, state, requests),
        );
    });
}

/// Draws the transport of a replay, from right to left: the playhead's time,
/// the speeds, play or pause, and in the rest the scrub bar over the
/// recordings' extent. Space plays or pauses, Left and Right step by a tenth
/// of the window.
fn transport(ui: &mut egui::Ui, state: &AppState, requests: &mut Requests) {
    let palette = theme::active_palette(ui.ctx());
    let Some(extent) = state.replay_extent() else {
        return;
    };
    let playhead = state.playhead().copied();
    let origin = *extent.start();
    let time = playhead.map_or(origin, |playhead| playhead.time);
    let speed = playhead.map_or(1.0, |playhead| playhead.speed);
    ui.spacing_mut().item_spacing.x = 8.0;
    let whole = extent.end().duration_since(origin);
    steady::label(
        ui,
        "replay_clock",
        egui::RichText::new(format!(
            "{} / {}",
            text::header_seconds(time.duration_since(origin), 1),
            text::header_seconds(whole, 1)
        ))
        .family(egui::FontFamily::Monospace)
        .size(theme::TEXT_BODY)
        .color(palette.text_secondary),
    );
    button::segments(ui, |ui| {
        for choice in crate::state::SPEEDS.into_iter().rev() {
            let text = speed_label(choice);
            let selected = (choice - speed).abs() < 1e-9;
            let name = format!("{SPEED_PREFIX}{text}");
            if button::segment(ui, selected, &text, &name).clicked() {
                requests.intents.push(Intent::SetSpeed(choice));
            }
        }
    });
    let label = if state.playing() {
        PAUSE_LABEL
    } else {
        PLAY_LABEL
    };
    if small_button(ui, label).clicked() {
        requests.intents.push(Intent::TogglePlay);
    }
    let bar = egui::vec2((ui.available_width() - SCRUB_ROOM).max(40.0), SCRUB_HEIGHT);
    scrub_bar(ui, bar, (&extent, time), requests);
}

/// Draws the scrub bar over `extent` with the playhead at `time`: a click or
/// a drag moves the playhead (and a drag pauses play while it lasts).
fn scrub_bar(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    (extent, time): (&octant_origin::TimeRange, octant_origin::Timestamp),
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Slider, true, SCRUB_LABEL));
    let origin = *extent.start();
    let whole = extent.end().duration_since(origin).as_secs_f64().max(1e-9);
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a fraction of a bar's width"
    )]
    let fraction = |at: octant_origin::Timestamp| {
        (at.duration_since(origin).as_secs_f64() / whole).clamp(0.0, 1.0) as f32
    };
    let track = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width(), 4.0));
    let painter = ui.painter();
    painter.rect_filled(track, theme::SMALL_RADIUS, palette.border_strong);
    let x = rect.left() + rect.width() * fraction(time);
    painter.rect_filled(
        egui::Rect::from_min_max(track.min, egui::pos2(x, track.max.y)),
        theme::SMALL_RADIUS,
        palette.text_muted,
    );
    painter.circle_filled(egui::pos2(x, rect.center().y), 5.0, palette.text_primary);
    if response.dragged() || response.clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let at = ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            #[allow(
                clippy::cast_possible_truncation,
                reason = "a position within a recording"
            )]
            let nanos = (f64::from(at) * whole * 1e9) as i64;
            requests.intents.push(Intent::Scrub(
                origin.saturating_add(Duration::from_nanos(u64::try_from(nanos).unwrap_or(0))),
            ));
        }
    }
    if response.drag_stopped() || response.clicked() {
        requests.intents.push(Intent::EndScrub);
    }
}

/// Draws the title row, with the replay controls when `replay` says so.
fn title_row(ui: &mut egui::Ui, state: &AppState, replay: bool, requests: &mut Requests) {
    let palette = theme::active_palette(ui.ctx());
    chrome::panel_content(ui, |ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), theme::TITLE_ROW_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(theme::body("Timeline", palette.text_primary).family(theme::medium()));
                let Some(window) = state.time() else {
                    return;
                };
                ui.add_space(TITLE_GAP);
                let origin = *window.extent().start();
                let visible = window.visible();
                let span = visible.end().duration_since(*visible.start());
                let decimals = text::header_decimals(span);
                // While live data is followed these change in every frame.
                let number = |ui: &mut egui::Ui, place: &str, text: String| {
                    steady::label(
                        ui,
                        ("timeline", place, decimals),
                        egui::RichText::new(text)
                            .family(egui::FontFamily::Monospace)
                            .size(theme::TEXT_BODY)
                            .color(palette.text_secondary),
                    );
                };
                let words = |ui: &mut egui::Ui, text: &str| {
                    ui.label(theme::body(text, palette.text_muted));
                };
                ui.spacing_mut().item_spacing.x = 0.0;
                number(
                    ui,
                    "start",
                    text::header_seconds(visible.start().duration_since(origin), decimals),
                );
                words(ui, DASH);
                number(
                    ui,
                    "end",
                    text::header_seconds(visible.end().duration_since(origin), decimals),
                );
                words(ui, DOT);
                number(ui, "span", text::header_seconds(span, decimals));
                if let Some(delta) = state.cursors_for(state.views().active().id).delta() {
                    words(ui, DOT);
                    // One label, so the readout is one node: `Δt 3.000 s`.
                    number(
                        ui,
                        "delta",
                        format!("{DELTA_LABEL} {}", text::delta_seconds(delta, decimals)),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let show_all = small_button(ui, SHOW_ALL_LABEL);
                    if show_all.clicked() {
                        requests.intents.push(Intent::ShowAll { view: None });
                    }
                    if state.has_live_source() {
                        follow_controls(ui, state, requests);
                    }
                    if replay {
                        ui.add_space(FOLLOW_GAP);
                        transport(ui, state, requests);
                    }
                });
            },
        );
    });
}
