//! # Terminal Tests
//!
//! The terminal of a live source through the real app: opened from the menu of
//! the source's name, fed by a real reader thread, with its controls; the send
//! row of a serial source; and Save.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/terminal.rs` | Tests | Arturo de los Rios | 2026-11-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `the_name_menu_opens_a_terminal_that_shows_the_raw_lines_and_closes` | test | a simulator source: lines flow, no send row, Clear, Capture, Close |
//! | `a_serial_terminal_has_a_send_row_that_refuses_bad_hex` | test | the row's controls and the hex message |
//! | `save_writes_the_lines_to_the_chosen_file` | test | the worker writes `as_file_text` and a notice says where |
//! | `follow_scrolls_to_the_newest_line_and_keeps_following` | test | Pause view, more lines, Follow: the newest line is on screen and stays |
//! | `scrolling_up_while_following_pauses_the_view` | test | a wheel scroll up pauses; the button reads Follow |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless`, `headless_with_files` from `app/src/tests/mod.rs` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{drop_files, fixture, headless, headless_with_files, step_until, wait_for_loads};
use crate::app::OctantApp;
use crate::files::Files;
use crate::live::ConnectRequest;
use crate::requests::{FileCommand, LiveCommand};
use crate::state::{Intent, LiveId, LiveKind};
use crate::tests::Folder;
use crate::ui::regions::source_explorer::menu::OPEN_TERMINAL;
use crate::ui::views::terminal::{
    CAPTURE_BUTTON, CLEAR_BUTTON, CLOSE_BUTTON, HEX_LABEL, INPUT_LABEL, PAUSE_BUTTON,
    RESUME_BUTTON, SEND_BUTTON,
};
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use octant_origin::Timestamp;

/// A headless app with a file open, so the dock is shown (an empty app shows
/// the welcome page), and a serial terminal of a source called `board` open
/// with no lines.
fn with_a_terminal() -> Harness<'static, OctantApp> {
    let mut harness = headless();
    drop_files(&mut harness, vec![fixture("hop_test.csv")]);
    wait_for_loads(&mut harness);
    harness
        .state_mut()
        .state
        .open_terminal("board".to_owned(), LiveId(1), LiveKind::Serial);
    harness.run_steps(2);
    harness
}

#[test]
fn the_name_menu_opens_a_terminal_that_shows_the_raw_lines_and_closes() {
    let mut harness = headless();
    let context = harness.ctx.clone();
    harness.state_mut().run_live(
        LiveCommand::Connect(ConnectRequest::Simulator {
            rate_hz: 1_000,
            channels: 3,
            line_limit: None,
        }),
        &context,
    );
    step_until(&mut harness, "the source", |app| {
        app.state.has_source_named("sim")
    });
    assert!(
        harness.state().state.terminal().is_none(),
        "closed until asked"
    );
    harness.run_steps(2);
    harness.get_by_label("sim").click_secondary();
    harness.run_steps(2);
    harness.get_by_label(OPEN_TERMINAL).click();
    step_until(&mut harness, "raw lines", |app| {
        app.state
            .terminal()
            .is_some_and(|terminal| terminal.lines().len() > 20)
    });
    let terminal = harness.state().state.terminal().unwrap();
    assert_eq!(terminal.source, "sim");
    assert!(
        terminal
            .lines()
            .iter()
            .skip(2)
            .all(|line| line.text.contains(',')),
        "the simulator's lines, as text"
    );
    harness.run_steps(2);
    assert!(
        harness.query_by_label(SEND_BUTTON).is_none(),
        "a simulator cannot be sent to"
    );
    // The capture button is there, reading Capture (it is not pressed: that
    // would write to the user's Documents).
    harness.get_by_label(CAPTURE_BUTTON);
    harness.get_by_label(CLEAR_BUTTON).click();
    harness.step();
    harness.get_by_label(CLOSE_BUTTON).click();
    harness.run_steps(3);
    assert!(harness.state().state.terminal().is_none());
    // The feed is closed with it: nothing more is collected.
    harness.run_steps(5);
    assert!(harness.state().state.terminal().is_none());
}

