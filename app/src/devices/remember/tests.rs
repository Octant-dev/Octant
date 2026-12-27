//! # Devices: Tests of Remembering
//!
//! What Remember this device writes, and what it never overwrites.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/devices/remember/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | a new file matched by USB identity or by name, a second one beside it, an update that keeps the name and the match, a broken file left as it is |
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
use crate::devices::folder::list_folder;
use crate::devices::read::read_device;
use crate::devices::testing::{matched, usb_port};
use crate::tests::Folder;
use octant_origin::ingest::{ChannelSpec, DeviceMatch, TimeSource, TimeUnit};
use std::path::Path;

/// What a board that sent a header would be remembered from.
fn job(folder: &Path, transport: RememberTransport) -> Remember {
    Remember {
        transport,
        framing: octant_origin::ingest::FramerConfig {
            skip_first_partial: true,
            ..octant_origin::ingest::FramerConfig::default()
        },
        delimiter: b',',
        time: TimeSource::Column(TimeUnit::Milliseconds),
        channels: vec![
            ChannelSpec::named("seq"),
            ChannelSpec {
                name: "lat".to_owned(),
                label: Some("Latency".to_owned()),
                unit: Some("ns".to_owned()),
                detail: octant_origin::ingest::ChannelDetail::default(),
            },
        ],
        folder: folder.to_path_buf(),
        update: None,
    }
}

#[test]
fn a_remembered_serial_board_is_matched_by_usb_identity_and_reads_back_as_itself() {
    let folder = Folder::new("remember-serial");
    let serial = RememberTransport::Serial {
        port: "COM5".to_owned(),
        settings: SerialSettings {
            baud: 921_600,
            ..SerialSettings::default()
        },
    };
    let ports = [usb_port("COM5", Some("L1100ABC"))];
    let path = remember(&job(&folder.0, serial.clone()), &ports).unwrap();
    // The name is the USB product, the file its name by the naming rule.
    assert_eq!(path.file_name().unwrap(), "xds110.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let device = read_device(&text).unwrap();
    let spec = device.spec();
    assert_eq!(spec.name, "XDS110");
    assert_eq!(
        spec.matcher,
        Some(DeviceMatch::Usb {
            vendor: 0x0451,
            product: 0xBEF3,
            serial: Some("L1100ABC".to_owned())
        })
    );
    assert_eq!(spec.serial.unwrap().baud, 921_600);
    // The same board on another port (renamed COM7) is that device.
    let entries = list_folder(&folder.0).unwrap();
    assert_eq!(
        matched(&entries, &usb_port("COM7", Some("L1100ABC"))),
        ["xds110.toml"]
    );
    // A second remember does not overwrite: `_2`.
    let again = remember(&job(&folder.0, serial), &ports).unwrap();
    assert_eq!(again.file_name().unwrap(), "xds110_2.toml");
    // A port the system does not list is matched by name.
    let by_name = remember(
        &job(
            &folder.0,
            RememberTransport::Serial {
                port: "COM9".to_owned(),
                settings: SerialSettings::default(),
            },
        ),
        &[],
    )
    .unwrap();
    let device = read_device(&std::fs::read_to_string(&by_name).unwrap()).unwrap();
    let spec = device.spec();
    assert_eq!(spec.name, "COM9");
    assert_eq!(spec.matcher, Some(DeviceMatch::Port("COM9".to_owned())));
}

#[test]
fn a_tcp_device_is_remembered_by_its_address() {
    let folder = Folder::new("remember-tcp");
    let address = octant_origin::ingest::TcpConfig {
        host: "192.168.1.40".to_owned(),
        port: 5000,
    };
    let tcp = RememberTransport::Tcp(address.clone());
    let path = remember(&job(&folder.0, tcp), &[]).unwrap();
    let device = read_device(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(device.spec().name, "TCP 192.168.1.40");
    assert_eq!(device.spec().matcher, Some(DeviceMatch::Tcp(address)));
}

#[test]
fn updating_a_device_file_rewrites_it_and_keeps_its_name_and_match() {
    let folder = Folder::new("remember-update");
    let udp = RememberTransport::Udp {
        port: 5000,
        sender: Some("10.0.0.2".parse().unwrap()),
    };
    let path = remember(&job(&folder.0, udp.clone()), &[]).unwrap();
    assert_eq!(path.file_name().unwrap(), "udp_5000.toml");
    // The user renames the device in the file, then updates after the
    // channels changed.
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("name = \"UDP 5000\"", "name = \"Bench rig\"");
    std::fs::write(&path, text).unwrap();
    let mut update = job(&folder.0, udp);
    update.channels.push(ChannelSpec::named("extra"));
    update.update = Some(path.clone());
    assert_eq!(remember(&update, &[]).unwrap(), path);
    let device = read_device(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let spec = device.spec();
    assert_eq!(spec.name, "Bench rig");
    let DecoderSpec::Lines(lines) = &spec.decoder else {
        panic!("a lines device");
    };
    assert_eq!(lines.channels.len(), 3);
    assert_eq!(list_folder(&folder.0).unwrap().len(), 1, "no second file");
}

#[test]
fn a_new_device_file_never_replaces_one_that_is_there() {
    let folder = Folder::new("remember-create-new");
    // A file made a moment ago, as by a second Remember at the same time.
    std::fs::write(folder.0.join("rig.toml"), "first").unwrap();
    let second = create_device_file(&folder.0, "Rig", "second").unwrap();
    let third = create_device_file(&folder.0, "Rig", "third").unwrap();
    assert_eq!(second.file_name().unwrap(), "rig_2.toml");
    assert_eq!(third.file_name().unwrap(), "rig_3.toml");
    assert_eq!(
        std::fs::read_to_string(folder.0.join("rig.toml")).unwrap(),
        "first"
    );
    assert_eq!(std::fs::read_to_string(&second).unwrap(), "second");
}

#[test]
fn updating_a_file_that_cannot_be_read_writes_nothing_and_names_it() {
    let folder = Folder::new("remember-broken");
    let udp = RememberTransport::Udp {
        port: 5000,
        sender: None,
    };
    let path = folder.0.join("bench.toml");
    let broken = "octant-device = 1\nname = \"Bench\"\n[serial]\nbaudrate = 9600\n";
    std::fs::write(&path, broken).unwrap();
    let mut update = job(&folder.0, udp.clone());
    update.update = Some(path.clone());
    let error = remember(&update, &[]).unwrap_err();
    assert!(
        error.starts_with("bench.toml could not be read ("),
        "{error}"
    );
    assert!(
        error.contains("baudrate") && error.contains("remember the device as new"),
        "{error}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), broken, "untouched");
    // Not a device file, and a file that is not there.
    std::fs::write(&path, "just notes").unwrap();
    assert!(remember(&update, &[]).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "just notes");
    update.update = Some(folder.0.join("missing.toml"));
    assert!(remember(&update, &[])
        .unwrap_err()
        .starts_with("missing.toml could not be read"));
    assert!(!folder.0.join("missing.toml").exists());
    // A written file leaves no .part behind.
    let fresh = remember(&job(&folder.0, udp), &[]).unwrap();
    assert!(fresh.exists() && !folder.0.join("udp_5000.toml.part").exists());
}
