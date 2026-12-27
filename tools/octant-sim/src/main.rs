//! # octant-sim
//!
//! A test streamer. It runs the core's simulator (numbered channels, or the
//! reference board's lines) and sends what it makes over UDP or a serial port,
//! at a chosen rate, so that Octant can be tried against a live source with no
//! hardware. It is the same `Simulator` the app's built-in connection uses, so
//! its lines are exact and a test can recompute them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/octant-sim/src/main.rs` | Tool | Arturo de los Rios | 2026-12-08 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `octant-sim udp <host:port>`, `octant-sim serial <port> <baud>` | command | stream until `--lines` is reached, or for ever; see `--help` |
//! | [`args`] | module | the command line, read by hand |
//!
//! ## Design
//!
//! The simulator paces itself by the wall clock, so the streamer only moves
//! its bytes. A text profile goes out in datagrams of whole lines (a datagram
//! is one frame to Octant); a binary one in the clumps the simulator makes,
//! each of about 10 ms of frames. A serial port gets the bytes as they come.
//! Nothing is buffered between reads, so Ctrl C, which ends the process, has
//! nothing to flush. A failure ends the process with status 1 and one line on
//! standard error; a bad command line ends it with status 2.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::ingest::{Simulator, SimulatorConfig, ByteSource}`; `serialport`; `std::net` |
//! | Used by | `app/src/tests/sim.rs` (runs it as a child process), `tools/octant-sim/tests/cli.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod args;

use args::{Command, Stream, Target};
use octant_origin::ingest::{ByteSource, Profile, Read, Simulator, SimulatorConfig};
use std::io::Write;
use std::net::{ToSocketAddrs, UdpSocket};
use std::process::ExitCode;

/// The most bytes of lines one datagram holds: what fits a network's usual
/// packet, so a line is never split.
const DATAGRAM_MAX: usize = 1_400;

/// The size of the buffer the simulator is read into.
const READ_SIZE: usize = 4_096;

/// Where the bytes go.
enum Sink {
    /// A UDP socket and the address it sends to.
    Udp(UdpSocket, std::net::SocketAddr),
    /// A serial port.
    Serial(Box<dyn serialport::SerialPort>),
}

impl Sink {
    /// Opens the sink `target` names.
    fn open(target: &Target) -> Result<Self, String> {
        match target {
            Target::Udp(address) => {
                let to = address
                    .to_socket_addrs()
                    .map_err(|error| format!("cannot use the address {address}: {error}"))?
                    .next()
                    .ok_or_else(|| format!("the address {address} names no host"))?;
                let local = if to.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
                let socket = UdpSocket::bind(local)
                    .map_err(|error| format!("cannot open a UDP socket: {error}"))?;
                Ok(Self::Udp(socket, to))
            }
            Target::Serial { port, baud } => serialport::new(port.as_str(), *baud)
                .timeout(std::time::Duration::from_secs(1))
                .open()
                .map(Self::Serial)
                .map_err(|error| {
                    format!("cannot open the serial port {port}: {}", error.description)
                }),
        }
    }

    /// Sends `bytes`; text goes in datagrams of whole lines.
    fn send(&mut self, bytes: &[u8], text: bool) -> Result<(), String> {
        match self {
            Self::Udp(socket, to) => {
                let pieces: Vec<&[u8]> = if text {
                    whole_lines(bytes, DATAGRAM_MAX)
                } else {
                    vec![bytes]
                };
                for piece in pieces {
                    socket
                        .send_to(piece, *to)
                        .map_err(|error| format!("cannot send to {to}: {error}"))?;
                }
                Ok(())
            }
            Self::Serial(port) => port
                .write_all(bytes)
                .map_err(|error| format!("cannot write to the serial port: {error}")),
        }
    }
}

/// Cuts `bytes` after a line end into pieces of at most `max` bytes. A line
/// longer than `max` is a piece of its own.
fn whole_lines(bytes: &[u8], max: usize) -> Vec<&[u8]> {
    let mut pieces = Vec::new();
    let mut start = 0;
    let mut last_end = 0;
    for (at, byte) in bytes.iter().enumerate() {
        if *byte == b'\n' {
            let end = at + 1;
            if end - start > max && last_end > start {
                pieces.push(&bytes[start..last_end]);
                start = last_end;
            }
            last_end = end;
        }
    }
    if last_end > start {
        pieces.push(&bytes[start..last_end]);
    }
    if last_end < bytes.len() {
        // A rest with no line end: sent as it is.
        pieces.push(&bytes[last_end..]);
    }
    pieces
}

/// Streams `stream` until its line limit, or for ever.
fn stream(stream: &Stream) -> Result<(), String> {
    let mut simulator = Simulator::new(SimulatorConfig {
        profile: stream.profile,
        rate_hz: stream.rate_hz,
        seed: stream.seed,
        line_limit: stream.lines,
        ..SimulatorConfig::default()
    })?;
    let mut sink = Sink::open(&stream.target)?;
    let mut buffer = vec![0_u8; READ_SIZE];
    loop {
        match simulator
            .read(&mut buffer)
            .map_err(|error| format!("the simulator failed: {error}"))?
        {
            Read::Bytes(count) => sink.send(&buffer[..count], stream.profile != Profile::Binary)?,
            Read::End => return Ok(()),
            Read::Timeout | Read::Datagram { .. } => {}
        }
    }
}

fn main() -> ExitCode {
    match args::parse(std::env::args().skip(1)) {
        Ok(Command::Help) => {
            print!("{}", args::USAGE);
            ExitCode::SUCCESS
        }
        Ok(Command::Run(wanted)) => match stream(&wanted) {
            Ok(()) => ExitCode::SUCCESS,
            Err(reason) => {
                eprintln!("octant-sim: {reason}");
                ExitCode::from(1)
            }
        },
        Err(reason) => {
            eprintln!("octant-sim: {reason}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_cut_whole_and_within_the_limit() {
        let bytes = b"aaaa\r\nbbbb\r\ncccc\r\n";
        assert_eq!(whole_lines(bytes, 100), [&bytes[..]]);
        let pieces = whole_lines(bytes, 12);
        assert_eq!(
            pieces,
            [&b"aaaa\r\nbbbb\r\n"[..], &b"cccc\r\n"[..]],
            "two lines fit, the third starts the next"
        );
        assert_eq!(pieces.concat(), bytes);
        let tiny = whole_lines(bytes, 3);
        assert_eq!(tiny.len(), 3, "a long line is a piece of its own");
        assert_eq!(tiny.concat(), bytes);
    }

    #[test]
    fn a_rest_without_a_line_end_is_kept() {
        let pieces = whole_lines(b"one\nhalf", 100);
        assert_eq!(pieces.concat(), b"one\nhalf");
        assert_eq!(pieces.len(), 2);
        assert!(whole_lines(b"", 10).is_empty());
    }
}
