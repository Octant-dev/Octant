//! # User Interface
//!
//! Everything egui draws: [`regions`] (the shell's areas) and the [`views`] they host, which read
//! [`AppState`] and emit [`Intent`](crate::state::Intent)s, built from [`widgets`] (reusable pieces
//! that know nothing about the application). This file declares them and
//! owns [`UiState`], the widget-local state.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/mod.rs` | UI | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`UiState`] | struct | widget state kept across frames: panel visibility, the theme cross-fade, the Connect form, the Settings dialog and the Find box |
//! | [`PanelVisibility`] | struct | which of Sources, Timeline and Selection are shown |
//! | [`regions`], [`views`], [`widgets`], [`theme_transition`], [`format`](mod@format), [`shortcuts`], [`traces`] | modules | see the diagram below |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ThemeTransition`] |
//! | Used by | [`crate::app::OctantApp`] (owns [`UiState`], calls every region) |
//!
//! ## Two kinds of state
//!
//! | Kind | Lives in | Changed by | Examples |
//! |---|---|---|---|
//! | Application state | [`AppState`] | [`AppState::apply`] only | the color scheme |
//! | Widget state | [`UiState`] | widgets, directly | panel visibility, a theme cross-fade in progress, the Connect form's typed values |
//!
//! Widget state is what egui widgets need a `&mut` to, has no meaning
//! outside its widget, and is not worth an intent. Anything another region
//! could care about is application state.
//!
//! ```mermaid
//! flowchart TB
//!     regions["regions<br/><i>top_bar · status · source_explorer<br/>inspector · timeline · workspace</i>"]
//!     widgets["widgets<br/><i>icon · logo · button · chrome</i>"]
//!     transition["theme_transition"]
//!     theme["crate::theme"]
//!     regions --> widgets
//!     widgets --> theme
//!     transition --> theme
//! ```
//!
//! [`AppState`]: crate::state::AppState
//! [`AppState::apply`]: crate::state::AppState::apply
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod dock;
pub(crate) mod format;
pub(crate) mod regions;
pub(crate) mod shortcuts;
pub(crate) mod theme_transition;
pub(crate) mod traces;
pub(crate) mod views;
pub(crate) mod widgets;

use theme_transition::ThemeTransition;

/// Which of the hideable regions are shown. The top-bar toggles flip these;
/// the central area takes the space of whatever is hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PanelVisibility {
    /// The Sources panel on the left.
    pub(crate) sources: bool,
    /// The timeline at the bottom.
    pub(crate) timeline: bool,
    /// The Selection panel on the right.
    pub(crate) selection: bool,
}

impl Default for PanelVisibility {
    /// Starts with every region shown.
    fn default() -> Self {
        Self {
            sources: true,
            timeline: true,
            selection: true,
        }
    }
}

/// Widget-local state that persists across frames.
#[derive(Default)]
pub(crate) struct UiState {
    /// Which hideable regions are shown.
    pub(crate) panels: PanelVisibility,
    /// The cross-fade of a theme switch in progress, if any.
    pub(crate) theme_transition: ThemeTransition,
    /// The Connect form of a live source: open or not, and what it holds.
    pub(crate) connect: regions::connect::form::ConnectForm,
    /// Whether the Settings dialog is open.
    pub(crate) settings_dialog: regions::settings_dialog::SettingsDialog,
    /// Whether the list of shortcuts is open.
    pub(crate) shortcuts_dialog: regions::shortcuts_dialog::ShortcutsDialog,
    /// The box that finds channels, views and commands.
    pub(crate) finder: regions::find::Finder,
}

impl UiState {
    /// Closes the dialog on top when Escape is pressed. Called before the
    /// regions are drawn: what lies under a dialog is drawn before it, and
    /// would take the press.
    pub(crate) fn escape(&mut self, context: &eframe::egui::Context) {
        let open = self.finder.is_open()
            || self.shortcuts_dialog.is_open()
            || self.settings_dialog.is_open()
            || self.connect.is_open();
        if !open || !shortcuts::escape(context) {
            return;
        }
        if self.finder.is_open() {
            self.finder.close();
        } else if self.shortcuts_dialog.is_open() {
            self.shortcuts_dialog.close();
        } else if self.settings_dialog.is_open() {
            self.settings_dialog.close();
        } else {
            self.connect.hide();
        }
    }
}
