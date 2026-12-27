//! # Terminal Feed Tests
//!
//! What the terminal asks of a connection, and what may be sent.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/live/terminal/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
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
use crate::live::testing::spied;
use crate::requests::LiveCommand;
use crate::state::LiveEvent;
use eframe::egui;
use std::time::Instant;

#[test]
fn a_closed_terminal_asks_for_no_raw_feed_and_an_open_one_asks_once_and_closes_it() {
    let (mut live, mut state, asked) = spied(LiveKind::Serial);
    let context = egui::Context::default();
    for _ in 0..5 {
        live.poll(&mut state, &context, Instant::now());
    }
    assert!(
        asked.borrow().is_empty(),
        "a closed terminal costs nothing: {:?}",
        asked.borrow()
    );
    live.run(LiveCommand::OpenTerminal(LiveId(0)), &mut state, &context);
    for _ in 0..5 {
        live.poll(&mut state, &context, Instant::now());
    }
    assert_eq!(*asked.borrow(), ["raw open"]);
    assert_eq!(state.terminal().map(|t| t.source.as_str()), Some("board"));
    live.run(LiveCommand::CloseTerminal, &mut state, &context);
    assert_eq!(*asked.borrow(), ["raw open", "raw close"]);
    assert!(state.terminal().is_none());
    // Closed again: nothing more is asked.
    live.run(LiveCommand::CloseTerminal, &mut state, &context);
    assert_eq!(asked.borrow().len(), 2);
}

#[test]
fn a_send_goes_to_a_serial_connection_only_and_its_result_is_kept() {
    let (mut live, mut state, asked) = spied(LiveKind::Serial);
    let context = egui::Context::default();
    live.run(LiveCommand::OpenTerminal(LiveId(0)), &mut state, &context);
    live.run(
        LiveCommand::TerminalSend {
            id: LiveId(0),
            bytes: b"AT\r\n".to_vec(),
            typed: "AT".to_owned(),
        },
        &mut state,
        &context,
    );
    assert_eq!(asked.borrow().last().unwrap(), "send [65, 84, 13, 10]");
    assert_eq!(state.terminal().unwrap().history.back().unwrap(), "AT");
    let _ = state.receive_live(LiveEvent::Sent {
        id: LiveId(0),
        bytes: 4,
        error: None,
    });
    assert_eq!(
        state
            .terminal()
            .unwrap()
            .last_result
            .as_ref()
            .unwrap()
            .bytes,
        4
    );
    let _ = state.receive_live(LiveEvent::Sent {
        id: LiveId(0),
        bytes: 4,
        error: Some("the device does not listen".to_owned()),
    });
    assert!(state
        .terminal()
        .unwrap()
        .last_result
        .as_ref()
        .unwrap()
        .error
        .is_some());
    // A UDP source cannot be sent to: nothing reaches the link, a notice says so.
    let (mut udp, mut udp_state, udp_asked) = spied(LiveKind::Udp);
    udp.run(
        LiveCommand::OpenTerminal(LiveId(0)),
        &mut udp_state,
        &context,
    );
    udp.run(
        LiveCommand::TerminalSend {
            id: LiveId(0),
            bytes: b"x".to_vec(),
            typed: "x".to_owned(),
        },
        &mut udp_state,
        &context,
    );
    assert_eq!(*udp_asked.borrow(), ["raw open"], "only the feed");
    assert!(udp_state
        .notices()
        .iter()
        .any(|notice| notice.text.contains("Only a serial port")));
}
