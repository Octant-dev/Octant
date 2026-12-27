//! # Application: Keys
//!
//! The keys and the dropped files that mean the same wherever the pointer is.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/app/keys.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`dialogs`] | fn | the shortcuts of the Connect dialog, the find box and the list of shortcuts |
//! | [`files`] | fn | the shortcuts that open and save, and the files dropped on the window |
//! | [`mark`] | fn | `M`: marks like the Mark button |
//! | [`replay`] | fn | Space, Left and Right: the transport of a replay |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`shortcuts`]; [`FileCommand`], [`Intent`]; [`regions::top_bar::mark`] |
//! | Used by | [`super`] (its `ui`) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::files::workspaces;
use crate::requests::{FileCommand, Requests};
use crate::state::{AppState, Intent};
use crate::ui::{regions, shortcuts, UiState};
use eframe::egui;
use std::path::PathBuf;

/// Opens the Connect dialog, and opens or closes the find box and the list of
/// shortcuts, for their shortcuts.
pub(super) fn dialogs(context: &egui::Context, ui_state: &mut UiState) {
    if context.input_mut(|input| input.consume_shortcut(&shortcuts::CONNECT)) {
        ui_state.connect.show();
    }
    if context.input_mut(|input| input.consume_shortcut(&shortcuts::FIND)) {
        ui_state.finder.toggle();
    }
    if context.input_mut(|input| input.consume_shortcut(&shortcuts::KEYS)) {
        if ui_state.shortcuts_dialog.is_open() {
            ui_state.shortcuts_dialog.close();
        } else {
            ui_state.finder.close();
            ui_state.settings_dialog.close();
            ui_state.shortcuts_dialog.show();
        }
    }
}

/// Returns the commands the frame's input asks for directly: the Open
/// dialog for its shortcut, and opening the files dropped on the window.
pub(super) fn files(context: &egui::Context) -> Vec<FileCommand> {
    let mut commands = Vec::new();
    // The more specific shortcut first, so Ctrl Shift S is not also Ctrl S.
    if context.input_mut(|input| input.consume_shortcut(&shortcuts::SAVE_AS)) {
        commands.push(FileCommand::SaveWorkspaceAs);
    }
    if context.input_mut(|input| input.consume_shortcut(&shortcuts::SAVE)) {
        commands.push(FileCommand::SaveWorkspace);
    }
    if context.input_mut(|input| input.consume_shortcut(&shortcuts::OPEN)) {
        commands.push(FileCommand::ChooseFiles);
    }
    let dropped: Vec<PathBuf> = context.input(|input| {
        input
            .raw
            .dropped_files
            .iter()
            .map(|file| file.path().to_path_buf())
            .filter(|path| !path.as_os_str().is_empty())
            .collect()
    });
    let (workspaces, recordings): (Vec<PathBuf>, Vec<PathBuf>) = dropped
        .into_iter()
        .partition(|path| workspaces::is_workspace(path));
    commands.extend(workspaces.into_iter().map(FileCommand::OpenWorkspace));
    if !recordings.is_empty() {
        commands.push(FileCommand::Open(recordings));
    }
    commands
}

/// Marks the active plot's source when `M` is pressed and no text field has
/// the keyboard (the terminal's send box, a rename).
pub(super) fn mark(context: &egui::Context, state: &AppState, requests: &mut Requests) {
    if context.egui_wants_keyboard_input() {
        return;
    }
    let pressed = context.input_mut(|input| input.consume_shortcut(&shortcuts::MARK));
    if pressed {
        regions::top_bar::mark(state.mark_plan(), requests);
    }
}

/// Returns what the keys of the transport ask for: Space plays or pauses,
/// Left and Right step by a tenth of the window. Nothing while a text field
/// has the keyboard.
pub(super) fn replay(context: &egui::Context) -> Vec<Intent> {
    if context.egui_wants_keyboard_input() {
        return Vec::new();
    }
    let mut intents = Vec::new();
    context.input_mut(|input| {
        if input.consume_shortcut(&shortcuts::PLAY) {
            intents.push(Intent::TogglePlay);
        }
        if input.consume_shortcut(&shortcuts::STEP_BACK) {
            intents.push(Intent::StepPlayhead(-1));
        }
        if input.consume_shortcut(&shortcuts::STEP_ON) {
            intents.push(Intent::StepPlayhead(1));
        }
    });
    intents
}
