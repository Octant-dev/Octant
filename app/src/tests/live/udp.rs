//! # Tests of UDP Sources
//!
//! Lines from a socket of this machine: headers, resets, silence, other
//! senders, ports that are taken and a source that comes back.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/live/udp.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `udp_lines_arrive_as_a_channel` | `#[test]` | a std socket sends lines to the runtime's UDP source; the channels appear and grow |
//! | `a_device_that_stops_sending_is_an_alert_until_it_sends_again` | `#[test]` | a std socket stops for a few seconds with real threads: one alert, that lasts on, and is over once lines come again |
//! | `listening_on_a_port_that_is_taken_says_so_and_adds_no_source` | `#[test]` | the bind failure becomes a notice |
//! | `a_udp_connection_with_no_traffic_has_a_row_and_can_be_disconnected_and_reconnected` | `#[test]` | with real threads: a row from Connect, a second Connect refused, Disconnect from the row frees the port, a third Connect listens |
//! | `the_first_datagram_turns_the_pending_row_into_the_sources_row` | `#[test]` | no duplicate row, the same name |
//! | `reconnecting_the_same_port_continues_the_same_source_and_adds_up_the_counters` | `#[test]` | a UDP connection, Disconnect, Connect on the same port with real threads: one source, both batches in its channels, the counters summed, no second row |
//! | `a_udp_header_with_units_opens_one_plot_per_unit_through_real_threads` | `#[test]` | a UDP source whose header says `lat [ns],jit [ns],load [%]`: the channels carry their units, two plots open, the repeated header is ignored |
//! | `a_device_restart_keeps_every_sample_and_the_hover_counts_it` | `#[test]` | a UDP source on device time whose board is reset in the middle keeps every sample, drops none as out of order, and its hover says `1 device restart` |
//! | `a_second_host_cannot_add_to_a_udp_source_over_loopback` | `#[test]` | two senders on one port: the first is the source, the other is counted |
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
use crate::ui::regions::workspace::welcome::TITLE;
use std::ops::Range;

#[test]
fn udp_lines_arrive_as_a_channel() {
    let mut harness = headless();
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    // The thread binds on its own time: send until the first line has come.
    let (address, _) = first_line_over_udp(&mut harness, &sender, udp_on, |_| b"1,2\n".to_vec());
    let name = format!("udp_{}", address.port());
    assert_eq!(live_source(harness.state()).unwrap().name, name);
    for n in 0..20 {
        send_acked(
            &mut harness,
            &sender,
            address,
            format!("{}.5,{}\n", 100 + n, 200 + n).as_bytes(),
            "a line to arrive",
            |app| live_source(app).map_or(0, |source| source.rows),
        );
    }
    // A line that came twice is two rows: the values are checked below, with
    // the repeats taken out.
    let source = live_source(harness.state()).unwrap();
    let ids: Vec<&str> = source.channels.iter().map(|c| c.id().as_str()).collect();
    assert_eq!(ids, [format!("{name}/ch1"), format!("{name}/ch2")]);
    let channel = harness
        .state()
        .state
        .channel(&ChannelId::parse(&format!("{name}/ch1")).unwrap())
        .unwrap();
    let mut values: Vec<f64> = (0..channel.len())
        .map(|index| match channel.value(index).unwrap() {
            Value::Float(value) => value,
            other => panic!("{other:?}"),
        })
        .collect();
    values.dedup();
    let expected: Vec<f64> = (0..20).map(|n| 100.5 + f64::from(n)).collect();
    assert_eq!(
        values[values.len() - 20..],
        expected,
        "the twenty lines, each once and in order"
    );
    drop(sender);
}

#[test]
fn a_device_that_stops_sending_is_an_alert_until_it_sends_again() {
    let mut harness = headless();
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let line = |tick: u32| format!("{tick}\n").into_bytes();
    let (address, _) = first_line_over_udp(&mut harness, &sender, udp_on, line);
    let send = |harness: &mut Harness<'_, OctantApp>, ticks: Range<u32>| {
        for tick in ticks {
            sender.send_to(&line(tick), address).unwrap();
            std::thread::sleep(Duration::from_millis(20));
            harness.step();
        }
    };
    let alerts = |harness: &Harness<'_, OctantApp>| -> Vec<(Duration, bool)> {
        let alerts = harness.state().state.alerts().iter();
        let lasted = alerts.map(|one| (one.until().duration_since(one.from()), one.is_over()));
        lasted.collect()
    };
    send(&mut harness, 100..150);
    assert_eq!(alerts(&harness), [], "it sends");
    let mut lasted = Duration::ZERO;
    wait_until("the alert, and that it lasts", || {
        harness.step();
        match alerts(&harness)[..] {
            [(so_far, false)] if so_far > lasted && !lasted.is_zero() => return Ok(()),
            [(so_far, false)] => lasted = so_far,
            _ => {}
        }
        Err(format!("{:?}", alerts(&harness)))
    });
    assert_eq!(harness.state().state.alerts().waiting().count, 1);
    assert!(lasted > octant_origin::silence::SILENT_AFTER, "{lasted:?}");
    send(&mut harness, 200..210);
    wait_until("it to be over", || {
        harness.step();
        match alerts(&harness)[..] {
            [(whole, true)] if whole > lasted => Ok(()),
            _ => Err(format!("{:?}", alerts(&harness))),
        }
    });
}

