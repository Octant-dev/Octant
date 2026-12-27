//! # Devices: Test Helpers
//!
//! What the tests of the device files share.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/devices/testing.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`BOARD`] | const | the board of the design: lines of device time and four channels |
//! | [`entry`] | fn | a file of the folder, from its name and its text |
//! | [`usb_port`] | fn | a serial port of the design's board |
//! | [`matched`] | fn | the files that match a port, best first |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::folder`] |
//! | Used by | the tests of [`super`] and of the app |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::folder::{rank_matches, DeviceEntry};
use octant_origin::ingest::PortInfo;
use std::path::Path;

/// The board of the design: lines of device time and four channels.
pub(crate) const BOARD: &str = r#"
octant-device = 1
name = "Hercules RTI telemetry"

[match]
usb = { vendor = 0x0451, product = 0xBEF3, serial = "L1100ABC" }

[serial]
baud = 115200

[lines]
delimiter = ","
time = { column = 0, unit = "ms" }
channels = [
  { name = "seq" },
  { name = "irq_lat_max", label = "IRQ latency max", unit = "ns" },
]
"#;

/// Returns the file `file` of the folder with the text `text`.
pub(crate) fn entry(file: &str, text: &str) -> DeviceEntry {
    DeviceEntry::of(Path::new(file), text.to_owned())
}

/// A USB port 0451:BEF3 with `serial`.
pub(crate) fn usb_port(name: &str, serial: Option<&str>) -> PortInfo {
    PortInfo {
        name: name.to_owned(),
        product: Some("XDS110".to_owned()),
        usb: Some(octant_origin::ingest::UsbIdentity {
            vendor: 0x0451,
            product: 0xBEF3,
            serial: serial.map(str::to_owned),
            manufacturer: None,
        }),
    }
}

/// The names of the files that matched `port`, best first.
pub(crate) fn matched(entries: &[DeviceEntry], port: &PortInfo) -> Vec<String> {
    rank_matches(entries, port)
        .iter()
        .map(|entry| entry.file_name.clone())
        .collect()
}
