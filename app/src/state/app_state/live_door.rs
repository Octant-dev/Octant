//! # Live door
//!
//! [`AppState::receive_live`]: the state's third door, for what live connections
//! deliver. This file holds the connections and hands each event to the part it
//! is about: `layout` (the channels), `samples` (the data), `follow` (the window
//! that moves with the newest) and `memory` (what each channel may keep). See
//! [`crate::state::live`] for the events.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/live_door.rs` | State | Arturo de los Rios | 2026-11-21 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`AppState::receive_live`] | fn | applies one [`LiveEvent`] and says whether the connection must stop |
//! | [`AppState::live_known`], [`AppState::live_layout_known`] | fn | whether a connection is open as far as the state knows, and whether its layout is known (for a continuing connection: checked) |
//! | [`AppState::pending_connections`] | fn | the connections with no source yet (nothing has arrived): id, reserved name, description, whether the layout is known |
//! | [`LiveState`] | struct | the open connections, and a window a test may fix |
//!
//! ## What each event does
//!
//! | Event | Effect |
//! |---|---|
//! | `Started` | the name is reserved: the name asked for when a disconnected live source of the same kind has it, which the connection then continues (that source is connected again, back to connecting, its earlier counters kept apart), else the first free one starting with it |
//! | `Layout` | the units come with the names, and the channels get them; for a connection that continues a source, the names must be that source's channels in order, or either side is only named from data (`ch1`, ...), then the source is named by the real names; else the source gets back what it was (disconnected, its link, latest connection, transport, device file and counters) and the connection gets a name of its own, with a notice; the channel names are kept; more than [`MAX_LIVE_CHANNELS`](crate::state::live::MAX_LIVE_CHANNELS) (256) names, or more channels than a workspace can hold, refuses the connection with a notice and [`LiveReply::Stop`] |
//! | `Samples` (first) | the source is made, with a float channel `<name>/<column>` for each name, the samples appended, and added by the path of a file: colors, plots, time window |
//! | `Samples` (later) | each channel appends in place; a batch earlier than the channel's last is refused and counted; nothing is trimmed here; the shared extent grows to the newest sample (the staged trim recomputes it) |
//! | `Relabel` | channels that were named from data take the names and units of a late header; ids, colors and plots stay |
//! | `Health` | the counters are kept on the source |
//! | `Run` | the source of that connection holds the run its recording began (id, operator, device file, samples before recording); `live_decoded_samples` tells how many the interface had counted |
//! | `EventMarked` | the recorder took a mark: it is an event of the source's run, as recorded |
//! | `Link` | the app's measure of the link (state and rate) is kept on the source, unless it has ended |
//! | `Ended` | the connection goes; the source stays, disconnected; a failure says why in a notice; a connection that ends before its layout gives back the source it was to continue, as `Layout` does for other channels, and a failure of it says it could not start |
//! | `Refused` | a notice says the connection could not start |
//!
//! An event for a connection the state does not know, or that comes before
//! the connection's `Started` or `Layout`, changes nothing.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`LiveEvent`] and friends from [`crate::state::live`]; the parts; `AppState`'s private fields (this is a child module) |
//! | Used by | [`crate::live`] (hands it the events), the tests |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod follow;
mod layout;
mod memory;
mod samples;

use super::AppState;
use crate::state::live::{
    sum_stats, LinkHealth, LinkState, LiveEvent, LiveFacts, LiveId, LiveKind, LiveReply, Pending,
    DEFAULT_LIVE_MIB, FIXED_CEILING_MIB, LIVE_MEMORY_BUDGET,
};
use crate::state::{NoticeLevel, Source};
use octant_origin::ingest::{Layout, LiveEnd, LiveStats};