#[test]
fn reconnecting_the_same_port_continues_the_same_source_and_adds_up_the_counters() {
    let mut harness = headless();
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    // The first port is held, so the first connect fails to bind and the
    // retry on a fresh port is the one that connects.
    let held = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let (address, first_id) = first_line_over_udp_from(
        &mut harness,
        &sender,
        Some(held.local_addr().unwrap()),
        udp_on,
        |_| b"1,2\n".to_vec(),
    );
    drop(held);
    let name = format!("udp_{}", address.port());
    let wait_for_rows = |harness: &mut Harness<'_, OctantApp>, above: usize, line: &str| {
        wait_until("more rows over UDP", || {
            sender.send_to(line.as_bytes(), address).unwrap();
            std::thread::sleep(Duration::from_millis(10));
            harness.step();
            let rows = live_source(harness.state()).map_or(0, |source| source.rows);
            if rows > above {
                Ok(())
            } else {
                Err(format!("{rows} rows, wanted more than {above}"))
            }
        });
    };
    let before = live_source(harness.state()).unwrap().rows;
    let context = harness.ctx.clone();
    harness
        .state_mut()
        .run_live(LiveCommand::Disconnect(first_id), &context);
    step_until(&mut harness, "the first connection to end", |app| {
        app.live_open() == 0
    });
    let first_total = live_source(harness.state())
        .unwrap()
        .live_info()
        .unwrap()
        .stats
        .decoder
        .samples;
    assert!(first_total > 0);

    // A reconnect while connected is refused as before; this one is not.
    let second_id = connect_id(&mut harness, udp_on(address));
    harness.step();
    assert_eq!(
        harness.state().state.pending_connections().count(),
        0,
        "the old row is the connection: no second row"
    );
    wait_for_rows(&mut harness, before, "3,4\n");
    step_until(&mut harness, "the counters of the new connection", |app| {
        live_source(app)
            .unwrap()
            .live_info()
            .unwrap()
            .stats
            .decoder
            .samples
            > first_total
    });
    let sources: Vec<&str> = harness
        .state()
        .state
        .sources()
        .iter()
        .map(|source| source.name.as_str())
        .collect();
    assert_eq!(sources, [name.as_str()], "one source, no `_2`");
    harness
        .state_mut()
        .run_live(LiveCommand::Disconnect(second_id), &context);
    step_until(&mut harness, "the second connection to end", |app| {
        app.live_open() == 0
    });
    let source = live_source(harness.state()).unwrap();
    let info = source.live_info().unwrap();
    assert_eq!(info.connections, 2);
    assert_eq!(
        info.stats.decoder.samples,
        source.rows as u64 * 2,
        "the counters of both connections add up to the samples both delivered"
    );
    assert_eq!(info.stats.dropped_samples, 0);
    assert!(harness.state().state.notices().is_empty());
}

#[test]
fn listening_on_a_port_that_is_taken_says_so_and_adds_no_source() {
    let mut harness = headless();
    let taken = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = taken.local_addr().unwrap();
    connect(&mut harness, udp_on(address));
    step_until(&mut harness, "the bind failure", |app| {
        app.live_open() == 0 && !app.state.notices().is_empty()
    });
    let app = harness.state();
    assert!(app.state.sources().is_empty());
    let text = &app.state.notices()[0].text;
    assert!(
        text.starts_with(&format!(
            "Could not listen on UDP port {}: ",
            address.port()
        )),
        "{text}"
    );
    assert!(!app.state.live_known(LiveId(0)));
    // The name is free again.
    assert_eq!(
        app.state.unique_name(&format!("udp_{}", address.port())),
        format!("udp_{}", address.port())
    );
    drop(taken);
}

