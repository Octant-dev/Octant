//! # Sources: Headers
//!
//! The name row of a source: a file, the source of differences, a live source,
//! and a connection that has no source yet. A live one has a second line with
//! its rate and its count, and its controls on the right.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/source_explorer/header.rs` | UI regions | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`file_header`], [`derived_header`], [`live_header`] | fn | draw the header of a source and return its response, for the hover |
//! | [`pending_row`] | fn | the row of a connection nothing has arrived on: `Connecting`, its reserved name, `Disconnect`, and under them what it is and that it is waiting for data |
//! | [`link_color`], [`link_line`] | fn | the color of a link's state (receiving green, stale amber, failed red, the others muted; the state's word is always beside it), and what the second line says of the link |
//! | [`DISCONNECT_BUTTON`], [`DISCONNECTED_TEXT`], [`COMPUTING`] | const | a live source's stop button, what it says once closed, and what the derived source says while a difference is computed |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Source`], [`LiveInfo`]; [`super::menu`] (the menu of the name); [`crate::ui::regions::record`] (the recording button) |
//! | Used by | [`super::render`]; [`crate::ui::regions::status`] ([`link_color`]) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::requests::{LiveCommand, Requests};
use crate::state::difference::Status;
use crate::state::{
    align, AppState, Intent, LinkState, LiveId, LiveInfo, LiveKind, Pending, Source,
};
use crate::theme;
use crate::ui::format;
use crate::ui::regions::record;
use crate::ui::regions::source_explorer::menu::source_menu;
use crate::ui::widgets::{line, Icon};
use eframe::egui;

/// Side of the dot that shows a link's state.
const DOT_SIZE: f32 = 7.0;
/// The button that stops a live connection, also its accessible name.
pub(crate) const DISCONNECT_BUTTON: &str = "Disconnect";
/// What a live source says once its connection is closed.
pub(crate) const DISCONNECTED_TEXT: &str = "Disconnected";
/// What the derived source's row says while a difference is computed.
pub(crate) const COMPUTING: &str = "Computing";

/// Draws the name of a source, cut in its middle when it does not fit, and
/// returns its response, for its clicks and its menu.
fn name_label(ui: &mut egui::Ui, name: &str, color: egui::Color32) -> egui::Response {
    let font = egui::FontId::new(theme::TEXT_BODY, theme::medium());
    line::file(ui, name, &font, color, egui::Sense::click())
}

/// Draws the sign that `problems` rows or cells could not be read, when there
/// are any.
fn problems_sign(ui: &mut egui::Ui, problems: usize) {
    if problems > 0 {
        let palette = theme::active_palette(ui.ctx());
        Icon::Warning
            .show(ui, theme::ICON_SIZE, palette.warning)
            .on_hover_text(format::counted(
                problems,
                "unreadable row or cell",
                "unreadable rows or cells",
            ));
    }
}

/// Draws a row with the recording icon at its left end, and `content` after it.
fn icon_row(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    let palette = theme::active_palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.set_min_height(theme::PANEL_ROW_HEIGHT);
        ui.spacing_mut().item_spacing.x = 6.0;
        Icon::Recording.show(ui, theme::ICON_SIZE, palette.text_secondary);
        content(ui);
    })
    .response
}

/// Draws a file source's name row and returns it: icon, name (Ctrl+click
/// chooses it for a comparison), the offset it is shown at, its menu and its
/// row count.
pub(super) fn file_header(
    ui: &mut egui::Ui,
    source: &Source,
    state: &AppState,
    requests: &mut Requests,
) -> egui::Response {
    let palette = theme::active_palette(ui.ctx());
    let place = state
        .selected_sources()
        .iter()
        .position(|name| *name == source.name);
    icon_row(ui, |ui| {
        let color = if place.is_some() {
            palette.accent
        } else {
            palette.text_primary
        };
        let name = name_label(ui, &source.file, color);
        if name.clicked() && ui.input(|input| input.modifiers.command) {
            requests
                .intents
                .push(Intent::ToggleSourceSelected(source.name.clone()));
        }
        if let Some(place) = place {
            let (letter, meaning) = if place == 0 {
                ("A", "Chosen for a comparison: the reference")
            } else {
                ("B", "Chosen for a comparison: the one compared")
            };
            ui.label(
                egui::RichText::new(letter)
                    .size(theme::TEXT_LABEL)
                    .family(theme::medium())
                    .color(palette.accent),
            )
            .on_hover_text(meaning);
        }
        offset_badge(ui, source.offset_ns, palette);
        source_menu(&name, source, state, requests);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(theme::small(
                format::counted(source.rows, "row", "rows"),
                palette.text_muted,
            ));
            problems_sign(ui, source.problems());
        });
    })
}

