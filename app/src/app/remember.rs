//! # Application: What Is Remembered
//!
//! Starts the app from the settings of the last launch, and writes what changed
//! among them: the theme, the welcome picture, the live memory, the dialogs'
//! folders and the files opened last as they change, the window when the app
//! closes.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/app/remember.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`OctantApp::with_settings`] | fn | starts from the remembered settings and tells the user what reading them found; without it the app reads and writes no settings, which is what every test's window does |
//! | [`OctantApp::remember`] | fn | writes what changed since the last write |
//! | [`OctantApp::watch_window`], [`OctantApp::remember_window`] | fn | see where the window is, and write it once |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Settings`], [`Store`]; [`WindowWatch`](super::placement::WindowWatch); [`theme::show`] |
//! | Used by | [`super`], [`super::window`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::OctantApp;
use crate::settings::{Note, Settings, Store};
use crate::state::Intent;
use crate::theme;
use eframe::egui;

impl OctantApp {
    /// Starts from the remembered `settings` read with `store`, and tells the
    /// user what reading them found (`notes`). Without this the app reads and
    /// writes no settings, which is what every test's window does.
    pub(crate) fn with_settings(
        mut self,
        context: &egui::Context,
        store: Store,
        settings: Settings,
        notes: Vec<Note>,
    ) -> Self {
        self.state.apply(Intent::SetColorScheme(settings.theme));
        theme::show(context, settings.theme);
        self.state
            .apply(Intent::SetWelcomePicture(settings.welcome_picture));
        self.state
            .start_live_memory(settings.live_memory_mib, store.ceiling_mib());
        self.files.set_folders(settings.folders.clone());
        self.state.start_recent(settings.recent.clone());
        self.settings = settings;
        self.store = store;
        self.tell(notes);
        self
    }

    /// Writes what changed among the remembered values since the last write.
    /// The window is written when the app closes.
    pub(super) fn remember(&mut self) {
        let current = Settings {
            theme: self.state.color_scheme(),
            welcome_picture: self.state.welcome_picture(),
            live_memory_mib: self.state.live_memory_mib(),
            folders: self.files.folders(),
            recent: self.state.recent().clone(),
            window: self.settings.window,
        };
        if current != self.settings {
            self.write(current);
        }
    }

    /// Notes where the window is, and brings it back to the main screen when
    /// it opened off every one.
    pub(super) fn watch_window(&mut self, context: &egui::Context) {
        let remembered = self.settings.window.rect;
        let back = context.input(|input| self.window.see(input.viewport(), remembered));
        let Some(maximized) = back else {
            return;
        };
        context.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::Pos2::ZERO));
        if maximized {
            context.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
    }

    /// Writes the window's rectangle and whether it is maximized, once, as the
    /// app closes; nothing when no frame has shown the window.
    pub(super) fn remember_window(&mut self) {
        if let Some(window) = self.window.to_remember(self.settings.window) {
            self.write(Settings {
                window,
                ..self.settings.clone()
            });
        }
    }

    /// Writes `settings`, and tells the user what went wrong.
    fn write(&mut self, settings: Settings) {
        let notes = self.store.save(&settings);
        self.settings = settings;
        self.tell(notes);
    }

    /// Tells the user `notes`.
    fn tell(&mut self, notes: Vec<Note>) {
        for note in notes {
            self.state.notify(note.level, note.text);
        }
    }
}
