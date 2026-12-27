//! # Devices: Remembering
//!
//! Writes a device file from what a connection knew. A new file is created so
//! that it replaces nothing; an update is written whole or not at all, and
//! never over a file that cannot be read.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/devices/remember.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`remember`] | fn | writes the file and returns its path |
//! | [`Remember`], [`RememberTransport`] | struct, enum | what it is written from: the transport, the framing, the time and the channels |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::read`], [`super::write`]; [`crate::disk`]; `octant_origin::naming` (the file's name) |
//! | Used by | [`crate::live`] (Remember this device) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::read::read_device;
use super::write::write_device;
use crate::paths::file_name;
use octant_origin::ingest::{
    ChannelSpec, DecoderSpec, DeviceMatch, DeviceSpec, LinesSpec, PortInfo, SerialSettings,
    TcpConfig, TimeSource, ValidDevice,
};
use std::io::Write as _;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

/// What a connection to a transport knew when it was remembered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RememberTransport {
    /// A serial port by name, with its settings.
    Serial {
        /// The port's name.
        port: String,
        /// Its settings.
        settings: SerialSettings,
    },
    /// A UDP socket by local port, and the sender it accepted.
    Udp {
        /// The local port.
        port: u16,
        /// The first sender's address, if one was accepted.
        sender: Option<IpAddr>,
    },
    /// A device that listens on a TCP port, by its address.
    Tcp(TcpConfig),
}

/// What "Remember this device" writes a file from.
#[derive(Clone, Debug)]
pub(crate) struct Remember {
    /// Where the data comes from.
    pub(crate) transport: RememberTransport,
    /// How the bytes are cut.
    pub(crate) framing: octant_origin::ingest::FramerConfig,
    /// The byte between fields.
    pub(crate) delimiter: u8,
    /// Where time comes from.
    pub(crate) time: TimeSource,
    /// The channels the source has now.
    pub(crate) channels: Vec<ChannelSpec>,
    /// The folder the file goes in.
    pub(crate) folder: PathBuf,
    /// The file to rewrite, when the source already came from one.
    pub(crate) update: Option<PathBuf>,
}

/// Returns the file name of a device called `name`, without `.toml`: the name
/// by the naming rule.
fn device_file_base(name: &str) -> String {
    octant_origin::naming::names([name])
        .into_iter()
        .next()
        .map_or_else(|| "device".to_owned(), |named| named.segment)
}

/// Makes a new file for a device called `name` in `folder` holding `text`,
/// named by the naming rule, and never in place of a file that is there.
fn create_device_file(folder: &Path, name: &str, text: &str) -> Result<PathBuf, String> {
    let (path, mut file) = crate::disk::create_new(folder, &device_file_base(name), "toml")?;
    file.write_all(text.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|error| {
            // Best effort: a file that is not whole is not left behind.
            let _ = std::fs::remove_file(&path);
            format!("{} could not be written ({error})", path.display())
        })?;
    Ok(path)
}

/// Reads the device file at `path`, which is to be updated. One that cannot be
/// read (broken by hand, or not a device file) is not overwritten: the user's
/// work stays as it is.
fn read_old(path: &Path) -> Result<ValidDevice, String> {
    let refused = |error: String| {
        let name = file_name(path);
        format!("{name} could not be read ({error}); fix it or remember the device as new")
    };
    let text = std::fs::read_to_string(path).map_err(|error| refused(error.to_string()))?;
    read_device(&text).map_err(|error| refused(error.to_string()))
}

/// Writes a device file from `job` and returns its path. `ports` is what the
/// system lists, for the USB identity of a serial port; a port that is not in
/// it is matched by name.
///
/// # Errors
///
/// Returns why the file could not be made or written, or which rule the
/// device breaks.
pub(crate) fn remember(job: &Remember, ports: &[PortInfo]) -> Result<PathBuf, String> {
    let old = job.update.as_deref().map(read_old).transpose()?;
    let old = old.as_ref().map(ValidDevice::spec);
    let (matcher, product) = match &job.transport {
        RememberTransport::Serial { port, .. } => {
            let info = ports.iter().find(|info| info.name == *port);
            let matcher = match info.and_then(|info| info.usb.as_ref()) {
                Some(usb) => DeviceMatch::Usb {
                    vendor: usb.vendor,
                    product: usb.product,
                    serial: usb.serial.clone(),
                },
                None => DeviceMatch::Port(port.clone()),
            };
            let product = info
                .and_then(|info| info.product.clone())
                .unwrap_or_else(|| port.clone());
            (matcher, product)
        }
        RememberTransport::Udp { port, sender } => (
            DeviceMatch::Udp {
                port: *port,
                sender: *sender,
            },
            format!("UDP {port}"),
        ),
        RememberTransport::Tcp(address) => (
            DeviceMatch::Tcp(address.clone()),
            format!("TCP {}", address.host),
        ),
    };
    let old_binary = old
        .filter(|old| matches!(old.decoder, DecoderSpec::Binary(_)))
        .map(|old| (old.framing.clone(), old.decoder.clone()));
    let mut spec = DeviceSpec::lines(old.map_or(product, |old| old.name.clone()));
    spec.matcher = Some(old.and_then(|old| old.matcher.clone()).unwrap_or(matcher));
    spec.serial = match &job.transport {
        RememberTransport::Serial { settings, .. } => Some(*settings),
        RememberTransport::Udp { .. } | RememberTransport::Tcp(_) => None,
    };
    if let Some((framing, decoder)) = old_binary {
        // A binary device keeps its framing and message: only the serial
        // settings are the connection's.
        spec.framing = framing;
        spec.decoder = decoder;
    } else {
        spec.framing = job.framing.clone();
        spec.decoder = DecoderSpec::Lines(LinesSpec {
            delimiter: job.delimiter,
            time: job.time,
            channels: job.channels.clone(),
        });
    }
    let device = spec
        .validate()
        .map_err(|error| format!("the device cannot be written: {error}"))?;
    std::fs::create_dir_all(&job.folder)
        .map_err(|error| format!("{} could not be made ({error})", job.folder.display()))?;
    let Some(path) = job.update.clone() else {
        // A new file is created, never replaced: a second Remember of the
        // same name takes the next free name.
        return create_device_file(&job.folder, &device.spec().name, &write_device(&device));
    };
    // An update is written beside the file and renamed over it, so that a
    // crash never leaves half a device file.
    crate::disk::replace(&path, write_device(&device).as_bytes())
        .map_err(|error| format!("{} could not be written ({error})", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests;
