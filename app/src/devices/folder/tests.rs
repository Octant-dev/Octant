//! # Devices: Tests of the Folder
//!
//! What the folder lists, and which device a port is.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/devices/folder/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | valid and refused files by name; the match of a port, by serial number first; the UDP devices |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::devices::testing`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::devices::testing::{entry, matched, usb_port, BOARD};
use crate::tests::Folder;
use octant_origin::ingest::PortInfo;

/// The file of a device called `name` that is recognised by `matcher`.
fn recognised(file: &str, name: &str, matcher: &str) -> DeviceEntry {
    let text = format!("octant-device = 1\nname = \"{name}\"\n[match]\n{matcher}\n");
    entry(file, &text)
}

#[test]
fn the_listing_reads_valid_and_invalid_files_by_name() {
    let folder = Folder::new("devices-listing");
    folder.file("board.toml", BOARD);
    folder.file("broken.toml", "octant-device = 1\nname = 7\n");
    folder.file("notes.txt", "not a device");
    let entries = list_folder(&folder.0).unwrap();
    let titles: Vec<&str> = entries.iter().map(DeviceEntry::title).collect();
    assert_eq!(titles, ["Hercules RTI telemetry", "broken.toml"]);
    let broken = entries[1].device.as_ref().unwrap_err();
    assert!(
        broken.starts_with("broken.toml: line 2, column 8"),
        "{broken}"
    );
}

#[test]
fn a_port_is_the_device_whose_match_fits_and_a_serial_number_wins_a_tie() {
    let entries = [
        recognised(
            "a_any.toml",
            "Any",
            "usb = { vendor = 0x0451, product = 0xBEF3 }",
        ),
        recognised(
            "b_abc.toml",
            "Board ABC",
            "usb = { vendor = 0x0451, product = 0xBEF3, serial = \"ABC\" }",
        ),
        recognised(
            "c_xyz.toml",
            "Board XYZ",
            "usb = { vendor = 0x0451, product = 0xBEF3, serial = \"XYZ\" }",
        ),
        recognised("d_port.toml", "By name", "port = \"COM5\""),
        recognised(
            "e_other.toml",
            "Another",
            "usb = { vendor = 0x1234, product = 0xBEF3 }",
        ),
    ];
    // The ids alone fit any board; with a serial number the file that
    // names it wins over the one that does not.
    assert_eq!(
        matched(&entries, &usb_port("COM6", Some("ABC"))),
        ["b_abc.toml", "a_any.toml"]
    );
    assert_eq!(
        matched(&entries, &usb_port("COM7", Some("XYZ"))),
        ["c_xyz.toml", "a_any.toml"]
    );
    // A serial number no file names: the one without a serial number.
    assert_eq!(
        matched(&entries, &usb_port("COM8", Some("QQQ"))),
        ["a_any.toml"]
    );
    // A board with no serial number: only the ids fit.
    assert_eq!(matched(&entries, &usb_port("COM9", None)), ["a_any.toml"]);
    // A port name; and a port that is both: the first by file name when
    // neither names a serial number.
    assert_eq!(
        matched(&entries, &usb_port("COM5", None)),
        ["a_any.toml", "d_port.toml"]
    );
    // Another device matches nothing.
    let other = PortInfo {
        name: "COM1".to_owned(),
        product: None,
        usb: None,
    };
    assert!(matched(&entries, &other).is_empty());
}

#[test]
fn network_devices_are_listed_by_file_name_with_their_address() {
    let entries = [
        recognised("b.toml", "B", "udp = 6000"),
        recognised("a.toml", "A", "udp = 5000"),
        recognised("c.toml", "C", "port = \"COM1\""),
        recognised("d.toml", "D", "tcp = { host = \"bench\", port = 7000 }"),
    ];
    let found: Vec<(&str, u16)> = udp_devices(&entries)
        .into_iter()
        .map(|(entry, port)| (entry.file_name.as_str(), port))
        .collect();
    assert_eq!(found, [("a.toml", 5000), ("b.toml", 6000)]);
    let found = tcp_devices(&entries);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0.file_name, "d.toml");
    assert_eq!(found[0].1.to_string(), "bench:7000");
}
