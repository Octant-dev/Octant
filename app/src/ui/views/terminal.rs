//! # Terminal
//!
//! The terminal of a live source, a view in the dock: the raw lines
//! the framer cut, each with its arrival time (the ones the decoder refused in
//! the warning color), with bytes that are not text shown as `\xNN`. The bar
//! has the mode (continuous: the last 10 000 lines; capture: everything up to
//! 64 MiB), pause (the view stops scrolling, the buffer still fills; Follow
//! scrolls to the newest line, and scrolling up while following pauses), Clear,
//! Save…, the count of lines the feed dropped and Close. A serial source also
//! has a send row: a text with a line ending, or hex, a history of the last
//! 20 sends, and the result of the last. The feed is open only while the panel
//! is, so a closed terminal costs nothing.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/terminal.rs` | UI view | Arturo de los Rios | 2026-11-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`], [`Placement`] | fn, enum | draws the terminal in a dock panel or in its window; the send row's state is kept between frames in egui's memory, by view |
//! | [`row_height`] | fn | the height of one row of lines: the monospace row height, rounded up to whole pixels; every row is drawn exactly this tall |
//! | [`show_window`] | fn | the terminal's own window while it is popped out: drawn in the main window's frame while that is shown, by its own frame loop while it is minimized; it drains the raw lines into the shared model and draws it, about thirty frames a second while lines come |
//! | [`window_builder`] | fn | the window's title, first size and icon, the same every frame |
//! | [`next_frame_after`], [`WINDOW_BUSY_EVERY`], [`WINDOW_IDLE_EVERY`], [`WINDOW_ID`] | fn, const | how soon the window wants its next frame (33 ms after one in which lines came, 100 ms otherwise), and its viewport's id |
//! | [`TerminalInput`] | struct | the send row's text, line ending and hex choice, and the one-shot request to scroll to the end |
//! | [`POP_OUT_BUTTON`], [`DOCK_BUTTON`] | const | the buttons that move the terminal to its window and back |
//! | [`SEND_BUTTON`], [`CLEAR_BUTTON`], [`SAVE_BUTTON`], [`PAUSE_BUTTON`], [`CLOSE_BUTTON`], [`HEX_LABEL`], [`CAPTURE_BUTTON`], [`STOP_CAPTURE_BUTTON`] | const | the controls' words, also their accessible names |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`] (the terminal), [`Intent`], [`FileCommand`], [`LiveCommand`]; [`crate::theme`] |
//! | Used by | [`crate::ui::views`] (the dock draws the terminal view through it) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::requests::{FileCommand, LiveCommand, Requests};
use crate::state::{
    format_hex, parse_hex, AppState, Intent, LineEnding, Terminal, ViewId, HISTORY,
};
use crate::theme;
use crate::ui::widgets::field;
use crate::ui::widgets::scroll;
use eframe::egui;

/// The button that sends.
pub(crate) const SEND_BUTTON: &str = "Send";
/// The button that forgets the lines.
pub(crate) const CLEAR_BUTTON: &str = "Clear";
/// The button that saves the lines to a file.
pub(crate) const SAVE_BUTTON: &str = "Save\u{2026}";
/// The button that stops the view scrolling.
pub(crate) const PAUSE_BUTTON: &str = "Pause view";
/// The button that lets it scroll again.
pub(crate) const RESUME_BUTTON: &str = "Follow";
/// The button that closes the terminal.
pub(crate) const CLOSE_BUTTON: &str = "Close terminal";
/// The checkbox that sends hex.
pub(crate) const HEX_LABEL: &str = "Hex";
/// The button that starts a capture to a file.
pub(crate) const CAPTURE_BUTTON: &str = "Capture";
/// The button that ends it.
pub(crate) const STOP_CAPTURE_BUTTON: &str = "Stop capture";
/// The capture button's menu item that shows the captures folder.
pub(crate) const OPEN_CAPTURES_FOLDER: &str = "Open the captures folder";
/// The send text field's accessible name.
pub(crate) const INPUT_LABEL: &str = "Text to send";
/// The name of the list of what ends a line that is sent.
const ENDING_LABEL: &str = "Line ending";
/// The name of the list of what was sent before.
const HISTORY_LABEL: &str = "History";

