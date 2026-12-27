//! # Connect Form: Lists
//!
//! The two lists of the dialog: the serial ports the system has, and the device
//! files of the devices folder. Both are asked for on a worker, so the dialog
//! never waits. A port that a device file matches is offered by the name of the
//! device, and connects at once.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/connect/lists.rs` | UI | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`port_list`] | fn | the serial ports, with what answers on each when a device file says |
//! | [`device_fields`] | fn | the device files, one of which the data is read as |
//! | [`REFRESH_BUTTON`], [`KNOWN_MORE`], [`NO_DEVICE_CHOICE`] | const | the names of what the lists offer |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ConnectForm`]; [`rank_matches`], [`ask_for_devices`], [`ask_for_ports`]; [`crate::theme`] |
//! | Used by | [`super::settings`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::form::ConnectForm;
use crate::devices::folder::{ask_for_devices, rank_matches, DeviceEntry};
use crate::live::{ask_for_ports, ConnectRequest};
use crate::requests::Requests;
use crate::theme;
use crate::ui::widgets::button;
use crate::ui::widgets::scroll;
use crate::worker::Listing;
use eframe::egui;
use std::fmt::Write as _;

/// The button that asks the system for its serial ports again.
pub(crate) const REFRESH_BUTTON: &str = "Refresh";
/// The button after a known port that fills the form from its device file.
pub(crate) const KNOWN_MORE: &str = "\u{2026}";
/// The choice of no device file: the settings of the form alone.
pub(crate) const NO_DEVICE_CHOICE: &str = "None (use these settings)";
/// The tallest the list of ports grows before it scrolls, in points.
const PORT_LIST_HEIGHT: f32 = 180.0;

/// The Device choice: no device file, or one of the files of the devices
/// folder, which is read on a thread of its own when the form is opened. A
/// file that is refused is listed muted, with its error on hover, and cannot
/// be chosen.
pub(super) fn device_fields(ui: &mut egui::Ui, form: &mut ConnectForm) {
    let palette = theme::active_palette(ui.ctx());
    let listing = form.devices.listing();
    if listing == Listing::Idle {
        ask_for_devices(&mut form.devices, ui.ctx());
    }
    caption(ui, "Device");
    match &listing {
        Listing::Idle | Listing::Loading => {
            ui.label(theme::small(
                "Looking for device files…",
                palette.text_muted,
            ));
        }
        Listing::Failed(reason) => {
            ui.add(
                egui::Label::new(theme::small(
                    format!("Could not read the devices folder: {reason}"),
                    palette.warning,
                ))
                .wrap(),
            );
        }
        Listing::Found(_) => {}
    }
    let shown =
        egui::ScrollArea::vertical()
            .id_salt("connect_devices")
            .max_height(PORT_LIST_HEIGHT)
            .show(ui, |ui| {
                if button::row(ui, form.device.is_none(), NO_DEVICE_CHOICE).clicked() {
                    form.device = None;
                }
                let Listing::Found(entries) = &listing else {
                    return;
                };
                for entry in entries.iter() {
                    match &entry.device {
                        Ok(device) => {
                            let chosen = form
                                .device
                                .as_ref()
                                .is_some_and(|chosen| chosen.file == entry.file);
                            let row = button::row(ui, chosen, entry.title()).on_hover_text(
                                format!("{} ({})", device.spec().name, entry.file_name),
                            );
                            if row.clicked() {
                                form.choose_device(entry);
                            }
                        }
                        Err(why) => {
                            ui.add(egui::Label::new(
                                egui::RichText::new(&entry.file_name).color(palette.text_muted),
                            ))
                            .on_hover_text(why);
                        }
                    }
                }
            });
    scroll::name(ui.ctx(), &shown, "the devices");
}

