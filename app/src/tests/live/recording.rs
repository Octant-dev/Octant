//! # Tests of Recording a Live Source
//!
//! What is recorded, with its device file, its run and its marks, is there
//! again when the file is opened.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/live/recording.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | the Record button | `#[test]` | the file, what the interface says of it, and where it is |
//! | what a recording holds | `#[test]` | the device file as it was at the connection, the run with its details, and the marks |
//! | recordings opened again | `#[test]` | binary and typed sources come back with the same samples and kinds |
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
use octant_origin::ingest::recording::read_recording;
use std::cell::Cell;
use std::fs::File;

#[test]
fn the_record_button_records_and_stop_ends_the_file_and_says_where_it_is() {
    let temporary = Folder::new("ui-record");
    let folder = temporary.0.clone();
    let mut harness = headless();
    harness.state_mut().set_recordings_folder(folder.clone());
    connect(&mut harness, simulator(None));
    step_until(&mut harness, "samples", |app| {
        live_source(app).is_some_and(|source| source.rows > 50)
    });
    harness.run_steps(2);
    assert!(harness.query_by_label(STOP_RECORDING_BUTTON).is_none());
    harness.get_by_label(RECORD_BUTTON).click();
    step_until(&mut harness, "the recording to show", |app| {
        live_source(app)
            .and_then(Source::live_info)
            .and_then(|info| info.recording.as_ref())
            .is_some_and(|recording| recording.bytes > 100)
    });
    harness.run_steps(2);
    let recording = live_source(harness.state())
        .and_then(Source::live_info)
        .and_then(|info| info.recording.clone())
        .unwrap();
    assert!(recording.path.starts_with(&folder));
    assert_eq!(
        recording.path.extension().and_then(|text| text.to_str()),
        Some("octrec")
    );
    assert!(recording.error.is_none() && recording.lost == 0);
    // The button is now Stop, and a running file cannot be opened.
    assert!(harness.query_by_label(RECORD_BUTTON).is_none());
    assert!(harness
        .state()
        .state
        .files_being_recorded()
        .any(|file| file == recording.path));
    // Dropping the file that is being written is refused, with the reason.
    drop_files(&mut harness, vec![recording.path.clone()]);
    step_until(&mut harness, "the refusal", |app| {
        let mut notices = app.state.notices().iter();
        notices.any(|notice| notice.text.contains("still being recorded"))
    });
    assert_eq!(harness.state().state.sources().len(), 1, "no second source");
    harness.get_by_label(STOP_RECORDING_BUTTON).click();
    step_until(&mut harness, "the recording to end", |app| {
        live_source(app)
            .and_then(Source::live_info)
            .is_some_and(|info| info.recording.is_none())
    });
    harness.run_steps(2);
    harness.get_by_label(RECORD_BUTTON);
    let notices = harness.state().state.notices();
    assert!(
        notices
            .iter()
            .any(|notice| notice.text.contains("stopped") && notice.text.contains(".octrec")),
        "{notices:?}"
    );
    let file = File::open(&recording.path).unwrap();
    let read = octant_origin::ingest::recording::read_recording(file).unwrap();
    assert!(read.ended_cleanly && read.channels.len() == 4);
    assert!(!harness
        .state()
        .state
        .files_being_recorded()
        .any(|file| file == recording.path));
}

#[test]
fn a_recording_holds_the_device_file_text_as_it_was_at_connection() {
    let temporary = Folder::new("run-device");
    let folder = temporary.0.clone();
    let mut harness = headless();
    harness.state_mut().set_recordings_folder(folder.clone());
    // The device file is only in memory: nothing on disk could be re-read at
    // Record, so the text in the recording is the one the connection used.
    let device = device_of("test_board.toml", DEVICE_TEXT);
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let (_, _) = first_line_over_udp(
        &mut harness,
        &sender,
        |bind| udp_with(bind, TimeSource::Host, Some(&device)),
        |_| {
            b"1,2
"
            .to_vec()
        },
    );
    harness.get_by_label(RECORD_BUTTON).click();
    step_until(&mut harness, "the recording", |app| {
        live_source(app).is_some_and(|source| source.run_file_path().is_some())
    });
    let live_id = live_source(harness.state())
        .unwrap()
        .live_info()
        .unwrap()
        .id;
    stop_recording(&mut harness, live_id);
    let file = wait_for_recording_file(&mut harness, &folder);
    let read =
        octant_origin::ingest::recording::read_recording(File::open(&file).unwrap()).unwrap();
    let run = read.run.expect("the recording holds its run");
    assert_eq!(
        run.device,
        Some(("test_board.toml".to_owned(), DEVICE_TEXT.to_owned()))
    );
    drop(sender);
}