#[test]
fn a_serial_terminal_has_a_send_row_that_refuses_bad_hex() {
    let mut harness = with_a_terminal();
    {
        let state = &mut harness.state_mut().state;
        state.terminal_push(vec![
            (Timestamp::from_nanos(1), b"1,2,3".to_vec(), false),
            (Timestamp::from_nanos(2), vec![0xFF, b'x'], true),
        ]);
    }
    harness.run_steps(2);
    harness.get_by_label(SEND_BUTTON);
    harness.get_by_label("\\xFFx");
    harness.get_by_label(HEX_LABEL).click();
    harness.run_steps(2);
    harness.get_by_label(INPUT_LABEL).click();
    harness.run_steps(2);
    harness.get_by_label(INPUT_LABEL).type_text("zz");
    harness.run_steps(2);
    harness.get_by_label_contains("not a hex digit");
    harness.get_by_label(SEND_BUTTON);
    assert!(
        harness.state().state.terminal().unwrap().history.is_empty(),
        "nothing was sent"
    );
    let _ = Intent::ClearTerminal;
}

#[test]
fn save_writes_the_lines_to_the_chosen_file() {
    let folder = Folder::new("terminal-save");
    let out = folder.0.join("terminal.txt");
    let target = out.clone();
    let mut harness = headless_with_files(move || {
        Files::with_picker(Box::new(|_| None))
            .with_terminal_picker(Box::new(move |_, _| Some(target.clone())))
    });
    harness
        .state_mut()
        .state
        .open_terminal("board".to_owned(), LiveId(1), LiveKind::Serial);
    harness.state_mut().state.terminal_push(vec![
        (Timestamp::from_nanos(5), b"1,2".to_vec(), false),
        (Timestamp::from_nanos(6), vec![0xFF, b'?'], true),
    ]);
    let expected = harness.state().state.terminal().unwrap().as_file_text();
    let context = harness.ctx.clone();
    harness
        .state_mut()
        .run_files(FileCommand::SaveTerminal, &context);
    step_until(&mut harness, "the notice", |app| {
        !app.state.notices().is_empty()
    });
    assert_eq!(std::fs::read_to_string(&out).unwrap(), expected);
    assert!(harness.state().state.notices()[0]
        .text
        .contains("terminal.txt"));
}

#[test]
fn a_save_that_fails_leaves_the_old_file_as_it_was() {
    let folder = Folder::new("terminal-save-fails");
    let out = folder.0.join("terminal.txt");
    std::fs::write(&out, "the old lines").unwrap();
    // A folder where the part file would go makes the write fail.
    std::fs::create_dir(crate::disk::part_path(&out)).unwrap();
    let target = out.clone();
    let mut harness = headless_with_files(move || {
        Files::with_picker(Box::new(|_| None))
            .with_terminal_picker(Box::new(move |_, _| Some(target.clone())))
    });
    harness
        .state_mut()
        .state
        .open_terminal("board".to_owned(), LiveId(1), LiveKind::Serial);
    harness.state_mut().state.terminal_push(vec![(
        Timestamp::from_nanos(5),
        b"1,2".to_vec(),
        false,
    )]);
    let context = harness.ctx.clone();
    harness
        .state_mut()
        .run_files(FileCommand::SaveTerminal, &context);
    step_until(&mut harness, "the notice", |app| {
        !app.state.notices().is_empty()
    });
    assert!(harness.state().state.notices()[0]
        .text
        .contains("was not saved"));
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "the old lines");
}

/// Lines `from` to `to` (not including `to`), as a terminal takes them.
fn numbered(from: i64, to: i64) -> Vec<(Timestamp, Vec<u8>, bool)> {
    (from..to)
        .map(|n| {
            (
                Timestamp::from_nanos(n),
                format!("line {n:04}").into_bytes(),
                false,
            )
        })
        .collect()
}

