//! # Sources: Menus
//!
//! The menu a right-click on a name opens. A source's offers what can be done
//! with it: compare, export, align, its run, its terminal, its device file, and
//! removing it. An entry that would lose data asks first, in the menu itself.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/source_explorer/menu.rs` | UI regions | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`source_menu`] | fn | the menu of a source, by what it is: a file compares, aligns and exports; a live source has its device file, its terminal and its export; the source of differences can only be removed |
//! | [`name_menu`] | fn | the menu of a name, with the contents given: a click inside does not close it, and a question left open is forgotten when it closes |
//! | [`confirmed_removal`] | fn | an item that asks first, inline, with a red `Remove` and `Cancel` |
//! | [`COMPARE`], [`EXPORT_WHOLE`], [`EXPORT_VISIBLE`], [`CANCEL_EXPORT`], [`OPEN_TERMINAL`], [`REMEMBER_DEVICE`], [`UPDATE_DEVICE`], [`CONFIRM_UPDATE_DEVICE`], [`OPEN_DEVICES_FOLDER`] | const | the items' texts |
//! | [`REMOVE_SOURCE`], [`REMOVE_DISCONNECTED`], [`CONFIRM_REMOVE`] | const | Remove (a file at once; a live source asks first), Remove all disconnected sources when two or more are, and the button that confirms |
//! | [`COMPARE_NEEDS_TWO`], [`COMPARE_TOO_MANY`], [`REMOVE_NEEDS_DISCONNECT`], [`REMOVE_NEEDS_EXPORT_CANCELLED`] | const | why an item is disabled |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Source`], [`AppState`]; [`Requests`]; [`run_details`], [`align_form`] (the forms it opens) |
//! | Used by | [`super::header`], [`super::channel_row`](mod@super::channel_row), [`super::events`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::requests::{FileCommand, LiveCommand, Requests};
use crate::state::{AppState, Intent, LiveId, LiveInfo, LiveKind, Source};
use crate::theme;
use crate::ui::regions::{align_form, run_details};
use eframe::egui;

/// The entry of a source's name menu that exports all of it to CSV.
pub(crate) const EXPORT_WHOLE: &str = "Export to CSV\u{2026}";
/// The entry that exports only the visible range.
pub(crate) const EXPORT_VISIBLE: &str = "Export the visible range to CSV\u{2026}";
/// The entry of a connected live source's name menu that opens its terminal.
pub(crate) const OPEN_TERMINAL: &str = "Open the terminal";
/// The entry of a serial, UDP or TCP source's name menu that writes a device file
/// from it.
pub(crate) const REMEMBER_DEVICE: &str = "Remember this device";
/// The entry of a source that is read as a device file: rewrites that file.
pub(crate) const UPDATE_DEVICE: &str = "Update device file";
/// The button that confirms rewriting the device file.
pub(crate) const CONFIRM_UPDATE_DEVICE: &str = "Overwrite";
/// The entry that shows the devices folder.
pub(crate) const OPEN_DEVICES_FOLDER: &str = "Open the devices folder";
/// The entry that stops a running export.
pub(crate) const CANCEL_EXPORT: &str = "Cancel the export";
/// The entry of a file source's name menu that compares the two sources
/// chosen with Ctrl+click.
pub(crate) const COMPARE: &str = "Compare\u{2026}";
/// Why Compare is disabled with fewer than two sources chosen.
pub(crate) const COMPARE_NEEDS_TWO: &str =
    "Choose two sources first: Ctrl+click their names. The first chosen is the reference.";
/// Why Compare is disabled with more than two sources chosen.
pub(crate) const COMPARE_TOO_MANY: &str =
    "Compare takes exactly two sources: Ctrl+click a chosen name to take it out.";

/// The entry of a source's name menu that removes a source that is not
/// connected.
pub(crate) const REMOVE_SOURCE: &str = "Remove";
/// The entry of a disconnected live source's menu that removes every
/// disconnected live source.
pub(crate) const REMOVE_DISCONNECTED: &str = "Remove all disconnected sources";
/// The red button that confirms removing live sources, whose samples are
/// kept only in memory.
pub(crate) const CONFIRM_REMOVE: &str = "Remove";
/// What a disabled Remove says of a connected source.
pub(crate) const REMOVE_NEEDS_DISCONNECT: &str = "Disconnect first";
/// What a disabled Remove says of a source being exported.
pub(crate) const REMOVE_NEEDS_EXPORT_CANCELLED: &str = "Cancel the export first";
/// Where the menu being drawn is remembered, for the question it may ask.
const CURRENT_MENU: &str = "source_menu_current";
/// Where the question a menu has asked is kept: the menu and what it asks.
const OPEN_QUESTION: &str = "source_menu_question";