/// A connection the state knows: its reserved name and what it has learned.
#[derive(Debug)]
struct Connection {
    /// The connection.
    id: LiveId,
    /// The source's name, reserved from `Started`.
    name: String,
    /// The kind of transport.
    kind: LiveKind,
    /// The transport in words.
    description: String,
    /// Its channels, once they are known.
    layout: Option<Layout>,
    /// The position of its source in the state's sources, once it exists; at
    /// once for a connection that continues a disconnected source.
    source: Option<usize>,
    /// For a connection that continues a disconnected source until its
    /// layout is checked: what the source was before it took it on.
    continuing: Option<Continued>,
    /// The counters the source had when this connection began: zero for the
    /// first connection of a source, the earlier ones' sum after a reconnect.
    earlier: LiveStats,
    /// The device file it reads: the device's name and the file's.
    device: Option<(String, String)>,
    /// Whether the user was told that the device clock is far off, so that it
    /// is said once for a connection.
    drift_warned: bool,
    /// Whether samples of it have come: the first put the budget the user has
    /// chosen in force.
    delivered: bool,
}

/// What a disconnected source was before a connection took it on: what it
/// gets back if the connection's layout is not its channels, or the
/// connection ends before its layout.
#[derive(Debug)]
struct Continued {
    /// How the source's link stood.
    link: LinkHealth,
    /// The source's latest connection.
    id: LiveId,
    /// The transport in words.
    description: String,
    /// The device file it was read as.
    device: Option<(String, String)>,
}

/// The live connections, and the window a test may fix.
#[derive(Debug)]
pub(super) struct LiveState {
    /// The open connections, in the order they started.
    connections: Vec<Connection>,
    /// The memory the live channels share, in bytes: what the user had chosen
    /// when a connection last delivered its first samples.
    budget: usize,
    /// The budget the user has chosen, in MiB: in force once the next
    /// connection delivers samples.
    chosen_mib: u64,
    /// The most the user may choose, in MiB.
    ceiling_mib: u64,
    /// A window set by a test that cannot make as many samples as the
    /// budget allows; the shared budget decides when it is `None`.
    window_override: Option<usize>,
}

impl Default for LiveState {
    /// No connections, the default budget (1 GiB) chosen and in force, and
    /// the ceiling a machine of unknown memory has.
    fn default() -> Self {
        Self {
            connections: Vec::new(),
            budget: LIVE_MEMORY_BUDGET,
            chosen_mib: DEFAULT_LIVE_MIB,
            ceiling_mib: FIXED_CEILING_MIB,
            window_override: None,
        }
    }
}

impl LiveState {
    /// Returns whether `name` is reserved by a connection.
    pub(super) fn reserves(&self, name: &str) -> bool {
        self.connections
            .iter()
            .any(|connection| connection.name == name)
    }

    /// Notes that the source at `index` was removed: the sources after it
    /// moved one place up.
    pub(super) fn source_removed(&mut self, index: usize) {
        for connection in &mut self.connections {
            connection.source = match connection.source {
                Some(at) if at == index => None,
                Some(at) if at > index => Some(at - 1),
                other => other,
            };
        }
    }

    /// Forgets every connection (a workspace opened).
    pub(super) fn clear(&mut self) {
        self.connections.clear();
    }
}