#[test]
fn a_device_restart_keeps_every_sample_and_the_hover_counts_it() {
    let mut harness = headless();
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    // The first line is sent until the source shows, on a port that is
    // retried when another test took it; the header travels with it.
    let (address, _) = first_line_over_udp(
        &mut harness,
        &sender,
        |bind| udp_with(bind, BY_MILLISECONDS, None),
        |_| b"t_ms,a\n4990,1\n".to_vec(),
    );
    // Each line is sent until it has arrived, so none is lost on loopback;
    // the board is reset after its fifth line. The header travels with the
    // first line (a datagram of its own could be lost before the socket is
    // bound, and a first data line would then wait for a partner).
    let lines = [
        "t_ms,a\n4990,1",
        "5000,2",
        "5010,3",
        "5020,4",
        "5030,5",
        "10,6",
        "20,7",
        "30,8",
    ];
    for line in lines.into_iter().skip(1) {
        send_acked(
            &mut harness,
            &sender,
            address,
            format!("{line}\n").as_bytes(),
            line,
            |app| live_source(app).map_or(0, |source| distinct_values(&source.channels[0]).len()),
        );
    }
    // A line may have come twice, and the line after the reset may share the
    // time of the one before it (it is never given an earlier time), so the
    // lines that arrived are counted by their distinct values, 1 to 8.
    let source = live_source(harness.state()).unwrap();
    assert_eq!(
        source.channels.len(),
        1,
        "the first column is not a channel"
    );
    let times = source.channels[0].times();
    assert_eq!(
        distinct_values(&source.channels[0]),
        (1..=8).map(f64::from).collect::<Vec<_>>(),
        "the distinct values of the channel are 1 to 8; times {times:?}, values {:?}",
        values_of(&source.channels[0])
    );
    assert!(times.is_sorted(), "every time ascends: {times:?}");
    assert_eq!(
        source.live_info().unwrap().stats.decoder.restarts,
        1,
        "the reset was one restart"
    );
    assert_eq!(
        source.live_info().unwrap().out_of_order(),
        0,
        "nothing left out"
    );
    harness.run_steps(3);
    let row = harness
        .get_by_label(&format!("udp_{}", address.port()))
        .rect();
    hover_along(&mut harness, row.center().y, "device restart");
    harness.get_by_label("1 device restart");
}

#[test]
fn a_udp_header_with_units_opens_one_plot_per_unit_through_real_threads() {
    let mut harness = headless();
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    // The header, then a line, until the source shows (loopback can lose a
    // datagram); the header is repeated, which is ignored.
    let _ = first_line_over_udp(&mut harness, &sender, udp_on, |_| {
        b"lat [ns],jit [ns],load [%]\n1,2,3\n".to_vec()
    });
    let source = live_source(harness.state()).unwrap();
    let units: Vec<Option<&str>> = source.channels.iter().map(|c| c.unit()).collect();
    assert_eq!(units, [Some("ns"), Some("ns"), Some("%")]);
    let plots = harness
        .state()
        .state
        .views()
        .iter()
        .filter(|view| view.kind.channels().is_some_and(|c| !c.is_empty()))
        .count();
    assert_eq!(plots, 2, "one plot for ns, one for %");
}

#[test]
fn a_second_host_cannot_add_to_a_udp_source_over_loopback() {
    let mut harness = headless();
    // 127.0.0.2 is another address of this machine on Windows and Linux; a
    // system that does not have it cannot run this test.
    let Ok(stranger) = UdpSocket::bind((Ipv4Addr::new(127, 0, 0, 2), 0)) else {
        eprintln!("this system has no 127.0.0.2: the two-sender test is skipped");
        return;
    };
    let device = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    // The device sends until its first line has come: it locks the source.
    let (address, id) = first_line_over_udp(&mut harness, &device, udp_on, |_| b"1,2\n".to_vec());
    // The stranger sends values the device never does.
    step_until(
        &mut harness,
        "the stranger's datagrams to be counted",
        |app| {
            let _ = stranger.send_to(b"-777,-777\n", address);
            let _ = device.send_to(b"3,4\n", address);
            live_source(app)
                .unwrap()
                .live_info()
                .unwrap()
                .stats
                .foreign_datagrams
                > 0
        },
    );
    let context = harness.ctx.clone();
    harness
        .state_mut()
        .run_live(LiveCommand::Disconnect(id), &context);
    step_until(&mut harness, "the end", |app| app.live_open() == 0);
    let source = live_source(harness.state()).unwrap();
    let info = source.live_info().unwrap();
    assert_eq!(
        info.stats.sender.map(|sender| sender.ip()),
        Some(Ipv4Addr::LOCALHOST.into())
    );
    assert!(info.stats.foreign_datagrams > 0);
    for channel in &source.channels {
        for index in 0..channel.len() {
            assert_ne!(
                channel.value(index),
                Some(Value::Float(-777.0)),
                "a stranger's value reached {}",
                channel.id().as_str()
            );
        }
    }
    assert!(crate::ui::regions::source_explorer::header::link_line(info).starts_with("127.0.0.1"));
}

