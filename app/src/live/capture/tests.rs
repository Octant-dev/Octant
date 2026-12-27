//! # Terminal Capture Control Tests
//!
//! A capture has every line it was given, wherever its terminal is, and ends
//! whole.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/live/capture/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | the tests | `#[test]` fns | named for what they show, each traced by an LLR in `requirements/` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`]; the live module's `testing` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::live::testing::poll_until;
use crate::live::{ConnectRequest, Live};
use crate::requests::{LiveCommand, Requests};
use crate::state::LiveId;
use crate::tests::{wait_until, Folder};
use eframe::egui;
use std::sync::Arc;
use std::time::Instant;

/// Polls `live` until the connection `sim` has ended and a poll finds
/// nothing more in the terminal's feed: everything the reader framed has
/// then been taken or counted as dropped.
fn poll_until_drained(live: &mut Live, state: &mut AppState) {
    let context = egui::Context::default();
    let mut seen = None;
    wait_until("the reader to end and its feed to drain", || {
        live.poll(state, &context, Instant::now());
        let ended = state
            .live_source_info("sim")
            .is_some_and(|info| !info.connected);
        let terminal = state.terminal().unwrap();
        let taken = terminal
            .capture
            .as_ref()
            .map_or(0, |capture| capture.lines + capture.not_captured);
        let total = taken + terminal.dropped;
        let still = seen == Some(total);
        seen = Some(total);
        if ended && still {
            Ok(())
        } else {
            Err(format!(
                "ended: {ended}; the capture took {taken} and the feed dropped {}",
                terminal.dropped
            ))
        }
    });
}

/// A simulator source with its terminal open, a `Live` whose captures go
/// in `folder`, and what the state has.
fn with_a_terminal(folder: &std::path::Path, lines: Option<u64>) -> (Live, AppState) {
    terminal_of(folder, 20_000, lines)
}

/// [`with_a_terminal`] for a simulator of `rate_hz` lines a second.
fn terminal_of(folder: &std::path::Path, rate_hz: u32, lines: Option<u64>) -> (Live, AppState) {
    let context = egui::Context::default();
    let mut state = AppState::default();
    let mut live = Live::default();
    live.keep_in(Kept::Captures, folder.to_path_buf());
    live.run(
        LiveCommand::Connect(ConnectRequest::Simulator {
            rate_hz,
            channels: 3,
            line_limit: lines,
        }),
        &mut state,
        &context,
    );
    poll_until(&mut live, &mut state, "the source", |_, state| {
        state.has_source_named("sim")
    });
    live.run(LiveCommand::OpenTerminal(LiveId(0)), &mut state, &context);
    (live, state)
}

/// Runs `command`, which ends the capture, and polls until its file is whole.
fn finish(live: &mut Live, state: &mut AppState, command: LiveCommand) {
    live.run(command, state, &egui::Context::default());
    file_finished(live, state);
}

/// Polls until no file of a capture is being finished.
fn file_finished(live: &mut Live, state: &mut AppState) {
    poll_until(live, state, "the file to be finished", |live, _| {
        !live.terminal.is_ending()
    });
}

