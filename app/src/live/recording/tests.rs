//! # Recording Tests
//!
//! A recording follows its source, holds every sample, and ends cleanly however
//! it ends.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/live/recording/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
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
use crate::live::link::{events, Link};
use crate::live::testing::{
    connection, endless_simulator, poll_until, recordings_in, simulated, spied,
};
use crate::live::{ConnectRequest, Live};
use crate::requests::LiveCommand;
use crate::state::LiveKind;
use crate::tests::Folder;
use eframe::egui;
use octant_origin::ingest::{ControlFull, Durable, LiveEnd, LiveReport, LiveSource};
use octant_origin::Timestamp;

impl Recordings {
    /// Returns how many samples the first recording has written.
    pub(in crate::live) fn written(&self) -> u64 {
        self.running
            .first()
            .map_or(0, |item| item.recorder.progress().samples)
    }
}

#[test]
fn a_recording_follows_its_source_across_a_reconnect_into_one_file() {
    let (folder, mut live, mut state, context) = simulated("reconnect");
    let first = LiveId(0);
    live.run(LiveCommand::Record(first), &mut state, &context);
    poll_until(
        &mut live,
        &mut state,
        "the recording to hold samples",
        |live, _| live.recordings.written() > 100,
    );
    // The state is told: the source's hover can say where it records.
    let shown = state
        .live_source_info("sim")
        .and_then(|info| info.recording.clone());
    assert!(shown.is_some_and(|info| info.path.starts_with(&folder.0)));
    let before_disconnect = live.recordings.written();
    live.run(LiveCommand::Disconnect(first), &mut state, &context);
    poll_until(&mut live, &mut state, "the disconnect", |live, _| {
        live.open() == 0
    });
    assert_eq!(
        live.recordings.running.len(),
        1,
        "the recording waits for a reconnect"
    );
    // The same transport again: the source continues, and so does the file.
    live.run(
        LiveCommand::Connect(endless_simulator()),
        &mut state,
        &context,
    );
    let second = LiveId(1);
    poll_until(
        &mut live,
        &mut state,
        "the second connection's samples",
        |live, _| live.recordings.written() > before_disconnect + 100,
    );
    stop(&mut live, &mut state, second);
    let all = recordings_in(&folder.0);
    assert_eq!(all.len(), 1, "one file");
    let recording = &all[0];
    assert_eq!(recording.connections.len(), 2, "two Connection frames");
    assert!(recording.ended_cleanly && recording.problem.is_none());
    let times = &recording.channels[0].times;
    let total: usize = recording.channels.iter().map(|c| c.values.len()).sum();
    assert!(
        total as u64 > before_disconnect + 100,
        "samples of both connections"
    );
    assert!(times.windows(2).all(|pair| pair[0] <= pair[1]), "in order");
    assert_eq!(recording.source.as_ref().unwrap().name, "sim");
    assert!(state
        .live_source_info("sim")
        .is_some_and(|info| info.recording.is_none()));
}