/// The send row's state, kept between frames.
#[derive(Clone, Debug, Default)]
pub(crate) struct TerminalInput {
    /// What is typed.
    pub(crate) text: String,
    /// What a text send ends with.
    pub(crate) ending: LineEnding,
    /// Whether the text is hex.
    pub(crate) hex: bool,
}

impl TerminalInput {
    /// Returns the bytes this input sends, or why it cannot send.
    pub(crate) fn bytes(&self) -> Result<Vec<u8>, String> {
        if self.hex {
            parse_hex(&self.text).map_err(|error| error.to_string())
        } else {
            let bytes = self.ending.apply(&self.text);
            if bytes.is_empty() {
                Err("nothing to send".to_owned())
            } else {
                Ok(bytes)
            }
        }
    }
}

/// The button that moves the terminal out of the dock into a window.
pub(crate) const POP_OUT_BUTTON: &str = "Pop out";
/// The window's button that puts the terminal back in the dock.
pub(crate) const DOCK_BUTTON: &str = "Dock";

/// Where the terminal is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Placement {
    /// A tab of the dock.
    Dock,
    /// A window of its own.
    Window,
}

/// How soon the window looks again for lines after a frame in which lines
/// came: about thirty frames a second.
pub(crate) const WINDOW_BUSY_EVERY: std::time::Duration = std::time::Duration::from_millis(33);
/// The id of the terminal's window, the same whether the main window draws it
/// or it runs its own frame loop.
pub(crate) const WINDOW_ID: &str = "octant_terminal_window";
/// How soon it looks again after a frame in which none came.
pub(crate) const WINDOW_IDLE_EVERY: std::time::Duration = std::time::Duration::from_millis(100);

/// Shows the terminal's window while it is popped out, 900 by 400 at first,
/// with the app's icon: drawn inside the main window's frame while that is
/// shown, by a frame loop of its own while it is minimized, so that only one
/// window asks for paints at a time (see [`crate::terminal_window`]). Its
/// frame drains the raw lines into the model in the shared cell and draws it.
/// Its controls ask the main window for what they cannot do themselves
/// through the cell; its close box docks the terminal again, and does not
/// close it.
pub(crate) fn show_window(ctx: &egui::Context, state: &AppState) {
    let Some(cell) = state.terminal_window().cloned() else {
        return;
    };
    let source = crate::terminal_window::lock(&cell).terminal.source.clone();
    let builder = window_builder(&source);
    let id = egui::ViewportId::from_hash_of(WINDOW_ID);
    crate::terminal_window::start_waker(&cell, ctx);
    // Only one window asks for paints at a time (see `terminal_window`).
    let minimized = ctx.input(|input| input.viewport().minimized.unwrap_or(false));
    let drawn_by = crate::terminal_window::drawn_by(minimized, id);
    crate::terminal_window::lock(&cell).drawn_by = drawn_by;
    if drawn_by == id {
        ctx.show_viewport_deferred(id, builder, move |ui, _class| window_frame(ui, &cell));
    } else {
        ctx.show_viewport_immediate(id, builder, |ui, _class| window_frame(ui, &cell));
    }
}

/// The description of the terminal's window of the source `source`: its
/// title, first size and icon. It is built every frame and must describe the
/// same window each time, for egui changes the window wherever it differs (an
/// icon decoded anew counted as a new icon every frame).
pub(crate) fn window_builder(source: &str) -> egui::ViewportBuilder {
    let mut builder = egui::ViewportBuilder::default()
        .with_title(format!("Terminal: {source} \u{2014} Octant"))
        .with_inner_size([900.0, 400.0])
        .with_resizable(true);
    if let Some(icon) = crate::app_icon::icon() {
        builder = builder.with_icon(icon);
    }
    builder
}

