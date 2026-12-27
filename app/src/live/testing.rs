//! # Live Testing
//!
//! A live runtime for the tests of its parts: with a scripted reader, a reader
//! that only notes what it is asked, or the real simulator writing to a folder
//! of the test's.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/live/testing.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`rig`], [`Rig`], [`Fake`] | fn, structs | one connection whose queue the test fills and whose end it decides |
//! | [`Panicked`] | struct | a reader whose thread panicked |
//! | [`spied`], [`Spy`] | fn, struct | one connection that keeps what it was asked, in words |
//! | [`simulated`], [`endless_simulator`] | fn | a simulator connected, its first samples in |
//! | [`poll_until`] | fn | polls until something holds; fails after the watchdog |
//! | [`recordings_in`] | fn | the recordings of a folder, read |
//! | [`arrival`], [`one_sample`], [`layout`], [`kept`], [`secs`] | fn | messages and times |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::Live`]; [`crate::tests`] |
//! | Used by | the tests of the live module |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::folders::Kept;
use super::link::{Connection, Link};
use super::tracker::Tracker;
use super::{ConnectRequest, Live};
use crate::requests::LiveCommand;
use crate::state::app_state::testing::live::layout_of;
use crate::state::{AppState, LiveEvent, LiveId, LiveKind};
use crate::tests::{wait_until, Folder};
use eframe::egui;
use octant_origin::ingest::{
    ChannelSamples, Control, ControlFull, LiveEnd, LiveMessage, LiveReport, LiveStats,
};
use octant_origin::Timestamp;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

impl Live {
    /// Makes what `kept` names go in `folder`.
    pub(crate) fn keep_in(&mut self, kept: Kept, folder: std::path::PathBuf) {
        self.folders.give(kept, folder);
    }

    /// Returns how many connections are open (their threads not yet joined).
    pub(crate) fn open(&self) -> usize {
        self.connections.len()
    }
}

/// Returns the connection `id` read by `link`, with nothing else known of it.
pub(super) fn connection(id: LiveId, link: impl Link + 'static) -> Connection {
    Connection {
        id,
        link: Box::new(link),
        tracker: Tracker::default(),
        description: String::new(),
        device: None,
        device_file: None,
        continues: None,
    }
}

/// Connects the endless simulator to a runtime whose recordings go in a folder
/// of the test `name`, and returns them once its first samples are in.
pub(super) fn simulated(name: &str) -> (Folder, Live, AppState, egui::Context) {
    let folder = Folder::new(name);
    let context = egui::Context::default();
    let mut state = AppState::default();
    let mut live = Live::default();
    live.keep_in(Kept::Recordings, folder.0.clone());
    live.run(
        LiveCommand::Connect(endless_simulator()),
        &mut state,
        &context,
    );
    poll_until(&mut live, &mut state, "the first samples", |_, state| {
        state.has_source_named("sim")
    });
    (folder, live, state, context)
}

/// A simulator that never ends, at 1 kHz, three channels.
pub(super) fn endless_simulator() -> ConnectRequest {
    ConnectRequest::Simulator {
        rate_hz: 1_000,
        channels: 3,
        line_limit: None,
    }
}

/// Polls `live` until `ready` holds; fails after the watchdog, naming
/// `what` and how many sources and connections there were.
pub(super) fn poll_until(
    live: &mut Live,
    state: &mut AppState,
    what: &str,
    ready: impl Fn(&Live, &AppState) -> bool,
) {
    let context = egui::Context::default();
    wait_until(what, || {
        if ready(live, state) {
            return Ok(());
        }
        live.poll(state, &context, Instant::now());
        Err(format!(
            "{} sources, {} connections open",
            state.sources().len(),
            live.open()
        ))
    });
}

/// The recordings in `folder`, read.
pub(super) fn recordings_in(
    folder: &std::path::Path,
) -> Vec<octant_origin::ingest::recording::Recording> {
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    files.sort();
    files
        .iter()
        .map(|path| {
            octant_origin::ingest::recording::read_recording(std::fs::File::open(path).unwrap())
                .unwrap()
        })
        .collect()
}

/// A connection whose queue the test fills and whose end it decides.
pub(super) struct Fake {
    pub(super) receiver: Receiver<LiveMessage>,
    pub(super) stops: Rc<Cell<u32>>,
    pub(super) finished: Rc<Cell<bool>>,
    /// A message queued, and the link reported finished, the first time
    /// `is_finished` is asked: a thread that finishes during the frame,
    /// right after it queued its last batch.
    pub(super) last: RefCell<Option<(Sender<LiveMessage>, LiveMessage)>>,
}

impl Link for Fake {
    fn receiver(&self) -> &Receiver<LiveMessage> {
        &self.receiver
    }

    fn stop(&mut self) {
        self.stops.set(self.stops.get() + 1);
    }

    fn is_finished(&self) -> bool {
        if let Some((sender, message)) = self.last.borrow_mut().take() {
            sender.send(message).unwrap();
            return true;
        }
        self.finished.get()
    }

    fn join(self: Box<Self>) -> LiveReport {
        LiveReport {
            end: LiveEnd::Finished,
            stats: Some(LiveStats::default()),
        }
    }
}

