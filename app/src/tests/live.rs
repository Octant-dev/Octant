//! # Live Tests
//!
//! What the tests of live sources share. They connect through the real shell
//! with the real reader threads, the simulator and UDP sockets of this machine.
//! Counts and values are exact; the only timing is a watchdog on each wait.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/live.rs` | Tests | Arturo de los Rios | 2026-11-21 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`connect_id`], `connect` | fn | connects as the form's button does |
//! | [`udp_with`], [`device_of`] | fn | a UDP connection and its device file |
//! | [`first_line_over_udp`], [`send_acked`] | fn | lines from a socket, each until it shows |
//! | [`live_source`], `values_of`, `distinct_values`, [`distinct_times`] | fn | what has arrived |
//! | `inject`, `health` | fn | a live source with no thread, given as events |
//! | [`stop_recording`], [`wait_for_recording_file`] | fn | the file of a recording |
//! | `hover_along`, `settle` | fn | the pointer over a row; frames until something is so |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | the harness of [`crate::tests`]; [`simulated_value`] |
//! | Used by | the test files beside this one, and the tests of scenes and of simulated flights |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod add_menu;
mod connection;
mod devices;
mod follow;
mod form;
mod hover;
mod recording;
mod rows;
mod tcp;
mod udp;

use super::{
    drop_files, fixture, headless, headless_choosing, headless_choosing_every, headless_with,
    step_until, wait_for_loads, wait_until, BlankScreenshots, REAL_STEP,
};
use crate::app::OctantApp;
use crate::devices::folder::DeviceEntry;
use crate::live::{ConnectRequest, DeviceRef};
use crate::requests::LiveCommand;
use crate::state::app_state::testing::live::{layout_of, live_source_by_hand};
use crate::state::{
    Intent, LinkHealth, LinkState, LiveEvent, LiveId, LiveKind, NoticeLevel, Source,
};
use crate::ui::regions::connect::settings::UDP_NOTE;
use crate::ui::regions::connect::{
    CONNECT_BUTTON, FORM_CANCEL, FORM_CONNECT, SIMULATOR_CHOICE, UDP_CHOICE,
};
use crate::ui::regions::record::{RECORD_BUTTON, STOP_RECORDING_BUTTON};
use crate::ui::regions::source_explorer::add_menu::{
    ADD_BUTTON, MENU_CONNECT, MENU_OPEN, MENU_WIDTH,
};
use crate::ui::regions::source_explorer::header::{DISCONNECTED_TEXT, DISCONNECT_BUTTON};
use crate::worker::Listing;
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};
use octant_origin::ingest::simulator::simulated_value;
use octant_origin::ingest::{ChannelSamples, HostTime, TimeSource, TimeUnit};
use octant_origin::{Channel, ChannelId, Timestamp, Value};
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Connects through the runtime, as the form's button does.
fn connect(harness: &mut Harness<'_, OctantApp>, request: ConnectRequest) {
    let context = harness.ctx.clone();
    harness
        .state_mut()
        .run_live(LiveCommand::Connect(request), &context);
}

/// A UDP connection on `address`, host time, no device file.
fn udp_on(address: SocketAddr) -> ConnectRequest {
    udp_with(address, TimeSource::Host, None)
}

/// Lines whose first column is a time in milliseconds.
pub(super) const BY_MILLISECONDS: TimeSource = TimeSource::Column(TimeUnit::Milliseconds);

/// A UDP connection on `bind` whose lines are timed by `time`, their channels
/// named by `device`.
pub(super) fn udp_with(
    bind: SocketAddr,
    time: TimeSource,
    device: Option<&Arc<DeviceRef>>,
) -> ConnectRequest {
    ConnectRequest::Udp {
        bind,
        time,
        device: device.map(Arc::clone),
        host_time: HostTime::default(),
    }
}

/// Sends `line(tick)` from `sender` to `address` until the connection shows
/// its source, and returns true; returns false when the connection ended
/// instead, which is a failed bind: another test took the port the system had
/// just freed.
fn send_until_source(
    harness: &mut Harness<'_, OctantApp>,
    sender: &UdpSocket,
    address: SocketAddr,
    mut line: impl FnMut(u32) -> Vec<u8>,
) -> bool {
    let mut tick = 0_u32;
    let mut bound = true;
    wait_until("the first line over UDP", || {
        tick += 1;
        sender.send_to(&line(tick), address).unwrap();
        std::thread::sleep(Duration::from_millis(10));
        harness.step();
        if live_source(harness.state()).is_some() {
            return Ok(());
        }
        if harness.state().live_open() == 0 {
            bound = false;
            return Ok(());
        }
        Err(format!("{tick} sends to {address}, no source yet"))
    });
    bound
}

