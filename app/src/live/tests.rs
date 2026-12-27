//! # Live Tests
//!
//! What one poll hands to the state, how connections end, and what a connection
//! that continues a source is handed.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/live/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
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
use crate::state::{LinkState, LiveKind};
use octant_origin::ingest::{ChannelSamples, LiveStats};
use octant_origin::Timestamp;
use std::cell::Cell;
use std::net::SocketAddr;
use std::rc::Rc;
use std::sync::mpsc::channel;
use testing::{
    arrival, connection, kept, layout, layout_message, one_sample, rig, secs, spied, Fake, Panicked,
};

#[test]
fn a_burst_gets_at_most_the_budget_a_frame_and_a_repaint() {
    let mut rig = rig();
    rig.sender.send(layout()).unwrap();
    for n in 0..10_000 {
        rig.sender.send(one_sample(n)).unwrap();
    }
    rig.live.poll(&mut rig.state, &rig.context, Instant::now());
    assert_eq!(
        kept(&rig.state),
        MESSAGES_PER_FRAME - 1,
        "the layout and 63 batches: 64 messages"
    );
    assert!(rig.context.has_requested_repaint(), "more is waiting");
    rig.live.poll(&mut rig.state, &rig.context, Instant::now());
    assert_eq!(kept(&rig.state), 2 * MESSAGES_PER_FRAME - 1);
}

#[test]
fn a_connection_whose_thread_finished_is_joined_and_reported_after_its_queue() {
    let mut rig = rig();
    rig.sender.send(layout()).unwrap();
    for n in 0..100 {
        rig.sender.send(one_sample(n)).unwrap();
    }
    rig.finished.set(true);
    rig.live.poll(&mut rig.state, &rig.context, Instant::now());
    assert_eq!(
        rig.live.open(),
        1,
        "100 messages are still queued: not joined yet"
    );
    rig.live.poll(&mut rig.state, &rig.context, Instant::now());
    assert_eq!(rig.live.open(), 0);
    assert_eq!(
        kept(&rig.state),
        100,
        "everything queued arrived before the end"
    );
    assert!(!rig.state.sources()[0].live_info().unwrap().connected);
    assert!(!rig.state.live_known(LiveId(0)));
}

#[test]
fn a_link_that_finishes_right_now_keeps_its_last_batch_and_ends_after_it() {
    let mut rig = rig();
    // Replace the rig's link: a layout and one batch are queued; the
    // thread then finishes during the frame, right after it queues one
    // more batch, so that `is_finished` is true when `poll` asks.
    rig.live.connections.clear();
    let (sender, receiver) = channel();
    sender.send(layout()).unwrap();
    sender.send(one_sample(1)).unwrap();
    rig.live.connections.push(connection(
        LiveId(0),
        Fake {
            receiver,
            stops: Rc::clone(&rig.stops),
            finished: Rc::new(Cell::new(false)),
            last: std::cell::RefCell::new(Some((sender, one_sample(2)))),
        },
    ));
    rig.live.poll(&mut rig.state, &rig.context, Instant::now());
    assert_eq!(rig.live.open(), 0, "joined in the same poll");
    assert_eq!(kept(&rig.state), 2, "the last batch was not lost");
    let info = rig.state.sources()[0].live_info().unwrap();
    assert!(!info.connected, "the end came after the samples");
    assert!(!rig.state.live_known(LiveId(0)));
}

#[test]
fn a_reader_that_panicked_leaves_the_last_counters_and_shows_failed() {
    let mut rig = rig();
    let mut stats = LiveStats::default();
    stats.decoder.samples = 9;
    stats.dropped_samples = 7;
    stats.out_of_order = 2;
    rig.sender.send(layout()).unwrap();
    rig.sender
        .send(LiveMessage::Samples {
            channels: vec![ChannelSamples {
                channel: 0,
                times: vec![Timestamp::from_nanos(1)],
                values: vec![1.0],
            }],
            stats,
        })
        .unwrap();
    rig.live.poll(&mut rig.state, &rig.context, Instant::now());
    assert_eq!(rig.state.sources()[0].live_info().unwrap().stats, stats);
    // The thread then panics.
    let (_sender, receiver) = channel();
    rig.live.connections[0].link = Box::new(Panicked { receiver });
    rig.live.poll(&mut rig.state, &rig.context, Instant::now());
    assert_eq!(rig.live.open(), 0, "joined");
    let info = rig.state.sources()[0].live_info().unwrap();
    assert_eq!(info.stats, stats, "the counters received are kept");
    assert!(
        matches!(&info.link.state, LinkState::Failed(reason) if reason.contains("panicked")),
        "{:?}",
        info.link.state
    );
    assert!(!info.connected);
}

