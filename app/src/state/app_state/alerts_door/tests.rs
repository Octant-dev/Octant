//! # Alerts Door Tests
//!
//! Alerts through the reducer: the same from a live source as from a file, a
//! way to an alert's time, limits set by the user, and what a workspace keeps.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/alerts_door/tests.rs` | Tests | Arturo de los Rios | 2026-12-23 |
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
//! | Uses | [`super`] (the alerts door), [`AppState`], [`WorkspaceDocument`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::alerts::{Alert, AlertId, Cause, Subject};
use crate::state::app_state::testing::live::{layout, layout_of, samples, start};
use crate::state::app_state::testing::{channel_id, open};
use crate::state::limits::LimitSet;
use crate::state::live::{LiveEvent, LiveId, LiveKind};
use crate::state::{AppState, Intent, LoadEvent, LoadId};
use crate::workspace_file::WorkspaceDocument;
use octant_origin::ingest::recording::{ChannelInfo, RecordingWriter, SourceInfo};
use octant_origin::ingest::{ChannelSamples, LiveEnd};
use octant_origin::watch::Excursion;
use octant_origin::{LimitLevel, Limits, Timestamp};
use std::fmt::Write as _;
use std::path::PathBuf;

/// Samples of a flight of 200 s at 10 Hz: warm for 3 s at 60 s and hot for 2 s
/// at 150 s, chattering as it cools.
fn flight() -> Vec<(i64, f64)> {
    let value = |step: i64| match step {
        600..630 => 35.0,
        630..640 if step % 3 == 0 => 31.0,
        1_500..1_520 => 44.0,
        1_520..1_530 => 32.0,
        _ => 20.0,
    };
    (0..2_000).map(|step| (step, value(step))).collect()
}

/// The time of the sample `step`.
fn at(step: i64) -> Timestamp {
    Timestamp::from_nanos(step * 100_000_000)
}

/// Opens the flight as the file source `name`.
fn open_file(state: &mut AppState, name: &str) {
    let mut text = "time_ms,temp\n".to_owned();
    for (step, value) in flight() {
        let _ = writeln!(text, "{},{value}", step * 100);
    }
    open(state, 1, name, &text);
}

/// Limits for `channel`: a warning above 30 and an alarm above 40.
fn limit(state: &mut AppState, channel: &str) {
    state.apply(Intent::SetChannelLimits {
        channel: channel_id(channel),
        limits: Some(LimitSet {
            warning: Limits::new(None, Some(30.0)).ok(),
            alarm: Limits::new(None, Some(40.0)).ok(),
            range: None,
            ..LimitSet::default()
        }),
    });
}

/// The state with the flight open, limited and read.
fn opened() -> AppState {
    let mut state = AppState::default();
    open_file(&mut state, "rig");
    limit(&mut state, "rig/temp");
    while state.watch_alerts() {}
    state
}

/// What was found.
fn found(state: &AppState) -> Vec<Excursion> {
    let excursion = |cause| match cause {
        Cause::Limits(_, excursion) => Some(excursion),
        Cause::Silence(..) => None,
    };
    let alerts = state.alerts().iter();
    alerts.filter_map(|alert| excursion(alert.cause)).collect()
}

/// What the alert `nth` is known by.
fn id(state: &AppState, nth: usize) -> AlertId {
    state.alerts().iter().nth(nth).unwrap().id()
}

#[test]
fn a_live_source_raises_the_alerts_its_recording_does() {
    let recorded = found(&opened());
    let levels: Vec<LimitLevel> = recorded.iter().map(|one| one.level).collect();
    assert_eq!(levels, [LimitLevel::Warning, LimitLevel::Alarm]);
    assert_eq!((recorded[0].from, recorded[0].until), (at(600), at(639)));
    for size in [1, 7, 450] {
        let mut state = AppState::default();
        start(&mut state, 1, "board");
        layout(&mut state, 1, &["temp"]);
        let mut most = 0;
        for batch in flight().chunks(size) {
            let batches = vec![ChannelSamples {
                channel: 0,
                times: batch.iter().map(|sample| at(sample.0)).collect(),
                values: batch.iter().map(|sample| sample.1).collect(),
            }];
            samples(&mut state, 1, batches);
            limit(&mut state, "board/temp");
            state.watch_alerts();
            most = most.max(state.alerts().waiting().count);
        }
        assert_eq!(found(&state), recorded, "{size} samples at a time");
        assert_eq!(most, 2, "never more than there are");
    }
}