/// A port a device file matches: the device's name first and the port second;
/// choosing it connects at once with the file's settings, and the `⋯` after it
/// fills the form instead, to connect with other settings. The hover says
/// which files also matched when several did.
fn known_row(
    ui: &mut egui::Ui,
    form: &mut ConnectForm,
    requests: &mut Requests,
    (known, others): (&DeviceEntry, &[&DeviceEntry]),
    port: &str,
) {
    ui.horizontal(|ui| {
        let chosen = form.serial_port == port
            && form
                .device
                .as_ref()
                .is_some_and(|device| device.file == known.file);
        let mut hover = format!("{} ({}). Connects at once.", known.title(), known.file_name);
        if !others.is_empty() {
            let names: Vec<&str> = others.iter().map(|other| other.file_name.as_str()).collect();
            let _ = write!(
                hover,
                " Also matched: {}; the one naming a serial number, or else the first by file name, is used.",
                names.join(", ")
            );
        }
        let row = button::row(ui, chosen, format!("{} \u{b7} {port}", known.title()))
            .on_hover_text(hover);
        if row.clicked() {
            if let Some(request) = ConnectRequest::serial_as(known, port) {
                requests.run(form.command(request));
                form.hide();
            }
        }
        if ui
            .small_button(KNOWN_MORE)
            .on_hover_text("Fill the form from this device file, to connect with other settings")
            .clicked()
        {
            form.choose_device(known);
            port.clone_into(&mut form.serial_port);
        }
    });
}

/// The ports the system listed. The system is asked on first showing and on
/// Refresh, on a thread of its own.
pub(super) fn port_list(ui: &mut egui::Ui, form: &mut ConnectForm, requests: &mut Requests) {
    let palette = theme::active_palette(ui.ctx());
    let listing = form.ports.listing();
    if listing == Listing::Idle {
        ask_for_ports(&mut form.ports, ui.ctx());
    }
    ui.horizontal(|ui| {
        caption(ui, "Ports");
        let (text, color) = match &listing {
            Listing::Idle | Listing::Loading => {
                ("Looking for ports…".to_owned(), palette.text_muted)
            }
            Listing::Found(ports) if ports.is_empty() => {
                ("No serial ports found.".to_owned(), palette.text_muted)
            }
            Listing::Found(ports) => (format!("{} found", ports.len()), palette.text_secondary),
            Listing::Failed(reason) => (format!("Could not list ports: {reason}"), palette.warning),
        };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(REFRESH_BUTTON).clicked() {
                ask_for_ports(&mut form.ports, ui.ctx());
            }
            ui.add(egui::Label::new(theme::small(text, color)).truncate());
        });
    });
    if let Listing::Found(ports) = &listing {
        let shown = egui::ScrollArea::vertical()
            .max_height(PORT_LIST_HEIGHT)
            .show(ui, |ui| {
                let devices = form.devices.listing();
                let entries: &[DeviceEntry] = match &devices {
                    Listing::Found(entries) => entries,
                    _ => &[],
                };
                for port in ports.iter() {
                    let matched = rank_matches(entries, port);
                    if let Some((known, others)) = matched.split_first() {
                        known_row(ui, form, requests, (known, others), &port.name);
                        continue;
                    }
                    let text = port_text(&port.name, port.product.as_deref());
                    let chosen = form.serial_port == port.name;
                    if button::row(ui, chosen, text).clicked() {
                        form.serial_port.clone_from(&port.name);
                    }
                }
            });
        scroll::name(ui.ctx(), &shown, "the serial ports");
    }
}

/// The caption of a list.
fn caption(ui: &mut egui::Ui, text: &str) {
    let palette = theme::active_palette(ui.ctx());
    ui.label(theme::body(text, palette.text_secondary).family(theme::medium()));
}

/// Returns a listed port's words: its name, then what it is. Windows ends the
/// product's name with the port's own, which is not said twice.
fn port_text(name: &str, product: Option<&str>) -> String {
    let product = product.map(|product| {
        let twice = format!("({name})");
        product.strip_suffix(&twice).unwrap_or(product).trim_end()
    });
    match product {
        Some(product) if !product.is_empty() => format!("{name} · {product}"),
        _ => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listed_port_says_its_name_once() {
        let uart = "XDS110 Class Application/User UART";
        assert_eq!(
            port_text("COM5", Some(&format!("{uart} (COM5)"))),
            format!("COM5 \u{b7} {uart}")
        );
        // Another port's name, and a product without one, stay as they are.
        assert_eq!(
            port_text("COM5", Some("Hub (COM51)")),
            "COM5 \u{b7} Hub (COM51)"
        );
        assert_eq!(port_text("ttyACM0", Some("Board")), "ttyACM0 \u{b7} Board");
        assert_eq!(port_text("COM3", Some("(COM3)")), "COM3");
        assert_eq!(port_text("COM3", None), "COM3");
    }
}
