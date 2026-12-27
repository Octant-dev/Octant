//! # Connect Form: Tests
//!
//! What the form asks for with its defaults, at its limits and past them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/connect/form/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | the simulator, UDP, TCP and serial: defaults, limits, and what a value that is not valid says |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ConnectForm`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

#[test]
fn the_defaults_connect_the_simulator() {
    let form = ConnectForm::default();
    assert_eq!(
        form.request(),
        Ok(ConnectRequest::Simulator {
            rate_hz: 100,
            channels: 4,
            line_limit: None
        })
    );
}

#[test]
fn the_simulator_limits_are_the_form_limits() {
    let mut form = ConnectForm::default();
    for (rate, channels, valid) in [
        ("1", "1", true),
        ("20000", "16", true),
        ("0", "4", false),
        ("20001", "4", false),
        ("100", "0", false),
        ("100", "17", false),
        ("abc", "4", false),
        ("10.5", "4", false),
        ("", "4", false),
        (" 50 ", " 3 ", true),
    ] {
        form.rate = rate.to_owned();
        form.channels = channels.to_owned();
        assert_eq!(form.request().is_ok(), valid, "{rate:?} {channels:?}");
    }
}

#[test]
fn the_serial_defaults_are_115200_8n1_and_a_port_is_needed() {
    let mut form = ConnectForm {
        choice: Choice::Serial,
        ..ConnectForm::default()
    };
    assert_eq!(
        form.request(),
        Err("Pick a port from the list or type one, such as COM5.".to_owned())
    );
    form.serial_port = " COM5 ".to_owned();
    assert_eq!(
        form.request(),
        Ok(ConnectRequest::Serial {
            port: "COM5".to_owned(),
            settings: SerialSettings::default(),
            time: octant_origin::ingest::TimeSource::Host,
            device: None,
            host_time: octant_origin::ingest::HostTime::default(),
        })
    );
    for (baud, valid) in [
        ("50", true),
        ("4000000", true),
        ("49", false),
        ("4000001", false),
        ("x", false),
        ("", false),
    ] {
        form.baud = baud.to_owned();
        assert_eq!(form.request().is_ok(), valid, "{baud:?}");
    }
}

#[test]
fn a_udp_port_is_one_to_65535_on_all_interfaces() {
    let mut form = ConnectForm {
        choice: Choice::Udp,
        ..ConnectForm::default()
    };
    assert_eq!(
        form.request(),
        Ok(ConnectRequest::Udp {
            bind: SocketAddr::from((Ipv4Addr::UNSPECIFIED, 5000)),
            time: octant_origin::ingest::TimeSource::Host,
            device: None,
            host_time: octant_origin::ingest::HostTime::default(),
        })
    );
    for (port, valid) in [
        ("1", true),
        ("65535", true),
        ("0", false),
        ("65536", false),
        ("-1", false),
        ("x", false),
    ] {
        form.port = port.to_owned();
        assert_eq!(form.request().is_ok(), valid, "{port:?}");
    }
}

#[test]
fn a_tcp_address_is_a_host_and_a_port() {
    let mut form = ConnectForm {
        choice: Choice::Tcp,
        ..ConnectForm::default()
    };
    assert!(form.request().unwrap_err().contains("192.168.1.40"));
    for (host, valid) in [
        (" bench.local ", true),
        ("::1", true),
        ("bench:5000", false),
        ("a b", false),
    ] {
        form.host = host.to_owned();
        assert_eq!(form.request().is_ok(), valid, "{host:?}");
    }
    form.host = " bench.local ".to_owned();
    let Ok(ConnectRequest::Tcp { address, .. }) = form.request() else {
        panic!("a TCP connection");
    };
    assert_eq!(address.to_string(), "bench.local:5000");
    form.port = "0".to_owned();
    assert!(form.request().unwrap_err().contains("65535"));
}

#[test]
fn an_invalid_value_says_what_is_wrong() {
    let mut form = ConnectForm {
        rate: "0".to_owned(),
        ..ConnectForm::default()
    };
    assert!(form.request().unwrap_err().contains("20000"));
    form.rate = "10".to_owned();
    form.channels = "99".to_owned();
    assert!(form.request().unwrap_err().contains("16"));
    form.choice = Choice::Udp;
    form.port = "0".to_owned();
    assert!(form.request().unwrap_err().contains("65535"));
}
