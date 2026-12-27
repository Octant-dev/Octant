//! # Tests of the Connect Form in Use
//!
//! The form by its buttons and fields: what it checks, what it asks for, and
//! what connecting does.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/live/form.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | opening and closing | `#[test]` | the button, the shortcut, Cancel and Escape; centred and inside the smallest window; clicks do not reach the window behind |
//! | checking | `#[test]` | an invalid value disables Connect; the Time choice; the defaults of a serial port |
//! | device files | `#[test]` | a chosen file fills the settings, a refused one is listed muted, a known port connects at once |
//! | connecting | `#[test]` | the ticked box records too; a port that is not there says so and adds no source |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`] (its helpers); the real shell |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::tests::Folder;
use crate::ui::regions::connect::form::Choice;
use crate::ui::regions::connect::lists::{NO_DEVICE_CHOICE, REFRESH_BUTTON};
use crate::ui::regions::connect::settings::FIRST_COLUMN_CHOICE;
use crate::ui::regions::connect::{RECORD_CHOICE, SERIAL_CHOICE};
use octant_origin::ingest::{Parity, PortInfo, SerialSettings, StopBits, TimeUnit, UsbIdentity};

/// Replaces what the text field named `label` holds.
fn type_into(harness: &mut Harness<'_, OctantApp>, label: &str, text: &str) {
    field(harness, label).click();
    harness.run_steps(2);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.run_steps(2);
    harness.event(egui::Event::Text(text.to_owned()));
    harness.run_steps(2);
}

#[test]
fn the_connect_form_opens_checks_and_connects() {
    let mut harness = headless();
    assert!(
        harness.query_by_label(FORM_CONNECT).is_none(),
        "closed at first"
    );
    harness.get_by_label(CONNECT_BUTTON).click();
    harness.run_steps(2);
    harness.get_by_label(SIMULATOR_CHOICE);
    harness.get_by_label(UDP_CHOICE);
    field(&harness, "Rate (Hz)");
    field(&harness, "Channels");
    // An invalid rate disables Connect and says why.
    type_into(&mut harness, "Rate (Hz)", "0");
    assert!(harness
        .get_by_label(FORM_CONNECT)
        .accesskit_node()
        .is_disabled());
    harness.get_by_label_contains("20000");
    // UDP says it listens on every interface and takes a port.
    harness.get_by_label(UDP_CHOICE).click();
    harness.run_steps(2);
    harness.get_by_label(UDP_NOTE);
    field(&harness, "Port");
    type_into(&mut harness, "Port", "70000");
    assert!(harness
        .get_by_label(FORM_CONNECT)
        .accesskit_node()
        .is_disabled());
    // Back to a valid simulator: Connect starts it and closes the form.
    harness.get_by_label(SIMULATOR_CHOICE).click();
    harness.run_steps(2);
    type_into(&mut harness, "Rate (Hz)", "1000");
    type_into(&mut harness, "Channels", "3");
    harness.get_by_label(FORM_CONNECT).click();
    step_until(&mut harness, "the source", |app| {
        live_source(app).is_some_and(|source| source.channels.len() == 3)
    });
    assert!(
        harness.query_by_label(FORM_CONNECT).is_none(),
        "the form closed"
    );
    harness.get_by_label(DISCONNECT_BUTTON).click();
    step_until(&mut harness, "the end", |app| app.live_open() == 0);
}

/// Gives the Connect form a fake list of ports and chooses Serial, as the
/// system's own answer would arrive: no call to the system is made.
fn fake_ports(harness: &mut Harness<'_, OctantApp>) {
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
}

