//! # Settings of a Live Source
//!
//! Where the bytes of a live source come from and how they are read.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/config.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Transport`] | enum | the simulator, a UDP socket, a TCP connection or a serial port, with its settings |
//! | [`LiveConfig`] | struct | the transport, the framer, the decoder, the device, how host time is treated |
//! | [`LiveConfig::new`], [`LiveConfig::from_device`] | fn | for plain lines of numbers; as a device file says |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ValidDevice`]; the settings of the transports, the framer and the line decoder |
//! | Used by | [`super::LiveSource::spawn`]; the app |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::ingest::device::{HostTime, ValidDevice};
use crate::ingest::framer::FramerConfig;
use crate::ingest::line_decoder::LineDecoderConfig;
use crate::ingest::serial::SerialConfig;
use crate::ingest::simulator::SimulatorConfig;
use crate::ingest::tcp::TcpConfig;
use crate::ingest::udp::UdpConfig;

/// Where the bytes come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Transport {
    /// The built-in simulated device.
    Simulator(SimulatorConfig),
    /// A UDP socket, one datagram a message.
    Udp(UdpConfig),
    /// A connection to a device's TCP port, a byte stream.
    Tcp(TcpConfig),
    /// A serial port, a byte stream.
    Serial(SerialConfig),
}

/// A live source's settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveConfig {
    /// Where the bytes come from.
    pub transport: Transport,
    /// How lines are read.
    pub decoder: LineDecoderConfig,
    /// How the bytes are cut into lines or binary frames.
    pub framer: FramerConfig,
    /// The device this source reads, when there is one: its channels, if it
    /// names them, are fixed before the first line (see
    /// [`LiveConfig::from_device`]).
    pub device: Option<ValidDevice>,
    /// Whether the times of a host-timed source are smoothed by a
    /// [`HostTimeline`](crate::ingest::HostTimeline) (the default) or are the
    /// arrivals as the [`ArrivalSpread`](crate::ingest::ArrivalSpread) gives
    /// them. Device time is never smoothed.
    pub host_time: HostTime,
    /// Whether the reader keeps what it would send a recorder from its
    /// start, until a [`Control::Record`](super::Control::Record) takes it or
    /// a [`Control::Release`](super::Control::Release) drops it. Only a
    /// connection that continues a recorded source sets it.
    pub hold_for_tap: bool,
}

impl LiveConfig {
    /// The settings of a source of `transport` that sends lines of
    /// comma-separated numbers ending in a line feed (a carriage return before
    /// it is dropped), stamped as they arrive. A serial port is opened in the
    /// middle of a stream, so its partial first line is thrown away; a TCP
    /// connection starts with the first line the device sends to it.
    #[must_use]
    pub fn new(transport: Transport) -> Self {
        Self {
            decoder: LineDecoderConfig::default(),
            framer: FramerConfig {
                skip_first_partial: matches!(transport, Transport::Serial(_)),
                ..FramerConfig::default()
            },
            transport,
            device: None,
            host_time: HostTime::default(),
            hold_for_tap: false,
        }
    }

    /// The settings of a source of `transport` that reads `device`: its
    /// framing and its line decoder, and its channels if it names them.
    #[must_use]
    pub fn from_device(transport: Transport, device: &ValidDevice) -> Self {
        Self {
            decoder: device.decoder_config(),
            framer: device.spec().framing.clone(),
            device: Some(device.clone()),
            host_time: device.spec().host_time,
            ..Self::new(transport)
        }
    }
}