/// Opens the menu of `source` from its name: what can be done with it, by what
/// it is.
pub(super) fn source_menu(
    name: &egui::Response,
    source: &Source,
    state: &AppState,
    requests: &mut Requests,
) {
    name_menu(name, |ui| {
        // The source of the differences has no file and no connection: it can
        // only be taken away.
        if !source.is_derived() {
            match source.live_info() {
                Some(info) => connection_items(ui, info, requests),
                None => compare_item(ui, state.selected_sources(), requests),
            }
            export_items(ui, source, state, requests);
            form_items(ui, source);
            ui.separator();
        }
        remove_items(ui, source, state, requests);
    });
}

/// Draws the item `text`, and closes the menu when it is chosen. Returns
/// whether it was.
fn item(ui: &mut egui::Ui, text: &str) -> bool {
    let chosen = ui.button(text).clicked();
    if chosen {
        ui.close();
    }
    chosen
}

/// The Compare item of a file: it compares the two sources chosen, and says
/// why it cannot when they are not two.
fn compare_item(ui: &mut egui::Ui, chosen: &[String], requests: &mut Requests) {
    let reason = match chosen {
        [a, b] => {
            if item(ui, COMPARE) {
                requests.intents.push(Intent::Compare {
                    a: a.clone(),
                    b: b.clone(),
                });
            }
            return;
        }
        [] | [_] => COMPARE_NEEDS_TWO,
        _ => COMPARE_TOO_MANY,
    };
    ui.add_enabled(false, egui::Button::new(COMPARE))
        .on_disabled_hover_text(reason);
}

/// The items of a live source's connection: its device file, unless it is the
/// simulator, and its terminal while it is connected.
fn connection_items(ui: &mut egui::Ui, info: &LiveInfo, requests: &mut Requests) {
    if info.kind != LiveKind::Simulator {
        let file = info.device.as_ref().map(|(_, file)| file.as_str());
        device_items(ui, info.id, file, requests);
        ui.separator();
    }
    if info.connected && item(ui, OPEN_TERMINAL) {
        requests.run(LiveCommand::OpenTerminal(info.id));
    }
}

/// The items that remember a serial, UDP or TCP source as a device: a new file, or,
/// for a source read as the device file `file`, a rewrite of that file after a
/// confirmation that names it; and the devices folder.
fn device_items(ui: &mut egui::Ui, id: LiveId, file: Option<&str>, requests: &mut Requests) {
    match file {
        None => {
            if item(ui, REMEMBER_DEVICE) {
                requests.run(LiveCommand::RememberDevice { id, update: false });
            }
        }
        Some(file) if is_asking(ui, "update_device") => {
            ui.label(format!("Overwrite {file}?"));
            ui.horizontal(|ui| {
                if item(ui, CONFIRM_UPDATE_DEVICE) {
                    requests.run(LiveCommand::RememberDevice { id, update: true });
                    ask(ui, None);
                }
                if ui.button("Cancel").clicked() {
                    ask(ui, None);
                }
            });
        }
        Some(_) => {
            if ui.button(UPDATE_DEVICE).clicked() {
                ask(ui, Some("update_device"));
            }
        }
    }
    if item(ui, OPEN_DEVICES_FOLDER) {
        requests.run(LiveCommand::OpenDevicesFolder);
    }
}

/// The items that export a source to CSV, all of it or the visible range; or
/// the one that cancels the export that runs.
fn export_items(ui: &mut egui::Ui, source: &Source, state: &AppState, requests: &mut Requests) {
    if is_exporting(source, state) {
        if item(ui, CANCEL_EXPORT) {
            requests.run(FileCommand::CancelExport(source.name.clone()));
        }
        return;
    }
    for (text, visible) in [(EXPORT_WHOLE, false), (EXPORT_VISIBLE, true)] {
        if item(ui, text) {
            requests.run(FileCommand::ExportCsv {
                source: source.name.clone(),
                visible,
            });
        }
    }
}

/// Returns whether `source` is being exported.
fn is_exporting(source: &Source, state: &AppState) -> bool {
    let mut exports = state.exports().iter();
    exports.any(|export| export.source == source.name)
}

/// The items that open a form about a source: its run, when it has a file to
/// keep it in, and its offset, unless it is live, which is never moved.
fn form_items(ui: &mut egui::Ui, source: &Source) {
    if source.run_file_path().is_some() && item(ui, run_details::RUN_DETAILS) {
        run_details::ask_to_open(ui, &source.name);
    }
    if source.live_info().is_none() && item(ui, align_form::ALIGN) {
        align_form::ask_to_open(ui, &source.name);
    }
}