#[test]
fn an_idle_connection_stays_open_and_is_not_stopped() {
    let mut rig = rig();
    for _ in 0..3 {
        rig.live.poll(&mut rig.state, &rig.context, Instant::now());
    }
    assert_eq!(rig.live.open(), 1);
    assert_eq!(rig.stops.get(), 0);
    assert!(rig.state.live_known(LiveId(0)));
}

#[test]
fn a_connection_the_state_forgot_is_stopped() {
    let mut rig = rig();
    rig.state.receive(crate::state::LoadEvent::WorkspaceOpened {
        path: std::path::PathBuf::from("/w/a.octant"),
        document: Box::new(crate::workspace_file::WorkspaceDocument::capture(
            &AppState::default(),
        )),
    });
    rig.live.poll(&mut rig.state, &rig.context, Instant::now());
    assert!(rig.stops.get() >= 1);
}

#[test]
fn a_refusal_by_the_state_stops_the_connection() {
    let mut rig = rig();
    let names: Vec<String> = (0..5_000).map(|n| format!("c{n}")).collect();
    rig.sender.send(layout_message(&names)).unwrap();
    rig.live.poll(&mut rig.state, &rig.context, Instant::now());
    assert_eq!(rig.stops.get(), 1);
    assert!(rig.state.notices()[0].text.contains("at most 256"));
}

#[test]
fn disconnect_only_stops_and_connect_over_the_limit_says_why() {
    let mut rig = rig();
    rig.live.run(
        LiveCommand::Disconnect(LiveId(0)),
        &mut rig.state,
        &rig.context,
    );
    assert_eq!(rig.stops.get(), 1);
    assert_eq!(rig.live.open(), 1, "disconnect does not join");
    while rig.live.open() < MAX_CONNECTIONS {
        let (_keep, receiver) = channel();
        rig.live.connections.push(connection(
            LiveId(rig.live.next_id),
            Fake {
                receiver,
                stops: Rc::new(Cell::new(0)),
                finished: Rc::new(Cell::new(false)),
                last: std::cell::RefCell::new(None),
            },
        ));
        rig.live.next_id += 1;
    }
    let request = ConnectRequest::Udp {
        bind: SocketAddr::from(([127, 0, 0, 1], 9)),
        time: octant_origin::ingest::TimeSource::Host,
        device: None,
        host_time: octant_origin::ingest::HostTime::default(),
    };
    rig.live
        .run(LiveCommand::Connect(request), &mut rig.state, &rig.context);
    assert_eq!(rig.live.open(), MAX_CONNECTIONS);
    assert_eq!(
        rig.state.notices()[0].text,
        "Could not listen on UDP port 9: 16 connections are already open."
    );
}

#[test]
fn dropping_the_runtime_stops_every_connection() {
    let rig = rig();
    let stops = Rc::clone(&rig.stops);
    drop(rig.live);
    assert_eq!(stops.get(), 1);
}

#[test]
fn a_connection_that_does_not_continue_a_recorded_source_lets_go_of_what_it_held() {
    let (mut live, mut state, asked) = spied(LiveKind::Serial);
    // It was to continue another source: its layout is not that one's.
    let mut connection = live.connections.remove(0);
    connection.continues = Some("other".to_owned());
    live.hand_over(&mut connection, &mut state);
    assert_eq!(*asked.borrow(), ["release"]);
    // It continues its own source, which is no longer recorded.
    connection.continues = Some("board".to_owned());
    live.hand_over(&mut connection, &mut state);
    assert_eq!(*asked.borrow(), ["release", "release"]);
}

#[test]
fn the_next_frame_is_wanted_soon_when_receiving_later_when_idle_and_never_when_closed() {
    let mut rig = rig();
    let now = Instant::now();
    assert_eq!(rig.live.repaint_after(now), Some(IDLE_EVERY));
    rig.live.connections[0]
        .tracker
        .on_samples(now, &arrival(0, 5, 1));
    assert_eq!(rig.live.repaint_after(now), Some(BUSY_EVERY));
    assert_eq!(
        rig.live.repaint_after(now + secs(1.5)),
        Some(IDLE_EVERY),
        "a quiet link is looked at a quarter of a second apart"
    );
    rig.live.connections.clear();
    assert_eq!(rig.live.repaint_after(now), None);
}