/// A link whose reader thread panicked: finished, nothing more queued,
/// and no counters in its report.
pub(super) struct Panicked {
    pub(super) receiver: Receiver<LiveMessage>,
}

impl Link for Panicked {
    fn receiver(&self) -> &Receiver<LiveMessage> {
        &self.receiver
    }

    fn stop(&mut self) {}

    fn is_finished(&self) -> bool {
        true
    }

    fn join(self: Box<Self>) -> LiveReport {
        LiveReport {
            end: LiveEnd::Failed("the reader thread panicked".to_owned()),
            stats: None,
        }
    }
}

pub(super) struct Rig {
    pub(super) live: Live,
    pub(super) state: AppState,
    pub(super) sender: Sender<LiveMessage>,
    pub(super) stops: Rc<Cell<u32>>,
    pub(super) finished: Rc<Cell<bool>>,
    pub(super) context: egui::Context,
}

/// A live runtime with one fake connection (id 0) whose state knows it.
pub(super) fn rig() -> Rig {
    let (sender, receiver) = channel();
    let stops = Rc::new(Cell::new(0));
    let finished = Rc::new(Cell::new(false));
    let mut state = AppState::default();
    let _ = state.receive_live(LiveEvent::Started {
        id: LiveId(0),
        name: "sim".to_owned(),
        kind: LiveKind::Simulator,
        description: "the simulator".to_owned(),
    });
    let mut live = Live::default();
    live.connections.push(connection(
        LiveId(0),
        Fake {
            receiver,
            stops: Rc::clone(&stops),
            finished: Rc::clone(&finished),
            last: RefCell::new(None),
        },
    ));
    live.next_id = 1;
    Rig {
        live,
        state,
        sender,
        stops,
        finished,
        context: egui::Context::default(),
    }
}

pub(super) fn layout() -> LiveMessage {
    layout_message(&["a"])
}

/// The layout of channels called `names`, with no units.
pub(super) fn layout_message<S: AsRef<str>>(names: &[S]) -> LiveMessage {
    LiveMessage::Layout(layout_of(names))
}

pub(super) fn one_sample(n: i64) -> LiveMessage {
    LiveMessage::Samples {
        channels: vec![ChannelSamples {
            channel: 0,
            times: vec![Timestamp::from_nanos(n)],
            values: vec![1.0],
        }],
        stats: LiveStats::default(),
    }
}

pub(super) fn kept(state: &AppState) -> usize {
    state.sources().first().map_or(0, |source| source.rows)
}

/// A link that only keeps what it was asked: its controls, in words.
pub(super) struct Spy {
    pub(super) receiver: Receiver<LiveMessage>,
    pub(super) asked: Rc<RefCell<Vec<String>>>,
}

impl Link for Spy {
    fn receiver(&self) -> &Receiver<LiveMessage> {
        &self.receiver
    }

    fn stop(&mut self) {}

    fn is_finished(&self) -> bool {
        false
    }

    fn join(self: Box<Self>) -> LiveReport {
        LiveReport {
            end: LiveEnd::Finished,
            stats: Some(LiveStats::default()),
        }
    }

    fn control(&self, control: Control) -> Result<(), ControlFull> {
        self.asked.borrow_mut().push(match control {
            Control::Raw(Some(_)) => "raw open".to_owned(),
            Control::Raw(None) => "raw close".to_owned(),
            Control::Send(bytes) => format!("send {bytes:?}"),
            Control::Record(_) => "record".to_owned(),
            Control::StopRecording => "stop recording".to_owned(),
            Control::Release => "release".to_owned(),
        });
        Ok(())
    }
}

/// A live runtime with one spy connection (id 0) of the given kind whose
/// source exists, and what the spy is asked.
pub(super) fn spied(kind: LiveKind) -> (Live, AppState, Rc<RefCell<Vec<String>>>) {
    let (_sender, receiver) = channel();
    let asked = Rc::new(RefCell::new(Vec::new()));
    let mut state = AppState::default();
    let id = LiveId(0);
    let _ = state.receive_live(LiveEvent::Started {
        id,
        name: "board".to_owned(),
        kind,
        description: "a board".to_owned(),
    });
    let _ = state.receive_live(LiveEvent::Layout {
        id,
        layout: layout_of(&["a"]),
    });
    let _ = state.receive_live(LiveEvent::Samples {
        id,
        batches: vec![ChannelSamples {
            channel: 0,
            times: vec![Timestamp::from_nanos(1)],
            values: vec![1.0],
        }],
    });
    let mut live = Live::default();
    live.connections.push(connection(
        LiveId(0),
        Spy {
            receiver,
            asked: Rc::clone(&asked),
        },
    ));
    (live, state, asked)
}

/// A batch of `lines` samples whose times start at `from` nanoseconds and
/// are `step` apart, in one channel.
pub(super) fn arrival(from: i64, lines: i64, step: i64) -> Vec<ChannelSamples> {
    vec![ChannelSamples {
        channel: 0,
        times: (0..lines)
            .map(|n| Timestamp::from_nanos(from + n * step))
            .collect(),
        values: vec![0.0; usize::try_from(lines).unwrap()],
    }]
}

pub(super) fn secs(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds)
}
