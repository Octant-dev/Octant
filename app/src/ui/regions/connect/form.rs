//! # Connect Form: Values
//!
//! What the Connect dialog holds between frames: the transport chosen and the
//! values as they were typed, so that one that is not valid can be shown and
//! say why. It knows nothing of how it is drawn.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/connect/form.rs` | UI | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ConnectForm`] | struct | open or not, the transport chosen and the typed values |
//! | [`ConnectForm::request`] | fn | what the form asks for, or the sentence that says what is wrong |
//! | [`ConnectForm::choose_device`] | fn | fills the form from a device file |
//! | [`Choice`] | enum | the simulator, a UDP port or a serial port |
//! | [`MAX_RATE_HZ`], [`MAX_CHANNELS`], [`BAUD_RANGE`] | const | the limits of the form: 20 000 Hz and 16 channels for the simulator, 50 to 4 000 000 baud |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ConnectRequest`], [`DeviceRef`], [`LiveCommand`]; [`DeviceEntry`], [`Asked`] |
//! | Used by | [`super`] and its parts, [`crate::ui::UiState`] (holds it) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::devices::folder::DeviceEntry;
use crate::live::{ConnectRequest, DeviceRef};
use crate::requests::LiveCommand;
use crate::worker::Asked;
use octant_origin::ingest::{
    DeviceMatch, HostTime, Parity, PortInfo, SerialSettings, StopBits, TcpConfig, TimeSource,
    TimeUnit, DEFAULT_BAUD,
};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

/// The slowest and the fastest baud rate the form accepts.
pub(crate) const BAUD_RANGE: std::ops::RangeInclusive<u32> = 50..=4_000_000;
/// The most lines a second the form asks of the simulator.
pub(crate) const MAX_RATE_HZ: u32 = 20_000;
/// The most channels the form asks of the simulator.
pub(crate) const MAX_CHANNELS: usize = 16;

/// Which transport the form is about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Choice {
    /// The simulated device.
    #[default]
    Simulator,
    /// A UDP port.
    Udp,
    /// A device that listens on a TCP port.
    Tcp,
    /// A serial port.
    Serial,
}

/// The Connect form: whether it is open and what it holds.
#[derive(Debug)]
pub(crate) struct ConnectForm {
    /// Whether the dialog is shown.
    open: bool,
    /// The transport chosen.
    pub(crate) choice: Choice,
    /// The simulator's rate, as typed.
    pub(crate) rate: String,
    /// The simulator's channel count, as typed.
    pub(crate) channels: String,
    /// The UDP or TCP port, as typed.
    pub(crate) port: String,
    /// The name or IP address of the device to connect to over TCP, as typed.
    pub(crate) host: String,
    /// The serial port's name, as typed or picked from the list.
    pub(crate) serial_port: String,
    /// The baud rate, as typed.
    pub(crate) baud: String,
    /// The parity.
    pub(crate) parity: Parity,
    /// The stop bits.
    pub(crate) stop_bits: StopBits,
    /// The serial ports the system listed.
    pub(crate) ports: Asked<PortInfo>,
    /// Whether UDP, TCP and serial take time from their first column, not from
    /// the arrival of the data.
    pub(crate) device_time: bool,
    /// The unit of that column.
    pub(crate) time_unit: TimeUnit,
    /// The device files of the devices folder.
    pub(crate) devices: Asked<DeviceEntry>,
    /// The device file chosen, if one is: UDP, TCP and serial read their data as
    /// it says.
    pub(crate) device: Option<Arc<DeviceRef>>,
    /// Whether host time is smoothed, for a source that takes its time from
    /// the arrival of the data.
    pub(crate) host_time: HostTime,
    /// Whether the source is recorded from its first sample.
    pub(crate) record: bool,
}

impl Default for ConnectForm {
    /// Closed, on the simulator, at 100 Hz, 4 channels, port 5000, and
    /// serial 115200 baud 8N1 with no port chosen.
    fn default() -> Self {
        Self {
            open: false,
            choice: Choice::Simulator,
            rate: "100".to_owned(),
            channels: "4".to_owned(),
            port: "5000".to_owned(),
            host: String::new(),
            serial_port: String::new(),
            baud: DEFAULT_BAUD.to_string(),
            parity: Parity::None,
            stop_bits: StopBits::One,
            ports: Asked::default(),
            device_time: false,
            time_unit: TimeUnit::Milliseconds,
            devices: Asked::default(),
            device: None,
            host_time: HostTime::default(),
            record: false,
        }
    }
}

impl ConnectForm {
    /// Opens the dialog.
    pub(crate) fn show(&mut self) {
        self.open = true;
        self.devices.invalidate();
    }