/// What was silent, when it began and ended, and whether it is over.
fn silences(state: &AppState) -> Vec<(String, Timestamp, Timestamp, bool)> {
    let silences = state.alerts().iter().map(|alert| {
        let whose = match alert.id().subject {
            Subject::Source(_) => "all".to_owned(),
            Subject::Silent(channel) => channel.name().to_owned(),
            Subject::Limits(channel) => panic!("{channel} has no limits"),
        };
        (whose, alert.from(), alert.until(), alert.is_over())
    });
    let mut silences: Vec<_> = silences.collect();
    silences.sort_by_key(|silence| silence.1);
    silences
}

/// What a device sends: `temp` ten times a second and `alt` with it, but for
/// the second stretch.
enum Sent {
    /// Samples from one step until another, of both or of `temp` alone.
    Steps(i64, i64, bool),
    /// None had come by this step.
    Quiet(i64),
    /// The connection ends, and another one is made.
    Again,
}

/// A recording of the source `board` that has begun.
fn begun() -> RecordingWriter<Vec<u8>> {
    let mut writer = RecordingWriter::new(Vec::new()).unwrap();
    let info = SourceInfo {
        name: "board".to_owned(),
        description: "a board".to_owned(),
        version: String::new(),
        started: at(0),
    };
    writer.source(&info).unwrap();
    writer.connection(at(0)).unwrap();
    let channels = ["temp", "alt"].map(|name| ChannelInfo {
        segment: name.to_owned(),
        label: name.to_owned(),
        unit: None,
    });
    writer.layout(&channels).unwrap();
    writer
}

/// Connects the same source as `id`.
fn connect(state: &mut AppState, id: LiveId) {
    state.receive_live(LiveEvent::Started {
        id,
        name: "board".to_owned(),
        kind: LiveKind::Simulator,
        description: "a board".to_owned(),
    });
    state.receive_live(LiveEvent::Layout {
        id,
        layout: layout_of(&["temp", "alt"]),
    });
}

/// The state with the recording `bytes` open and read.
fn reopened(bytes: &[u8]) -> AppState {
    let (id, path) = (LoadId(1), PathBuf::from("/data/board.octrec"));
    let (name, file) = ("board".to_owned(), "board.octrec".to_owned());
    let mut state = AppState::default();
    state.receive(LoadEvent::Started {
        id,
        name: name.clone(),
        file: file.clone(),
        path: path.clone(),
    });
    let now = std::time::Instant::now();
    let size = bytes.len() as u64;
    let result = crate::files::import::import_recording(bytes, size, name, file, path, now);
    let result = result.map(Box::new);
    state.receive(LoadEvent::Finished { id, result });
    while state.watch_alerts() {}
    state
}

#[test]
fn a_live_source_is_silent_when_its_recording_is() {
    let sent = [
        Sent::Steps(0, 100, true),
        Sent::Steps(100, 200, false),
        Sent::Steps(200, 300, true),
        Sent::Quiet(310),
        Sent::Quiet(345),
        Sent::Again,
        Sent::Steps(900, 1_000, true),
        Sent::Steps(1_050, 1_100, true),
        Sent::Quiet(1_110),
        Sent::Quiet(1_160),
    ];
    let (mut writer, mut state) = (begun(), AppState::default());
    let mut live = LiveId(1);
    connect(&mut state, live);
    for what in sent {
        match what {
            Sent::Steps(from, until, both) => {
                let times: Vec<Timestamp> = (from..until).map(at).collect();
                let values = vec![1.0; times.len()];
                for channel in 0..=usize::from(both) {
                    writer.samples(channel, &times, &values).unwrap();
                }
                for times in times.chunks(7) {
                    let batch = |channel| ChannelSamples {
                        channel,
                        times: times.to_vec(),
                        values: vec![1.0; times.len()],
                    };
                    let batches = (0..=usize::from(both)).map(batch).collect();
                    state.receive_live(LiveEvent::Samples { id: live, batches });
                    state.watch_alerts();
                }
            }
            Sent::Quiet(until) => {
                writer.quiet(at(until)).unwrap();
                let until = at(until);
                state.receive_live(LiveEvent::Quiet { id: live, until });
                state.watch_alerts();
            }
            Sent::Again => {
                writer.connection(at(800)).unwrap();
                let end = LiveEnd::Stopped;
                state.receive_live(LiveEvent::Ended { id: live, end });
                live = LiveId(2);
                connect(&mut state, live);
                state.watch_alerts();
            }
        }
    }
    let expected = [
        ("alt".to_owned(), at(99), at(200), true),
        ("all".to_owned(), at(299), at(345), true),
        ("all".to_owned(), at(999), at(1_050), true),
        ("all".to_owned(), at(1_099), at(1_160), false),
    ];
    assert_eq!(silences(&state), expected);
    assert_eq!(
        state.sources().len(),
        1,
        "the second connection continues it"
    );

    let mut opened = reopened(&writer.finish().unwrap());
    assert_eq!(silences(&opened), expected);

    // The last one goes on past the end of the data: what is shown for it is
    // the end.
    let last = opened.alerts().iter().max_by_key(Alert::from).unwrap();
    let last = last.id();
    opened.apply(Intent::GoToAlert(last));
    let shown = opened.time().unwrap().visible().clone();
    assert_eq!(*shown.end(), at(1_099));
    assert!(shown.end().duration_since(*shown.start()).as_secs() <= 11);
}

