//! # Record Button
//!
//! Starts and stops recording a live source. With one live source the button
//! is in the top bar; with several, each has its own in its Sources row, so
//! it is always clear which one a click records.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/record.rs` | UI regions | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | the button of one live source: `Record` while it is connected and not recorded, `Stop` while it is recorded |
//! | [`only`] | fn | the one live source the top bar's button is for, if there is exactly one |
//! | [`RECORD_BUTTON`], [`STOP_RECORDING_BUTTON`] | const | the two names |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`], [`LiveInfo`]; [`LiveCommand`], [`Requests`]; [`crate::theme`] |
//! | Used by | [`super::top_bar`], [`super::source_explorer`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::requests::{LiveCommand, Requests};
use crate::state::{AppState, LiveInfo};
use crate::theme;
use eframe::egui;

/// The button that starts recording a live source, also its accessible name.
pub(crate) const RECORD_BUTTON: &str = "Record";
/// The button that stops a recording, also its accessible name.
pub(crate) const STOP_RECORDING_BUTTON: &str = "Stop";

/// Side of the red mark in the button.
const MARK: f32 = 7.0;
/// The strength of the red in the button's outline.
const OUTLINE: f32 = 0.55;

/// Returns whether `info` is being recorded without an error.
fn is_running(info: &LiveInfo) -> bool {
    info.recording
        .as_ref()
        .is_some_and(|recording| recording.error.is_none())
}

/// Returns the live source that can be recorded or is, when there is exactly
/// one.
pub(crate) fn only(state: &AppState) -> Option<&LiveInfo> {
    let mut sources = state
        .sources()
        .iter()
        .filter_map(crate::state::Source::live_info)
        .filter(|info| info.connected || is_running(info));
    let first = sources.next()?;
    sources.next().is_none().then_some(first)
}

/// Draws a live source's recording button: `Stop` while it records, `Record`
/// while it is connected and does not, nothing when it is neither (a
/// disconnected source that is not being recorded), its text `size` points. A
/// right click on it offers
/// the recordings folder.
pub(crate) fn show(ui: &mut egui::Ui, info: &LiveInfo, size: f32, requests: &mut Requests) {
    let palette = theme::active_palette(ui.ctx());
    let running = is_running(info);
    if !running && !info.connected {
        return;
    }
    let (text, hover) = if running {
        (
            STOP_RECORDING_BUTTON,
            "Stop recording and close the file (right click: open the recordings folder)",
        )
    } else {
        (
            RECORD_BUTTON,
            "Record this source to Documents/Octant/Recordings, from now on (right click: open the recordings folder)",
        )
    };
    let color = if running {
        palette.error
    } else {
        palette.text_primary
    };
    let mark = egui::Id::new("record_mark");
    let drawn = egui::Button::new((
        egui::Atom::custom(mark, egui::Vec2::splat(MARK)),
        egui::RichText::new(text).size(size).color(color),
    ))
    .stroke(egui::Stroke::new(
        1.0_f32,
        palette.error.gamma_multiply(OUTLINE),
    ))
    .atom_ui(ui);
    if let Some(at) = drawn.rect(mark) {
        // A dot records; a square stops, as on a recorder.
        let round = if running { 1.0 } else { MARK / 2.0 };
        ui.painter().rect_filled(at, round, palette.error);
    }
    let button = drawn.response.on_hover_text(hover);
    if button.clicked() {
        requests.run(if running {
            LiveCommand::StopRecording(info.id)
        } else {
            LiveCommand::Record(info.id)
        });
    }
    button.context_menu(|ui| {
        if ui.button("Open the recordings folder").clicked() {
            requests.run(LiveCommand::OpenRecordingsFolder);
            ui.close();
        }
    });
}
