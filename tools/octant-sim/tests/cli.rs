//! # octant-sim command-line tests
//!
//! Runs the built binary as a user does: the help text, a bad command line, an
//! address that cannot be used, and a short stream over a local UDP socket.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/octant-sim/tests/cli.rs` | Tests | Arturo de los Rios | 2026-12-08 |
//!
//! ## Interface
//!
//! | Test | Checks |
//! |---|---|
//! | `help_prints_the_usage_and_names_the_device_file` | status 0, the usage on standard output |
//! | `a_bad_command_line_exits_non_zero_with_one_line` | status 2, one line on standard error |
//! | `an_address_that_cannot_be_used_exits_non_zero_with_one_line` | status 1, one line |
//! | `a_short_reference_stream_arrives_over_udp_as_the_boards_lines` | the header and every line, and the end of the stream |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | the built `octant-sim` binary; `octant_origin::ingest::reference` (what the lines must be); `std` only |
//! | Used by | `cargo test --workspace` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

// Test code: a failure should stop the test loudly, and clippy exempts only `#[test]` bodies.
#![allow(clippy::expect_used)]

use octant_origin::ingest::reference;
use std::net::UdpSocket;
use std::process::{Command, Output};
use std::time::Duration;

/// Runs the streamer with `arguments`.
fn sim(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_octant-sim"))
        .args(arguments)
        .output()
        .expect("the streamer runs")
}

#[test]
fn help_prints_the_usage_and_names_the_device_file() {
    let output = sim(&["--help"]);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("octant-sim udp <host:port>"));
    assert!(text.contains("firmware/reference/reference.toml"));
}

#[test]
fn a_bad_command_line_exits_non_zero_with_one_line() {
    let output = sim(&["udp", "127.0.0.1:5000", "--rate", "fast"]);
    assert_eq!(output.status.code(), Some(2));
    let error = String::from_utf8(output.stderr).unwrap();
    assert_eq!(error.lines().count(), 1, "{error}");
    assert!(error.starts_with("octant-sim: --rate is a whole number"));
}

#[test]
fn an_address_that_cannot_be_used_exits_non_zero_with_one_line() {
    let output = sim(&["udp", "not an address", "--lines", "1"]);
    assert_eq!(output.status.code(), Some(1));
    let error = String::from_utf8(output.stderr).unwrap();
    assert_eq!(error.lines().count(), 1, "{error}");
    assert!(error.contains("cannot use the address"), "{error}");
    let output = sim(&["udp", "127.0.0.1:5000", "--rate", "0", "--lines", "1"]);
    assert_eq!(output.status.code(), Some(1), "a rate the core refuses");
}

#[test]
fn a_short_reference_stream_arrives_over_udp_as_the_boards_lines() {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let address = socket.local_addr().unwrap().to_string();
    let mut child = Command::new(env!("CARGO_BIN_EXE_octant-sim"))
        .args([
            "udp", &address, "--rate", "1000", "--seed", "7", "--lines", "60",
        ])
        .spawn()
        .expect("the streamer runs");
    let mut text = Vec::new();
    let mut datagram = [0_u8; 2_048];
    // The stream ends after 60 lines; stop reading once the last has come.
    while String::from_utf8_lossy(&text).matches('\n').count() < 61 {
        let count = socket.recv(&mut datagram).expect("a datagram in time");
        assert_eq!(datagram[count - 1], b'\n', "a datagram holds whole lines");
        text.extend_from_slice(&datagram[..count]);
    }
    assert!(child.wait().unwrap().success());
    let expected: String = std::iter::once(reference::header())
        .chain((0..60).map(|n| reference::line(7, n, 1_000)))
        .collect();
    assert_eq!(String::from_utf8(text).unwrap(), expected);
}