impl AppState {
    /// Returns the connections that have started and have no source yet, in
    /// the order they started: nothing has arrived on them, so the Sources
    /// panel would otherwise show nothing of them.
    pub(crate) fn pending_connections(&self) -> impl Iterator<Item = Pending<'_>> {
        self.live
            .connections
            .iter()
            .filter(|connection| connection.source.is_none())
            .map(|connection| Pending {
                id: connection.id,
                name: &connection.name,
                description: &connection.description,
                layout_known: connection.layout.is_some(),
            })
    }

    /// Returns what a device file is written from for the live source whose
    /// latest connection is `id`: its channels as they are now, the sender a
    /// UDP source accepted, and the device file it is read as.
    pub(crate) fn live_facts(&self, id: LiveId) -> Option<LiveFacts> {
        let source = self
            .sources
            .iter()
            .find(|source| source.live_info().is_some_and(|info| info.id == id))?;
        let info = source.live_info()?;
        let channels = source
            .channels
            .iter()
            .map(|channel| {
                let id = channel.id().as_str();
                let segment = id.split_once('/').map_or(id, |(_, segment)| segment);
                (
                    segment.to_owned(),
                    channel.label().to_owned(),
                    channel.unit().map(str::to_owned),
                )
            })
            .collect();
        Some(LiveFacts {
            channels,
            sender: info.stats.sender.map(|sender| sender.ip()),
            device: info.device.clone(),
        })
    }

    /// Returns whether the state knows the connection `id` as open.
    pub(crate) fn live_known(&self, id: LiveId) -> bool {
        self.live.connections.iter().any(|item| item.id == id)
    }

    /// Returns whether the state knows the layout of the open connection
    /// `id`: for a connection that was to continue a source, the layout was
    /// checked then, and [`AppState::live_source_name`] says whether it does.
    pub(crate) fn live_layout_known(&self, id: LiveId) -> bool {
        self.live
            .connections
            .iter()
            .any(|item| item.id == id && item.layout.is_some())
    }

    /// Returns the name of the source the connection `id` feeds: of an open
    /// connection, or of a source whose latest connection it was. `None`
    /// before the source exists (no samples yet) or once it is removed.
    pub(crate) fn live_source_name(&self, id: LiveId) -> Option<String> {
        let by_connection = self
            .live
            .connections
            .iter()
            .find(|item| item.id == id)
            .and_then(|item| item.source)
            .and_then(|index| self.sources.get(index));
        by_connection
            .or_else(|| {
                self.sources
                    .iter()
                    .find(|source| source.live_info().is_some_and(|info| info.id == id))
            })
            .map(|source| source.name.clone())
    }

    /// A recording began on the source of the connection `id`: it holds the
    /// run `info` says. Marks held for the session before stay with it.
    fn live_run(&mut self, id: LiveId, info: &octant_origin::run::RunInfo) {
        let Some(source) = self
            .sources
            .iter_mut()
            .find(|source| source.live_info().is_some_and(|live| live.id == id))
        else {
            return;
        };
        let held = source.run.take().map(|run| run.changes.added);
        let mut run = crate::state::Run::recorded(info, Vec::new());
        run.changes.added = held.unwrap_or_default();
        source.run = Some(run);
    }

    /// The recorder took a mark on the source of the connection `id`.
    fn live_event_marked(&mut self, id: LiveId, event: octant_origin::run::Event) {
        if let Some(run) = self
            .sources
            .iter_mut()
            .find(|source| source.live_info().is_some_and(|live| live.id == id))
            .and_then(|source| source.run.as_mut())
        {
            run.add_recorded_event(event);
        }
    }

    /// Returns how many samples the connection `id` has decoded so far, as
    /// the interface last counted them (0 when it is not a source yet).
    pub(crate) fn live_decoded_samples(&self, id: LiveId) -> u64 {
        self.sources
            .iter()
            .filter_map(Source::live_info)
            .find(|info| info.id == id)
            .map_or(0, |info| info.stats.decoder.samples)
    }

    /// Returns the live source called `name`: for a test to look at what the
    /// state shows of it.
    #[cfg(test)]
    pub(crate) fn live_source_info(&self, name: &str) -> Option<&crate::state::LiveInfo> {
        self.sources
            .iter()
            .find(|source| source.name == name)
            .and_then(Source::live_info)
    }

    /// Forgets every source and connection, as opening a workspace does: for
    /// a test of what depends on a source being gone.
    #[cfg(test)]
    pub(crate) fn forget_sources_for_test(&mut self) {
        self.sources.clear();
        self.live.clear();
    }

    /// Returns whether a source of this name is open.
    pub(crate) fn has_source_named(&self, name: &str) -> bool {
        self.sources.iter().any(|source| source.name == name)
    }

    /// Returns the files live sources are being recorded to right now, as the
    /// recorder names them.
    pub(crate) fn files_being_recorded(&self) -> impl Iterator<Item = &std::path::Path> {
        self.sources
            .iter()
            .filter_map(Source::live_info)
            .filter_map(|info| info.recording.as_ref())
            .map(|recording| recording.path.as_path())
    }

    /// Sets the sample count a source shows, for tests that cannot make
    /// twelve million samples.
    #[cfg(test)]
    pub(crate) fn set_source_rows(&mut self, index: usize, rows: usize) {
        if let Some(source) = self.sources.get_mut(index) {
            source.rows = rows;
        }
    }

    /// Applies one live event.
    pub(crate) fn receive_live(&mut self, event: LiveEvent) -> LiveReply {
        match event {
            LiveEvent::Started {
                id,
                name,
                kind,
                description,
            } => {
                if !self.live_known(id) {
                    self.live_started(id, name, kind, description);
                }
                LiveReply::Continue
            }
            LiveEvent::Device { id, name, file } => {
                self.live_device(id, name, file);
                LiveReply::Continue
            }
            LiveEvent::HeaderMismatch { id, device } => {
                self.live_header_mismatch(id, &device);
                LiveReply::Continue
            }
            LiveEvent::Layout { id, layout } => self.live_layout(id, layout),
            LiveEvent::Relabel { id, channels } => {
                self.live_relabel(id, &channels);
                LiveReply::Continue
            }
            LiveEvent::Run { id, info } => {
                self.live_run(id, &info);
                LiveReply::Continue
            }
            LiveEvent::EventMarked { id, event } => {
                self.live_event_marked(id, event);
                LiveReply::Continue
            }
            LiveEvent::Recording { id, info } => {
                if let Some(live) = self
                    .sources
                    .iter_mut()
                    .filter_map(Source::live_info_mut)
                    .find(|live| live.id == id)
                {
                    live.recording = info;
                }
                LiveReply::Continue
            }
            LiveEvent::Sent { id, bytes, error } => {
                self.terminal_sent(id, bytes, error);
                LiveReply::Continue
            }
            LiveEvent::Samples { id, batches } => self.live_samples(id, batches),
            LiveEvent::Quiet { id, until } => {
                self.live_quiet(id, until);
                LiveReply::Continue
            }
            LiveEvent::Health { id, stats } => {
                self.live_health(id, stats);
                LiveReply::Continue
            }
            LiveEvent::Link { id, health } => {
                self.live_link(id, health);
                LiveReply::Continue
            }
            LiveEvent::Ended { id, end } => {
                self.live_ended(id, &end);
                LiveReply::Continue
            }
            LiveEvent::Refused {
                kind,
                description,
                reason,
            } => {
                self.notify(
                    NoticeLevel::Error,
                    kind.could_not_start(&description, &reason),
                );
                LiveReply::Continue
            }
        }
    }

    /// Reserves a name for the connection `id`. A name that a disconnected
    /// live source of the same kind already has is reused, so the connection
    /// continues that source: it goes back to connecting, and the channels
    /// stay. Otherwise the first free name starting with `base` is reserved.
    fn live_started(&mut self, id: LiveId, base: String, kind: LiveKind, description: String) {
        let reusable = self.sources.iter().position(|source| {
            source.name == base
                && !self.live.reserves(&base)
                && source
                    .live_info()
                    .is_some_and(|info| !info.connected && info.kind == kind)
        });
        let (name, source, continuing, earlier) = match reusable {
            Some(index) => {
                let carried = self.sources[index].live_info_mut().map(|info| {
                    let previous = Continued {
                        link: std::mem::take(&mut info.link),
                        id: info.id,
                        description: std::mem::replace(&mut info.description, description.clone()),
                        device: info.device.take(),
                    };
                    info.id = id;
                    info.connected = true;
                    info.connections += 1;
                    let earlier = info.stats;
                    // The new connection starts unlocked.
                    info.stats.sender = None;
                    (previous, earlier)
                });
                match carried {
                    Some((previous, earlier)) => (base, Some(index), Some(previous), earlier),
                    None => (base, None, None, LiveStats::default()),
                }
            }
            None => (self.unique_name(&base), None, None, LiveStats::default()),
        };
        self.live.connections.push(Connection {
            id,
            name,
            kind,
            description,
            layout: None,
            source,
            continuing,
            earlier,
            device: None,
            drift_warned: false,
            delivered: false,
        });
    }

    /// Notes that the connection `id` reads the device file `file`, whose
    /// device is `name`.
    fn live_device(&mut self, id: LiveId, name: String, file: String) {
        let Some(position) = self.live_position(id) else {
            return;
        };
        let connection = &mut self.live.connections[position];
        connection.device = Some((name.clone(), file.clone()));
        if let Some(info) = connection
            .source
            .and_then(|index| self.sources.get_mut(index))
            .and_then(Source::live_info_mut)
        {
            info.device = Some((name, file));
        }
    }

    /// Returns the position of the connection `id` among the known ones.
    fn live_position(&self, id: LiveId) -> Option<usize> {
        self.live
            .connections
            .iter()
            .position(|connection| connection.id == id)
    }

    /// Keeps the counters on the source of `id`, if it has one.
    #[allow(
        clippy::large_types_passed_by_value,
        reason = "the counters come out of the event that carries them"
    )]
    fn live_health(&mut self, id: LiveId, stats: LiveStats) {
        let Some(position) = self.live_position(id) else {
            return;
        };
        let earlier = self.live.connections[position].earlier;
        let Some(index) = self.live.connections[position].source else {
            return;
        };
        let off = stats
            .clock
            .drift_ppb
            .map(|drift| drift / 1_000)
            .filter(|ppm| ppm.abs() > octant_origin::ingest::DRIFT_WARNING_PPM);
        let ahead = stats.clock.forward_restarts >= octant_origin::ingest::FORWARD_RESTARTS_WARNING;
        if (off.is_some() || ahead) && !self.live.connections[position].drift_warned {
            self.live.connections[position].drift_warned = true;
            let name = self.live.connections[position].name.clone();
            let text = match off {
                Some(ppm) => format!(
                    "The device clock of {name} is {:.1} % off: check its time unit or its crystal.",
                    ppm.abs() as f64 / 10_000.0
                ),
                None => format!(
                    "The device time of {name} runs far ahead of the arrivals: check its time unit."
                ),
            };
            self.notify_about(NoticeLevel::Warning, text, &name);
        }
        if let Some(source) = self.sources.get_mut(index) {
            let total = sum_stats(earlier, stats);
            source.skipped_rows = usize::try_from(total.decoder.bad_lines).unwrap_or(usize::MAX);
            source.bad_cells = usize::try_from(total.decoder.bad_cells).unwrap_or(usize::MAX);
            if let Some(info) = source.live_info_mut() {
                info.stats = total;
            }
        }
    }

    /// Keeps what the app measured of the link of `id` on its source, unless
    /// the connection has ended; a rate that is not a number or is negative
    /// reads as zero.
    fn live_link(&mut self, id: LiveId, health: LinkHealth) {
        let Some(position) = self.live_position(id) else {
            return;
        };
        let Some(index) = self.live.connections[position].source else {
            return;
        };
        if let Some(info) = self.sources.get_mut(index).and_then(Source::live_info_mut) {
            if info.connected {
                let rate = if health.rate.is_finite() && health.rate > 0.0 {
                    health.rate
                } else {
                    0.0
                };
                info.link = LinkHealth { rate, ..health };
            }
        }
    }

    /// Ends the connection `id`: its source stays, disconnected; a failure is
    /// told in a notice. A connection that was to continue a source and ends
    /// before its layout gives the source back as it was, and a failure of
    /// it is told as a connection that could not start.
    fn live_ended(&mut self, id: LiveId, end: &LiveEnd) {
        let Some(position) = self.live_position(id) else {
            return;
        };
        self.give_back(position);
        let connection = self.live.connections.remove(position);
        if let Some(info) = connection
            .source
            .and_then(|index| self.sources.get_mut(index))
            .and_then(Source::live_info_mut)
        {
            info.connected = false;
            info.link = LinkHealth {
                state: match end {
                    LiveEnd::Failed(reason) => LinkState::Failed(reason.clone()),
                    LiveEnd::Stopped | LiveEnd::Finished => LinkState::Ended,
                },
                rate: 0.0,
            };
        }
        if let LiveEnd::Failed(reason) = end {
            let text = if connection.source.is_some() {
                format!(
                    "{} stopped: {}.",
                    connection.name,
                    reason.trim_end_matches('.')
                )
            } else {
                connection
                    .kind
                    .could_not_start(&connection.description, reason)
            };
            self.notify_about(NoticeLevel::Error, text, &connection.name);
        }
    }
}

#[cfg(test)]
mod tests;
