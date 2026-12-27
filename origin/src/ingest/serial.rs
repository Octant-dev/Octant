//! # Serial source
//!
//! A [`ByteSource`] that reads a serial port: a byte stream, in any chunk
//! sizes, for the reader thread's [`Framer`](super::Framer). Nothing is ever
//! written to the port (decision D10: only a future serial terminal writes).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/serial.rs` | Core | Arturo de los Rios | 2026-11-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`SerialSource`] | struct | the open port as a [`ByteSource`]; [`SerialSource::open`] |
//! | [`SerialConfig`] | struct | the port name, baud rate, data bits, parity and stop bits; defaults to 115200 8N1 |
//! | [`Parity`], [`StopBits`] | enum | the line settings, as the Connect form offers them |
//! | [`PortInfo`], [`UsbIdentity`], [`list_ports`] | structs, fn | the ports the system lists, with the USB product name and identity (vendor, product, serial number, manufacturer) when it gives them; blocking, so a caller runs it off the UI thread |
//! | [`DEFAULT_BAUD`] | const | 115200 |
//!
//! ## Design
//!
//! The port is opened on the reader thread, as a socket is (decision D16), so
//! a port that is busy or missing ends the thread with
//! [`LiveEnd::Failed`](super::LiveEnd::Failed) and the operating system's
//! message. The read timeout is half of [`READ_TIMEOUT`], like UDP's, so the
//! thread sees its stop flag at least every 50 ms. A timeout is
//! [`Read::Timeout`]; any other error, such as a cable that was pulled, is
//! returned and ends the thread `Failed`: reconnecting the same port then
//! continues the same source. The control lines are left as they are (the
//! crate's default) and flow control is off.
//! The bytes the system buffered before the open (old lines, the board's boot
//! text) are discarded at once (`ClearBuffer::Input`); without that they come
//! first and glue to the live stream. A port opened mid-stream starts inside a
//! line: the serial reader asks its framer for
//! [`FramerConfig::skip_first_partial`](super::FramerConfig).
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ByteSource`], [`Read`], [`READ_TIMEOUT`]; the `serialport` crate (no default features: no `libudev` on Linux) |
//! | Used by | [`super::live`] (opens it on the reader thread); `app/src/live.rs` (lists ports for the Connect form) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::source::{ByteSource, Read, READ_TIMEOUT};
use std::io;

/// The baud rate a new serial source starts with.
pub const DEFAULT_BAUD: u32 = 115_200;

/// Whether and how a serial line checks each byte.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Parity {
    /// No parity bit.
    #[default]
    None,
    /// An even-parity bit.
    Even,
    /// An odd-parity bit.
    Odd,
}

/// How many stop bits end a byte.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StopBits {
    /// One stop bit.
    #[default]
    One,
    /// Two stop bits.
    Two,
}

/// A serial source's settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SerialConfig {
    /// The port's name: `COM5` on Windows, `/dev/ttyACM0` on Linux.
    pub port: String,
    /// The baud rate.
    pub baud: u32,
    /// Data bits in a byte, 5 to 8.
    pub data_bits: u8,
    /// The parity.
    pub parity: Parity,
    /// The stop bits.
    pub stop_bits: StopBits,
}

impl SerialConfig {
    /// Returns the settings for `port` at 115200 baud, 8 data bits, no parity
    /// and one stop bit.
    #[must_use]
    pub fn new(port: impl Into<String>) -> Self {
        Self {
            port: port.into(),
            baud: DEFAULT_BAUD,
            data_bits: 8,
            parity: Parity::None,
            stop_bits: StopBits::One,
        }
    }
}

/// An open serial port read as a [`ByteSource`]; see the
/// [module documentation](self).
pub struct SerialSource {
    /// The port, with a read timeout.
    port: Box<dyn serialport::SerialPort>,
}

impl std::fmt::Debug for SerialSource {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SerialSource")
            .field("port", &self.port.name())
            .finish()
    }
}

impl SerialSource {
    /// Opens the port.
    ///
    /// # Errors
    ///
    /// Returns an error saying why when the settings are not accepted or the
    /// port cannot be opened (busy, missing, not permitted).
    pub fn open(config: &SerialConfig) -> io::Result<Self> {
        let data_bits = match config.data_bits {
            5 => serialport::DataBits::Five,
            6 => serialport::DataBits::Six,
            7 => serialport::DataBits::Seven,
            8 => serialport::DataBits::Eight,
            other => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("{other} data bits: use 5 to 8"),
                ))
            }
        };
        let parity = match config.parity {
            Parity::None => serialport::Parity::None,
            Parity::Even => serialport::Parity::Even,
            Parity::Odd => serialport::Parity::Odd,
        };
        let stop_bits = match config.stop_bits {
            StopBits::One => serialport::StopBits::One,
            StopBits::Two => serialport::StopBits::Two,
        };
        let port = serialport::new(config.port.as_str(), config.baud)
            .data_bits(data_bits)
            .parity(parity)
            .stop_bits(stop_bits)
            .flow_control(serialport::FlowControl::None)
            .timeout(READ_TIMEOUT / 2)
            .open()
            .map_err(|error| io::Error::other(error.description))?;
        // Bytes buffered before the open (old lines, the board's boot text) would
        // come first and glue to the live stream; drop them.
        port.clear(serialport::ClearBuffer::Input)
            .map_err(|error| io::Error::other(error.description))?;
        Ok(Self { port })
    }
}

impl ByteSource for SerialSource {
    /// Writes to the port; the port's timeout (half of [`READ_TIMEOUT`])
    /// bounds the wait, so a stalled device cannot hold the reader.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        io::Write::write(&mut self.port, bytes)
    }

    fn read(&mut self, buffer: &mut [u8]) -> io::Result<Read> {
        match io::Read::read(&mut self.port, buffer) {
            Ok(0) => Ok(Read::Timeout),
            Ok(count) => Ok(Read::Bytes(count)),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                Ok(Read::Timeout)
            }
            Err(error) => Err(error),
        }
    }
}

/// A port the system lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortInfo {
    /// The name to open it by.
    pub name: String,
    /// The USB product name, when the system gives one.
    pub product: Option<String>,
    /// The USB identity of the device behind the port, when it is a USB one.
    pub usb: Option<UsbIdentity>,
}

/// The identity of a USB device, as the system gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsbIdentity {
    /// The vendor id.
    pub vendor: u16,
    /// The product id.
    pub product: u16,
    /// The serial number, when the device has one.
    pub serial: Option<String>,
    /// The manufacturer, when the system gives one.
    pub manufacturer: Option<String>,
}

/// Lists the serial ports of this machine, sorted by name. It asks the
/// operating system and may take a moment: call it off the UI thread.
///
/// # Errors
///
/// Returns why the system could not list its ports.
pub fn list_ports() -> Result<Vec<PortInfo>, String> {
    let mut ports: Vec<PortInfo> = serialport::available_ports()
        .map_err(|error| error.description)?
        .into_iter()
        .map(|port| {
            let usb = match port.port_type {
                serialport::SerialPortType::UsbPort(usb) => Some(usb),
                _ => None,
            };
            PortInfo {
                product: usb.as_ref().and_then(|usb| usb.product.clone()),
                usb: usb.map(|usb| UsbIdentity {
                    vendor: usb.vid,
                    product: usb.pid,
                    serial: usb.serial_number.filter(|serial| !serial.trim().is_empty()),
                    manufacturer: usb.manufacturer,
                }),
                name: port.port_name,
            }
        })
        .collect();
    ports.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(ports)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_115200_8n1() {
        let config = SerialConfig::new("COM5");
        assert_eq!(
            (
                config.baud,
                config.data_bits,
                config.parity,
                config.stop_bits
            ),
            (115_200, 8, Parity::None, StopBits::One)
        );
        assert_eq!(config.port, "COM5");
    }

    #[test]
    fn a_port_that_does_not_exist_is_an_error_with_a_message() {
        let error = SerialSource::open(&SerialConfig::new("OCTANT_NO_SUCH_PORT_7")).unwrap_err();
        assert!(!error.to_string().is_empty());
    }

    #[test]
    fn data_bits_outside_5_to_8_are_refused_before_the_port_is_touched() {
        let mut config = SerialConfig::new("OCTANT_NO_SUCH_PORT_7");
        config.data_bits = 9;
        let error = SerialSource::open(&config).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn listing_ports_gives_a_list_or_a_reason_and_never_panics() {
        match list_ports() {
            Ok(ports) => assert!(ports.windows(2).all(|pair| pair[0].name <= pair[1].name)),
            Err(reason) => assert!(!reason.is_empty()),
        }
    }
}
