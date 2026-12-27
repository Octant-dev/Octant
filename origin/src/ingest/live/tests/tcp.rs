//! # Tests of a TCP Source
//!
//! A device on this machine that listens, sends lines and goes away.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/tests/tcp.rs` | Tests | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | lines cut anywhere become the values sent, and a device that closes ends the source with the reason |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`LiveSource`], `std::net::TcpListener` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::ingest::tcp::TcpConfig;
use std::fmt::Write as _;
use std::io::Write as _;
use std::net::TcpListener;

#[test]
fn lines_cut_anywhere_become_the_values_sent_until_the_device_closes() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let handle = LiveSource::spawn(LiveConfig::new(Transport::Tcp(TcpConfig {
        host: "127.0.0.1".to_owned(),
        port: listener.local_addr().unwrap().port(),
    })));
    let (mut device, _) = listener.accept().unwrap();
    device.set_nodelay(true).unwrap();
    let mut text = String::from("a,b\n");
    for n in 0..200 {
        writeln!(text, "{n},{}", f64::from(n) * 0.5).unwrap();
    }
    // A stream has no messages: the pieces end in the middle of a line.
    for piece in text.as_bytes().chunks(7) {
        device.write_all(piece).unwrap();
    }
    drop(device);
    let got = values(&drain(&handle), 2);
    let sent: Vec<f64> = (0..200).map(f64::from).collect();
    assert_eq!(got[0], sent);
    assert_eq!(got[1], sent.iter().map(|n| n * 0.5).collect::<Vec<_>>());
    let LiveEnd::Failed(why) = handle.join().end else {
        panic!("a device that goes away is a failure");
    };
    assert!(why.contains("the device closed the connection"), "{why}");
}