/// How soon the window wants its next frame after one in which `fresh` lines
/// came.
pub(crate) fn next_frame_after(fresh: usize) -> std::time::Duration {
    if fresh > 0 {
        WINDOW_BUSY_EVERY
    } else {
        WINDOW_IDLE_EVERY
    }
}

/// One frame of the terminal's window: drain, draw, and pass on what the
/// controls asked. The lock is held for the drain and the drawing only.
fn window_frame(ui: &mut egui::Ui, cell: &crate::terminal_window::Shared) {
    use crate::terminal_window::{drain_shared, lock};
    let frame_began = std::time::Instant::now();
    let _ = drain_shared(cell);
    let fresh = crate::terminal_window::take_fresh(cell);
    let mut requests = Requests::default();
    let close = ui.input(|input| input.viewport().close_requested());
    let area = ui.max_rect();
    {
        let mut popped = lock(cell);
        if close {
            requests.intents.push(Intent::DockTerminal);
        }
        // The send row's text is kept apart from the dock's: no view.
        show_model(
            ui,
            area,
            ViewId(0),
            Some(&popped.terminal),
            &mut requests,
            Placement::Window,
        );
        // Pause and Clear are the model's own, and show at once; the rest the
        // main window carries out.
        requests.intents.retain(|intent| match intent {
            Intent::SetTerminalPaused(paused) => {
                popped.terminal.paused = *paused;
                false
            }
            Intent::ClearTerminal => {
                popped.terminal.clear();
                false
            }
            _ => true,
        });
        popped.ask(requests);
    }
    let delay = next_frame_after(fresh);
    let drawn_by = {
        let mut popped = lock(cell);
        popped.drew(std::time::Instant::now(), delay);
        popped.drawn_by
    };
    tracing::trace!(
        fresh,
        ?drawn_by,
        next_ms = delay.as_millis(),
        took_us = frame_began.elapsed().as_micros(),
        "terminal window: frame"
    );
    ui.ctx().request_repaint_after_for(delay, drawn_by);
}

/// Draws the terminal in `area` of the view `view` (the dock panel): the bar,
/// the send row of a serial source, and the lines.
pub(crate) fn show(
    ui: &mut egui::Ui,
    area: egui::Rect,
    view: ViewId,
    state: &AppState,
    requests: &mut Requests,
    placement: Placement,
) {
    show_model(ui, area, view, state.terminal(), requests, placement);
}

/// Draws `terminal` (the open terminal's model, or the one in the window's
/// cell) in `area`.
fn show_model(
    ui: &mut egui::Ui,
    area: egui::Rect,
    view: ViewId,
    terminal: Option<&Terminal>,
    requests: &mut Requests,
    placement: Placement,
) {
    let palette = theme::active_palette(ui.ctx());
    ui.painter_at(area)
        .rect_filled(area, theme::SHEET_BOTTOM, palette.plot_background);
    let Some(terminal) = terminal else {
        ui.scope_builder(egui::UiBuilder::new().max_rect(area.shrink(8.0)), |ui| {
            ui.label(theme::small("No terminal is open.", palette.text_muted));
        });
        return;
    };
    // The send row lives with the view, between frames.
    let key = egui::Id::new(("terminal_input", view));
    let mut input = ui
        .data_mut(|data| data.get_temp::<TerminalInput>(key))
        .unwrap_or_default();
    ui.scope_builder(egui::UiBuilder::new().max_rect(area.shrink(4.0)), |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        bar(ui, terminal, requests, placement);
        if terminal.kind.takes_bytes() {
            send_row(ui, terminal, &mut input, requests);
        }
        lines(ui, terminal, requests);
    });
    ui.data_mut(|data| data.insert_temp(key, input));
}