/// Connects through the runtime and returns the id the connection took: the
/// one the state knows after the connect that it did not know before. A
/// connect whose bind fails still takes an id, so a test never names one by
/// number once a retry can have happened.
pub(super) fn connect_id(harness: &mut Harness<'_, OctantApp>, request: ConnectRequest) -> LiveId {
    let known = |app: &OctantApp| -> Vec<u64> {
        (0..64)
            .filter(|n| app.state.live_known(LiveId(*n)))
            .collect()
    };
    let before = known(harness.state());
    connect(harness, request);
    let after = known(harness.state());
    let new: Vec<u64> = after.into_iter().filter(|n| !before.contains(n)).collect();
    assert_eq!(new.len(), 1, "one connect, one new connection: {new:?}");
    LiveId(new[0])
}

/// Connects a UDP source on a port the system has just freed and sends
/// `line(tick)` from `sender` until the source shows its first line; returns
/// the address it listens on and the id of the connection that bound. When
/// another test takes the port before the reader binds it the connection ends
/// with no source, and the connection is made again on a fresh port.
pub(super) fn first_line_over_udp(
    harness: &mut Harness<'_, OctantApp>,
    sender: &UdpSocket,
    request: impl Fn(SocketAddr) -> ConnectRequest,
    line: impl FnMut(u32) -> Vec<u8>,
) -> (SocketAddr, LiveId) {
    first_line_over_udp_from(harness, sender, None, request, line)
}

/// [`first_line_over_udp`] with the first address to try given: a test that
/// holds that port makes the first connect fail, so the retry is exercised.
fn first_line_over_udp_from(
    harness: &mut Harness<'_, OctantApp>,
    sender: &UdpSocket,
    first: Option<SocketAddr>,
    request: impl Fn(SocketAddr) -> ConnectRequest,
    mut line: impl FnMut(u32) -> Vec<u8>,
) -> (SocketAddr, LiveId) {
    let mut first = first;
    for _ in 0..20 {
        let address = first.take().unwrap_or_else(free_loopback);
        let noticed: Vec<u64> = harness
            .state()
            .state
            .notices()
            .iter()
            .map(|notice| notice.id)
            .collect();
        let id = connect_id(harness, request(address));
        if send_until_source(harness, sender, address, &mut line) {
            return (address, id);
        }
        // The failed bind left its notice: a test that counts notices must
        // not count it.
        let left: Vec<u64> = harness
            .state()
            .state
            .notices()
            .iter()
            .map(|notice| notice.id)
            .filter(|id| !noticed.contains(id))
            .collect();
        for notice in left {
            harness
                .state_mut()
                .state
                .apply(Intent::DismissNotice(notice));
        }
    }
    panic!("twenty ports in a row were taken before the reader could bind them");
}

pub(super) fn live_source(app: &OctantApp) -> Option<&Source> {
    app.state.sources().iter().find(|source| source.is_live())
}

/// Sends `line` from `sender` to `address` until the app shows it arrived:
/// until `progress` (a count the line makes grow) is above what it was before
/// the first send. UDP may drop a datagram, and does on a loaded machine; a
/// line is sent again only while nothing shows it arrived, so what the app
/// holds afterwards is one copy of each line, in order, whatever was lost.
pub(super) fn send_acked(
    harness: &mut Harness<'_, OctantApp>,
    sender: &UdpSocket,
    address: SocketAddr,
    line: &[u8],
    what: &str,
    progress: impl Fn(&OctantApp) -> usize,
) {
    let before = progress(harness.state());
    wait_until(what, || {
        sender.send_to(line, address).unwrap();
        // Quiet window: the line is sent again only after the count has stayed
        // flat for this long with the app stepping, so a slow reader is waited
        // for. A line that came twice is still possible: tests check the
        // distinct lines (`distinct_times`, or `distinct_values` across a
        // device restart), never a raw count.
        let quiet = Instant::now();
        while quiet.elapsed() < SEND_QUIET {
            std::thread::sleep(Duration::from_millis(2));
            harness.step();
            if progress(harness.state()) > before {
                return Ok(());
            }
        }
        Err(format!(
            "{} after {before}: {what}",
            progress(harness.state())
        ))
    });
}

/// How long [`send_acked`] waits for a line to show before it sends it again.
const SEND_QUIET: Duration = Duration::from_millis(250);

/// Returns the numeric values of `channel` in arrival order.
fn values_of(channel: &Channel) -> Vec<f64> {
    (0..channel.len())
        .filter_map(|index| match channel.value(index) {
            Some(Value::Float(value)) => Some(value),
            _ => None,
        })
        .collect()
}

/// Returns the distinct numeric values of `channel`, ascending: a line that
/// arrived twice has one value. Fits lines whose values differ, whatever
/// their times.
fn distinct_values(channel: &Channel) -> Vec<f64> {
    let mut values = values_of(channel);
    values.sort_by(f64::total_cmp);
    values.dedup();
    values
}

/// Returns how many distinct times `channel` holds: a line that arrived twice
/// has one time. It fits only lines whose times differ, so not lines across a
/// device restart, where the line after the reset can take the time of the
/// one before it; count those by their values ([`distinct_values`]).
pub(super) fn distinct_times(channel: &Channel) -> usize {
    let mut times = channel.times().to_vec();
    times.dedup();
    times.len()
}