#[test]
fn follow_scrolls_to_the_newest_line_and_keeps_following() {
    let mut harness = with_a_terminal();
    harness.state_mut().state.terminal_push(numbered(0, 300));
    harness.run_steps(4);
    harness.get_by_label("line 0299");
    harness.get_by_label(PAUSE_BUTTON).click();
    harness.run_steps(2);
    assert!(harness.state().state.terminal().unwrap().paused);
    harness.state_mut().state.terminal_push(numbered(300, 600));
    harness.run_steps(4);
    assert!(
        harness.query_by_label("line 0599").is_none(),
        "paused: the view stays where it was"
    );
    harness.get_by_label(RESUME_BUTTON).click();
    harness.run_steps(6);
    let screen = harness.ctx.content_rect();
    let newest = harness.get_by_label("line 0599");
    let bar = harness.get_by_label(PAUSE_BUTTON).rect();
    assert!(
        newest.rect().top() > bar.bottom(),
        "the newest line is in the panel, under its bar"
    );
    assert!(
        screen.contains_rect(newest.rect()),
        "the newest line is on screen: {:?} in {screen:?}",
        newest.rect()
    );
    // And it keeps following.
    harness.state_mut().state.terminal_push(numbered(600, 650));
    harness.run_steps(4);
    harness.get_by_label("line 0649");
    assert!(!harness.state().state.terminal().unwrap().paused);
}

#[test]
fn scrolling_up_while_following_pauses_the_view() {
    let mut harness = with_a_terminal();
    harness.state_mut().state.terminal_push(numbered(0, 400));
    harness.run_steps(4);
    assert!(!harness.state().state.terminal().unwrap().paused);
    // Over the lines: below the bar and the send row of the panel.
    let bar = harness.get_by_label(PAUSE_BUTTON).rect();
    let at = egui::pos2(bar.center().x, bar.center().y + 60.0);
    harness.hover_at(at);
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 5.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(4);
    assert!(harness.state().state.terminal().unwrap().paused);
    harness.get_by_label(RESUME_BUTTON);
}

#[test]
fn the_bar_shows_a_capture_and_stop_capture() {
    use crate::state::terminal::CaptureStatus;
    use crate::ui::views::terminal::STOP_CAPTURE_BUTTON;
    let mut harness = with_a_terminal();
    harness.get_by_label(CAPTURE_BUTTON);
    assert!(harness.query_by_label(STOP_CAPTURE_BUTTON).is_none());
    harness
        .state_mut()
        .state
        .terminal_capture(Some(CaptureStatus {
            file: "board_2026-11-30_10-00-00.txt".to_owned(),
            lines: 1_234,
            bytes: 56_000,
            not_captured: 7,
        }));
    harness.run_steps(2);
    harness.get_by_label(STOP_CAPTURE_BUTTON);
    assert!(harness.query_by_label(CAPTURE_BUTTON).is_none());
    harness.get_by_label_contains("Capturing to board_2026-11-30_10-00-00.txt");
    harness.get_by_label_contains("7 lines not captured");
}

#[test]
fn popping_out_draws_the_terminal_in_a_window_of_its_own_and_dock_brings_it_back() {
    use crate::ui::views::terminal::{DOCK_BUTTON, POP_OUT_BUTTON};
    let mut harness = with_a_terminal();
    harness.state_mut().state.terminal_push(numbered(0, 5));
    harness.run_steps(2);
    harness.get_by_label(POP_OUT_BUTTON).click();
    harness.run_steps(4);
    let state = &harness.state().state;
    assert!(state.terminal().unwrap().popped);
    assert!(
        state.views().terminal().is_none(),
        "the main dock has no terminal tab"
    );
    // A frame with the terminal popped out runs and draws it, with Dock in
    // place of Pop out. (kittest has no second OS window: egui shows the
    // viewport embedded; the real window is checked by hand.)
    harness.get_by_label(DOCK_BUTTON);
    assert!(harness.query_by_label(POP_OUT_BUTTON).is_none());
    harness.get_by_label("line 0004");
    harness.get_by_label(DOCK_BUTTON).click();
    harness.run_steps(4);
    let state = &harness.state().state;
    assert!(!state.terminal().unwrap().popped);
    assert!(state.views().terminal().is_some(), "back in the dock");
    harness.get_by_label(POP_OUT_BUTTON);
    assert!(harness.query_by_label(DOCK_BUTTON).is_none());
}