#[test]
fn the_serial_form_lists_the_ports_and_connects_with_its_defaults() {
    let mut harness = headless();
    fake_ports(&mut harness);
    harness.get_by_label(CONNECT_BUTTON).click();
    harness.run_steps(2);
    harness.get_by_label(SERIAL_CHOICE);
    harness.get_by_label(REFRESH_BUTTON);
    harness.get_by_label("COM5 \u{b7} XDS110 Class Application/User UART");
    harness.get_by_label("COM7");
    // No port is chosen yet: Connect says why it cannot.
    assert!(harness
        .get_by_label(FORM_CONNECT)
        .accesskit_node()
        .is_disabled());
    harness.get_by_label_contains("Pick a port");
    // Picking one from the list fills the port; the defaults are 115200 8N1.
    harness.get_by_label("COM7").click();
    harness.run_steps(2);
    assert_eq!(harness.state().ui_state.connect.serial_port, "COM7");
    assert_eq!(harness.state().ui_state.connect.baud, "115200");
    assert_eq!(
        harness.state().ui_state.connect.request(),
        Ok(ConnectRequest::Serial {
            port: "COM7".to_owned(),
            settings: SerialSettings::default(),
            time: TimeSource::Host,
            device: None,
            host_time: HostTime::default(),
        })
    );
    // A baud rate that is not a number disables Connect again.
    type_into(&mut harness, "Baud rate", "fast");
    assert!(harness
        .get_by_label(FORM_CONNECT)
        .accesskit_node()
        .is_disabled());
}

#[test]
fn connecting_a_serial_port_that_is_not_there_says_so_and_adds_no_source() {
    let mut harness = headless();
    fake_ports(&mut harness);
    harness.get_by_label(CONNECT_BUTTON).click();
    harness.run_steps(2);
    type_into(&mut harness, "Port", "OCTANT_NO_SUCH_PORT_7");
    harness.get_by_label(FORM_CONNECT).click();
    step_until(&mut harness, "the notice", |app| {
        !app.state.notices().is_empty()
    });
    let text = &harness.state().state.notices()[0].text;
    assert!(
        text.starts_with("Could not open OCTANT_NO_SUCH_PORT_7, 115200 8N1:"),
        "{text}"
    );
    assert_eq!(
        text.matches("OCTANT_NO_SUCH_PORT_7").count(),
        1,
        "the port is named once: {text}"
    );
    assert!(live_source(harness.state()).is_none());
    step_until(&mut harness, "the thread to be joined", |app| {
        app.live_open() == 0
    });
}

#[test]
fn first_column_time_with_a_unit_is_what_the_udp_and_serial_forms_ask_for() {
    let mut harness = headless();
    harness.get_by_label(CONNECT_BUTTON).click();
    harness.run_steps(2);
    assert!(
        harness.query_by_label(FIRST_COLUMN_CHOICE).is_none(),
        "the simulator has no time choice"
    );
    harness.get_by_label(UDP_CHOICE).click();
    harness.run_steps(2);
    harness.get_by_label("Arrival");
    // Arrival is the default; the first column offers its unit, ms first.
    assert!(matches!(
        harness.state().ui_state.connect.request(),
        Ok(ConnectRequest::Udp {
            time: TimeSource::Host,
            ..
        })
    ));
    harness.get_by_label(FIRST_COLUMN_CHOICE).click();
    harness.run_steps(2);
    harness.get_by_label("ms");
    assert!(matches!(
        harness.state().ui_state.connect.request(),
        Ok(ConnectRequest::Udp {
            time: BY_MILLISECONDS,
            ..
        })
    ));
    harness.get_by_label("ns").click();
    harness.run_steps(2);
    assert!(matches!(
        harness.state().ui_state.connect.request(),
        Ok(ConnectRequest::Udp {
            time: TimeSource::Column(TimeUnit::Nanoseconds),
            ..
        })
    ));
    harness.get_by_label("\u{b5}s");
    harness.get_by_label("s");
}

#[test]
fn cancel_and_escape_close_the_form() {
    let mut harness = headless();
    harness.get_by_label(CONNECT_BUTTON).click();
    harness.run_steps(2);
    harness.get_by_label(FORM_CANCEL).click();
    harness.run_steps(2);
    assert!(harness.query_by_label(FORM_CONNECT).is_none());
    harness.get_by_label(CONNECT_BUTTON).click();
    harness.run_steps(2);
    harness.get_by_label(FORM_CONNECT);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    assert!(harness.query_by_label(FORM_CONNECT).is_none());
}

#[test]
fn ctrl_l_opens_the_form() {
    let mut harness = headless();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
    harness.run_steps(2);
    harness.get_by_label(FORM_CONNECT);
}

