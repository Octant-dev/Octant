//! # Tests of TCP Sources
//!
//! A device of this machine that Octant connects to: its lines, a command
//! sent to it, and its going away.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/live/tcp.rs` | Tests | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `a_tcp_device_is_read_and_a_reconnect_continues_its_source` | `#[test]` | with real threads: channels from the lines, a notice when the device closes, the same source after Connect |
//! | `a_tcp_port_nobody_listens_on_says_so` | `#[test]` | the refusal becomes a notice and adds no source |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`] (its helpers); the real shell |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use octant_origin::ingest::TcpConfig;
use std::io::Write as _;
use std::net::TcpListener;

/// A TCP connection to `port` of this machine, host time, no device file.
fn tcp_to(port: u16) -> ConnectRequest {
    ConnectRequest::Tcp {
        address: TcpConfig {
            host: "127.0.0.1".to_owned(),
            port,
        },
        time: TimeSource::Host,
        device: None,
        host_time: HostTime::default(),
    }
}

/// Steps the app until a notice holds `text`.
fn wait_for_notice(harness: &mut Harness<'_, OctantApp>, text: &str) {
    wait_until("the notice", || {
        harness.step();
        let notices = harness.state().state.notices();
        if notices.iter().any(|notice| notice.text.contains(text)) {
            return Ok(());
        }
        Err(format!("{notices:?}"))
    });
}

#[test]
fn a_tcp_device_is_read_and_a_reconnect_continues_its_source() {
    let mut harness = headless();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut rows = 0;
    for _ in 0..2 {
        connect(&mut harness, tcp_to(port));
        let (mut device, _) = listener.accept().unwrap();
        device.write_all(b"1,2\n3,4\n").unwrap();
        rows += 2;
        wait_until("the lines", || {
            harness.step();
            let have = live_source(harness.state()).map_or(0, |source| source.rows);
            if have == rows {
                return Ok(());
            }
            Err(format!("{have} rows"))
        });
        let name = live_source(harness.state()).unwrap().name.clone();
        assert_eq!(name, format!("tcp_127_0_0_1_{port}"));
        drop(device);
        wait_until("the connection to end", || {
            harness.step();
            match harness.state().live_open() {
                0 => Ok(()),
                open => Err(format!("{open} open")),
            }
        });
    }
    wait_for_notice(&mut harness, "the device closed the connection");
}

#[test]
fn a_tcp_port_nobody_listens_on_says_so() {
    let mut harness = headless();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    connect(&mut harness, tcp_to(port));
    let said = format!("Could not connect to 127.0.0.1:{port} over TCP");
    wait_for_notice(&mut harness, &said);
    assert!(live_source(harness.state()).is_none());
}
