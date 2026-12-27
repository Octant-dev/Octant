//! # Sources: Add Menu
//!
//! The `+` button of the Sources panel and the menu it opens: open a file,
//! connect a live source, or connect at once to a device file that names a UDP
//! port.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/source_explorer/add_menu.rs` | UI regions | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`add_menu`] | fn | draws the button at the right end of the title row and, below it, its menu |
//! | [`ADD_BUTTON`], [`MENU_OPEN`], [`MENU_CONNECT`], [`MENU_BINARY_SIMULATOR`] | const | the accessible name of the button, and the entries; the first two show their shortcut after the name |
//! | [`MENU_WIDTH`] | const | the widest the menu gets: under 240 pt |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ConnectForm`] (the form, the device files it lists); [`shortcuts`]; [`Requests`] |
//! | Used by | [`super::render`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::devices::folder::ask_for_devices;
use crate::live::ConnectRequest;
use crate::requests::{FileCommand, LiveCommand, Requests};
use crate::theme;
use crate::ui::regions::connect::form::ConnectForm;
use crate::ui::shortcuts;
use crate::worker::Listing;
use eframe::egui;

/// The widest the title row's menu may be, in points.
pub(crate) const MENU_WIDTH: f32 = 220.0;
/// The title row's button that opens the menu, also its accessible name.
pub(crate) const ADD_BUTTON: &str = "Add source";
/// The menu's Open item.
pub(crate) const MENU_OPEN: &str = "Open file\u{2026}";
/// The menu's item that connects the binary simulator.
pub(crate) const MENU_BINARY_SIMULATOR: &str = "Simulator (binary)";
/// The binary simulator's rate in the menu, in fast frames a second.
const BINARY_SIMULATOR_RATE_HZ: u32 = 100;
/// The menu's Connect item.
pub(crate) const MENU_CONNECT: &str = "Connect\u{2026}";
/// The menu's item for the layout of another workspace.
pub(crate) const MENU_LAYOUT: &str = "Use a layout\u{2026}";
/// What it says on hover.
const LAYOUT_HINT: &str = "Show the open data in the views, colors and limits of a saved workspace";
/// Gap between an item's name and its shortcut.
const SHORTCUT_GAP: f32 = 18.0;

/// Draws the `+` button at the right end of the title row and, below it, the
/// menu it opens: Open file… and Connect…, each with its shortcut after its
/// name, and, while there is data (`any_open`), Use a layout….
pub(super) fn add_menu(
    ui: &mut egui::Ui,
    form: &mut ConnectForm,
    any_open: bool,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    let plus = ui.add(
        egui::Button::new(theme::body("+", palette.text_primary))
            .stroke(egui::Stroke::NONE)
            .min_size(egui::vec2(22.0, 20.0)),
    );
    plus.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, ADD_BUTTON));
    if plus.clicked() {
        // The device files are read again each time the menu opens.
        form.devices.invalidate();
    }
    let devices = form.devices.listing();
    if devices == Listing::Idle {
        ask_for_devices(&mut form.devices, ui.ctx());
    }
    egui::Popup::menu(&plus).show(|ui| {
        ui.set_max_width(MENU_WIDTH);
        if menu_item(ui, MENU_OPEN, shortcuts::OPEN).clicked() {
            requests.run(FileCommand::ChooseFiles);
            ui.close();
        }
        if menu_item(ui, MENU_CONNECT, shortcuts::CONNECT).clicked() {
            form.show();
            ui.close();
        }
        let layout = ui.add_enabled(any_open, egui::Button::new(MENU_LAYOUT));
        if layout.on_hover_text(LAYOUT_HINT).clicked() {
            requests.run(FileCommand::ChooseLayout);
            ui.close();
        }
        if ui.button(MENU_BINARY_SIMULATOR).clicked() {
            requests.run(LiveCommand::Connect(ConnectRequest::BinarySimulator {
                rate_hz: BINARY_SIMULATOR_RATE_HZ,
                line_limit: None,
            }));
            ui.close();
        }
        // A device file that matches a network address is an item by name.
        if let Listing::Found(entries) = &devices {
            for (entry, port) in crate::devices::folder::udp_devices(entries) {
                let label = format!("{} (UDP {port})", entry.title());
                if ui.button(label).clicked() {
                    if let Some(request) = ConnectRequest::udp_as(entry, port) {
                        requests.run(LiveCommand::Connect(request));
                    }
                    ui.close();
                }
            }
            for (entry, address) in crate::devices::folder::tcp_devices(entries) {
                let label = format!("{} (TCP {address})", entry.title());
                if ui.button(label).clicked() {
                    if let Some(request) = ConnectRequest::tcp_as(entry, address) {
                        requests.run(LiveCommand::Connect(request));
                    }
                    ui.close();
                }
            }
        }
    });
}

/// Draws one menu item: its name and, after it, its shortcut in muted text,
/// as one button (no right-to-left layout, which would stretch a menu to the
/// window's width).
fn menu_item(ui: &mut egui::Ui, name: &str, shortcut: egui::KeyboardShortcut) -> egui::Response {
    let palette = theme::active_palette(ui.ctx());
    let keys = shortcuts::text(shortcut);
    let mut job = egui::text::LayoutJob::default();
    job.append(
        name,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(theme::TEXT_BODY),
            color: palette.text_primary,
            ..Default::default()
        },
    );
    job.append(
        &keys,
        SHORTCUT_GAP,
        egui::TextFormat {
            font_id: egui::FontId::proportional(theme::TEXT_LABEL),
            color: palette.text_muted,
            ..Default::default()
        },
    );
    let item = ui.add(egui::Button::new(job).frame(false));
    item.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    item
}
