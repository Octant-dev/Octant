//! # Tests of Live Sources With a Device File
//!
//! Channels a device file names, types and limits, a device that is remembered,
//! and the binary simulator.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/live/devices.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | named channels | `#[test]` | ids before any header, one warning for a header that differs, a remembered device from the first sample |
//! | kinds and limits | `#[test]` | a state, an on/off and a number channel; a card turns amber in the next frame |
//! | the binary simulator | `#[test]` | both messages' channels, from the menu |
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
use crate::tests::arrange::add_cards;
use crate::tests::Folder;
use crate::ui::regions::source_explorer::add_menu::MENU_BINARY_SIMULATOR;
use crate::ui::views::readouts::seen::PAINTED;
use octant_origin::{ChannelKind, Limits};
use std::cell::Cell;

#[test]
fn a_connection_with_a_device_file_has_its_ids_before_any_header_and_one_warning_for_a_differing_one(
) {
    let mut harness = headless();
    let device = device_of("test_board.toml", DEVICE_TEXT);
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let (address, _) = first_line_over_udp(
        &mut harness,
        &sender,
        |bind| udp_with(bind, TimeSource::Host, Some(&device)),
        |_| b"1,2\n".to_vec(),
    );
    // The file's ids, labels and units, with no header seen.
    let name = format!("udp_{}", address.port());
    let source = live_source(harness.state()).unwrap();
    let ids: Vec<&str> = source.channels.iter().map(|c| c.id().as_str()).collect();
    assert_eq!(ids, [format!("{name}/seq"), format!("{name}/lat")]);
    assert_eq!(source.channels[1].label(), "Latency");
    assert_eq!(source.channels[1].unit(), Some("ns"));
    assert_eq!(source.live_info().unwrap().stats.decoder.headers, 0);
    assert_eq!(
        source.live_info().unwrap().device,
        Some(("Test board".to_owned(), "test_board.toml".to_owned()))
    );
    // A differing header, twice, then data: one Warning, the ids stay.
    let mismatches = |app: &OctantApp| {
        live_source(app)
            .and_then(Source::live_info)
            .map_or(0, |info| {
                usize::try_from(info.stats.decoder.header_mismatches).unwrap_or(usize::MAX)
            })
    };
    // The decoder counts a header once data follows it, so the three lines go
    // together, and again while two headers have not been counted: a header
    // sent twice is counted twice, and still warns once.
    wait_until("the differing headers to be counted", || {
        for line in [&b"a,b\n"[..], b"x,y\n", b"3,4\n"] {
            sender.send_to(line, address).unwrap();
        }
        std::thread::sleep(Duration::from_millis(10));
        harness.step();
        let counted = mismatches(harness.state());
        if counted >= 2 {
            Ok(())
        } else {
            Err(format!("{counted} headers counted"))
        }
    });
    harness.run_steps(3);
    let warnings = harness
        .state()
        .state
        .notices()
        .iter()
        .filter(|notice| notice.text.contains("differs from its device file"))
        .count();
    assert_eq!(warnings, 1, "{:?}", harness.state().state.notices());
    let notice = &harness.state().state.notices()[0];
    assert_eq!(notice.level, NoticeLevel::Warning);
    assert!(
        notice.text.starts_with("Test board sent a header"),
        "{}",
        notice.text
    );
    let source = live_source(harness.state()).unwrap();
    assert_eq!(source.channels[0].id().as_str(), format!("{name}/seq"));
    drop(sender);
}