/// Draws the bar: title, mode, pause, clear, save, drops and close.
fn bar(ui: &mut egui::Ui, terminal: &Terminal, requests: &mut Requests, placement: Placement) {
    let palette = theme::active_palette(ui.ctx());
    let button = |ui: &mut egui::Ui, text: &str, selected: bool| {
        ui.add(
            egui::Button::new(egui::RichText::new(text).size(theme::TEXT_CAPTION).color(
                if selected {
                    palette.text_primary
                } else {
                    palette.text_secondary
                },
            ))
            .selected(selected)
            .corner_radius(theme::CONTROL_RADIUS),
        )
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(
            theme::body(
                format!("Terminal: {}", terminal.source),
                palette.text_primary,
            )
            .family(theme::medium()),
        );
        capture_button(ui, terminal, requests);
        let paused_text = if terminal.paused {
            RESUME_BUTTON
        } else {
            PAUSE_BUTTON
        };
        if button(ui, paused_text, terminal.paused).clicked() {
            requests
                .intents
                .push(Intent::SetTerminalPaused(!terminal.paused));
        }
        if button(ui, CLEAR_BUTTON, false).clicked() {
            requests.intents.push(Intent::ClearTerminal);
        }
        if button(ui, SAVE_BUTTON, false).clicked() {
            requests.run(FileCommand::SaveTerminal);
        }
        ui.label(theme::small(
            format!(
                "{} \u{b7} {}",
                crate::numbers::counted(terminal.lines().len(), "line", "lines"),
                crate::numbers::bytes(terminal.held_bytes() as u64)
            ),
            palette.text_muted,
        ));
        if terminal.dropped > 0 {
            ui.label(theme::small(
                format!(
                    "{} dropped",
                    crate::numbers::counted(terminal.dropped, "line", "lines")
                ),
                palette.warning,
            ));
        }
        capture_info(ui, terminal);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if button(ui, CLOSE_BUTTON, false).clicked() {
                requests.run(LiveCommand::CloseTerminal);
            }
            let (text, intent) = match placement {
                Placement::Dock => (POP_OUT_BUTTON, Intent::PopOutTerminal),
                Placement::Window => (DOCK_BUTTON, Intent::DockTerminal),
            };
            if button(ui, text, false).clicked() {
                requests.intents.push(intent);
            }
        });
    });
}

/// Draws what the capture has done: its file, its lines and size, and the
/// lines it had no room for.
fn capture_info(ui: &mut egui::Ui, terminal: &Terminal) {
    let palette = theme::active_palette(ui.ctx());
    if let Some(capture) = &terminal.capture {
        ui.label(theme::small(
            format!(
                "Capturing to {} \u{b7} {} \u{b7} {}",
                capture.file,
                crate::numbers::counted(capture.lines, "line", "lines"),
                crate::numbers::bytes(capture.bytes)
            ),
            palette.text_muted,
        ));
        if capture.not_captured > 0 {
            ui.label(theme::small(
                format!(
                    "{} not captured",
                    crate::numbers::counted(capture.not_captured, "line", "lines")
                ),
                palette.warning,
            ));
        }
    }
}

/// Draws the Capture button, which reads Stop capture, in the error color,
/// while a capture runs; a right-click offers the captures folder.
fn capture_button(ui: &mut egui::Ui, terminal: &Terminal, requests: &mut Requests) {
    let palette = theme::active_palette(ui.ctx());
    let running = terminal.capture.is_some();
    let (text, hover) = if running {
        (
            STOP_CAPTURE_BUTTON,
            "End the capture: the file is closed (right click: open the captures folder)",
        )
    } else {
        (
            CAPTURE_BUTTON,
            "Write every line to a file in Documents/Octant/Captures from now on (right click: open the captures folder)",
        )
    };
    let button = ui
        .add(
            egui::Button::new(egui::RichText::new(text).size(theme::TEXT_CAPTION).color(
                if running {
                    palette.error
                } else {
                    palette.text_secondary
                },
            ))
            .selected(running)
            .corner_radius(theme::CONTROL_RADIUS),
        )
        .on_hover_text(hover);
    if button.clicked() {
        requests.run(if running {
            LiveCommand::StopCapture
        } else {
            LiveCommand::CaptureTerminal
        });
    }
    button.context_menu(|ui| {
        if ui.button(OPEN_CAPTURES_FOLDER).clicked() {
            requests.run(LiveCommand::OpenCapturesFolder);
            ui.close();
        }
    });
}