#[test]
fn a_recorded_binary_simulator_session_opens_as_the_same_samples() {
    let temporary = Folder::new("binary-rec");
    let folder = temporary.0.clone();
    let mut harness = headless();
    harness.state_mut().set_recordings_folder(folder.clone());
    connect(
        &mut harness,
        ConnectRequest::BinarySimulator {
            rate_hz: 2_000,
            line_limit: Some(2_000),
        },
    );
    step_until(&mut harness, "samples", |app| {
        live_source(app).is_some_and(|source| source.rows > 10)
    });
    harness.run_steps(2);
    harness.get_by_label(RECORD_BUTTON).click();
    // The simulator ends after 2 000 fast frames (one second).
    step_until(&mut harness, "the source to end", |app| {
        live_source(app)
            .and_then(Source::live_info)
            .is_some_and(|info| !info.connected)
    });
    harness.run_steps(3);
    // Stop the recording; its file is read back.
    let source = live_source(harness.state()).unwrap();
    let live_id = source.live_info().unwrap().id;
    let recorded: Vec<(String, Vec<f64>)> = source
        .channels
        .iter()
        .map(|channel| {
            (
                channel.id().as_str().to_owned(),
                (0..channel.len())
                    .map(|index| match channel.value(index).unwrap() {
                        Value::Float(value) => value,
                        // The simulator's bit channels are on/off; the
                        // recording still holds them as 0 and 1.
                        Value::Boolean(flag) => f64::from(flag),
                        other => panic!("{other:?}"),
                    })
                    .collect(),
            )
        })
        .collect();
    stop_recording(&mut harness, live_id);
    let file = std::fs::read_dir(&folder)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.extension()
                .is_some_and(|extension| extension == "octrec")
        })
        .expect("a recording");
    let read =
        octant_origin::ingest::recording::read_recording(File::open(&file).unwrap()).unwrap();
    assert!(read.ended_cleanly);
    // Every channel the live source holds is in the recording, with the same
    // values: what was recorded is what was drawn (the recording began a
    // little after the first samples, so it holds the tail of each channel).
    assert_eq!(read.channels.len(), recorded.len());
    for (channel, (id, live)) in read.channels.iter().zip(&recorded) {
        assert!(
            id.ends_with(&channel.info.segment),
            "{id} {}",
            channel.info.segment
        );
        assert!(!channel.values.is_empty(), "{id}");
        assert!(channel.values.len() <= live.len(), "{id}");
        let tail = &live[live.len() - channel.values.len()..];
        for (got, want) in channel.values.iter().zip(tail) {
            assert_eq!(got.to_bits(), want.to_bits(), "{id}");
        }
    }
}

#[test]
fn a_recording_holds_its_run_and_the_details_set_while_it_runs_go_beside_it() {
    let temporary = Folder::new("run-rec");
    let folder = temporary.0.clone();
    let mut harness = headless();
    harness.state_mut().set_recordings_folder(folder.clone());
    connect(
        &mut harness,
        ConnectRequest::BinarySimulator {
            rate_hz: 2_000,
            line_limit: Some(2_000),
        },
    );
    step_until(&mut harness, "samples", |app| {
        live_source(app).is_some_and(|source| source.rows > 10)
    });
    harness.get_by_label(RECORD_BUTTON).click();
    step_until(&mut harness, "the run", |app| {
        live_source(app)
            .is_some_and(|source| source.run.is_some() && source.run_file_path().is_some())
    });
    let source = live_source(harness.state()).unwrap();
    let name = source.name.clone();
    let run_id = source.run.as_ref().unwrap().id;
    harness.state_mut().state.apply(Intent::SetRunDetails {
        source: name,
        operator: "Ana".to_owned(),
        notes: "while recording".to_owned(),
    });
    step_until(&mut harness, "the source to end", |app| {
        live_source(app)
            .and_then(Source::live_info)
            .is_some_and(|info| !info.connected)
    });
    let live_id = live_source(harness.state())
        .unwrap()
        .live_info()
        .unwrap()
        .id;
    stop_recording(&mut harness, live_id);
    let file = wait_for_recording_file(&mut harness, &folder);
    let read =
        octant_origin::ingest::recording::read_recording(File::open(&file).unwrap()).unwrap();
    let recorded = read.run.expect("the recording holds its run");
    assert_eq!(recorded.run_id, run_id);
    let beside = crate::state::run::run_file_path(&file);
    step_until(&mut harness, "the run file", |_| beside.exists());
    let text = std::fs::read_to_string(&beside).unwrap();
    assert!(text.contains(&run_id.to_string()), "{text}");
    assert!(text.contains("\"operator\": \"Ana\""), "{text}");
}