#[test]
fn a_remembered_device_names_its_channels_at_the_first_sample_of_a_new_session() {
    let temporary = Folder::new("remember");
    let folder = temporary.0.clone();

    // Session one: a board that prints its header, then lines of device time.
    let mut harness = headless();
    harness.state_mut().set_devices_folder(folder.clone());
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    // The thread binds on its own time: the header goes with each line until
    // one has come.
    let (address, _) = first_line_over_udp(
        &mut harness,
        &sender,
        |bind| udp_with(bind, BY_MILLISECONDS, None),
        |tick| format!("t [ms],lat [ns],load [%]\n{tick},{},{}\n", 10 * tick, tick).into_bytes(),
    );
    let id = live_source(harness.state())
        .unwrap()
        .live_info()
        .unwrap()
        .id;
    let context = harness.ctx.clone();
    harness
        .state_mut()
        .run_live(LiveCommand::RememberDevice { id, update: false }, &context);
    step_until(&mut harness, "the device file", |app| {
        app.state
            .notices()
            .iter()
            .any(|notice| notice.text.contains("device file") || notice.text.contains("remembered"))
    });
    let notice = harness.state().state.notices().last().unwrap().clone();
    assert_eq!(notice.level, NoticeLevel::Info, "{}", notice.text);
    let files: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    assert_eq!(files.len(), 1);
    let path = files[0].path();
    assert!(
        notice.text.contains(&path.display().to_string()),
        "{}",
        notice.text
    );
    drop(sender);
    drop(harness);

    // Session two: the file is chosen, and no header is sent at all.
    let text = std::fs::read_to_string(&path).unwrap();
    let entries = [DeviceEntry::of(&path, text)];
    // It is a UDP device on the port it was remembered from, listed in the
    // Connect menu by its name.
    assert_eq!(
        crate::devices::folder::udp_devices(&entries)
            .into_iter()
            .map(|(_, port)| port)
            .collect::<Vec<_>>(),
        [address.port()]
    );
    let mut harness = headless();
    let request = ConnectRequest::udp_as(&entries[0], address.port()).unwrap();
    assert_eq!(
        request,
        udp_with(
            SocketAddr::from((Ipv4Addr::UNSPECIFIED, address.port())),
            BY_MILLISECONDS,
            Some(&device_of(path.to_str().unwrap(), &entries[0].text)),
        )
    );
    let ConnectRequest::Udp { time, device, .. } = request else {
        unreachable!()
    };
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let (second, _) = first_line_over_udp(
        &mut harness,
        &sender,
        |bind| udp_with(bind, time, device.as_ref()),
        |tick| format!("{tick},{},{}\n", 10 * tick, tick).into_bytes(),
    );
    let name = format!("udp_{}", second.port());
    let source = live_source(harness.state()).unwrap();
    let ids: Vec<&str> = source.channels.iter().map(|c| c.id().as_str()).collect();
    eprintln!(
        "FILE:
{}",
        std::fs::read_to_string(&entries[0].file).unwrap()
    );
    assert_eq!(ids, [format!("{name}/lat"), format!("{name}/load")]);
    assert_eq!(source.channels[0].unit(), Some("ns"));
    assert_eq!(source.channels[1].unit(), Some("%"));
    assert_eq!(
        source.live_info().unwrap().stats.decoder.headers,
        0,
        "no header was sent"
    );
}

#[test]
fn the_binary_simulator_draws_both_messages_channels_and_is_in_the_menu() {
    let mut harness = headless();
    drop_files(&mut harness, vec![fixture("bench_run.csv")]);
    wait_for_loads(&mut harness);
    harness.get_by_label(ADD_BUTTON).click();
    harness.run_steps(2);
    harness.get_by_label(MENU_BINARY_SIMULATOR).click();
    step_until(&mut harness, "both messages", |app| {
        live_source(app).is_some_and(|source| {
            source.channels.len() == 7
                && source.channels[0].len() >= 50
                && source.channels[6].len() >= 3
        })
    });
    let source = live_source(harness.state()).unwrap();
    assert_eq!(source.name, "sim_binary");
    let names: Vec<&str> = source
        .channels
        .iter()
        .map(|channel| channel.id().as_str())
        .collect();
    assert_eq!(
        names,
        [
            "sim_binary/sine_a",
            "sim_binary/sine_b",
            "sim_binary/counter",
            "sim_binary/ready",
            "sim_binary/fault",
            "sim_binary/charging",
            "sim_binary/temperature"
        ]
    );
    // The fast message is ten times the slow one's rate.
    let fast = source.channels[0].len();
    let slow = source.channels[6].len();
    assert!(fast >= 5 * slow.max(1), "{fast} fast, {slow} slow");
    let stats = source.live_info().unwrap().stats;
    assert_eq!(
        (
            stats.decoder.bad_checksums,
            stats.decoder.short_frames,
            stats.framer.unknown_ids
        ),
        (0, 0, 0)
    );
    // The hover of the slow channel says its unit, and the source is live.
    assert_eq!(source.channels[6].unit(), Some("C"));
}