    /// Chooses the device file `entry` (a valid one), filling the form's
    /// settings from it: for a serial port the baud rate, parity and stop
    /// bits, for UDP and TCP the address of the match, and the time source.
    pub(crate) fn choose_device(&mut self, entry: &DeviceEntry) {
        let Ok(device) = &entry.device else {
            return;
        };
        let spec = device.spec();
        if let Some(serial) = spec.serial {
            self.baud = serial.baud.to_string();
            self.parity = serial.parity;
            self.stop_bits = serial.stop_bits;
        }
        match &spec.matcher {
            Some(DeviceMatch::Udp { port, .. }) => self.port = port.to_string(),
            Some(DeviceMatch::Tcp(address)) => {
                self.host.clone_from(&address.host);
                self.port = address.port.to_string();
            }
            Some(DeviceMatch::Port(port)) => self.serial_port.clone_from(port),
            Some(DeviceMatch::Usb { .. }) | None => {}
        }
        self.host_time = spec.host_time;
        match device.decoder_config().time {
            TimeSource::Host => self.device_time = false,
            TimeSource::Column(unit) => {
                self.device_time = true;
                self.time_unit = unit;
            }
        }
        self.device = DeviceRef::of(entry);
    }

    /// Closes the dialog, keeping what was typed.
    pub(crate) fn hide(&mut self) {
        self.open = false;
    }

    /// Returns whether the dialog is open.
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Returns the command that connects as `request` says, recorded from the
    /// start when the box is ticked.
    pub(super) fn command(&self, request: ConnectRequest) -> LiveCommand {
        if self.record {
            LiveCommand::ConnectAndRecord(request)
        } else {
            LiveCommand::Connect(request)
        }
    }

    /// Returns the data bits of the serial port: as the chosen device file
    /// says, 8 without one. The form shows them and does not ask for them.
    pub(super) fn data_bits(&self) -> u8 {
        let device = self.device.as_ref();
        let settings = device.and_then(|device| device.device.spec().serial);
        settings.unwrap_or_default().data_bits
    }

    /// Returns where time comes from: the arrival, or the first column in
    /// the chosen unit.
    fn time_source(&self) -> TimeSource {
        if let Some(device) = &self.device {
            return device.device.decoder_config().time;
        }
        if self.device_time {
            TimeSource::Column(self.time_unit)
        } else {
            TimeSource::Host
        }
    }

    /// Returns the UDP or TCP port typed, or the sentence that says what it
    /// has to be.
    fn network_port(&self) -> Result<u16, String> {
        whole(&self.port, 1..=u16::MAX)
            .ok_or_else(|| "The port is a whole number from 1 to 65535.".to_owned())
    }

    /// Returns what the form asks for, or why it cannot.
    ///
    /// # Errors
    ///
    /// Returns the sentence to show when a value is not a whole number in
    /// its range.
    pub(crate) fn request(&self) -> Result<ConnectRequest, String> {
        match self.choice {
            Choice::Simulator => {
                let rate_hz = whole(&self.rate, 1..=MAX_RATE_HZ).ok_or_else(|| {
                    format!("The rate is a whole number from 1 to {MAX_RATE_HZ} Hz.")
                })?;
                let channels = whole(&self.channels, 1..=MAX_CHANNELS).ok_or_else(|| {
                    format!("The channels are a whole number from 1 to {MAX_CHANNELS}.")
                })?;
                Ok(ConnectRequest::Simulator {
                    rate_hz,
                    channels,
                    line_limit: None,
                })
            }
            Choice::Udp => {
                let port = self.network_port()?;
                Ok(ConnectRequest::Udp {
                    bind: SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)),
                    time: self.time_source(),
                    device: self.device.clone(),
                    host_time: self.host_time,
                })
            }
            Choice::Tcp => {
                let address = TcpConfig {
                    port: self.network_port()?,
                    host: self.host.trim().to_owned(),
                };
                if !address.is_valid() {
                    return Err(
                        "The host is the device's name or IP address, such as 192.168.1.40."
                            .to_owned(),
                    );
                }
                Ok(ConnectRequest::Tcp {
                    address,
                    time: self.time_source(),
                    device: self.device.clone(),
                    host_time: self.host_time,
                })
            }
            Choice::Serial => {
                let port = self.serial_port.trim();
                if port.is_empty() {
                    return Err("Pick a port from the list or type one, such as COM5.".to_owned());
                }
                let baud = whole(&self.baud, BAUD_RANGE).ok_or_else(|| {
                    format!(
                        "The baud rate is a whole number from {} to {}.",
                        BAUD_RANGE.start(),
                        BAUD_RANGE.end()
                    )
                })?;
                Ok(ConnectRequest::Serial {
                    port: port.to_owned(),
                    settings: SerialSettings {
                        baud,
                        data_bits: self.data_bits(),
                        parity: self.parity,
                        stop_bits: self.stop_bits,
                    },
                    time: self.time_source(),
                    device: self.device.clone(),
                    host_time: self.host_time,
                })
            }
        }
    }
}

/// Returns the whole number in `text` (spaces around it are ignored) if it
/// is between `low` and `high`.
fn whole<T: std::str::FromStr + PartialOrd>(
    text: &str,
    range: std::ops::RangeInclusive<T>,
) -> Option<T> {
    text.trim()
        .parse::<T>()
        .ok()
        .filter(|value| range.contains(value))
}

#[cfg(test)]
mod tests;
