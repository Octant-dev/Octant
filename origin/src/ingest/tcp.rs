//! # TCP source
//!
//! A [`ByteSource`] that connects to a device's TCP port and reads what it
//! sends as a stream of bytes, as from a serial port: the framer cuts it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/tcp.rs` | Core | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`TcpSource`] | struct | the connection as a [`ByteSource`]; [`TcpSource::connect`] |
//! | [`TcpConfig`] | struct | the host and the port to connect to; [`TcpConfig::is_valid`] |
//! | [`CONNECT_TIMEOUT`] | const | the longest a device may take to answer, 5 s |
//!
//! ## Design
//!
//! Octant connects and the device listens. Finding the host and waiting for its
//! answer may take seconds, and nothing can interrupt them, so they run on a
//! thread of their own while the reader thread watches its stop flag: a stop is
//! seen within [`READ_TIMEOUT`], and the other thread ends by itself. A host with
//! several addresses has each tried, the time shared among them.
//!
//! A device that closes the connection has gone away, which is an error like a
//! serial cable that is pulled, and not the end of the data.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::source`]; `std::net` |
//! | Used by | [`super::live`] (the TCP transport); [`super::device`] (a match by address) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::source::{ByteSource, Read, READ_TIMEOUT};
use std::fmt;
use std::io;
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, RecvTimeoutError};
use std::time::{Duration, Instant};

/// The longest a device may take to answer.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// A TCP source's settings: where the device listens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TcpConfig {
    /// The device's name or IP address.
    pub host: String,
    /// The port it listens on.
    pub port: u16,
}

impl TcpConfig {
    /// Returns whether this can be an address: a host with no space or slash
    /// in it, a colon only in an IPv6 address, and a port that is not 0.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        let host = self.host.as_str();
        let odd = |c: char| c.is_whitespace() || c.is_control() || c == '/';
        self.port != 0
            && !host.is_empty()
            && !host.contains(odd)
            && (!host.contains(':') || host.parse::<IpAddr>().is_ok())
    }
}

impl fmt::Display for TcpConfig {
    /// Writes `host:port`, with an IPv6 address in brackets.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.host.contains(':') {
            write!(formatter, "[{}]:{}", self.host, self.port)
        } else {
            write!(formatter, "{}:{}", self.host, self.port)
        }
    }
}

/// A TCP connection read as a stream; see the [module documentation](self).
#[derive(Debug)]
pub struct TcpSource {
    /// The connection, with a time limit on reads and writes.
    stream: TcpStream,
}

impl TcpSource {
    /// Connects to the device, or returns `None` when `stop` is set first.
    ///
    /// # Errors
    ///
    /// Returns the I/O error when the host is not found, refuses, or does not
    /// answer within [`CONNECT_TIMEOUT`].
    pub fn connect(config: &TcpConfig, stop: &AtomicBool) -> io::Result<Option<Self>> {
        let (answer, answered) = sync_channel(1);
        let wanted = config.clone();
        std::thread::Builder::new()
            .name("octant-tcp-connect".to_owned())
            .spawn(move || {
                // Nobody listens once the reader was stopped: the connection
                // is then closed here.
                let _ = answer.send(connect(&wanted));
            })?;
        while !stop.load(Ordering::Relaxed) {
            match answered.recv_timeout(READ_TIMEOUT / 2) {
                Ok(stream) => return stream.and_then(Self::over).map(Some),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(io::Error::other("the connecting thread ended"));
                }
            }
        }
        Ok(None)
    }

    /// Returns the source over an open `stream`.
    fn over(stream: TcpStream) -> io::Result<Self> {
        stream.set_read_timeout(Some(READ_TIMEOUT / 2))?;
        stream.set_write_timeout(Some(READ_TIMEOUT / 2))?;
        // A command goes out at once, not with the next one.
        stream.set_nodelay(true)?;
        Ok(Self { stream })
    }
}

