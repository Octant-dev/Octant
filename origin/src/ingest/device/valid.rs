//! # A Checked Device
//!
//! The one door from a device as described to a device the reader accepts.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/device/valid.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`DeviceSpec::validate`] | fn | checks every rule a spec can break |
//! | [`ValidDevice`] | struct | a checked device: its spec, the resolved channel layout, what each channel is, the plan of a binary device, the line decoder's settings |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | the rules of channels (`channel.rs`) and messages (`message.rs`); [`Framer`] (the rules of the framing) |
//! | Used by | [`crate::ingest::live`]; the app's device files |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::channel::{describe, resolve_names};
use super::message::check_binary;
use super::{
    DecoderSpec, DeviceError, DeviceMatch, DeviceSpec, LinesSpec, SerialSettings, MAX_BAUD,
    MAX_DEVICE_NAME,
};
use crate::channel_meta::ChannelDescription;
use crate::ingest::binary_decoder::BinaryPlan;
use crate::ingest::framer::{FrameMode, Framer, FramerConfig};
use crate::ingest::line_decoder::{ChannelNames, LineDecoderConfig, TimeSource, TimeUnit};

/// A device that passed [`DeviceSpec::validate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidDevice {
    /// The spec that was checked.
    spec: DeviceSpec,
    /// The channels' ids, labels and units, when the spec gave channels.
    layout: Option<ChannelNames>,
    /// What each channel is, in layout order, when the spec gave channels.
    descriptions: Option<Vec<ChannelDescription>>,
    /// The binary message, laid out, for a binary device.
    plan: Option<BinaryPlan>,
}

impl DeviceSpec {
    /// Checks the spec.
    ///
    /// # Errors
    ///
    /// Returns the first [`DeviceError`] found, in the order: name, match,
    /// serial settings, framing, decoder.
    pub fn validate(self) -> Result<ValidDevice, DeviceError> {
        let name_length = self.name.chars().count();
        if self.name.trim().is_empty() {
            return Err(DeviceError::EmptyName);
        }
        if name_length > MAX_DEVICE_NAME {
            return Err(DeviceError::NameTooLong {
                length: name_length,
            });
        }
        if let Some(matcher) = &self.matcher {
            check_match(matcher)?;
        }
        if let Some(serial) = self.serial {
            check_serial(serial)?;
        }
        Framer::new(&self.framing).map_err(DeviceError::Framing)?;
        let (layout, descriptions, plan) = match &self.decoder {
            DecoderSpec::Lines(lines) => {
                check_delimiter(lines, &self.framing)?;
                if lines.channels.is_empty() {
                    (None, None, None)
                } else {
                    let time_fields = usize::from(lines.time != TimeSource::Host);
                    let layout = resolve_names(&lines.channels, time_fields)?;
                    (Some(layout), Some(describe(&lines.channels)?), None)
                }
            }
            DecoderSpec::Binary(binary) => {
                let plan = check_binary(binary, &self.framing)?;
                let descriptions = describe(&plan.channel_specs())?;
                (Some(plan.layout().clone()), Some(descriptions), Some(plan))
            }
        };
        Ok(ValidDevice {
            spec: self,
            layout,
            descriptions,
            plan,
        })
    }
}

impl ValidDevice {
    /// Returns the checked spec.
    #[must_use]
    pub fn spec(&self) -> &DeviceSpec {
        &self.spec
    }

    /// Returns the ids, labels and units of the channels the spec named, or
    /// `None` when they are to be learned from the stream.
    #[must_use]
    pub fn layout(&self) -> Option<&ChannelNames> {
        self.layout.as_ref()
    }

    /// Returns what each channel is (its kind, limits and range), in the
    /// order of [`ValidDevice::layout`], or `None` when the spec named no
    /// channels.
    #[must_use]
    pub fn descriptions(&self) -> Option<&[ChannelDescription]> {
        self.descriptions.as_deref()
    }

    /// Returns the binary message, laid out, for a binary device.
    #[must_use]
    pub fn plan(&self) -> Option<&BinaryPlan> {
        self.plan.as_ref()
    }

    /// Returns the line decoder's settings: those of a lines device. For a
    /// binary device the delimiter is a comma and the time is the host
    /// clock's or, when the message has a time field, a device clock (the
    /// reader uses it to tell host time from device time).
    #[must_use]
    pub fn decoder_config(&self) -> LineDecoderConfig {
        match &self.spec.decoder {
            DecoderSpec::Lines(lines) => LineDecoderConfig {
                delimiter: lines.delimiter,
                time: lines.time,
            },
            DecoderSpec::Binary(_) => LineDecoderConfig {
                delimiter: b',',
                time: if self.plan.as_ref().is_some_and(BinaryPlan::time_is_host) {
                    TimeSource::Host
                } else {
                    TimeSource::Column(TimeUnit::Nanoseconds)
                },
            },
        }
    }
}

/// Checks a match against the framing it will be used with.
fn check_match(matcher: &DeviceMatch) -> Result<(), DeviceError> {
    match matcher {
        DeviceMatch::Usb {
            serial: Some(serial),
            ..
        } if serial.trim().is_empty() => Err(DeviceError::EmptyUsbSerial),
        DeviceMatch::Port(port) if port.trim().is_empty() => Err(DeviceError::EmptyPortName),
        DeviceMatch::Udp { port: 0, .. } => Err(DeviceError::ZeroUdpPort),
        DeviceMatch::Tcp(address) if !address.is_valid() => Err(DeviceError::BadTcpAddress),
        _ => Ok(()),
    }
}

/// Checks the settings of a serial port.
fn check_serial(serial: SerialSettings) -> Result<(), DeviceError> {
    if serial.baud == 0 || serial.baud > MAX_BAUD {
        return Err(DeviceError::BaudOutOfRange { baud: serial.baud });
    }
    if !(5..=8).contains(&serial.data_bits) {
        return Err(DeviceError::DataBitsOutOfRange {
            bits: serial.data_bits,
        });
    }
    Ok(())
}

/// Refuses a byte between fields that also ends a line.
fn check_delimiter(lines: &LinesSpec, framing: &FramerConfig) -> Result<(), DeviceError> {
    match &framing.mode {
        FrameMode::Delimiter(end) if end.contains(&lines.delimiter) => {
            Err(DeviceError::DelimiterInFraming {
                byte: lines.delimiter,
            })
        }
        _ => Ok(()),
    }
}
