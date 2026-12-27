//! # Snapshots of the Connect Form
//!
//! The form on each of its choices, with fake ports and device files.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/snapshots/connect.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Test | Baseline | What it shows |
//! |---|---|---|
//! | `the_connect_form_matches_baseline` | `octant_live_connect.png` | 1920 × 1080 at 100 %, the Connect form open over the empty Sources panel: Simulator, UDP, TCP and Serial, the rate and channels at their defaults, Connect and Cancel |
//! | `the_serial_connect_form_matches_baseline` | `octant_live_connect_serial.png` | 1920 × 1080 at 100 %, the Connect form on Serial with two fake ports listed, Refresh, the port, 115200 baud, parity None, one stop bit, the note and the Time choice (Arrival) |
//! | `the_tcp_connect_form_matches_baseline` | `octant_live_connect_tcp.png` | the form on TCP: the host and port, the Time choices and the note |
//! | `the_connect_form_with_a_device_matches_baseline` | `octant_live_connect_device.png` | a device file chosen, its rate and time filled in, and a refused file listed muted |
//! | `the_port_list_with_a_known_device_matches_baseline` | `octant_live_connect_known.png` | a USB board shown by the name of its device file, and a port no file matches |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`]; baselines in `app/tests/snapshots/` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::devices::testing::entry;
use crate::ui::regions::connect::form::Choice;
use crate::ui::regions::connect::CONNECT_BUTTON;
use egui_kittest::kittest::Queryable;
use octant_origin::ingest::{PortInfo, UsbIdentity};

/// The Connect form open over the Sources panel of an empty workbench: the
/// two transports to choose from, the simulator's two fields at their
/// defaults, Connect and Cancel.
#[test]
fn the_connect_form_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    harness.get_by_label(CONNECT_BUTTON).click();
    harness.run();
    assert_matches(&mut harness, "octant_live_connect");
}

/// The Connect form on its Serial choice with a fake list of two ports (one
/// with a USB product name): the list, Refresh, the port and baud fields,
/// parity None and one stop bit chosen, and the note that Octant only reads.
#[test]
fn the_serial_connect_form_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    let form = &mut harness.state_mut().ui_state.connect;
    form.choice = Choice::Serial;
    form.ports.set(Listing::Found(
        [
            PortInfo {
                name: "COM5".to_owned(),
                product: Some("XDS110 Class Application/User UART".to_owned()),
                usb: None,
            },
            PortInfo {
                name: "COM7".to_owned(),
                product: None,
                usb: None,
            },
        ]
        .into(),
    ));
    form.serial_port = "COM5".to_owned();
    harness.get_by_label(CONNECT_BUTTON).click();
    harness.run();
    assert_matches(&mut harness, "octant_live_connect_serial");
}

/// The Connect form on TCP with an address typed: the device list, the host,
/// the port, where time comes from and what connecting does.
#[test]
fn the_tcp_connect_form_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    let form = &mut harness.state_mut().ui_state.connect;
    form.choice = Choice::Tcp;
    form.host = "192.168.1.40".to_owned();
    harness.get_by_label(CONNECT_BUTTON).click();
    harness.run();
    assert_matches(&mut harness, "octant_live_connect_tcp");
}

/// The Connect form on Serial with a device file chosen (its baud rate and
/// time filled from it) and a refused file listed muted beside it.
#[test]
fn the_connect_form_with_a_device_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    harness.get_by_label(CONNECT_BUTTON).click();
    harness.run();
    let form = &mut harness.state_mut().ui_state.connect;
    form.choice = Choice::Serial;
    form.ports.set(Listing::Found([].into()));
    form.serial_port = "COM5".to_owned();
    let board = entry(
        "hercules.toml",
        "octant-device = 1
name = \"Hercules RTI telemetry\"
[serial]
baud = 921600
[lines]
time = { column = 0, unit = \"ms\" }
",
    );
    form.devices.set(Listing::Found(
        [
            entry(
                "broken.toml",
                "octant-device = 1
name = 7
",
            ),
            board.clone(),
        ]
        .into(),
    ));
    form.choose_device(&board);
    harness.run();
    assert_matches(&mut harness, "octant_live_connect_device");
}

/// The Connect form on Serial with a USB board a device file recognises (shown
/// by the device's name, then the port), a second port that no file matches
/// and the `⋯` after the known one.
#[test]
fn the_port_list_with_a_known_device_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    harness.get_by_label(CONNECT_BUTTON).click();
    harness.run();
    let board = entry(
        "hercules.toml",
        "octant-device = 1
name = \"Hercules RTI telemetry\"
[match]
usb = { vendor = 0x0451, product = 0xBEF3, serial = \"L1100ABC\" }
[serial]
baud = 921600
[lines]
channels = [{ name = \"seq\" }]
",
    );
    let form = &mut harness.state_mut().ui_state.connect;
    form.choice = Choice::Serial;
    form.ports.set(Listing::Found(
        [
            PortInfo {
                name: "COM5".to_owned(),
                product: Some("XDS110 Class Application/User UART".to_owned()),
                usb: Some(UsbIdentity {
                    vendor: 0x0451,
                    product: 0xBEF3,
                    serial: Some("L1100ABC".to_owned()),
                    manufacturer: Some("Texas Instruments".to_owned()),
                }),
            },
            PortInfo {
                name: "COM7".to_owned(),
                product: None,
                usb: None,
            },
        ]
        .into(),
    ));
    form.devices.set(Listing::Found([board].into()));
    harness.run();
    assert_matches(&mut harness, "octant_live_connect_known");
}
