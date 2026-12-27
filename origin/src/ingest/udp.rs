//! # UDP source
//!
//! A [`ByteSource`] that listens on a UDP socket and hands over one datagram
//! per read. A datagram is a whole message: the reader thread treats each as
//! a whole number of lines, adding the line end when a sender left it off.
//!
//! **The default listens on all interfaces** (`0.0.0.0:5000`), and every
//! read says which address sent the datagram ([`Read::Datagram`]). The socket
//! takes anything that reaches the port; the reader thread keeps only the
//! first sender's IP address (see [`crate::ingest::LiveStats::sender`]). Bind
//! a loopback address (`127.0.0.1:port`) to accept only this machine. Port `0` lets the system pick one; the address in use is reported
//! by [`UdpSource::local_addr`].
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/udp.rs` | Core | Arturo de los Rios | 2026-11-21 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`UdpSource`] | struct | the bound socket as a [`ByteSource`]; [`UdpSource::bind`], [`UdpSource::local_addr`] |
//! | [`UdpConfig`] | struct | the address to bind; defaults to `0.0.0.0:5000` |
//! | [`DATAGRAM_BUFFER`] | const | the receive buffer, 64 KiB, the largest a datagram can be |
//!
//! ## Design
//!
//! The socket has a read timeout of half of [`READ_TIMEOUT`], so a reader
//! thread looks at its stop flag at least every 50 ms. A timeout, and the
//! "connection reset" Windows reports after a send to a closed port, are
//! [`Read::Timeout`], not failures.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::source`]; `std::net` |
//! | Used by | [`super::live`] (the UDP transport) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::source::{ByteSource, Read, READ_TIMEOUT};
use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};

/// The receive buffer: the largest a datagram can be, 64 KiB.
pub const DATAGRAM_BUFFER: usize = 64 * 1024;

/// A UDP source's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UdpConfig {
    /// The address to listen on; port `0` lets the system pick one.
    pub bind: SocketAddr,
}

impl Default for UdpConfig {
    /// All interfaces, port 5000: datagrams from any sender are accepted.
    fn default() -> Self {
        Self {
            bind: SocketAddr::from((Ipv4Addr::UNSPECIFIED, 5000)),
        }
    }
}

/// A bound UDP socket read one datagram at a time; see the
/// [module documentation](self).
#[derive(Debug)]
pub struct UdpSource {
    /// The socket, with a read timeout.
    socket: UdpSocket,
}

impl UdpSource {
    /// Binds a socket.
    ///
    /// # Errors
    ///
    /// Returns the I/O error when the address cannot be bound (in use, not
    /// permitted, not an address of this machine).
    pub fn bind(config: &UdpConfig) -> io::Result<Self> {
        let socket = UdpSocket::bind(config.bind)?;
        socket.set_read_timeout(Some(READ_TIMEOUT / 2))?;
        Ok(Self { socket })
    }

    /// Returns the address the socket is bound to, with the port the system
    /// picked when `0` was asked for.
    ///
    /// # Errors
    ///
    /// Returns the I/O error when the socket cannot say.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }
}

impl ByteSource for UdpSource {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<Read> {
        match self.socket.recv_from(buffer) {
            Ok((count, from)) => Ok(Read::Datagram { count, from }),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::ConnectionReset
                ) =>
            {
                Ok(Read::Timeout)
            }
            Err(error) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loopback() -> UdpConfig {
        UdpConfig {
            bind: SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
        }
    }

    #[test]
    fn the_default_listens_on_all_interfaces_at_5000() {
        let bind = UdpConfig::default().bind;
        assert!(bind.ip().is_unspecified());
        assert_eq!(bind.port(), 5000);
    }

    #[test]
    fn a_datagram_is_one_read_and_silence_is_a_timeout() {
        let mut source = UdpSource::bind(&loopback()).unwrap();
        let address = source.local_addr().unwrap();
        assert_ne!(address.port(), 0, "the system picked a port");
        let mut buffer = vec![0_u8; DATAGRAM_BUFFER];
        assert_eq!(source.read(&mut buffer).unwrap(), Read::Timeout);
        let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        sender.send_to(b"1,2\n", address).unwrap();
        sender.send_to(b"", address).unwrap();
        assert_eq!(
            source.read(&mut buffer).unwrap(),
            Read::Datagram {
                count: 4,
                from: sender.local_addr().unwrap()
            }
        );
        assert_eq!(&buffer[..4], b"1,2\n");
        assert_eq!(
            source.read(&mut buffer).unwrap(),
            Read::Datagram {
                count: 0,
                from: sender.local_addr().unwrap()
            }
        );
    }

    #[test]
    fn an_address_in_use_is_an_error() {
        let first = UdpSource::bind(&loopback()).unwrap();
        let taken = UdpConfig {
            bind: first.local_addr().unwrap(),
        };
        assert!(UdpSource::bind(&taken).is_err());
    }
}