#[test]
fn a_continued_recording_holds_every_sample_of_the_reconnect_from_its_first() {
    let (folder, mut live, mut state, context) = simulated("from-the-start");
    let first = LiveId(0);
    live.run(LiveCommand::Record(first), &mut state, &context);
    poll_until(&mut live, &mut state, "the recording", |live, _| {
        live.recordings.written() > 100
    });
    live.run(LiveCommand::Disconnect(first), &mut state, &context);
    poll_until(&mut live, &mut state, "the disconnect", |live, _| {
        live.open() == 0
    });
    for _ in 0..5 {
        live.poll(&mut state, &context, Instant::now());
    }
    let channel_times = |state: &AppState, index: usize| -> Vec<Timestamp> {
        state
            .sources()
            .iter()
            .find(|source| source.name == "sim")
            .unwrap()
            .channels[index]
            .times()
            .to_vec()
    };
    let old = channel_times(&state, 0).len();
    live.run(
        LiveCommand::Connect(endless_simulator()),
        &mut state,
        &context,
    );
    let second = LiveId(1);
    // The state is slow to take the layout, as a busy frame would be: the
    // reader decodes a good many samples before the hand-over.
    std::thread::sleep(Duration::from_millis(150));
    poll_until(
        &mut live,
        &mut state,
        "the second connection's samples",
        |live, state| {
            live.recordings.running[0].id == second
                && live.recordings.written() > 3 * (old as u64 + 200)
                && channel_times(state, 0).len() > old + 300
        },
    );
    stop(&mut live, &mut state, second);
    let all = recordings_in(&folder.0);
    assert_eq!(all.len(), 1);
    let recording = &all[0];
    assert_eq!(recording.connections.len(), 2);
    assert!(recording.losses.is_empty());
    for (index, recorded) in recording.channels.iter().enumerate() {
        let seen = channel_times(&state, index);
        // The file began a few samples after the state (it was started
        // later); the first sample the state had after the reconnect must
        // be in it, with the last one before it just ahead.
        let first = recorded.times.iter().position(|time| *time == seen[old]);
        assert!(
            first.is_some(),
            "channel {index}: the reconnect's first sample is in the file"
        );
        let first = first.unwrap();
        assert!(
            first > 0 && recorded.times[first - 1] == seen[old - 1],
            "channel {index}: the connection before it ends just ahead"
        );
        let held = &recorded.times[first..];
        let both = held.len().min(seen.len() - old);
        assert!(both > 100, "the new connection is in");
        assert!(
            held[..both] == seen[old..old + both],
            "channel {index}: the file holds the reconnect's samples, none missing"
        );
    }
}

#[test]
fn a_source_connected_to_be_recorded_is_recorded_from_its_first_sample() {
    let folder = Folder::new("connect-and-record");
    let context = egui::Context::default();
    let mut state = AppState::default();
    let mut live = Live::default();
    live.keep_in(Kept::Recordings, folder.0.clone());
    live.run(
        LiveCommand::ConnectAndRecord(endless_simulator()),
        &mut state,
        &context,
    );
    // A good many samples are decoded before the state takes the layout.
    std::thread::sleep(Duration::from_millis(150));
    poll_until(&mut live, &mut state, "the recording", |live, state| {
        state.has_source_named("sim") && live.recordings.written() > 2_000
    });
    assert!(live.recordings.asked.is_empty());
    stop(&mut live, &mut state, LiveId(0));
    let all = recordings_in(&folder.0);
    assert_eq!(all.len(), 1);
    assert!(all[0].losses.is_empty());
    let source = state.sources().iter().find(|source| source.name == "sim");
    for (recorded, seen) in all[0].channels.iter().zip(&source.unwrap().channels) {
        assert_eq!(
            recorded.times.first(),
            seen.times().first(),
            "the file begins where the source does"
        );
    }
}

/// Stops the recording of the connection `id` and polls until its file is
/// whole.
fn stop(live: &mut Live, state: &mut AppState, id: LiveId) {
    live.run(
        LiveCommand::StopRecording(id),
        state,
        &egui::Context::default(),
    );
    poll_until(live, state, "the file to be finished", |live, _| {
        live.recordings.is_empty()
    });
}

/// The time of the newest sample of the source called `name`.
fn newest(state: &AppState, name: &str) -> Timestamp {
    let mut sources = state.sources().iter();
    let source = sources.find(|source| source.name == name).unwrap();
    let times = source.channels.iter().filter_map(|c| c.times().last());
    *times.max().unwrap()
}