/// The lines of the one capture file in `folder` that are not comments.
fn captured(folder: &std::path::Path) -> Vec<String> {
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    files.sort();
    assert_eq!(files.len(), 1, "one capture file");
    std::fs::read_to_string(&files[0])
        .unwrap()
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// How many frames (the header is one) the simulator had sent before the
/// terminal's feed opened, from the first line the feed delivered: the
/// header itself, or the line whose first value is `simulated_value(1, 0, n)`
/// (seed 1 is the app's).
fn framed_before_the_feed(first_delivered: &str) -> u64 {
    let text = first_delivered.split('\t').nth(2).unwrap();
    if text.starts_with("ch") {
        return 0;
    }
    let first: f64 = text.split(',').next().unwrap().parse().unwrap();
    let line = (0..1_000_000_u64)
        .find(|&n| {
            octant_origin::ingest::simulator::simulated_value(1, 0, n).to_bits() == first.to_bits()
        })
        .unwrap();
    line + 1
}

#[test]
fn a_capture_writes_every_line_it_was_given_in_order_while_the_view_keeps_the_last_ten_thousand() {
    const LINES: u64 = 25_000;
    let folder = Folder::new("capture");
    let context = egui::Context::default();
    let (mut live, mut state) = with_a_terminal(&folder.0, Some(LINES));
    live.run(LiveCommand::CaptureTerminal, &mut state, &context);
    assert!(state.terminal().unwrap().capture.is_some());
    // The reader ends after its lines; what it framed is then taken by
    // the terminal or counted as dropped by the feed, and nothing else.
    poll_until_drained(&mut live, &mut state);
    let framed = state
        .live_source_info("sim")
        .unwrap()
        .stats
        .framer
        .frames_out;
    assert_eq!(framed, LINES + 1, "the simulator's lines and its header");
    let terminal = state.terminal().unwrap();
    let dropped = terminal.dropped;
    let status = terminal.capture.clone().unwrap();
    let view = terminal.as_file_text();
    let view_len = terminal.lines().len() as u64;
    finish(&mut live, &mut state, LiveCommand::StopCapture);
    assert!(state.terminal().unwrap().capture.is_none());
    let written = captured(&folder.0);
    // The lines the terminal took are those in the file and those the
    // capture had no room for; the view keeps the last ten thousand.
    let delivered = written.len() as u64 + status.not_captured;
    assert_eq!(
        view_len,
        delivered.min(10_000),
        "the view keeps the last ten thousand delivered"
    );
    assert_eq!(
        dropped_noted_in(&folder.0),
        dropped,
        "the file notes every line the feed dropped"
    );
    // The lines the feed opened after are the delivered, the dropped and
    // nothing else: delivered plus dropped is everything framed from the
    // first line the file has.
    let before = framed_before_the_feed(&written[0]);
    assert_eq!(
        delivered + dropped,
        framed - before,
        "delivered {delivered} plus dropped {dropped} is the {framed} framed less the {before} before the feed"
    );
    let times: Vec<i64> = written
        .iter()
        .map(|line| line.split('\t').next().unwrap().parse().unwrap())
        .collect();
    assert!(times.windows(2).all(|pair| pair[0] <= pair[1]), "in order");
    let viewed: Vec<&str> = view.lines().collect();
    if status.not_captured == 0 {
        let tail = written[written.len().saturating_sub(10_000)..].join("\n") + "\n";
        assert_eq!(
            tail, view,
            "the file's last lines are the view's, in the format of Save"
        );
    } else {
        // The capture had no room for some lines: what it wrote is in the
        // view in order, where the view reaches.
        let mut rest = viewed.iter();
        let from = written
            .iter()
            .position(|line| viewed.first().is_some_and(|first| line == first))
            .unwrap_or(0);
        assert!(
            written[from..]
                .iter()
                .all(|line| rest.any(|seen| seen == line)),
            "the file's lines are the view's, in order"
        );
    }
}

/// The sum of the counts in the capture file's notes, such as `# 3 lines
/// dropped by the feed`.
fn dropped_noted_in(folder: &std::path::Path) -> u64 {
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    files.sort();
    std::fs::read_to_string(&files[0])
        .unwrap()
        .lines()
        .filter_map(|line| {
            line.strip_prefix("# ")?
                .strip_suffix(" lines dropped by the feed")?
                .parse::<u64>()
                .ok()
        })
        .sum()
}

/// The lines of the capture file in `folder`, comments left out.
fn capture_text(folder: &std::path::Path) -> String {
    captured(folder).join("\n") + "\n"
}

#[test]
fn the_window_alone_takes_every_line_in_order_into_the_model_and_the_capture() {
    use crate::state::Intent;
    use crate::terminal_window::{drain_shared, lock};
    let folder = Folder::new("window-alone");
    let context = egui::Context::default();
    let (mut live, mut state) = terminal_of(&folder.0, 100, None);
    live.run(LiveCommand::CaptureTerminal, &mut state, &context);
    state.apply(Intent::PopOutTerminal);
    live.poll(&mut state, &context, Instant::now());
    let cell = state
        .terminal_window()
        .cloned()
        .expect("the window has its cell");
    // The main window's frame loop does not run: only the window's drain.
    wait_until("the window to take 150 lines", || {
        drain_shared(&cell);
        let taken = lock(&cell).terminal.lines().len();
        if taken >= 150 {
            Ok(())
        } else {
            Err(format!("{taken} of 150 lines"))
        }
    });
    let (lines, status) = {
        let popped = lock(&cell);
        (
            popped
                .terminal
                .lines()
                .iter()
                .map(|line| line.time.as_nanos())
                .collect::<Vec<_>>(),
            popped.terminal.capture.clone(),
        )
    };
    assert!(lines.len() >= 150, "{} lines", lines.len());
    assert!(lines.windows(2).all(|pair| pair[0] <= pair[1]), "in order");
    assert_eq!(status.unwrap().not_captured, 0);
    live.run(LiveCommand::StopCapture, &mut state, &context);
    let model = lock(&cell).terminal.as_file_text();
    file_finished(&mut live, &mut state);
    assert_eq!(
        capture_text(&folder.0),
        model,
        "the capture has what the model has"
    );
}

#[test]
fn lines_the_main_window_drained_keep_the_window_at_its_busy_pace() {
    use crate::state::Intent;
    use crate::terminal_window::{drain_shared, take_fresh};
    use crate::ui::views::terminal::{next_frame_after, WINDOW_BUSY_EVERY, WINDOW_IDLE_EVERY};
    let folder = Folder::new("window-fresh");
    let context = egui::Context::default();
    // A source that ends after 60 lines: once it has ended, everything it
    // framed is queued, so one poll takes the rest.
    let (mut live, mut state) = terminal_of(&folder.0, 200, Some(60));
    state.apply(Intent::PopOutTerminal);
    live.poll(&mut state, &context, Instant::now());
    let cell = state.terminal_window().cloned().unwrap();
    let _ = take_fresh(&cell);
    // While the main window draws the terminal, its `logic` drains first:
    // the window's own drain then finds nothing, though lines came.
    poll_until(&mut live, &mut state, "the source to end", |_, state| {
        state
            .live_source_info("sim")
            .is_some_and(|info| !info.connected)
    });
    live.poll(&mut state, &context, Instant::now());
    assert_eq!(drain_shared(&cell), 0, "the main window took them");
    let fresh = take_fresh(&cell);
    assert!(fresh > 0, "the lines the main window took count");
    assert_eq!(next_frame_after(fresh), WINDOW_BUSY_EVERY);
    // Counted once: the next frame with none is idle.
    assert_eq!(next_frame_after(take_fresh(&cell)), WINDOW_IDLE_EVERY);
}

#[test]
fn docking_after_the_window_took_lines_gives_the_state_every_line_once_in_order() {
    use crate::state::Intent;
    use crate::terminal_window::drain_shared;
    let folder = Folder::new("window-dock");
    let context = egui::Context::default();
    let (mut live, mut state) = terminal_of(&folder.0, 200, None);
    live.run(LiveCommand::CaptureTerminal, &mut state, &context);
    state.apply(Intent::PopOutTerminal);
    live.poll(&mut state, &context, Instant::now());
    let cell = state.terminal_window().cloned().unwrap();
    // Some by the window, some by the main window's logic, in turns, until
    // each has taken a good many.
    let mut turn = 0_u32;
    wait_until("the two to take 100 lines between them", || {
        if turn.is_multiple_of(2) {
            drain_shared(&cell);
        } else {
            live.poll(&mut state, &context, Instant::now());
        }
        turn += 1;
        let taken = crate::terminal_window::lock(&cell).terminal.lines().len();
        if turn >= 40 && taken > 100 {
            Ok(())
        } else {
            Err(format!("{taken} lines after {turn} turns"))
        }
    });
    state.apply(Intent::DockTerminal);
    live.poll(&mut state, &context, Instant::now());
    assert!(state.terminal_window().is_none(), "the cell is back");
    assert!(!state.terminal().unwrap().popped);
    // Docked, the main window's poll takes the rest: more lines come.
    let before = state.terminal().unwrap().as_file_text().lines().count();
    poll_until(&mut live, &mut state, "lines after docking", |_, state| {
        state.terminal().unwrap().as_file_text().lines().count() > before + 20
    });
    let model = state.terminal().unwrap().as_file_text();
    finish(&mut live, &mut state, LiveCommand::StopCapture);
    let file = capture_text(&folder.0);
    // The file has every line once, from the start; the model too.
    assert_eq!(model.lines().count(), file.lines().count());
    assert!(file.starts_with(model.lines().next().unwrap()));
    assert!(
        model.lines().count() > 100,
        "{} lines",
        model.lines().count()
    );
    assert!(
        model.lines().zip(file.lines()).all(|(a, b)| a == b),
        "the same lines in the same order"
    );
}

#[test]
fn removing_a_disconnected_source_closes_its_popped_out_terminal_and_ends_its_capture() {
    use crate::state::Intent;
    let folder = Folder::new("remove-terminal");
    let context = egui::Context::default();
    // The simulator ends after 400 lines: the source is then disconnected.
    let (mut live, mut state) = terminal_of(&folder.0, 400, Some(400));
    live.run(LiveCommand::CaptureTerminal, &mut state, &context);
    state.apply(Intent::PopOutTerminal);
    poll_until(&mut live, &mut state, "the source to end", |_, state| {
        state
            .live_source_info("sim")
            .is_some_and(|info| !info.connected)
    });
    assert!(state.terminal().is_some() && state.terminal_popped());
    state.apply(Intent::RemoveSource("sim".to_owned()));
    live.poll(&mut state, &context, Instant::now());
    assert!(state.terminal().is_none(), "the model is closed");
    assert!(
        state.terminal_window().is_none(),
        "the window's cell is let go"
    );
    assert!(!live.terminal.is_open());
    // The capture ended whole: its file has lines and its end.
    file_finished(&mut live, &mut state);
    let lines = captured(&folder.0);
    assert!(!lines.is_empty(), "the capture has its lines");
}

#[test]
fn close_terminal_pressed_in_the_window_closes_the_model_and_the_window() {
    use crate::state::Intent;
    use crate::terminal_window::lock;
    let folder = Folder::new("window-close");
    let context = egui::Context::default();
    let (mut live, mut state) = terminal_of(&folder.0, 200, None);
    live.run(LiveCommand::CaptureTerminal, &mut state, &context);
    state.apply(Intent::PopOutTerminal);
    live.poll(&mut state, &context, Instant::now());
    let cell = state.terminal_window().cloned().unwrap();
    let mut pressed = Requests::default();
    pressed.run(LiveCommand::CloseTerminal);
    lock(&cell).ask(pressed);
    let asked = live.window_requests();
    assert_eq!(asked.commands, [LiveCommand::CloseTerminal.into()]);
    finish(&mut live, &mut state, LiveCommand::CloseTerminal);
    assert!(state.terminal().is_none(), "the model is closed");
    assert!(
        state.terminal_window().is_none(),
        "and the window's cell let go"
    );
    assert!(!live.terminal.is_open());
    // The capture ended whole: the file could be read, and there is but one.
    let _ = captured(&folder.0);
}

#[test]
fn two_captures_in_one_second_make_two_files() {
    let folder = Folder::new("capture-names");
    let (first, _) = crate::recordings::create_capture_file(&folder.0, "sim", 1_000).unwrap();
    let (second, _) = crate::recordings::create_capture_file(&folder.0, "sim", 1_000).unwrap();
    assert_ne!(first, second);
    assert!(first
        .to_string_lossy()
        .ends_with("sim_1970-01-01_00-16-40.txt"));
    assert!(second
        .to_string_lossy()
        .ends_with("sim_1970-01-01_00-16-40_2.txt"));
}

/// A writer that fails at once.
struct Failing;

impl std::io::Write for Failing {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("the disk is full"))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_write_failure_stops_the_capture_with_a_notice_and_the_app_goes_on() {
    let folder = Folder::new("capture-fails");
    let (mut live, mut state) = with_a_terminal(&folder.0, None);
    live.terminal
        .start_capture_with(Box::new(Failing), "board.txt".to_owned(), &mut state);
    poll_until(&mut live, &mut state, "the capture to stop", |_, state| {
        state
            .terminal()
            .is_some_and(|terminal| terminal.capture.is_none())
    });
    file_finished(&mut live, &mut state);
    let notice = state.notices().last().unwrap().text.clone();
    assert!(
        notice.contains("board.txt") && notice.contains("the disk is full"),
        "{notice}"
    );
    // The source and the terminal keep going.
    let rows = |state: &AppState| {
        state
            .sources()
            .iter()
            .find(|source| source.name == "sim")
            .map_or(0, |source| source.rows)
    };
    let before = rows(&state);
    poll_until(&mut live, &mut state, "more samples", |_, state| {
        rows(state) > before + 100
    });
    assert!(state.terminal().is_some());
    finish(&mut live, &mut state, LiveCommand::CloseTerminal);
}

#[test]
fn closing_the_terminal_while_capturing_leaves_a_whole_and_closed_file() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    struct Memory {
        bytes: Arc<Mutex<Vec<u8>>>,
        dropped: Arc<AtomicBool>,
    }
    impl std::io::Write for Memory {
        fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
            self.bytes.lock().unwrap().extend_from_slice(buffer);
            Ok(buffer.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl Drop for Memory {
        fn drop(&mut self) {
            self.dropped.store(true, Ordering::SeqCst);
        }
    }
    let folder = Folder::new("capture-close");
    let (mut live, mut state) = with_a_terminal(&folder.0, None);
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let dropped = Arc::new(AtomicBool::new(false));
    live.terminal.start_capture_with(
        Box::new(Memory {
            bytes: Arc::clone(&bytes),
            dropped: Arc::clone(&dropped),
        }),
        "mem.txt".to_owned(),
        &mut state,
    );
    poll_until(&mut live, &mut state, "some lines", |_, state| {
        state
            .terminal()
            .and_then(|terminal| terminal.capture.as_ref())
            .is_some_and(|capture| capture.lines > 50)
    });
    let seen = state.terminal().unwrap().capture.clone().unwrap();
    finish(&mut live, &mut state, LiveCommand::CloseTerminal);
    assert!(state.terminal().is_none());
    assert!(
        dropped.load(Ordering::SeqCst),
        "the writer thread has ended and its file is closed"
    );
    let text = String::from_utf8(bytes.lock().unwrap().clone()).unwrap();
    assert!(text.ends_with('\n'), "no half line");
    assert!(
        text.lines().count() as u64 >= seen.lines,
        "everything seen is there"
    );
}

/// A writer whose disk takes nothing until the test lets it.
struct SlowDisk(std::sync::mpsc::Receiver<()>);

impl std::io::Write for SlowDisk {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let _ = self.0.recv();
        Ok(())
    }
}

#[test]
fn ending_a_capture_waits_for_no_disk_and_is_said_once_its_file_is_whole() {
    let folder = Folder::new("capture-slow");
    let context = egui::Context::default();
    let (mut live, mut state) = with_a_terminal(&folder.0, None);
    let (release, disk) = std::sync::mpsc::channel();
    live.terminal
        .start_capture_with(Box::new(SlowDisk(disk)), "slow.txt".to_owned(), &mut state);
    // The disk answers nothing: a frame that waited for it would hang here.
    let guard = crate::tests::hang_guard("the frame to go on");
    live.run(LiveCommand::StopCapture, &mut state, &context);
    live.poll(&mut state, &context, Instant::now());
    drop(guard);
    assert!(state.terminal().unwrap().capture.is_none(), "it has ended");
    assert!(state.notices().is_empty(), "but its file is not whole");
    // Every flush the writer asks for from now on is let through.
    drop(release);
    file_finished(&mut live, &mut state);
    let notice = &state.notices()[0].text;
    assert!(notice.starts_with("The capture stopped: "), "{notice}");
}
