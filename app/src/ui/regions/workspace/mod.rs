//! # Workspace
//!
//! The central area: whatever space the edge panels leave. While nothing is
//! open it shows the [welcome page](welcome); once a recording or a
//! 3D view is open, the [dock](crate::ui::dock) of views.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/workspace/mod.rs` | UI regions | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`render`] | fn | fills the remaining space with the welcome page or the dock, collecting their requests |
//! | [`is_welcome`] | fn | whether the welcome page has the window: nothing is open or being connected |
//! | [`notices`] | module | messages such as why a file did not open, shown by both pages |
//! | [`picture`] | module | the welcome page's picture |
//! | [`scenes`] | module | what each picture shows |
//! | [`welcome`] | module | the page shown while nothing is open |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`welcome::show`], [`crate::ui::dock::show`]; [`AppState`]; [`Requests`]; [`crate::theme`] (the active palette) |
//! | Used by | [`crate::app::OctantApp`] (last region, so it takes what is left) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod notices;
pub(crate) mod picture;
pub(crate) mod scenes;
pub(crate) mod welcome;

use crate::requests::Requests;
use crate::state::AppState;
use crate::theme;
use crate::ui::regions::connect::form::ConnectForm;
use eframe::egui;

/// Room around the notices while a connection waits.
const NOTICE_INSET: f32 = 16.0;

/// Returns whether the welcome page has the whole window under the top bar:
/// with no source open, no connection waiting for its first data and no 3D
/// view or map, the panels would be empty.
pub(crate) fn is_welcome(state: &AppState) -> bool {
    state.sources().is_empty()
        && state.pending_connections().next().is_none()
        && !has_picture(state)
}

/// Returns whether a view is open that shows something before any data.
fn has_picture(state: &AppState) -> bool {
    state.views().iter().any(|view| view.kind.is_picture())
}

/// What the workspace says while a connection waits for its first data.
pub(crate) const WAITING: &str = "Waiting for the first data\u{2026}";

/// Draws the sheet shown while a connection waits for its first data, with
/// the notices there are.
fn waiting(ui: &mut egui::Ui, area: egui::Rect, state: &AppState, requests: &mut Requests) {
    let palette = theme::active_palette(ui.ctx());
    ui.painter().add(super::sheet_frame(palette).paint(area));
    let inner = area.shrink(NOTICE_INSET);
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        notices::show(ui, state.notices(), requests);
    });
    let place = egui::Rect::from_center_size(area.center(), egui::vec2(area.width(), 20.0));
    ui.put(
        place,
        egui::Label::new(
            egui::RichText::new(WAITING)
                .size(theme::TEXT_LEAD)
                .color(palette.text_muted),
        ),
    );
}

/// Fills the space the edge panels leave with the content background and
/// shows the welcome page, or the dock once a recording is open.
pub(crate) fn render(
    ui: &mut egui::Ui,
    state: &AppState,
    form: &mut ConnectForm,
    requests: &mut Requests,
) {
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(theme::active_palette(ui.ctx()).panel_background))
        .show(ui, |ui| {
            let area = ui.max_rect();
            if is_welcome(state) {
                welcome::show(ui, area, state, form, requests);
            } else if state.sources().is_empty() && !has_picture(state) {
                waiting(ui, area, state, requests);
            } else {
                picture::forget(ui.ctx());
                crate::ui::dock::show(ui, area, state, requests);
            }
        });
}