#[test]
fn a_reconnect_with_other_channels_leaves_the_old_sources_recording_and_terminal_alone() {
    let (folder, mut live, mut state, context) = simulated("other-channels");
    let (first, second) = (LiveId(0), LiveId(1));
    live.run(LiveCommand::Record(first), &mut state, &context);
    live.run(LiveCommand::OpenTerminal(first), &mut state, &context);
    poll_until(
        &mut live,
        &mut state,
        "samples in the file and lines in the terminal",
        |live, state| {
            live.recordings.written() > 100
                && state.terminal().is_some_and(|t| !t.lines().is_empty())
        },
    );
    live.run(LiveCommand::Disconnect(first), &mut state, &context);
    poll_until(&mut live, &mut state, "the disconnect", |live, _| {
        live.open() == 0
    });
    // Let the terminal take what the first connection sent.
    for _ in 0..5 {
        live.poll(&mut state, &context, Instant::now());
    }
    let lines = state.terminal().map(|t| t.lines().len());
    // Four channels: not the source's three.
    let other = ConnectRequest::Simulator {
        rate_hz: 1_000,
        channels: 4,
        line_limit: None,
    };
    live.run(LiveCommand::Connect(other), &mut state, &context);
    poll_until(&mut live, &mut state, "the new source", |_, state| {
        state
            .sources()
            .iter()
            .any(|source| source.name == "sim_2" && source.rows > 200)
    });
    let terminal = state.terminal().unwrap();
    assert_eq!(
        terminal.connection, first,
        "the terminal stays the old one's"
    );
    assert_eq!(Some(terminal.lines().len()), lines, "no new line came in");
    let ids = (
        state.live_source_info("sim").unwrap().id,
        state.live_source_info("sim_2").unwrap().id,
    );
    assert_eq!(ids, (first, second), "two sources, two ids");
    let last = newest(&state, "sim");
    // Record and Stop act on the source they name.
    stop(&mut live, &mut state, first);
    live.run(LiveCommand::Record(second), &mut state, &context);
    assert_eq!(
        live.recordings
            .running
            .first()
            .map(|item| item.source.as_str()),
        Some("sim_2")
    );
    stop(&mut live, &mut state, second);
    let all = recordings_in(&folder.0);
    assert_eq!(all.len(), 2, "one file for each source");
    let old = all
        .iter()
        .find(|recording| recording.source.as_ref().unwrap().name == "sim")
        .unwrap();
    assert!(
        old.ended_cleanly && old.problem.is_none(),
        "{:?}",
        old.problem
    );
    assert_eq!(
        old.connections.len(),
        1,
        "no Connection frame of the new one"
    );
    assert_eq!(old.channels.len(), 3);
    assert!(
        old.channels
            .iter()
            .all(|channel| channel.times.iter().all(|time| *time <= last)),
        "nothing of the new connection is in the old file"
    );
}

#[test]
fn a_recording_asked_for_while_a_source_reconnects_is_of_the_source_that_comes() {
    // The same channels go on as the source; others make a source of their own.
    for (channels, name, folder) in [(3, "sim", "asked-same"), (4, "sim_2", "asked-other")] {
        let (folder, mut live, mut state, context) = simulated(folder);
        let (first, second) = (LiveId(0), LiveId(1));
        live.run(LiveCommand::Disconnect(first), &mut state, &context);
        poll_until(&mut live, &mut state, "the disconnect", |live, _| {
            live.open() == 0
        });
        let again = ConnectRequest::Simulator {
            rate_hz: 1_000,
            channels,
            line_limit: None,
        };
        live.run(LiveCommand::Connect(again), &mut state, &context);
        // At once: nothing says yet which channels it has.
        live.run(LiveCommand::Record(second), &mut state, &context);
        poll_until(&mut live, &mut state, "samples in the file", |live, _| {
            live.recordings.written() > 100
        });
        stop(&mut live, &mut state, second);
        let all = recordings_in(&folder.0);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].source.as_ref().unwrap().name, name);
        assert_eq!(all[0].channels.len(), channels);
        assert_eq!(all[0].connections.len(), 1, "one connection, told once");
    }
}

#[test]
fn closing_the_app_while_recording_leaves_a_clean_file() {
    let (folder, mut live, mut state, context) = simulated("close");
    live.run(LiveCommand::Record(LiveId(0)), &mut state, &context);
    poll_until(&mut live, &mut state, "samples in the file", |live, _| {
        live.recordings.written() > 100
    });
    drop(live);
    let all = recordings_in(&folder.0);
    assert_eq!(all.len(), 1);
    assert!(all[0].ended_cleanly, "the end frame is there");
    assert!(all[0].channels[0].times.len() > 30);
}