/// The items that remove a source: Remove (disabled with its reason while the
/// source is connected or being exported; a live source's asks first, inline,
/// because its samples are not saved anywhere), and, on a disconnected live
/// source, Remove all disconnected sources when there are two or more.
fn remove_items(ui: &mut egui::Ui, source: &Source, state: &AppState, requests: &mut Requests) {
    let connected = source.live_info().is_some_and(|info| info.connected);
    if connected || is_exporting(source, state) {
        let reason = if connected {
            REMOVE_NEEDS_DISCONNECT
        } else {
            REMOVE_NEEDS_EXPORT_CANCELLED
        };
        ui.add_enabled(false, egui::Button::new(REMOVE_SOURCE))
            .on_disabled_hover_text(reason);
        return;
    }
    let name = &source.name;
    let is_live = source.live_info().is_some();
    let removed = if is_live {
        let question = format!("Remove {name}: its samples are not saved");
        confirmed_removal(ui, "remove", (REMOVE_SOURCE, &question))
    } else {
        ui.button(REMOVE_SOURCE).clicked()
    };
    if removed {
        requests.intents.push(Intent::RemoveSource(name.clone()));
        ui.close();
    }
    let disconnected = state.disconnected_live_count();
    if is_live && disconnected >= 2 {
        let question = format!("Remove {disconnected} sources: their samples are not saved");
        if confirmed_removal(ui, "remove_all", (REMOVE_DISCONNECTED, &question)) {
            requests.intents.push(Intent::RemoveDisconnectedSources);
            ui.close();
        }
    }
}

/// The context menu of a source's name. A click inside does not close it (a
/// live source's Remove asks first, inline, in the menu); an entry that acts
/// closes it itself.
/// A question an entry asked and the menu was closed on is forgotten: the next
/// time the menu opens it shows the entry, not the question.
pub(super) fn name_menu(name: &egui::Response, content: impl FnOnce(&mut egui::Ui)) {
    let menu = name.id;
    let shown = egui::Popup::context_menu(name)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.data_mut(|data| data.insert_temp(egui::Id::new(CURRENT_MENU), menu));
            content(ui);
        });
    if shown.is_none() {
        name.ctx.data_mut(|data| {
            let key = egui::Id::new(OPEN_QUESTION);
            if data
                .get_temp::<(egui::Id, &'static str)>(key)
                .is_some_and(|(asked, _)| asked == menu)
            {
                data.remove::<(egui::Id, &'static str)>(key);
            }
        });
    }
}

/// Returns whether the menu being drawn is asking `what`.
fn is_asking(ui: &egui::Ui, what: &'static str) -> bool {
    ui.data(|data| {
        let menu = data.get_temp::<egui::Id>(egui::Id::new(CURRENT_MENU));
        data.get_temp::<(egui::Id, &'static str)>(egui::Id::new(OPEN_QUESTION))
            .is_some_and(|(asked, kind)| Some(asked) == menu && kind == what)
    })
}

/// Makes the menu being drawn ask `what`, or nothing.
fn ask(ui: &egui::Ui, what: Option<&'static str>) {
    ui.data_mut(|data| {
        let key = egui::Id::new(OPEN_QUESTION);
        match (what, data.get_temp::<egui::Id>(egui::Id::new(CURRENT_MENU))) {
            (Some(what), Some(menu)) => {
                data.insert_temp(key, (menu, what));
            }
            _ => data.remove::<(egui::Id, &'static str)>(key),
        }
    });
}

/// An item that asks first, inline, as `Remember this device` asks before it
/// overwrites: the item `(item, question)` becomes the question with a red
/// `Remove` and `Cancel`. Returns whether `Remove` was pressed.
pub(super) fn confirmed_removal(
    ui: &mut egui::Ui,
    what: &'static str,
    (item, question): (&str, &str),
) -> bool {
    if !is_asking(ui, what) {
        if ui.button(item).clicked() {
            ask(ui, Some(what));
        }
        return false;
    }
    let palette = theme::active_palette(ui.ctx());
    ui.label(question);
    let mut confirmed = false;
    ui.horizontal(|ui| {
        let remove = egui::Button::new(egui::RichText::new(CONFIRM_REMOVE).color(palette.error));
        if ui.add(remove).clicked() {
            ask(ui, None);
            confirmed = true;
        }
        if ui.button("Cancel").clicked() {
            ask(ui, None);
        }
    });
    confirmed
}
