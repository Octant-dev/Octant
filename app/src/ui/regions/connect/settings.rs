//! # Connect Form: Settings
//!
//! The settings of the transport chosen: the simulator's rate and channels, a
//! UDP port, or a serial port with its line settings; and where the time of the
//! samples comes from.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/connect/settings.rs` | UI | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | the settings, in two columns for UDP, TCP and serial |
//! | [`ARRIVAL_CHOICE`], [`FIRST_COLUMN_CHOICE`], [`SMOOTHED_CHOICE`], [`AS_ARRIVES_CHOICE`] | const | the names of the choices of time |
//! | [`UDP_NOTE`], [`DEVICE_TIME_NOTE`] | const | what the form says of each |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ConnectForm`]; [`super::lists`]; [`chrome::setting`]; [`crate::theme`] |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::form::{Choice, ConnectForm};
use super::lists::{device_fields, port_list};
use super::pick;
use crate::requests::Requests;
use crate::theme;
use crate::ui::widgets::{button, chrome, field};
use eframe::egui;
use octant_origin::ingest::{HostTime, Parity, StopBits, TimeUnit};

/// The choice of taking time from the arrival of the data.
pub(crate) const ARRIVAL_CHOICE: &str = "Arrival";
/// The choice of smoothing the times of lines that take their time from the
/// arrival.
pub(crate) const SMOOTHED_CHOICE: &str = "Smoothed";
/// The choice of leaving those times as they arrive.
pub(crate) const AS_ARRIVES_CHOICE: &str = "As it arrives";
/// The choice of taking time from the first column of each line.
pub(crate) const FIRST_COLUMN_CHOICE: &str = "First column";
/// The words that say time comes from the chosen device file.
pub(crate) const DEVICE_TIME_NOTE: &str = "Time: as the device file says.";
/// The words under the UDP port.
pub(crate) const UDP_NOTE: &str =
    "Listens on all network interfaces; accepts the first sender only.";
/// The words under the TCP address.
pub(crate) const TCP_NOTE: &str = "Connects to the device, which listens on this port.";
/// Gap between the two columns of the settings.
const COLUMN_GAP: f32 = 24.0;
/// Width of a number field.
const FIELD_WIDTH: f32 = 110.0;

/// The settings of the transport chosen.
pub(super) fn show(ui: &mut egui::Ui, form: &mut ConnectForm, requests: &mut Requests) {
    let palette = theme::active_palette(ui.ctx());
    match form.choice {
        Choice::Simulator => {
            typed(ui, "Rate (Hz)", &mut form.rate);
            typed(ui, "Channels", &mut form.channels);
        }
        Choice::Udp => two_columns(ui, form, device_fields, |ui, form| {
            typed(ui, "Port", &mut form.port);
            time_fields(ui, form);
            ui.add(egui::Label::new(theme::small(UDP_NOTE, palette.text_secondary)).wrap());
        }),
        Choice::Tcp => two_columns(ui, form, device_fields, |ui, form| {
            typed(ui, "Host", &mut form.host);
            typed(ui, "Port", &mut form.port);
            time_fields(ui, form);
            ui.add(egui::Label::new(theme::small(TCP_NOTE, palette.text_secondary)).wrap());
        }),
        Choice::Serial => two_columns(
            ui,
            form,
            |ui, form| {
                port_list(ui, form, requests);
                ui.add_space(6.0);
                device_fields(ui, form);
            },
            |ui, form| {
                serial_fields(ui, form);
                time_fields(ui, form);
            },
        ),
    }
}

/// Shows two columns side by side.
fn two_columns(
    ui: &mut egui::Ui,
    form: &mut ConnectForm,
    left: impl FnOnce(&mut egui::Ui, &mut ConnectForm),
    right: impl FnOnce(&mut egui::Ui, &mut ConnectForm),
) {
    let inner = ui.spacing().item_spacing;
    ui.spacing_mut().item_spacing.x = COLUMN_GAP;
    ui.columns_const(|[first, second]| {
        for column in [&mut *first, &mut *second] {
            column.spacing_mut().item_spacing = inner;
        }
        left(first, form);
        right(second, form);
    });
}

/// The serial settings: the port, the baud rate, the parity and the stop
/// bits.
fn serial_fields(ui: &mut egui::Ui, form: &mut ConnectForm) {
    let palette = theme::active_palette(ui.ctx());
    typed(ui, "Port", &mut form.serial_port);
    typed(ui, "Baud rate", &mut form.baud);
    chrome::setting(ui, "Parity", |ui| {
        button::segments(ui, |ui| {
            pick(ui, &mut form.parity, Parity::None, "None");
            pick(ui, &mut form.parity, Parity::Even, "Even");
            pick(ui, &mut form.parity, Parity::Odd, "Odd");
        });
    });
    chrome::setting(ui, "Stop bits", |ui| {
        button::segments(ui, |ui| {
            pick(ui, &mut form.stop_bits, StopBits::One, "1");
            pick(ui, &mut form.stop_bits, StopBits::Two, "2");
        });
        let note = format!("{} data bits.", form.data_bits());
        ui.label(theme::small(note, palette.text_secondary));
    });
}

/// Where the samples' time comes from, for UDP, TCP and serial: the arrival of
/// the data (the default), or the first column of each line, in a unit.
fn time_fields(ui: &mut egui::Ui, form: &mut ConnectForm) {
    let palette = theme::active_palette(ui.ctx());
    if form.device.is_some() {
        ui.label(theme::small(DEVICE_TIME_NOTE, palette.text_secondary));
        return;
    }
    chrome::setting(ui, "Time", |ui| {
        button::segments(ui, |ui| {
            pick(ui, &mut form.device_time, false, ARRIVAL_CHOICE);
            pick(ui, &mut form.device_time, true, FIRST_COLUMN_CHOICE);
        });
    });
    if form.device_time {
        chrome::setting(ui, "Unit", |ui| {
            button::segments(ui, |ui| {
                for unit in [
                    TimeUnit::Milliseconds,
                    TimeUnit::Seconds,
                    TimeUnit::Microseconds,
                    TimeUnit::Nanoseconds,
                ] {
                    pick(ui, &mut form.time_unit, unit, unit_label(unit));
                }
            });
        });
    } else {
        chrome::setting(ui, "Host time", |ui| {
            button::segments(ui, |ui| {
                pick(ui, &mut form.host_time, HostTime::Smoothed, SMOOTHED_CHOICE);
                pick(
                    ui,
                    &mut form.host_time,
                    HostTime::Arrival,
                    AS_ARRIVES_CHOICE,
                );
            });
        });
    }
}

/// The words of a time unit, as the form shows them.
fn unit_label(unit: TimeUnit) -> &'static str {
    match unit {
        TimeUnit::Microseconds => "µs",
        unit => unit.symbol(),
    }
}

/// A value that is typed, after its name.
fn typed(ui: &mut egui::Ui, name: &str, text: &mut String) {
    chrome::setting(ui, name, |ui| {
        let edit = egui::TextEdit::singleline(text)
            .margin(theme::FIELD_MARGIN)
            .desired_width(FIELD_WIDTH);
        field::text(ui, name, edit);
    });
}