#[test]
fn closing_the_app_leaves_every_sample_the_interface_took_in_the_file() {
    let (folder, mut live, mut state, context) = simulated("close-all");
    live.run(LiveCommand::Record(LiveId(0)), &mut state, &context);
    // Enough samples for the recorder to have written some.
    poll_until(
        &mut live,
        &mut state,
        "samples taken after Record",
        |live, _| live.recordings.written() > 500,
    );
    let key = state.sources()[0].channels[0].id().clone();
    let taken = state.channel(&key).unwrap().time_span().unwrap();
    drop(live);
    let all = recordings_in(&folder.0);
    assert!(all[0].ended_cleanly);
    let kept = *all[0].channels[0].times.last().unwrap();
    assert!(
        kept >= *taken.end(),
        "the interface took in samples up to {:?}; the file ends at {kept:?}",
        taken.end()
    );
}

#[test]
fn removing_the_source_ends_its_recording_with_a_notice_and_a_running_file_is_not_opened() {
    let (folder, mut live, mut state, context) = simulated("removed");
    live.run(LiveCommand::Record(LiveId(0)), &mut state, &context);
    poll_until(&mut live, &mut state, "the recording", |live, state| {
        live.recordings
            .running
            .first()
            .is_some_and(|item| item.shown.is_some())
            && state
                .live_source_info("sim")
                .is_some_and(|info| info.recording.is_some())
    });
    let path = live.recordings.running[0].path.clone();
    assert!(
        state.files_being_recorded().any(|file| file == path),
        "a running recording cannot be opened"
    );
    state.forget_sources_for_test();
    poll_until(&mut live, &mut state, "the recording to end", |live, _| {
        live.recordings.is_empty()
    });
    assert!(state.notices().iter().any(
        |notice| notice.text.contains("source was removed") && notice.text.contains(".octrec")
    ));
    let all = recordings_in(&folder.0);
    assert!(all[0].ended_cleanly);
}

