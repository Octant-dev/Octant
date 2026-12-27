//! # Shortcuts
//!
//! The keyboard shortcuts of the app, each written once: the frame loop takes
//! them, and every button, menu and hint that names one asks here for its text,
//! so the two cannot drift apart.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/shortcuts.rs` | UI | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`OPEN`], [`SAVE`], [`SAVE_AS`] | const | Ctrl O: the Open dialog; Ctrl S: save the workspace, asking where when it has no file yet; Ctrl Shift S: save it under a new name |
//! | [`CONNECT`], [`FIND`] | const | Ctrl L: the Connect form of a live source; Ctrl K: the Find box |
//! | [`PAGE_BEFORE`], [`PAGE_AFTER`] | const | Ctrl Page Up and Ctrl Page Down: the page before and the one after |
//! | [`MARK`]; [`PLAY`], [`STEP_BACK`], [`STEP_ON`] | const | M: mark this moment; Space, Left and Right: the transport of a replay |
//! | [`KEYS`] | const | F1: the list of shortcuts |
//! | [`COPY`] | const | Ctrl C, which the system turns into a copy event; here for its text only |
//! | [`copies`] | fn | whether [`COPY`] was pressed, and not for a field |
//! | [`escape`] | fn | takes Escape for what asks first, unless a menu or a list is open |
//! | [`text`] | fn | a shortcut as the app writes it: `Ctrl Shift S`, with Cmd on macOS |
//!
//! ## Escape
//!
//! One press closes one thing, the one on top: an open menu or list, which egui
//! closes; then a dialog or the Find box ([`UiState::escape`](super::UiState::escape),
//! before anything is drawn); then the form of a source; then a tab drag, then a
//! maximized panel; and only then it clears the cursors of the plot under the
//! pointer. Each asks [`escape`] in that order, and the first to ask takes it.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `egui` |
//! | Used by | [`crate::app`] (open, save, connect and find), [`crate::ui::regions`] (the pages, the Find box, the menus), the measure table |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use eframe::egui::{Context, Event, Key, KeyboardShortcut, ModifierNames, Modifiers, Popup};

/// Takes this frame's press of Escape and returns `true`, or returns `false`
/// when there is none left, or a menu or a list is open: egui closes that one
/// with it.
pub(crate) fn escape(context: &Context) -> bool {
    !Popup::is_any_open(context)
        && context.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
}

/// Opens the Open dialog.
pub(crate) const OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
/// Saves the workspace, asking where when it has no file yet.
pub(crate) const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
/// Saves the workspace under a new name.
pub(crate) const SAVE_AS: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::S);
/// Opens the Connect form of a live source.
pub(crate) const CONNECT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::L);
/// Finds a channel, a view or a command.
pub(crate) const FIND: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::K);
/// Shows the page before.
pub(crate) const PAGE_BEFORE: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND, Key::PageUp);
/// Shows the page after.
pub(crate) const PAGE_AFTER: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND, Key::PageDown);
/// Marks this moment of the active plot's source.
pub(crate) const MARK: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::M);
/// Plays or pauses a replay.
pub(crate) const PLAY: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::Space);
/// Steps a replay back.
pub(crate) const STEP_BACK: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::NONE, Key::ArrowLeft);
/// Steps a replay on.
pub(crate) const STEP_ON: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::NONE, Key::ArrowRight);
/// Shows the list of shortcuts.
pub(crate) const KEYS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::F1);
/// Copies what the pointer is over.
pub(crate) const COPY: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::C);

/// Every shortcut, for the test that the list of them has each.
#[cfg(test)]
pub(crate) const ALL: [KeyboardShortcut; 13] = [
    OPEN,
    SAVE,
    SAVE_AS,
    CONNECT,
    FIND,
    PAGE_BEFORE,
    PAGE_AFTER,
    MARK,
    PLAY,
    STEP_BACK,
    STEP_ON,
    KEYS,
    COPY,
];

/// Returns whether the user pressed [`COPY`] this frame for something other than
/// the text of a field being typed in.
pub(crate) fn copies(ctx: &Context) -> bool {
    let pressed = ctx.input(|input| {
        // The window system says Copy for it; a key event that says it with the
        // modifier is the same press.
        input.events.iter().any(|event| match event {
            Event::Copy => true,
            Event::Key {
                key: Key::C,
                pressed,
                modifiers,
                ..
            } => *pressed && modifiers.command,
            _ => false,
        })
    });
    pressed && !ctx.egui_wants_keyboard_input()
}

/// Returns `shortcut` as the app writes it, such as `Ctrl Shift S`: the keys
/// with a space between them, and Cmd for Ctrl on macOS.
pub(crate) fn text(shortcut: KeyboardShortcut) -> String {
    shortcut
        .format(&ModifierNames::NAMES, cfg!(target_os = "macos"))
        .replace('+', " ")
        .replace("Page", "Page ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_is_written_as_its_keys_with_spaces() {
        let control = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        assert_eq!(text(OPEN), format!("{control} O"));
        assert_eq!(text(PAGE_BEFORE), format!("{control} Page Up"));
        assert_eq!(text(PAGE_AFTER), format!("{control} Page Down"));
        if !cfg!(target_os = "macos") {
            assert_eq!(text(SAVE_AS), "Ctrl Shift S");
        }
    }
}
