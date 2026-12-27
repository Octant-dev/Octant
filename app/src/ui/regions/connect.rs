//! # Connect form
//!
//! The dialog where the user chooses a live source and connects: the
//! simulator (a rate and a number of channels), a UDP port or a serial port.
//! It floats over the middle of the window, its top at a fixed height,
//! over the darkened window, whatever opened it and whichever panels are
//! shown: what to connect to on the left, its settings on the right. The values are widget state
//! ([`ConnectForm`], in [`UiState`](crate::ui::UiState)), kept as text so that
//! an invalid entry can be shown and say why; only a valid form can connect.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/connect.rs` | UI | Arturo de los Rios | 2026-11-21 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ConnectForm`] | struct | the values of the form, from [`form`] |
//! | [`render`] | fn | draws the dialog while the form is open; "Connect" pushes [`LiveCommand::Connect`](crate::requests::LiveCommand::Connect), or [`LiveCommand::ConnectAndRecord`](crate::requests::LiveCommand::ConnectAndRecord) with its box ticked; "Cancel", the cross and Escape close it |
//! | [`CONNECT_BUTTON`], [`FORM_CONNECT`], [`FORM_CANCEL`], [`FORM_CLOSE`], [`RECORD_CHOICE`], [`SIMULATOR_CHOICE`], [`UDP_CHOICE`], [`SERIAL_CHOICE`] | const | the button and choice names, also their accessible names |
//! | [`POPUP_WIDTH`] | const | the dialog's width, 720 points |
//!
//! ## Design
//!
//! The simulator takes 1 to 20 000 lines a second (default 100) and 1 to 16
//! channels (default 4). UDP takes a port from 1 to 65 535 (default 5000) and
//! listens on all network interfaces, which the form says. Serial lists the
//! ports the system knows (asked for on a thread of its own when Serial is
//! first shown and on Refresh, so the form never waits), takes a port picked
//! from the list or typed, a baud rate (50 to 4 000 000, default 115200),
//! parity (None, Even, Odd) and stop bits (1, 2); data bits are 8, or as the
//! device file says. UDP, TCP and serial also choose where time comes from: the
//! arrival of the data (the default) or the first column of each line, in ms
//! (default), s, µs or ns. An invalid value disables Connect and the form says
//! what is wrong; nothing is sent.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`form`], [`settings`], [`lists`]; [`crate::requests::LiveCommand`], [`Requests`]; [`crate::theme`]; `eframe::egui` |
//! | Used by | [`super::source_explorer`], [`super::workspace`] and [`super::find`] (open it), [`crate::ui::UiState`] (holds the form), [`crate::app::OctantApp`] (draws it every frame; the Ctrl L shortcut opens it) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod form;
pub(crate) mod lists;
pub(crate) mod settings;

use crate::requests::Requests;
use crate::theme;
use crate::ui::widgets::{button, chrome, scroll};
use eframe::egui;
use form::Choice;
pub(crate) use form::ConnectForm;

/// The welcome page's button that opens the form, also its accessible name.
pub(crate) const CONNECT_BUTTON: &str = "Connect…";
/// The form's button that connects.
pub(crate) const FORM_CONNECT: &str = "Connect";
/// The form's button that closes it.
pub(crate) const FORM_CANCEL: &str = "Cancel";
/// The close button at the dialog's corner, its accessible name.
pub(crate) const FORM_CLOSE: &str = "Close";
/// The box that records the source from its first sample.
pub(crate) const RECORD_CHOICE: &str = "Record from the first sample";
/// The choice of the simulator.
pub(crate) const SIMULATOR_CHOICE: &str = "Simulator";
/// The choice of a UDP port.
pub(crate) const UDP_CHOICE: &str = "UDP";
/// The choice of a TCP connection.
pub(crate) const TCP_CHOICE: &str = "TCP";
/// The choice of a serial port.
pub(crate) const SERIAL_CHOICE: &str = "Serial";
/// The least height the settings keep in a window too low for the dialog.
const MIN_SETTINGS_HEIGHT: f32 = 84.0;
/// The dialog's width, in points.
pub(crate) const POPUP_WIDTH: f32 = 720.0;
/// The height the dialog needs beside its settings: its margins, title,
/// transports, a warning of two lines and the buttons.
const AROUND_SETTINGS: f32 = 200.0;
/// How far down the window the dialog's top is, as a share of its height.
const TOP_SHARE: f32 = 0.18;