/// Draws the derived source's name row and returns it: what it is (`A − B`),
/// whether its differences are being computed, and a menu with Remove only.
pub(super) fn derived_header(
    ui: &mut egui::Ui,
    source: &Source,
    state: &AppState,
    requests: &mut Requests,
) -> egui::Response {
    let palette = theme::active_palette(ui.ctx());
    icon_row(ui, |ui| {
        let name = name_label(ui, &source.file, palette.text_primary);
        source_menu(&name, source, state, requests);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if state.differences_running() > 0 {
                ui.label(theme::small(COMPUTING, palette.text_muted));
                ui.add(egui::Spinner::new().size(theme::ICON_SIZE));
                return;
            }
            let failure =
                state
                    .differences()
                    .iter()
                    .find_map(|difference| match &difference.status {
                        Status::Failed(reason) => Some(reason),
                        _ => None,
                    });
            if let Some(reason) = failure {
                Icon::Warning
                    .show(ui, theme::ICON_SIZE, palette.warning)
                    .on_hover_text(format!("A difference could not be computed ({reason})"));
            }
        });
    })
}

/// Draws a live source's header and returns its response: the name row, then
/// a second line with the sample count and the rate.
pub(super) fn live_header(
    ui: &mut egui::Ui,
    (source, info): (&Source, &LiveInfo),
    state: &AppState,
    requests: &mut Requests,
) -> egui::Response {
    let connection = Connection {
        name: &source.file,
        state: &info.link.state,
        clock_suspect: info.clock_suspect(),
        line: &link_line(info),
        count: &format::counted(source.rows, "sample", "samples"),
        problems: source.problems(),
    };
    // The one live source there is has its recording button in the top bar.
    let alone = record::only(state).is_some();
    connection_row(
        ui,
        &connection,
        requests,
        |ui, requests| live_control(ui, info, alone, requests),
        |name, requests| source_menu(name, source, state, requests),
    )
}

/// Draws the row of a connection that has no source yet: `Connecting`, its
/// reserved name and `Disconnect`, and under them what it is, and that it is
/// waiting for data. Laid out as a live source's header is.
pub(super) fn pending_row(ui: &mut egui::Ui, pending: Pending<'_>, requests: &mut Requests) {
    let connection = Connection {
        name: pending.name,
        state: &LinkState::Connecting,
        clock_suspect: false,
        line: &format!("{} \u{b7} waiting for data", pending.description),
        count: "",
        problems: 0,
    };
    connection_row(
        ui,
        &connection,
        requests,
        |ui, requests| disconnect_button(ui, pending.id, requests),
        |_, _| {},
    )
    .on_hover_text(format!(
        "{}: nothing has arrived yet. Disconnect frees its port.",
        pending.description
    ));
}

/// What the header of a connection says.
struct Connection<'a> {
    /// The source's name, or the one reserved for it.
    name: &'a str,
    /// How the link is doing.
    state: &'a LinkState,
    /// Whether the device's clock is far off, so that its times are wrong.
    clock_suspect: bool,
    /// What the second line says of the link.
    line: &'a str,
    /// The count at the right end of that line; empty for none.
    count: &'a str,
    /// The lines and cells that could not be read.
    problems: usize,
}

/// Draws the two-line header of a live connection and returns its response:
/// `control` draws what is at the right end of the name row, and `menu` opens
/// the menu of the name.
///
/// The name row is laid out right to left: the controls on its right (the
/// warning icon, then whatever `control` draws, `Disconnect` or
/// `Disconnected`) first, then, in the width that is left, the icon, the
/// link's dot and word and the name, which is cut with an ellipsis when it
/// does not fit. Nothing on it depends on a count, so nothing moves as samples
/// arrive; the counts go on the line below.
fn connection_row(
    ui: &mut egui::Ui,
    connection: &Connection<'_>,
    requests: &mut Requests,
    control: impl FnOnce(&mut egui::Ui, &mut Requests),
    menu: impl FnOnce(&egui::Response, &mut Requests),
) -> egui::Response {
    let palette = theme::active_palette(ui.ctx());
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), theme::PANEL_ROW_HEIGHT),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                control(ui, requests);
                problems_sign(ui, connection.problems);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    Icon::Recording.show(ui, theme::ICON_SIZE, palette.text_secondary);
                    link_marker(ui, connection.state, connection.clock_suspect);
                    let name = name_label(ui, connection.name, palette.text_primary);
                    menu(&name, requests);
                });
            },
        );
        connection_line(ui, connection);
    })
    .response
}