fn simulator(lines: Option<u64>) -> ConnectRequest {
    ConnectRequest::Simulator {
        rate_hz: 20_000,
        channels: 4,
        line_limit: lines,
    }
}

/// A loopback address on a port the system has just given out and freed.
pub(super) fn free_loopback() -> SocketAddr {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    socket.local_addr().unwrap()
}

/// The text field named `label` (its caption has the same words).
fn field<'a>(harness: &'a Harness<'_, OctantApp>, label: &'a str) -> Node<'a> {
    harness.get_by_role_and_label(egui::accesskit::Role::TextInput, label)
}

/// Moves the pointer along the Sources row at height `y` until a label that
/// contains `text` shows, or fails.
fn hover_along(harness: &mut Harness<'_, OctantApp>, y: f32, text: &str) {
    for x in (20_i16..=300).step_by(20) {
        harness.hover_at(egui::pos2(f32::from(x), y));
        harness.run_steps(6);
        if harness.query_by_label_contains(text).is_some() {
            return;
        }
    }
    panic!("no tooltip with {text:?} along the row");
}

/// Gives the state a live source named after `base` with `lines` lines of one
/// channel at 100 Hz, as events, its link as `health` says.
fn inject(
    harness: &mut Harness<'_, OctantApp>,
    id: u64,
    base: &str,
    lines: i64,
    health: LinkHealth,
) {
    const START: i64 = 1_780_000_000_000_000_000;
    let state = &mut harness.state_mut().state;
    let id = LiveId(id);
    let samples = ChannelSamples {
        channel: 0,
        times: (0..lines)
            .map(|line| Timestamp::from_nanos(START + line * 10_000_000))
            .collect(),
        values: (0..lines).map(|line| (line % 50) as f64).collect(),
    };
    live_source_by_hand(
        state,
        id,
        base,
        (LiveKind::Simulator, "the simulator, 100 Hz, 1 channels"),
        layout_of(&["temperature"]),
        vec![samples],
    );
    let _ = state.receive_live(LiveEvent::Link { id, health });
}

/// A link in `state` at `rate` samples a second.
fn health(state: LinkState, rate: f64) -> LinkHealth {
    LinkHealth { state, rate }
}

/// Steps until `done` holds, then two frames more.
fn settle(harness: &mut Harness<'_, OctantApp>, what: &str, done: impl Fn(&OctantApp) -> bool) {
    step_until(harness, what, done);
    harness.run_steps(2);
}

/// A device file's text: a lines device of two named channels, one with a
/// label and a unit, read from UDP (no partial first line).
const DEVICE_TEXT: &str = r#"
octant-device = 1
name = "Test board"

[framing]
skip_first_partial = false

[lines]
channels = [
  { name = "seq" },
  { name = "lat", label = "Latency", unit = "ns" },
]
"#;

/// An entry of the devices list for `text`, as if it were the file `file`.
pub(super) fn device_entry(file: &str, text: &str) -> DeviceEntry {
    DeviceEntry::of(Path::new(file), text.to_owned())
}

/// What a connection with the device file `text` is given, as if the file were
/// called `file`.
pub(super) fn device_of(file: &str, text: &str) -> Arc<DeviceRef> {
    let entry = device_entry(file, text);
    Arc::new(DeviceRef {
        file: entry.file,
        device: entry.device.unwrap(),
        text: entry.text,
    })
}

/// Stops the recording of the connection `id` and waits until the app says
/// where its file is, which it does once the file is whole.
pub(super) fn stop_recording(harness: &mut Harness<'_, OctantApp>, id: LiveId) {
    let context = harness.ctx.clone();
    harness
        .state_mut()
        .run_live(LiveCommand::StopRecording(id), &context);
    step_until(harness, "the notice of the file", |app| {
        app.state
            .notices()
            .iter()
            .any(|notice| notice.level == NoticeLevel::Info && notice.text.contains(".octrec"))
    });
}

/// Waits until the folder holds a recording file and returns it.
pub(super) fn wait_for_recording_file(
    harness: &mut Harness<'_, OctantApp>,
    folder: &Path,
) -> PathBuf {
    let find = || {
        std::fs::read_dir(folder)
            .ok()?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "octrec")
            })
    };
    step_until(harness, "the recording file", |_| find().is_some());
    find().unwrap()
}

/// A device file with a state, an on/off and a number with a warning limit,
/// the first column of a line being device time in milliseconds.
const TYPED_DEVICE_TEXT: &str = r#"
octant-device = 1
name = "Typed board"

[framing]
skip_first_partial = false

[lines]
time = { column = 0, unit = "ms" }
channels = [
  { name = "mode", kind = "state", states = ["IDLE", "MASKED", "BUSY"] },
  { name = "btn", kind = "boolean" },
  { name = "lat", unit = "ns", limits = { warning = { high = 5000 } } },
]
"#;