/// Draws the send row: the text, its ending or hex, the history, the button
/// and the last result.
fn send_row(
    ui: &mut egui::Ui,
    terminal: &Terminal,
    input: &mut TerminalInput,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    let sendable = input.bytes();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let hint = if input.hex {
            "0A 1B FF"
        } else {
            "text to send"
        };
        let edit = egui::TextEdit::singleline(&mut input.text)
            .desired_width(260.0)
            .hint_text(hint)
            .font(egui::TextStyle::Monospace);
        let typed = field::text(ui, INPUT_LABEL, edit);
        crate::ui::widgets::button::checkbox(ui, &mut input.hex, HEX_LABEL);
        if !input.hex {
            let endings =
                LineEnding::ALL.map(|ending| (ending, ending.label(), ending == input.ending));
            let id = ("terminal_ending", ENDING_LABEL);
            if let Some(ending) = field::list(ui, id, input.ending.label(), endings) {
                input.ending = ending;
            }
        }
        if !terminal.history.is_empty() {
            let shown = format!("{HISTORY_LABEL} ({}/{HISTORY})", terminal.history.len());
            let sent = terminal.history.iter().rev();
            let sent = sent.map(|sent| (sent, sent.as_str(), false));
            let id = ("terminal_history", HISTORY_LABEL);
            if let Some(sent) = field::list(ui, id, &shown, sent) {
                input.text.clone_from(sent);
            }
        }
        let send = ui.add_enabled(sendable.is_ok(), egui::Button::new(SEND_BUTTON));
        let pressed = send.clicked()
            || (typed.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)));
        if pressed {
            if let Ok(bytes) = &sendable {
                let typed = if input.hex {
                    format_hex(bytes)
                } else {
                    input.text.clone()
                };
                requests.run(LiveCommand::TerminalSend {
                    id: terminal.connection,
                    bytes: bytes.clone(),
                    typed,
                });
            }
        }
        match (&sendable, &terminal.last_result) {
            (Err(reason), _) if input.hex && !input.text.is_empty() => {
                ui.label(theme::small(reason, palette.error));
            }
            (_, Some(result)) => match &result.error {
                Some(error) => {
                    ui.label(theme::small(format!("send failed: {error}"), palette.error));
                }
                None => {
                    ui.label(theme::small(
                        format!(
                            "sent {}",
                            crate::numbers::counted(result.bytes, "byte", "bytes")
                        ),
                        palette.ok,
                    ));
                }
            },
            _ => {}
        }
    });
}

/// Returns an arrival time as `HH:MM:SS.mmm` (UTC).
fn clock(nanos: i64) -> String {
    let millis = nanos.div_euclid(1_000_000);
    let in_day = millis.rem_euclid(86_400_000);
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        in_day / 3_600_000,
        in_day / 60_000 % 60,
        in_day / 1_000 % 60,
        in_day % 1_000
    )
}