#[test]
fn the_form_is_centred_and_inside_the_smallest_window() {
    let minimum = crate::theme::MIN_WINDOW_SIZE;
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, minimum);
    let mut harness = headless_with(minimum, 1.0, BlankScreenshots);
    harness.get_by_label(CONNECT_BUTTON).click();
    harness.run_steps(3);
    let form = |harness: &Harness<'_, OctantApp>| {
        let area = egui::Id::new("connect_form");
        harness.ctx.memory(|memory| memory.area_rect(area)).unwrap()
    };
    for choice in [Choice::Simulator, Choice::Udp, Choice::Tcp, Choice::Serial] {
        if choice == Choice::Serial {
            // The tallest: with ports listed, and the warning that none is
            // chosen.
            fake_ports(&mut harness);
        }
        harness.state_mut().ui_state.connect.choice = choice;
        // Its size is known a frame after it is drawn.
        harness.run_steps(8);
        let rect = form(&harness);
        assert!(window.contains_rect(rect), "{choice:?}: {rect:?}");
        let off = rect.center().x - window.center().x;
        assert!(off.abs() <= 1.0, "{choice:?}: {off} from the middle");
        assert!(rect.width() < 760.0, "{}", rect.width());
        assert!(rect.contains_rect(harness.get_by_label(FORM_CONNECT).rect()));
        assert!(rect.contains_rect(harness.get_by_label(FORM_CANCEL).rect()));
    }
    // In a window with room its top stays where it is as it grows.
    let mut roomy = headless();
    roomy.get_by_label(CONNECT_BUTTON).click();
    roomy.run_steps(4);
    let before = form(&roomy);
    fake_ports(&mut roomy);
    roomy.run_steps(4);
    let after = form(&roomy);
    assert!(after.height() > before.height() + 50.0);
    assert!((after.top() - before.top()).abs() < 0.5);
    // It belongs to no panel: with something open, hiding Sources leaves it.
    drop_files(&mut harness, vec![fixture("bench_run.csv")]);
    wait_for_loads(&mut harness);
    harness.state_mut().ui_state.panels.sources = false;
    harness.run_steps(3);
    harness.get_by_label(FORM_CONNECT);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    assert!(!harness.state().ui_state.connect.is_open());
}

#[test]
fn the_ticked_box_connects_and_records() {
    let folder = Folder::new("connect-and-record");
    let mut harness = headless();
    harness.state_mut().set_recordings_folder(folder.0.clone());
    harness.get_by_label(CONNECT_BUTTON).click();
    harness.run_steps(3);
    harness.get_by_label(RECORD_CHOICE).click();
    harness.run_steps(2);
    harness.get_by_label(FORM_CONNECT).click();
    settle(&mut harness, "the recording", |app| {
        app.state
            .live_source_info("sim")
            .is_some_and(|info| info.recording.is_some())
    });
}

#[test]
fn the_window_behind_the_form_takes_no_clicks() {
    let mut harness = headless();
    let gear = harness
        .get_by_label(crate::ui::regions::settings_dialog::SETTINGS_BUTTON)
        .rect()
        .center();
    harness.get_by_label(CONNECT_BUTTON).click();
    harness.run_steps(3);
    harness.hover_at(gear);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: gear,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(2);
    }
    assert!(!harness.state().ui_state.settings_dialog.is_open());
    assert!(harness.state().ui_state.connect.is_open());
}

/// A device file of a serial board with its own settings and device time.
const SERIAL_DEVICE_TEXT: &str = r#"
octant-device = 1
name = "Serial board"

[serial]
baud = 9600
data_bits = 7
parity = "even"
stop_bits = 2

[lines]
time = { column = 0, unit = "us" }
"#;