#[test]
fn going_to_an_alert_shows_its_time_and_all_of_it() {
    let mut state = opened();
    let shown = |state: &AppState| state.time().unwrap().visible().clone();
    // Ten seconds are shown, elsewhere: as many are, with the alert in them.
    state.apply(Intent::SetVisibleRange(at(0)..=at(100)));
    let second = id(&state, 1);
    state.apply(Intent::GoToAlert(second.clone()));
    let range = shown(&state);
    assert_eq!(range.end().duration_since(*range.start()).as_secs(), 10);
    assert!(range.contains(&at(1_500)) && range.contains(&at(1_529)));
    // Half a second is too little for it.
    state.apply(Intent::SetVisibleRange(at(0)..=at(5)));
    state.apply(Intent::GoToAlert(second.clone()));
    let range = shown(&state);
    assert!(range.contains(&at(1_500)) && range.contains(&at(1_529)));
    // All of the flight is shown, and the alert in it: from nearer, until its
    // 2.9 seconds are a tenth of what is shown.
    let whole = state.time().unwrap().extent().clone();
    state.apply(Intent::SetVisibleRange(whole));
    for _ in 0..2 {
        state.apply(Intent::GoToAlert(second.clone()));
        let range = shown(&state);
        assert!(range.contains(&at(1_500)) && range.contains(&at(1_529)));
        assert_eq!(
            range.end().duration_since(*range.start()).as_millis(),
            29_000
        );
    }
    // A source that was moved is shown where it is now.
    state.apply(Intent::SetOffset {
        source: "rig".to_owned(),
        offset_ns: 30_000_000_000,
    });
    state.apply(Intent::GoToAlert(second));
    assert!(shown(&state).contains(&at(1_800)));
}

#[test]
fn a_workspace_keeps_which_alerts_were_acknowledged() {
    let mut state = opened();
    let first = id(&state, 0);
    state.apply(Intent::AcknowledgeAlert(first));
    let json = WorkspaceDocument::capture(&state).to_json();
    let document = WorkspaceDocument::from_json(&json).unwrap();
    let mut again = AppState::default();
    again.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/data/rig.octant"),
        document: Box::new(document),
    });
    open_file(&mut again, "rig");
    while again.watch_alerts() {}
    let seen: Vec<bool> = again.alerts().iter().map(|one| one.acknowledged).collect();
    assert_eq!(seen, [true, false], "{json}");
    // Those of what was silent, each by its own key.
    let silent = |subject| AlertId {
        subject,
        from: at(9),
    };
    let ids = [
        silent(Subject::Source("rig".into())),
        silent(Subject::Silent(channel_id("rig/temp"))),
    ];
    let mut document = WorkspaceDocument::capture(&state);
    let ids = ids.map(|id| (id, LimitLevel::Warning));
    document.acknowledged.extend(ids);
    let json = document.to_json();
    for key in [
        "\"channel\": \"rig/temp\"",
        "\"source\": \"rig\"",
        "\"silent\": \"rig/temp\"",
    ] {
        assert!(json.contains(key), "{key} in {json}");
    }
    let read = WorkspaceDocument::from_json(&json).unwrap();
    assert_eq!(read.acknowledged, document.acknowledged);
    // None written for a workspace without, and none needed in an older file.
    let without = WorkspaceDocument::capture(&opened()).to_json();
    assert!(!without.contains("acknowledged"), "{without}");
    assert!(WorkspaceDocument::from_json(&without)
        .unwrap()
        .acknowledged
        .is_empty());
}
