//! # Application: Layout
//!
//! Lays the regions out for one frame. Their order is part of the layout: each
//! egui panel claims an edge of the space that is left (see [`regions`]).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/app/layout.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`OctantApp::render`] | fn | draws every region and returns what the user asked for; reads the state only |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | every module of [`regions`]; [`UiState`](crate::ui::UiState); [`crate::ui::views::terminal::show_window`] |
//! | Used by | [`super`] (its `ui`) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::OctantApp;
use crate::frame_time::FrameTime;
use crate::requests::Requests;
use crate::theme;
use crate::ui::{regions, PanelVisibility};
use eframe::egui;

impl OctantApp {
    /// Lays out every region for one frame and returns what the user asked
    /// for. Reads state only.
    pub(super) fn render(&mut self, ui: &mut egui::Ui) -> Requests {
        let mut requests = Requests::default();
        self.ui_state.escape(ui.ctx());
        let state = &self.state;
        // The ground: it shows between the sheets.
        ui.painter().rect_filled(
            ui.max_rect(),
            0.0,
            theme::active_palette(ui.ctx()).panel_background,
        );
        let frame_time = self.frame_time.as_ref().map(FrameTime::text);
        regions::top_bar::render(
            ui,
            state,
            &mut self.ui_state,
            frame_time.as_deref(),
            &mut requests,
        );
        let welcome = regions::workspace::is_welcome(state);
        let mut panels = self.ui_state.panels;
        if welcome {
            // The welcome page has the window to itself.
            panels = PanelVisibility {
                sources: false,
                timeline: false,
                selection: false,
            };
        } else {
            regions::edges(ui);
        }
        // The timeline lies under the workspace, between the side panels; in
        // a narrow window it takes the whole width instead.
        let narrow = ui.available_width() < theme::TIMELINE_BETWEEN_PANELS;
        if panels.timeline && narrow {
            regions::timeline::render(ui, state, &mut requests);
        }
        if panels.sources {
            regions::source_explorer::render(ui, state, &mut self.ui_state.connect, &mut requests);
        }
        if panels.selection {
            regions::inspector::render(ui, state, &mut requests);
        }
        if panels.timeline && !narrow {
            regions::timeline::render(ui, state, &mut requests);
        }
        regions::workspace::render(ui, state, &mut self.ui_state.connect, &mut requests);
        regions::drop_overlay::render(ui);
        regions::connect::render(ui.ctx(), &mut self.ui_state.connect, &mut requests);
        regions::settings_dialog::render(ui.ctx(), state, &mut self.ui_state, &mut requests);
        regions::shortcuts_dialog::render(ui.ctx(), &mut self.ui_state.shortcuts_dialog);
        regions::find::render(ui.ctx(), state, &mut self.ui_state, &mut requests);
        // Last, over the dialogs.
        regions::window_frame::render(ui.ctx());
        // A terminal popped out of the dock has a window of its own.
        crate::ui::views::terminal::show_window(ui.ctx(), state);
        requests
    }
}