#[test]
fn the_connect_form_fills_its_settings_from_a_chosen_device_file_and_lists_a_refused_one_muted() {
    let mut harness = headless();
    harness.get_by_label(CONNECT_BUTTON).click();
    harness.run_steps(2);
    let form = &mut harness.state_mut().ui_state.connect;
    form.choice = Choice::Serial;
    form.serial_port = "COM5".to_owned();
    // The computer's own ports would arrive later and move the rows.
    form.ports.set(Listing::Found([].into()));
    form.devices.set(Listing::Found(
        [
            device_entry("broken.toml", "octant-device = 1\nname = 7\n"),
            device_entry("serial_board.toml", SERIAL_DEVICE_TEXT),
        ]
        .into(),
    ));
    harness.run_steps(2);
    harness.get_by_label(NO_DEVICE_CHOICE);
    harness.get_by_label("broken.toml");
    // A refused file cannot be chosen.
    harness.get_by_label("broken.toml").click();
    harness.run_steps(2);
    assert!(harness.state().ui_state.connect.device.is_none());
    harness.get_by_label("Serial board").click();
    harness.run_steps(2);
    let form = &harness.state().ui_state.connect;
    assert_eq!(form.baud, "9600");
    assert_eq!((form.parity, form.stop_bits), (Parity::Even, StopBits::Two));
    assert!(form.device_time);
    let request = form.request().unwrap();
    harness.get_by_label("7 data bits.");
    match &request {
        ConnectRequest::Serial {
            port,
            settings,
            time,
            device,
            ..
        } => {
            assert_eq!((port.as_str(), settings.baud), ("COM5", 9_600));
            assert_eq!(settings.data_bits, 7);
            assert_eq!(*time, TimeSource::Column(TimeUnit::Microseconds));
            assert_eq!(device.as_ref().unwrap().name(), "Serial board");
        }
        other => panic!("{other:?}"),
    }
    harness.get_by_label(NO_DEVICE_CHOICE).click();
    harness.run_steps(2);
    assert!(harness.state().ui_state.connect.device.is_none());
    harness.get_by_label("8 data bits.");
}

#[test]
fn a_known_port_in_the_connect_form_connects_at_once_with_its_files_settings() {
    let mut harness = headless();
    harness.get_by_label(CONNECT_BUTTON).click();
    harness.run_steps(2);
    let usb = |serial: &str| UsbIdentity {
        vendor: 0x0451,
        product: 0xBEF3,
        serial: Some(serial.to_owned()),
        manufacturer: None,
    };
    let form = &mut harness.state_mut().ui_state.connect;
    form.choice = Choice::Serial;
    // Two boards of one model, and the first is renamed COM7 this session.
    form.ports.set(Listing::Found(
        [
            PortInfo {
                name: "COM7".to_owned(),
                product: Some("XDS110".to_owned()),
                usb: Some(usb("AAA")),
            },
            PortInfo {
                name: "COM8".to_owned(),
                product: Some("XDS110".to_owned()),
                usb: Some(usb("BBB")),
            },
            PortInfo {
                name: "COM9".to_owned(),
                product: None,
                usb: None,
            },
        ]
        .into(),
    ));
    let file = |name: &str, serial: &str, baud: u32| {
        device_entry(
            &format!("{name}.toml"),
            &format!(
                "octant-device = 1\nname = \"{name}\"\n[match]\nusb = {{ vendor = 0x0451, product = 0xBEF3, serial = \"{serial}\" }}\n[serial]\nbaud = {baud}\n[lines]\nchannels = [{{ name = \"a\" }}]\n"
            ),
        )
    };
    form.devices.set(Listing::Found(
        [file("Board A", "AAA", 9600), file("Board B", "BBB", 57600)].into(),
    ));
    // The form grows with the list and moves up to stay in the window.
    harness.run_steps(5);
    // Each board shows by its own file's name; the plain port as before.
    harness.get_by_label("Board A \u{b7} COM7");
    harness.get_by_label("Board B \u{b7} COM8");
    harness.get_by_label("COM9");
    // Choosing the second connects at once, with its file and its baud rate.
    harness.get_by_label("Board B \u{b7} COM8").click();
    harness.run_steps(3);
    assert!(
        !harness.state().ui_state.connect.is_open(),
        "the form closed"
    );
    // There is no such port here, so the open fails and says which settings
    // it was tried with: the second file's.
    step_until(&mut harness, "the refusal", |app| {
        app.state
            .notices()
            .iter()
            .any(|notice| notice.text.contains("COM8, 57600 8N1"))
    });
}
