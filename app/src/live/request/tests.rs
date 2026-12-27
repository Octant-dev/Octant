//! # Connect Request Tests
//!
//! The names, words and reader settings of each transport, and the list of
//! ports.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/live/request/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | the tests | `#[test]` fns | named for what they show, each traced by an LLR in `requirements/` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`]; the live module's `testing` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::tests::wait_until;

fn serial(port: &str) -> ConnectRequest {
    ConnectRequest::Serial {
        port: port.to_owned(),
        settings: SerialSettings::default(),
        time: octant_origin::ingest::TimeSource::Host,
        device: None,
        host_time: octant_origin::ingest::HostTime::default(),
    }
}

/// A port with none of the default settings.
fn unusual() -> ConnectRequest {
    ConnectRequest::Serial {
        port: "COM5".to_owned(),
        settings: SerialSettings {
            baud: 9_600,
            data_bits: 7,
            parity: Parity::Even,
            stop_bits: StopBits::Two,
        },
        time: octant_origin::ingest::TimeSource::Host,
        device: None,
        host_time: octant_origin::ingest::HostTime::default(),
    }
}

#[test]
fn a_serial_request_names_its_source_after_its_port_so_a_reconnect_continues_it() {
    assert_eq!(serial("COM5").base_name(), "serial_COM5");
    assert_eq!(serial("/dev/ttyACM0").base_name(), "serial_dev_ttyACM0");
    assert_eq!(serial("COM5").kind(), LiveKind::Serial);
    assert_eq!(serial("COM5").description(), "COM5, 115200 8N1");
    assert_eq!(unusual().description(), "COM5, 9600 7E2");
}

#[test]
fn every_serial_setting_reaches_the_port() {
    let Transport::Serial(opened) = unusual().config().transport else {
        panic!("a serial request opens a serial port");
    };
    assert_eq!(opened.port, "COM5");
    assert_eq!((opened.baud, opened.data_bits), (9_600, 7));
    assert_eq!(
        (opened.parity, opened.stop_bits),
        (Parity::Even, StopBits::Two)
    );
}

#[test]
fn a_serial_request_skips_the_partial_first_line_and_the_others_do_not() {
    let config = serial("COM5").config();
    assert!(config.framer.skip_first_partial);
    assert!(matches!(config.transport, Transport::Serial(ref port) if port.port == "COM5"));
    let udp = ConnectRequest::Udp {
        bind: SocketAddr::from(([0, 0, 0, 0], 5000)),
        time: octant_origin::ingest::TimeSource::Host,
        device: None,
        host_time: octant_origin::ingest::HostTime::default(),
    };
    assert!(!udp.config().framer.skip_first_partial);
}

#[test]
fn asking_for_the_ports_returns_at_once_and_the_answer_arrives_on_its_own() {
    use crate::worker::Listing;
    let mut list = Asked::default();
    // The system's answer may take as long as it likes: asking that
    // waited for it would block here until the guard ends the process.
    let guard = crate::tests::hang_guard("the asking to return");
    ask_for_ports(&mut list, &egui::Context::default());
    drop(guard);
    assert_ne!(list.listing(), Listing::Idle, "asked: loading or answered");
    wait_until("the system to answer", || match list.listing() {
        Listing::Loading => Err("still loading".to_owned()),
        _ => Ok(()),
    });
    assert!(matches!(
        list.listing(),
        Listing::Found(_) | Listing::Failed(_)
    ));
}

#[test]
fn a_requests_words_name_its_source() {
    let udp = ConnectRequest::Udp {
        bind: SocketAddr::from(([0, 0, 0, 0], 5000)),
        time: octant_origin::ingest::TimeSource::Host,
        device: None,
        host_time: octant_origin::ingest::HostTime::default(),
    };
    assert_eq!(udp.base_name(), "udp_5000");
    assert_eq!(udp.description(), "UDP port 5000");
    let tcp = ConnectRequest::Tcp {
        address: octant_origin::ingest::TcpConfig {
            host: "bench.local".to_owned(),
            port: 5000,
        },
        time: octant_origin::ingest::TimeSource::Host,
        device: None,
        host_time: octant_origin::ingest::HostTime::default(),
    };
    assert_eq!(tcp.base_name(), "tcp_bench_local_5000");
    assert_eq!(tcp.description(), "bench.local:5000 over TCP");
    assert!(!tcp.config().framer.skip_first_partial);
    let sim = ConnectRequest::Simulator {
        rate_hz: 100,
        channels: 4,
        line_limit: None,
    };
    assert_eq!(sim.base_name(), "sim");
    assert!(sim.description().contains("100 Hz"));
}