#[test]
fn closing_the_window_docks_the_terminal_and_does_not_close_it() {
    use crate::ui::views::terminal::DOCK_BUTTON;
    let mut harness = with_a_terminal();
    harness.state_mut().state.apply(Intent::PopOutTerminal);
    harness.run_steps(3);
    harness.get_by_label(DOCK_BUTTON);
    // The window's close box: a close request on the viewport.
    harness
        .input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
    harness.run_steps(3);
    let state = &harness.state().state;
    assert!(state.terminal().is_some(), "the terminal is not closed");
    assert!(!state.terminal().unwrap().popped);
    assert!(state.views().terminal().is_some());
}

#[test]
fn following_draws_each_row_on_one_grid_and_a_new_line_moves_the_view_one_row() {
    fn push(harness: &mut Harness<'_, OctantApp>, next: &mut i64, count: i64) {
        harness
            .state_mut()
            .state
            .terminal_push(numbered(*next, *next + count));
        *next += count;
        harness.step();
    }
    let mut harness = with_a_terminal();
    let mut next = 0_i64;
    // The rows as painted: the number in the text, and the top.
    let rows = |harness: &Harness<'_, OctantApp>| -> Vec<(i64, f32, f32)> {
        harness
            .query_all_by_label_contains("line 0")
            .map(|node| {
                let rect = node.rect();
                let accessible = node.accesskit_node();
                let number = accessible
                    .label()
                    .or_else(|| accessible.value())
                    .unwrap()
                    .trim_start_matches("line ")
                    .parse()
                    .unwrap();
                (number, rect.top(), rect.height())
            })
            .collect()
    };
    for frame in 0..300 {
        push(&mut harness, &mut next, 1 + frame % 2);
    }
    harness.run_steps(2);
    let mut before = rows(&harness);
    for frame in 0..60 {
        let added = (1 + frame % 2) as f32;
        push(&mut harness, &mut next, 1 + frame % 2);
        let after = rows(&harness);
        // The row height the list assumes, not what a row happens to measure.
        let height = crate::ui::views::terminal::row_height(
            &harness.ctx,
            &egui::FontId::monospace(crate::theme::TEXT_LABEL),
        );
        assert!(
            after.iter().all(|row| (row.2 - height).abs() < 0.5),
            "every row is {height} tall: {after:?}"
        );
        assert!(after.len() > 1, "some rows are drawn");
        // Every row sits a whole number of rows from the first.
        for row in &after {
            let rows_apart = (row.1 - after[0].1) / height;
            assert!(
                (rows_apart - rows_apart.round()).abs() * height < 0.5,
                "row {} is off the grid: {} rows from the first",
                row.0,
                rows_apart
            );
        }
        // Each new line moves the view by one row, in whole rows.
        for row in &after {
            if let Some(old) = before.iter().find(|old| old.0 == row.0) {
                let moved = old.1 - row.1;
                assert!(
                    (moved - added * height).abs() < 0.5,
                    "row {} moved {moved} for {added} new lines of {height}; paused {}",
                    row.0,
                    harness.state().state.terminal().unwrap().paused
                );
            }
        }
        before = after;
    }
}

#[test]
fn swatches_work_while_the_terminal_tab_is_active() {
    let mut harness = with_a_terminal();
    let state = &harness.state().state;
    assert!(
        matches!(
            state.views().active().kind,
            crate::state::ViewKind::Terminal(_)
        ),
        "the terminal tab is active"
    );
    // A channel the first plot shows, and its swatch.
    let plot = state
        .views()
        .iter()
        .find(|view| view.kind.plot().is_some())
        .unwrap();
    let (plot_id, id) = (plot.id, plot.kind.channels().unwrap()[0].clone());
    let label = state.channel(&id).unwrap().label().to_owned();
    harness.get_by_label(&format!("Show {label}")).click();
    harness.run_steps(3);
    let state = &harness.state().state;
    assert!(
        !state
            .views()
            .get(plot_id)
            .unwrap()
            .kind
            .channels()
            .unwrap()
            .contains(&id),
        "the click took the channel off the last plot"
    );
    assert!(state.terminal().is_some(), "the terminal stays open");
    harness.get_by_label(&format!("Show {label}")).click();
    harness.run_steps(3);
    assert!(harness
        .state()
        .state
        .views()
        .get(plot_id)
        .unwrap()
        .kind
        .channels()
        .unwrap()
        .contains(&id));
}