#[test]
fn two_marks_while_recording_are_two_event_frames_and_come_back_without_a_run_file() {
    let temporary = Folder::new("mark-rec");
    let folder = temporary.0.clone();
    let mut harness = headless();
    harness.state_mut().set_recordings_folder(folder.clone());
    connect(
        &mut harness,
        ConnectRequest::BinarySimulator {
            rate_hz: 2_000,
            line_limit: Some(4_000),
        },
    );
    step_until(&mut harness, "samples", |app| {
        live_source(app).is_some_and(|source| source.rows > 10)
    });
    harness.get_by_label(RECORD_BUTTON).click();
    step_until(&mut harness, "the recording", |app| {
        live_source(app).is_some_and(|source| source.run_file_path().is_some())
    });
    for _ in 0..2 {
        harness
            .get_by_label(crate::ui::regions::top_bar::MARK_BUTTON)
            .click();
        harness.run_steps(2);
    }
    step_until(&mut harness, "two events", |app| {
        live_source(app)
            .and_then(|source| source.run.as_ref())
            .is_some_and(|run| run.events().len() == 2)
    });
    step_until(&mut harness, "the source to end", |app| {
        live_source(app)
            .and_then(Source::live_info)
            .is_some_and(|info| !info.connected)
    });
    let live_id = live_source(harness.state())
        .unwrap()
        .live_info()
        .unwrap()
        .id;
    stop_recording(&mut harness, live_id);
    let file = wait_for_recording_file(&mut harness, &folder);
    let read =
        octant_origin::ingest::recording::read_recording(File::open(&file).unwrap()).unwrap();
    assert_eq!(read.events.len(), 2, "two Event frames");
    assert!(read.ended_cleanly);
    assert!(
        !crate::state::run::run_file_path(&file).exists(),
        "marks while recording need no run file"
    );
    let mut reopened = headless();
    crate::tests::open_in_one_plot(&mut reopened, vec![file]);
    reopened.run();
    let source = &reopened.state().state.sources()[0];
    assert_eq!(source.run.as_ref().unwrap().events().len(), 2);
}

/// The one `.octrec` file in `folder`.
fn recorded_file(folder: &Path) -> PathBuf {
    std::fs::read_dir(folder)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.extension()
                .is_some_and(|extension| extension == "octrec")
        })
        .expect("a recording")
}

#[test]
fn a_recorded_typed_udp_session_reopens_as_the_same_typed_channels() {
    let temporary = Folder::new("typed-rec");
    let folder = temporary.0.clone();
    let mut harness = headless();
    harness.state_mut().set_recordings_folder(folder.clone());
    let device = device_of("typed_board.toml", TYPED_DEVICE_TEXT);
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let last = Cell::new(0_u32);
    let (address, id) = first_line_over_udp(
        &mut harness,
        &sender,
        |bind| udp_with(bind, BY_MILLISECONDS, Some(&device)),
        |tick| {
            last.set(tick);
            format!("{},0,0,100\n", 1_000 + tick).into_bytes()
        },
    );
    harness.get_by_label(RECORD_BUTTON).click();
    step_until(&mut harness, "the recording to start", |app| {
        live_source(app)
            .and_then(Source::live_info)
            .is_some_and(|info| info.recording.is_some())
    });
    // The reader takes the recorder's tap at its next round: send idle lines
    // until the file has grown, which is when a line is recorded.
    let recorded_bytes = |app: &OctantApp| {
        live_source(app)
            .and_then(Source::live_info)
            .and_then(|info| info.recording.as_ref().map(|recording| recording.bytes))
            .unwrap_or(0)
    };
    let started = recorded_bytes(harness.state());
    let mut next = 1_000 + usize::try_from(last.get()).unwrap() + 1;
    wait_until("the recording to take a line", || {
        sender
            .send_to(format!("{next},0,0,100\n").as_bytes(), address)
            .unwrap();
        next += 1;
        std::thread::sleep(Duration::from_millis(10));
        harness.step();
        if recorded_bytes(harness.state()) > started {
            Ok(())
        } else {
            Err(format!("{started} bytes written"))
        }
    });
    let walk = [
        (0, 0, 100),
        (1, 1, 200),
        (2, 3, 6_000),
        (0, 1, 300),
        (7, 0, 400),
    ];
    for (mode, button, latency) in walk {
        send_acked(
            &mut harness,
            &sender,
            address,
            format!("{next},{mode},{button},{latency}\n").as_bytes(),
            "a line of the walk to arrive",
            |app| live_source(app).map_or(0, |source| source.channels[0].len()),
        );
        next += 1;
    }
    harness.run_steps(3);
    let live: Vec<Channel> = live_source(harness.state()).unwrap().channels.clone();
    stop_recording(&mut harness, id);
    let mut read = read_recording(File::open(recorded_file(&folder)).unwrap()).unwrap();
    assert!(read.ended_cleanly && read.problem.is_none());
    assert!(
        read.descriptions.is_some(),
        "the file says what its channels are"
    );
    let name = live_source(harness.state()).unwrap().name.clone();
    let opened = read.take_channels(&name);
    assert_eq!(opened.channels.len(), live.len());
    // The recording began after the first samples: each channel is the tail
    // of the live one, sample for sample, of the same kind, labels and limits.
    for (reopened, held) in opened.channels.iter().zip(&live) {
        assert_eq!(reopened.id(), held.id());
        assert_eq!(reopened.kind(), held.kind(), "{}", held.id());
        assert_eq!(reopened.meta(), held.meta(), "{}", held.id());
        assert!(!reopened.is_empty() && reopened.len() <= held.len());
        let skip = held.len() - reopened.len();
        for index in 0..reopened.len() {
            assert_eq!(
                reopened.value(index),
                held.value(skip + index),
                "{} sample {index}",
                held.id()
            );
            assert_eq!(reopened.times()[index], held.times()[skip + index]);
        }
    }
    assert!(opened.rejected >= 1, "the 3 of the button, as live");
    drop(sender);
}