/// Draws the dialog while the form is open: centred from left to right, its
/// top at a fixed height, so that nothing moves under the pointer when the
/// ports arrive or a choice makes it longer.
pub(crate) fn render(context: &egui::Context, form: &mut ConnectForm, requests: &mut Requests) {
    if !form.is_open() {
        return;
    }
    let window = context.content_rect();
    let area = egui::Area::new(egui::Id::new("connect_form"))
        .pivot(egui::Align2::CENTER_TOP)
        .fixed_pos(egui::pos2(
            window.center().x,
            window.top() + window.height() * TOP_SHARE,
        ))
        .constrain(true);
    let width = POPUP_WIDTH - 2.0 * f32::from(chrome::DIALOG_MARGIN);
    chrome::dialog(context, area, width, |ui| {
        // An area offers the height it had the frame before, in which a
        // longer choice could not grow.
        ui.set_max_height(window.height());
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
        fields(ui, form, requests);
    });
}

/// The dialog's contents: the title and the transports, the settings, and
/// the way on.
fn fields(ui: &mut egui::Ui, form: &mut ConnectForm, requests: &mut Requests) {
    let palette = theme::active_palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Connect a live source")
                .family(theme::medium())
                .size(theme::TEXT_LEAD)
                .color(palette.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let close = ui.add(egui::Button::new("\u{d7}").frame_when_inactive(false));
            close.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, FORM_CLOSE)
            });
            if close.clicked() {
                form.hide();
            }
            ui.add_space(8.0);
            button::segments(ui, |ui| {
                // Right to left.
                pick(ui, &mut form.choice, Choice::Serial, SERIAL_CHOICE);
                pick(ui, &mut form.choice, Choice::Tcp, TCP_CHOICE);
                pick(ui, &mut form.choice, Choice::Udp, UDP_CHOICE);
                pick(ui, &mut form.choice, Choice::Simulator, SIMULATOR_CHOICE);
            });
        });
    });
    chrome::dialog_line(ui);
    // In a low window the settings scroll; the title and the buttons stay.
    let room = ui.ctx().content_rect().height() - AROUND_SETTINGS;
    let room = room.max(MIN_SETTINGS_HEIGHT);
    let shown = egui::ScrollArea::vertical()
        .id_salt("connect_settings")
        .max_height(room)
        .min_scrolled_height(room)
        .auto_shrink([false, true])
        .show(ui, |ui| settings::show(ui, form, requests));
    scroll::name(ui.ctx(), &shown, "the settings");
    let request = form.request();
    if let Err(why) = &request {
        ui.add(egui::Label::new(theme::small(why, palette.warning)).wrap());
    }
    chrome::dialog_line(ui);
    ui.horizontal(|ui| {
        button::checkbox(ui, &mut form.record, RECORD_CHOICE);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // The way on is filled, as on the welcome page.
            let text = egui::RichText::new(FORM_CONNECT);
            let connect = if request.is_ok() {
                egui::Button::new(text.color(palette.panel_background)).fill(palette.accent)
            } else {
                egui::Button::new(text)
            };
            let connect = ui.add_enabled(request.is_ok(), connect);
            if connect.clicked() {
                if let Ok(request) = request {
                    requests.run(form.command(request));
                    form.hide();
                }
            }
            if ui.button(FORM_CANCEL).clicked() {
                form.hide();
            }
        });
    });
}

/// One choice of a switch that sets `current` to `value`.
fn pick<T: PartialEq>(ui: &mut egui::Ui, current: &mut T, value: T, name: &str) {
    if button::segment(ui, *current == value, name, name).clicked() {
        *current = value;
    }
}