#[test]
fn a_udp_device_with_kinds_gives_a_state_an_on_off_and_a_number_channel() {
    let mut harness = headless();
    let device = device_of("typed_board.toml", TYPED_DEVICE_TEXT);
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let last = Cell::new(0_u32);
    let (address, _) = first_line_over_udp(
        &mut harness,
        &sender,
        |bind| udp_with(bind, BY_MILLISECONDS, Some(&device)),
        |tick| {
            last.set(tick);
            format!("{},0,0,100\n", 1_000 + tick).into_bytes()
        },
    );
    let name = format!("udp_{}", address.port());
    let before = distinct_times(&live_source(harness.state()).unwrap().channels[0]);
    // The mode walks 0, 1, 2, 0 and 7; the button 0, 1 and 3 (not a value of
    // an on/off channel); the latency passes its warning limit.
    let walk = [
        (0, 0, 100),
        (1, 1, 200),
        (2, 3, 6_000),
        (0, 1, 300),
        (7, 0, 400),
    ];
    for (step, (mode, button, latency)) in walk.into_iter().enumerate() {
        let line = format!(
            "{},{mode},{button},{latency}\n",
            1_000 + usize::try_from(last.get()).unwrap() + 1 + step
        );
        send_acked(
            &mut harness,
            &sender,
            address,
            line.as_bytes(),
            "a line of the walk to arrive",
            |app| live_source(app).map_or(0, |source| source.channels[0].len()),
        );
    }
    // A line may have come twice (a slow reader, a repeating network): what
    // counts is the distinct lines, each with a time of its own.
    assert_eq!(
        distinct_times(&live_source(harness.state()).unwrap().channels[0]),
        before + 5,
        "one time of the mode for each line of the walk"
    );
    let source = live_source(harness.state()).unwrap();
    let mode = &source.channels[0];
    assert_eq!(mode.id().as_str(), format!("{name}/mode"));
    assert_eq!(
        mode.state_labels().unwrap(),
        ["IDLE", "MASKED", "BUSY", "#3", "#4", "#5", "#6", "#7"]
    );
    let button = &source.channels[1];
    assert_eq!(button.kind(), ChannelKind::Boolean);
    assert_eq!(
        distinct_times(button) + 1,
        distinct_times(mode),
        "the 3 is left out of the button's samples"
    );
    let latency = &source.channels[2];
    assert_eq!(latency.kind(), ChannelKind::Number);
    assert_eq!(
        latency.meta().warning,
        Some(Limits::new(None, Some(5_000.0)).unwrap())
    );
    assert!(
        source.live_info().unwrap().rejected >= 1,
        "the 3 was left out"
    );
    harness.run_steps(3);
    // The source is listed by its device's name.
    let listed = live_source(harness.state()).unwrap().file.clone();
    assert_ne!(listed, name);
    let row = harness.get_by_label(&listed).rect();
    hover_along(&mut harness, row.center().y, "the device file's kind");
    harness.get_by_label_contains("the device file's kind does not allow");
    drop(sender);
}

#[test]
fn a_value_pushed_past_a_device_files_warning_limit_turns_its_card_amber_in_the_next_frame() {
    let mut harness = headless();
    let device = device_of("typed_board.toml", TYPED_DEVICE_TEXT);
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let last = Cell::new(0_u32);
    let (address, _) = first_line_over_udp(
        &mut harness,
        &sender,
        |bind| udp_with(bind, BY_MILLISECONDS, Some(&device)),
        |tick| {
            last.set(tick);
            // The latency is well under its warning limit of 5000.
            format!(
                "{},0,0,100
",
                1_000 + tick
            )
            .into_bytes()
        },
    );
    let name = format!("udp_{}", address.port());
    // A card for the latency, in a readouts view.
    add_cards(&mut harness, &[format!("{name}/lat")]);
    harness.run_steps(3);
    let palette = *crate::theme::active_palette(&harness.ctx);
    let colour = |harness: &mut Harness<'_, OctantApp>| {
        PAINTED.with(|painted| painted.borrow_mut().clear());
        harness.step();
        PAINTED
            .with(|painted| painted.borrow().clone())
            .into_iter()
            .rev()
            .find(|(label, _)| label == "LAT")
            .map(|(_, colour)| colour)
    };
    assert_eq!(colour(&mut harness), Some(palette.text_primary), "100 ns");
    // One line past the limit.
    let before = live_source(harness.state()).unwrap().channels[2].len();
    let line = format!(
        "{},0,0,6000
",
        1_000 + usize::try_from(last.get()).unwrap() + 1
    );
    send_acked(
        &mut harness,
        &sender,
        address,
        line.as_bytes(),
        "the line past the limit to arrive",
        |app| live_source(app).map_or(0, |source| source.channels[2].len()),
    );
    assert!(live_source(harness.state()).unwrap().channels[2].len() > before);
    // The card was drawn with the new sample's level in the frame after it
    // arrived.
    assert_eq!(colour(&mut harness), Some(palette.limit_warning), "6000 ns");
    drop(sender);
}