#[test]
fn a_recorded_session_opens_with_every_channel_equal_to_the_live_one() {
    use octant_origin::ingest::recording::SourceInfo;
    let folder = Folder::new("identity");
    let path = folder.0.join("sim.octrec");
    let (recorder, tap) = Recorder::start(
        &path,
        SourceInfo {
            name: "sim".to_owned(),
            description: "the simulator".to_owned(),
            version: "test".to_owned(),
            started: Timestamp::from_nanos(1),
        },
        RunInfo {
            run_id: RunId::new(),
            operator: String::new(),
            device: None,
            before_record: 0,
        },
    );
    let request = ConnectRequest::Simulator {
        rate_hz: 20_000,
        channels: 4,
        line_limit: Some(2_000),
    };
    let handle = LiveSource::spawn(request.config());
    handle.control(Control::Record(tap)).unwrap();
    let mut state = AppState::default();
    let id = LiveId(0);
    let _ = state.receive_live(LiveEvent::Started {
        id,
        name: "sim".to_owned(),
        kind: LiveKind::Simulator,
        description: request.description(),
    });
    // The reader ends after its lines and closes the channel: that is the
    // end of the messages; one that never comes is a hang.
    loop {
        match handle.receiver().recv_timeout(crate::tests::WATCHDOG) {
            Ok(message) => {
                for event in events(id, message) {
                    let _ = state.receive_live(event);
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                panic!("the reader neither sent nor ended in the watchdog's time")
            }
        }
    }
    let report = handle.join();
    assert_eq!(report.stats.unwrap().dropped_samples, 0);
    assert_eq!(recorder.stop().result, Ok(()));
    let bytes = std::fs::read(&path).unwrap();
    let opened = crate::files::import::import_recording(
        bytes.as_slice(),
        bytes.len() as u64,
        "sim".to_owned(),
        "sim.octrec".to_owned(),
        path.clone(),
        Instant::now(),
    )
    .unwrap();
    let live = &state.sources()[0];
    assert_eq!(opened.channels.len(), live.channels.len());
    let facts = opened.recorded.as_ref().unwrap();
    assert!(facts.ended_cleanly && facts.connections == 1 && facts.lost == 0);
    for (got, want) in opened.channels.iter().zip(&live.channels) {
        assert_eq!(got.id(), want.id());
        assert_eq!(got.label(), want.label());
        assert_eq!(got.unit(), want.unit());
        // The tap is attached at the reader's first round; the recording
        // holds what was decoded from then on, to the end.
        let skipped = want.len() - got.len();
        assert!(
            skipped < want.len() / 2,
            "most of the session is in the file"
        );
        assert_eq!(got.times(), want.times().range(skipped..), "{}", got.id());
        for index in 0..got.len() {
            let (a, b) = (
                got.value(index).unwrap(),
                want.value(skipped + index).unwrap(),
            );
            assert_eq!(a, b, "{} at {index}", got.id());
        }
    }
}

/// A sink that makes what it holds durable only when the test lets it.
struct SlowDisk(std::sync::mpsc::Receiver<()>);

impl std::io::Write for SlowDisk {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Durable for SlowDisk {
    fn make_durable(&mut self) -> std::io::Result<()> {
        let _ = self.0.recv();
        Ok(())
    }
}

#[test]
fn stopping_a_recording_waits_for_no_disk_and_its_file_counts_as_recorded_until_it_is_whole() {
    let (mut live, mut state, asked) = spied(LiveKind::Serial);
    let context = egui::Context::default();
    let id = LiveId(0);
    let (release, disk) = std::sync::mpsc::channel();
    let facts = SourceInfo {
        name: "board".to_owned(),
        description: String::new(),
        version: String::new(),
        started: Timestamp::from_nanos(0),
    };
    let run = RunInfo {
        run_id: RunId::new(),
        operator: String::new(),
        device: None,
        before_record: 0,
    };
    let (recorder, _tap) = Recorder::start_writer(move || Ok(SlowDisk(disk)), facts, run);
    let path = PathBuf::from("/r/board.octrec");
    live.recordings.running.push(Active {
        source: "board".to_owned(),
        id,
        recorder,
        path: path.clone(),
        started: Instant::now(),
        shown: None,
    });
    live.poll(&mut state, &context, Instant::now());
    // The disk answers nothing: a frame that waited for it would hang here.
    let guard = crate::tests::hang_guard("the frame to go on");
    live.run(LiveCommand::StopRecording(id), &mut state, &context);
    for _ in 0..3 {
        live.poll(&mut state, &context, Instant::now());
    }
    drop(guard);
    assert_eq!(*asked.borrow(), ["stop recording"]);
    assert!(
        state.files_being_recorded().any(|file| file == path),
        "it is not whole yet"
    );
    assert!(state.notices().is_empty(), "so nothing says it is");
    // Stop pressed again, while it ends, changes nothing.
    live.run(LiveCommand::StopRecording(id), &mut state, &context);
    assert!(state.files_being_recorded().any(|file| file == path));
    release.send(()).unwrap();
    poll_until(&mut live, &mut state, "the file to be whole", |live, _| {
        live.recordings.is_empty()
    });
    assert!(!state.files_being_recorded().any(|file| file == path));
    let notice = &state.notices()[0].text;
    assert!(
        notice.starts_with("Recording of board stopped: "),
        "{notice}"
    );
}

/// A link that takes no request: its reader is ending.
struct Refusing(std::sync::mpsc::Receiver<octant_origin::ingest::LiveMessage>);

impl Link for Refusing {
    fn receiver(&self) -> &std::sync::mpsc::Receiver<octant_origin::ingest::LiveMessage> {
        &self.0
    }

    fn stop(&mut self) {}

    fn is_finished(&self) -> bool {
        false
    }

    fn join(self: Box<Self>) -> LiveReport {
        LiveReport {
            end: LiveEnd::Finished,
            stats: None,
        }
    }

    fn control(&self, _control: Control) -> Result<(), ControlFull> {
        Err(ControlFull)
    }
}

#[test]
fn a_recording_that_does_not_start_leaves_no_file_behind() {
    let folder = Folder::new("refused");
    let (mut live, mut state, _asked) = spied(LiveKind::Serial);
    live.keep_in(Kept::Recordings, folder.0.clone());
    let id = LiveId(0);
    let (_sender, receiver) = std::sync::mpsc::channel();
    live.connections = vec![connection(id, Refusing(receiver))];
    live.run(
        LiveCommand::Record(id),
        &mut state,
        &egui::Context::default(),
    );
    assert!(live.recordings.is_empty());
    let notice = &state.notices()[0].text;
    assert_eq!(
        notice,
        "The recording of board did not start: the connection is busy or ending."
    );
    assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 0);
}