/// Draws the lines, only those in view; the view follows the newest line
/// unless paused. The frame after Follow is pressed scrolls to the end; a
/// scroll by the user that leaves the end while following pauses the view.
fn lines(ui: &mut egui::Ui, terminal: &Terminal, requests: &mut Requests) {
    let palette = theme::active_palette(ui.ctx());
    let font = egui::FontId::monospace(theme::TEXT_LABEL);
    let row_height = row_height(ui.ctx(), &font);
    // Following puts the view at the end itself, every frame, in the same
    // frame as the lines: egui's own stick to the bottom would lag a frame
    // behind the lines. A scroll by the user moves the view off that offset
    // and pauses it.
    let following = !terminal.paused;
    let end = (terminal.lines().len() as f32 * row_height - ui.available_height()).max(0.0);
    let mut area = egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        // A small panel shows fewer lines; it does not overflow.
        .min_scrolled_height(0.0);
    if following {
        area = area.vertical_scroll_offset(end);
    }
    let output = ui
        .scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            area.show_rows(ui, row_height, terminal.lines().len(), |ui, range| {
                for index in range {
                    let Some(line) = terminal.lines().get(index) else {
                        continue;
                    };
                    row(ui, line, &font, row_height, palette);
                }
            })
        })
        .inner;
    scroll::name(ui.ctx(), &output, "the terminal");
    if following && (output.state.offset.y - end).abs() > 1.0 {
        requests.intents.push(Intent::SetTerminalPaused(true));
    }
}

/// Returns the height of one row: the font's row height, rounded up to whole
/// pixels, so every row of the list is exactly this tall and sits on one grid.
pub(crate) fn row_height(ctx: &egui::Context, font: &egui::FontId) -> f32 {
    let height = ctx.fonts_mut(|fonts| fonts.row_height(font));
    let pixels = ctx.pixels_per_point();
    (height * pixels).ceil() / pixels
}

/// Draws one line in a row of exactly `height`: its arrival time, muted, then
/// its text, cut at the panel's edge.
fn row(
    ui: &mut egui::Ui,
    line: &crate::state::terminal::TerminalLine,
    font: &egui::FontId,
    height: f32,
    palette: &theme::Palette,
) {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
    // The painted text has no node of its own: the row says what it shows.
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Label, true, line.text.as_str())
    });
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let time = painter.text(
        rect.left_center(),
        egui::Align2::LEFT_CENTER,
        clock(line.time.as_nanos()),
        font.clone(),
        palette.text_muted,
    );
    painter.text(
        egui::pos2(time.right() + 8.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        &line.text,
        font.clone(),
        if line.refused {
            palette.warning
        } else {
            palette.text_primary
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_built_again_next_frame_asks_the_system_for_no_change() {
        // The first frame's description, as egui keeps it.
        let mut kept = window_builder("serial_COM5");
        let (commands, recreate) = kept.patch(window_builder("serial_COM5"));
        assert!(
            commands.is_empty(),
            "the next frame changes nothing: {commands:?}"
        );
        assert!(!recreate);
        // Another source is another title, and only that.
        let (commands, _) = kept.patch(window_builder("udp_5000"));
        assert_eq!(commands.len(), 1, "{commands:?}");
        assert!(matches!(commands[0], egui::ViewportCommand::Title(_)));
    }

    #[test]
    fn an_input_gives_its_bytes_or_says_why_not() {
        let mut input = TerminalInput::default();
        assert_eq!(
            input.bytes(),
            Ok(b"\n".to_vec()),
            "an empty text still has its ending"
        );
        input.ending = LineEnding::None;
        assert!(input.bytes().is_err(), "nothing to send");
        input.text = "AT".to_owned();
        input.ending = LineEnding::CrLf;
        assert_eq!(input.bytes(), Ok(b"AT\r\n".to_vec()));
        input.hex = true;
        input.text = "0A 1b ff".to_owned();
        assert_eq!(input.bytes(), Ok(vec![0x0A, 0x1B, 0xFF]));
        input.text = "0A 1".to_owned();
        assert!(input.bytes().is_err());
        input.text = "zz".to_owned();
        assert!(input.bytes().is_err());
    }

    #[test]
    fn an_arrival_reads_as_a_clock_time() {
        assert_eq!(clock(0), "00:00:00.000");
        assert_eq!(clock(3_723_004_000_000), "01:02:03.004");
    }
}
