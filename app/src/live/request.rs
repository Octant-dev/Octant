//! # Connect Request
//!
//! What a connection is asked for: the transport and how its data is read. It
//! gives the source its name, says the transport in words, and makes the
//! reader's settings.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/live/request.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ConnectRequest`] | enum | a simulator (rate, channels, an optional line limit), the binary simulator (rate), a UDP address, a TCP address or a serial port (name and settings), each with where time comes from (arrival, or the first column in a unit); a serial source is named `serial_<port>`, so a reconnect continues it |
//! | [`ConnectRequest::serial_as`], [`ConnectRequest::udp_as`] | fn | a port connected as a device file says, with no form |
//! | [`DeviceRef`] | struct | a device file the data is read as: its file, the checked device, the text it was made from |
//! | [`ask_for_ports`] | fn | has the serial ports the Connect form offers listed on a worker ([`crate::worker::Asked`]) |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::ingest` ([`LiveConfig`] and the transports' settings); [`DeviceEntry`], [`RememberTransport`] |
//! | Used by | [`super::Live`], `remember`, [`crate::requests`], [`crate::ui::regions::connect`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::devices::folder::DeviceEntry;
use crate::devices::remember::RememberTransport;
use crate::state::LiveKind;
use crate::worker::Asked;
use eframe::egui;
use octant_origin::ingest::{
    HostTime, LiveConfig, Parity, PortInfo, Profile, SerialSettings, SimulatorConfig, StopBits,
    TcpConfig, TimeSource, Transport, UdpConfig, ValidDevice,
};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

/// What the Connect form asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ConnectRequest {
    /// The built-in simulated device.
    Simulator {
        /// Lines a second.
        rate_hz: u32,
        /// Channels in a line.
        channels: usize,
        /// Lines to make before it ends; the form leaves it open (`None`).
        line_limit: Option<u64>,
    },
    /// The built-in simulated device that sends binary frames: two messages
    /// by id (`octant_origin::ingest::binary_device`).
    BinarySimulator {
        /// Fast frames a second; the slow message comes at a tenth of it.
        rate_hz: u32,
        /// Fast frames to make before it ends; the menu leaves it open.
        line_limit: Option<u64>,
    },
    /// A UDP socket.
    Udp {
        /// The address to listen on.
        bind: SocketAddr,
        /// Where time comes from: the arrival, or the first column.
        time: TimeSource,
        /// The device file the data is read as, if one was chosen.
        device: Option<Arc<DeviceRef>>,
        /// Whether host time is smoothed; a device file's setting wins.
        host_time: HostTime,
    },
    /// A connection to a device's TCP port, read as a byte stream.
    Tcp {
        /// Where the device listens.
        address: TcpConfig,
        /// Where time comes from: the arrival, or the first column.
        time: TimeSource,
        /// The device file the data is read as, if one was chosen.
        device: Option<Arc<DeviceRef>>,
        /// Whether host time is smoothed; a device file's setting wins.
        host_time: HostTime,
    },
    /// A serial port, read as a byte stream.
    Serial {
        /// The port's name, such as `COM5`.
        port: String,
        /// The baud rate, data bits, parity and stop bits.
        settings: SerialSettings,
        /// Where time comes from: the arrival, or the first column.
        time: TimeSource,
        /// The device file the data is read as, if one was chosen.
        device: Option<Arc<DeviceRef>>,
        /// Whether host time is smoothed; a device file's setting wins.
        host_time: HostTime,
    },
}

/// A device file chosen in the Connect form: its file and the device it
/// holds, checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DeviceRef {
    /// The file.
    pub(crate) file: PathBuf,
    /// The device.
    pub(crate) device: ValidDevice,
    /// The file's text as it was read, which the device was made from: what a
    /// recording keeps of the device file it was made with.
    pub(crate) text: String,
}

impl DeviceRef {
    /// Returns the device file `entry`, or `None` for a refused one.
    pub(crate) fn of(entry: &DeviceEntry) -> Option<Arc<Self>> {
        let device = entry.device.as_ref().ok()?;
        Some(Arc::new(Self {
            file: entry.file.clone(),
            device: device.clone(),
            text: entry.text.clone(),
        }))
    }