/// Draws the second line of a connection's header. The count is at the right
/// end and the rate ends the left part, so neither pushes anything when it
/// changes.
fn connection_line(ui: &mut egui::Ui, connection: &Connection<'_>) {
    let muted = theme::active_palette(ui.ctx()).text_muted;
    let small = |text: &str| {
        let text = theme::small(text, muted);
        egui::Label::new(text).truncate()
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !connection.count.is_empty() {
                ui.add(small(connection.count));
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(theme::ICON_SIZE + 6.0);
                if !connection.line.is_empty() {
                    ui.add(small(connection.line));
                }
            });
        });
    });
}

/// Returns what the line under a live source's name says of its link:
/// `192.168.1.40 · 100 Hz`, the sender for a UDP source once it has locked to
/// it, and the rate while the link is receiving.
pub(crate) fn link_line(info: &LiveInfo) -> String {
    let sender = info
        .stats
        .sender
        .filter(|_| info.kind == LiveKind::Udp)
        .map(|sender| sender.ip().to_string());
    let rate = (info.link.state == LinkState::Receiving).then(|| format::rate(info.link.rate));
    let parts: Vec<String> = [sender, rate].into_iter().flatten().collect();
    parts.join(" \u{b7} ")
}

/// Returns the palette color of a link's state: receiving green, stale
/// amber, failed red, the others muted. The word beside the dot says it too,
/// so the color is never the only sign.
pub(crate) fn link_color(palette: &theme::Palette, state: &LinkState) -> egui::Color32 {
    match state {
        LinkState::Receiving => palette.ok,
        LinkState::Stale => palette.warning,
        LinkState::Failed(_) => palette.error,
        LinkState::Connecting | LinkState::Ended => palette.text_muted,
    }
}

/// Shows a live source's marker: a dot in the state's color and the state's
/// word.
fn link_marker(ui: &mut egui::Ui, state: &LinkState, clock_suspect: bool) {
    let palette = theme::active_palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(DOT_SIZE), egui::Sense::hover());
    // A link that receives from a device whose clock is far off is amber: it
    // works, and its times are wrong.
    let color = if clock_suspect && *state == LinkState::Receiving {
        palette.warning
    } else {
        link_color(palette, state)
    };
    ui.painter()
        .circle_filled(rect.center(), DOT_SIZE / 2.0, color);
    ui.label(theme::small(state.word(), palette.text_secondary));
}

/// Draws the `Disconnect` button of the connection `id`.
fn disconnect_button(ui: &mut egui::Ui, id: LiveId, requests: &mut Requests) {
    let palette = theme::active_palette(ui.ctx());
    let button = ui.add(
        egui::Button::new(theme::small(DISCONNECT_BUTTON, palette.text_primary))
            .corner_radius(theme::CONTROL_RADIUS),
    );
    if button.clicked() {
        requests.run(LiveCommand::Disconnect(id));
    }
}

/// Shows a live source's control: `Disconnect` while connected, then the
/// word `Disconnected`; and its recording button, unless it is the only live
/// source (`alone`).
fn live_control(ui: &mut egui::Ui, info: &LiveInfo, alone: bool, requests: &mut Requests) {
    let palette = theme::active_palette(ui.ctx());
    if info.connected {
        disconnect_button(ui, info.id, requests);
    } else {
        ui.label(theme::small(DISCONNECTED_TEXT, palette.text_muted));
    }
    if !alone {
        record::show(ui, info, theme::TEXT_LABEL, requests);
    }
}

/// Shows `offset_ns` after a source's name, as `+250 ms`, with what it means
/// on hover; nothing for 0.
fn offset_badge(ui: &mut egui::Ui, offset_ns: i64, palette: &theme::Palette) {
    if offset_ns == 0 {
        return;
    }
    ui.label(theme::small(align::label(offset_ns), palette.accent))
        .on_hover_text(format!(
            "Shown {} from its own times so that it lines up with the others. \
         Align\u{2026} in the name menu changes it.",
            align::label(offset_ns)
        ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::live::tests::info;

    #[test]
    fn a_source_line_says_the_sender_of_a_udp_source_and_the_rate_while_receiving() {
        use crate::state::LiveKind;
        let mut udp = info(LinkState::Receiving, 100.0);
        udp.kind = LiveKind::Udp;
        assert_eq!(link_line(&udp), "100 Hz", "not locked yet");
        udp.stats.sender = Some(std::net::SocketAddr::from(([192, 168, 1, 40], 5001)));
        assert_eq!(link_line(&udp), "192.168.1.40 \u{b7} 100 Hz");
        udp.link.state = LinkState::Stale;
        assert_eq!(link_line(&udp), "192.168.1.40");
        // Another transport never shows a sender.
        let mut sim = info(LinkState::Receiving, 1_000.0);
        sim.stats.sender = udp.stats.sender;
        assert_eq!(link_line(&sim), "1.0 kHz");
        for quiet in [LinkState::Stale, LinkState::Connecting, LinkState::Ended] {
            assert_eq!(link_line(&info(quiet, 50.0)), "");
        }
    }
}