#[test]
fn a_udp_connection_with_no_traffic_has_a_row_and_can_be_disconnected_and_reconnected() {
    let mut harness = headless();
    let address = free_loopback();
    let name = format!("udp_{}", address.port());
    let request = udp_on(address);
    connect(&mut harness, request.clone());
    harness.run_steps(3);
    // A row appears at once: Connecting, the name, Disconnect, and what it
    // waits on; the welcome page is gone.
    harness.get_by_label(&name);
    harness.get_by_label(DISCONNECT_BUTTON);
    harness.get_by_label(&format!(
        "UDP port {} \u{b7} waiting for data",
        address.port()
    ));
    assert_eq!(
        harness.get_all_by_label("Connecting").count(),
        2,
        "the row's word and the top bar's"
    );
    assert!(harness.query_by_label(TITLE).is_none());
    // A second Connect on the port says it cannot listen,
    // and one connection is still there with its row. Which of the two bound
    // first is up to the threads; the user sees one row and one notice.
    connect(&mut harness, request.clone());
    settle(&mut harness, "the bind failure", |app| {
        !app.state.notices().is_empty() && app.live_open() == 1
    });
    let notice = harness.state().state.notices()[0].text.clone();
    assert!(
        notice.starts_with(&format!(
            "Could not listen on UDP port {}: ",
            address.port()
        )),
        "{notice}"
    );
    let kept = harness
        .state()
        .state
        .pending_connections()
        .map(|pending| pending.name.to_owned())
        .collect::<Vec<_>>();
    assert_eq!(kept.len(), 1, "one row stays: {kept:?}");
    harness.get_by_label(&kept[0]);
    // Disconnect from the row ends the thread and the row goes.
    harness.get_by_label(DISCONNECT_BUTTON).click();
    settle(&mut harness, "the thread to end", |app| {
        app.live_open() == 0
    });
    assert!(harness.query_by_label(&kept[0]).is_none(), "the row went");
    assert!(harness.query_by_label(DISCONNECT_BUTTON).is_none());
    harness.get_by_label(TITLE);
    // The port is free again: a third Connect listens, with no new notice. A
    // failed bind ends a connection within a frame or two, so a quarter of a
    // second of stable frames shows it listens.
    connect(&mut harness, request);
    for _ in 0..25 {
        std::thread::sleep(Duration::from_millis(10));
        harness.step();
    }
    assert_eq!(
        harness.state().live_open(),
        1,
        "the third connection listens"
    );
    assert_eq!(harness.state().state.notices().len(), 1, "no new failure");
    let third = harness
        .state()
        .state
        .pending_connections()
        .map(|pending| pending.name.to_owned())
        .collect::<Vec<_>>();
    assert_eq!(third.len(), 1);
    harness.get_by_label(&third[0]);
    harness.get_by_label(DISCONNECT_BUTTON).click();
    settle(&mut harness, "the end", |app| app.live_open() == 0);
}

#[test]
fn the_first_datagram_turns_the_pending_row_into_the_sources_row() {
    let mut harness = headless();
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut listening = None;
    for _ in 0..20 {
        let address = free_loopback();
        connect(&mut harness, udp_on(address));
        harness.run_steps(2);
        harness.get_by_label_contains("waiting for data");
        if send_until_source(&mut harness, &sender, address, |_| b"1,2\n".to_vec()) {
            listening = Some(address);
            break;
        }
    }
    let address = listening.expect("twenty ports in a row were taken");
    let name = format!("udp_{}", address.port());
    harness.run_steps(3);
    assert_eq!(live_source(harness.state()).unwrap().name, name);
    assert_eq!(
        harness.get_all_by_label(&name).count(),
        1,
        "one row, not a pending row and a source row"
    );
    assert!(harness
        .query_by_label_contains("waiting for data")
        .is_none());
    assert_eq!(harness.state().state.pending_connections().count(), 0);
    harness.get_by_label(DISCONNECT_BUTTON).click();
    settle(&mut harness, "the end", |app| app.live_open() == 0);
}