    /// Returns the device's name.
    pub(crate) fn name(&self) -> &str {
        &self.device.spec().name
    }

    /// Returns the file's name, for the words that name it.
    pub(crate) fn file_name(&self) -> String {
        crate::paths::file_name(&self.file)
    }
}

impl ConnectRequest {
    /// Returns the request that connects the serial port `port` as the device
    /// file `entry` says: its settings, framing, decoder and channels; the form
    /// is not needed. `None` for a refused file.
    pub(crate) fn serial_as(entry: &DeviceEntry, port: &str) -> Option<Self> {
        let device = DeviceRef::of(entry)?;
        let spec = device.device.spec();
        Some(Self::Serial {
            port: port.to_owned(),
            settings: spec.serial.unwrap_or_default(),
            time: device.device.decoder_config().time,
            host_time: spec.host_time,
            device: Some(device),
        })
    }

    /// Returns the request that listens on UDP `port` as the device file
    /// `entry` says. `None` for a refused file.
    pub(crate) fn udp_as(entry: &DeviceEntry, port: u16) -> Option<Self> {
        let device = DeviceRef::of(entry)?;
        Some(Self::Udp {
            bind: SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)),
            time: device.device.decoder_config().time,
            host_time: device.device.spec().host_time,
            device: Some(device),
        })
    }

    /// Returns the request that connects to the TCP `address` as the device
    /// file `entry` says. `None` for a refused file.
    pub(crate) fn tcp_as(entry: &DeviceEntry, address: &TcpConfig) -> Option<Self> {
        let device = DeviceRef::of(entry)?;
        Some(Self::Tcp {
            address: address.clone(),
            time: device.device.decoder_config().time,
            host_time: device.device.spec().host_time,
            device: Some(device),
        })
    }

    /// Returns the transport as a device file remembers it, or `None` for a
    /// simulator. `sender` is where the data of a UDP port comes from, when
    /// one sender has it.
    pub(super) fn transport_to_remember(
        &self,
        sender: Option<std::net::IpAddr>,
    ) -> Option<RememberTransport> {
        match self {
            Self::Simulator { .. } | Self::BinarySimulator { .. } => None,
            Self::Udp { bind, .. } => Some(RememberTransport::Udp {
                port: bind.port(),
                sender,
            }),
            Self::Tcp { address, .. } => Some(RememberTransport::Tcp(address.clone())),
            Self::Serial { port, settings, .. } => Some(RememberTransport::Serial {
                port: port.clone(),
                settings: *settings,
            }),
        }
    }

    /// Returns the device file the request reads its data as, if there is
    /// one.
    pub(crate) fn device(&self) -> Option<&DeviceRef> {
        match self {
            Self::Simulator { .. } | Self::BinarySimulator { .. } => None,
            Self::Udp { device, .. } | Self::Tcp { device, .. } | Self::Serial { device, .. } => {
                device.as_deref()
            }
        }
    }

    /// Returns the kind of transport.
    pub(crate) fn kind(&self) -> LiveKind {
        match self {
            Self::Simulator { .. } | Self::BinarySimulator { .. } => LiveKind::Simulator,
            Self::Udp { .. } => LiveKind::Udp,
            Self::Tcp { .. } => LiveKind::Tcp,
            Self::Serial { .. } => LiveKind::Serial,
        }
    }

    /// Returns the name its source asks for: `sim` or `udp_5000`.
    pub(crate) fn base_name(&self) -> String {
        match self {
            Self::Simulator { .. } => "sim".to_owned(),
            Self::BinarySimulator { .. } => "sim_binary".to_owned(),
            Self::Udp { bind, .. } => format!("udp_{}", bind.port()),
            Self::Tcp { address, .. } => {
                format!("tcp_{}_{}", in_a_name(&address.host), address.port)
            }
            Self::Serial { port, .. } => format!("serial_{}", in_a_name(port)),
        }
    }

    /// Returns where the samples' time comes from: always the arrival for
    /// the simulator.
    fn time(&self) -> TimeSource {
        match self {
            Self::Simulator { .. } | Self::BinarySimulator { .. } => TimeSource::Host,
            Self::Udp { time, .. } | Self::Tcp { time, .. } | Self::Serial { time, .. } => *time,
        }
    }

    /// Returns the transport in words.
    pub(crate) fn description(&self) -> String {
        match self {
            Self::Simulator {
                rate_hz, channels, ..
            } => format!("the simulator, {rate_hz} Hz, {channels} channels"),
            Self::BinarySimulator { rate_hz, .. } => {
                format!("the binary simulator, {rate_hz} Hz")
            }
            Self::Udp { bind, .. } => format!("UDP port {}", bind.port()),
            Self::Tcp { address, .. } => format!("{address} over TCP"),
            Self::Serial { port, settings, .. } => {
                let parity = match settings.parity {
                    Parity::None => 'N',
                    Parity::Even => 'E',
                    Parity::Odd => 'O',
                };
                let stop = match settings.stop_bits {
                    StopBits::One => 1,
                    StopBits::Two => 2,
                };
                let (baud, data) = (settings.baud, settings.data_bits);
                format!("{port}, {baud} {data}{parity}{stop}")
            }
        }
    }

    /// Returns the reader's settings: what the device file says when one is
    /// chosen, else lines of comma-separated numbers with the time and the
    /// smoothing of the request.
    pub(super) fn config(&self) -> LiveConfig {
        let (transport, device) = match self {
            Self::BinarySimulator {
                rate_hz,
                line_limit,
            } => {
                let transport = Transport::Simulator(SimulatorConfig {
                    rate_hz: *rate_hz,
                    line_limit: *line_limit,
                    profile: Profile::Binary,
                    ..SimulatorConfig::default()
                });
                (transport, Some(octant_origin::ingest::binary_device()))
            }
            Self::Simulator {
                rate_hz,
                channels,
                line_limit,
            } => {
                let transport = Transport::Simulator(SimulatorConfig {
                    rate_hz: *rate_hz,
                    channels: *channels,
                    line_limit: *line_limit,
                    ..SimulatorConfig::default()
                });
                (transport, None)
            }
            Self::Udp { bind, device, .. } => {
                let device = device.as_ref().map(|chosen| chosen.device.clone());
                (Transport::Udp(UdpConfig { bind: *bind }), device)
            }
            Self::Tcp {
                address, device, ..
            } => {
                let device = device.as_ref().map(|chosen| chosen.device.clone());
                (Transport::Tcp(address.clone()), device)
            }
            // The port and the settings are the form's, filled from the file.
            Self::Serial {
                port,
                settings,
                device,
                ..
            } => {
                let device = device.as_ref().map(|chosen| chosen.device.clone());
                (Transport::Serial(settings.config(port.as_str())), device)
            }
        };
        if let Some(device) = device {
            return LiveConfig::from_device(transport, &device);
        }
        let mut config = LiveConfig::new(transport);
        config.decoder.time = self.time();
        config.host_time = self.host_time();
        config
    }

    /// Returns whether host time is smoothed: the setting of the request, and
    /// smoothed for the simulators.
    fn host_time(&self) -> HostTime {
        match self {
            Self::Simulator { .. } | Self::BinarySimulator { .. } => HostTime::default(),
            Self::Udp { host_time, .. }
            | Self::Tcp { host_time, .. }
            | Self::Serial { host_time, .. } => *host_time,
        }
    }
}

/// Returns `text` as a part of a source's name: what is not a letter or a
/// digit is an underscore.
fn in_a_name(text: &str) -> String {
    let name: String = text
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    name.trim_matches('_').to_owned()
}

/// Has the system's serial ports listed into `list`, on a worker: the system
/// may take its time.
pub(crate) fn ask_for_ports(list: &mut Asked<PortInfo>, context: &egui::Context) {
    list.ask(
        "octant-list-ports",
        context,
        octant_origin::ingest::list_ports,
    );
}

#[cfg(test)]
mod tests;