/// Connects to the first address of the host that answers.
fn connect(config: &TcpConfig) -> io::Result<TcpStream> {
    let until = Instant::now() + CONNECT_TIMEOUT;
    let found: Vec<SocketAddr> = (config.host.as_str(), config.port)
        .to_socket_addrs()?
        .collect();
    let mut failed = io::Error::new(io::ErrorKind::NotFound, "the host has no address");
    for (index, address) in found.iter().enumerate() {
        let left = u32::try_from(found.len() - index).unwrap_or(u32::MAX);
        let share = until.saturating_duration_since(Instant::now()) / left;
        match TcpStream::connect_timeout(address, share.max(Duration::from_millis(1))) {
            Ok(stream) => return Ok(stream),
            Err(error) => failed = error,
        }
    }
    Err(failed)
}

/// Returns whether `error` only says that the time limit passed.
fn is_timeout(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}

impl ByteSource for TcpSource {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<Read> {
        match io::Read::read(&mut self.stream, buffer) {
            Ok(0) => Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "the device closed the connection",
            )),
            Ok(count) => Ok(Read::Bytes(count)),
            Err(error) if is_timeout(&error) => Ok(Read::Timeout),
            Err(error) => Err(error),
        }
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        io::Write::write(&mut self.stream, bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read as _, Write as _};
    use std::net::{Ipv4Addr, TcpListener};

    fn at(host: &str, port: u16) -> TcpConfig {
        TcpConfig {
            host: host.to_owned(),
            port,
        }
    }

    /// A device on this machine and the source connected to it.
    fn connected() -> (TcpStream, TcpSource) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let config = at("127.0.0.1", listener.local_addr().unwrap().port());
        let source = TcpSource::connect(&config, &AtomicBool::new(false));
        let (device, _) = listener.accept().unwrap();
        (device, source.unwrap().unwrap())
    }

    #[test]
    fn what_the_device_sends_is_read_and_silence_is_a_timeout() {
        let (mut device, mut source) = connected();
        let mut buffer = [0_u8; 64];
        assert_eq!(source.read(&mut buffer).unwrap(), Read::Timeout);
        device.write_all(b"1,2\n").unwrap();
        let mut got = Vec::new();
        while got.len() < 4 {
            if let Read::Bytes(count) = source.read(&mut buffer).unwrap() {
                got.extend_from_slice(&buffer[..count]);
            }
        }
        assert_eq!(got, b"1,2\n");
    }

    #[test]
    fn what_is_written_reaches_the_device() {
        let (mut device, mut source) = connected();
        assert_eq!(source.write(b"arm\n").unwrap(), 4);
        let mut got = [0_u8; 4];
        device.read_exact(&mut got).unwrap();
        assert_eq!(&got, b"arm\n");
    }

    #[test]
    fn a_device_that_closes_the_connection_is_an_error() {
        let (device, mut source) = connected();
        drop(device);
        let error = source.read(&mut [0_u8; 64]).unwrap_err();
        assert_eq!(error.to_string(), "the device closed the connection");
    }

    #[test]
    fn a_port_nobody_listens_on_is_an_error_and_a_stop_ends_the_wait() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let config = at("127.0.0.1", listener.local_addr().unwrap().port());
        drop(listener);
        assert!(TcpSource::connect(&config, &AtomicBool::new(false)).is_err());
        let stopped = TcpSource::connect(&config, &AtomicBool::new(true));
        assert!(stopped.unwrap().is_none());
    }

    #[test]
    fn an_address_is_a_host_and_a_port() {
        for (host, shown) in [
            ("192.168.1.40", "192.168.1.40:5000"),
            ("bench.local", "bench.local:5000"),
            ("::1", "[::1]:5000"),
        ] {
            assert!(at(host, 5000).is_valid(), "{host}");
            assert_eq!(at(host, 5000).to_string(), shown);
        }
        for host in ["", " ", "a b", "bench:5000", "http://bench"] {
            assert!(!at(host, 5000).is_valid(), "{host:?}");
        }
        assert!(!at("bench", 0).is_valid());
    }
}
