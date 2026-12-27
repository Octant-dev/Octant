//! # Octant Origin
//!
//! The core of Octant: channel data and time navigation, with no
//! user-interface dependency. This file is the crate root;
//! it declares the modules and re-exports their public types.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/lib.rs` | Core | Arturo de los Rios | 2026-10-30 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`channel_id`] | module | [`ChannelId`]: a channel's stable identity, a validated path |
//! | [`channel`] | module | [`Channel`], [`ChannelData`]: one identified, typed, time-ordered series |
//! |   [`channel::build`](channel), [`channel::data`](channel), [`channel::grow`](channel), [`channel::gaps`](channel), [`channel::transitions`](channel), [`channel::bytes`](channel), [`channel::error`](channel), [`channel::tests`](channel), [`channel::tests::append`](channel), [`channel::tests::trim`](channel), [`channel::tests::gaps`](channel), [`channel::tests::transitions`](channel), [`channel::tests::support`](channel) | modules | its parts |
//! | [`column`](mod@column) | module | [`column::Column`]: a column of samples in chunks of 8 192, copied as a snapshot, losing its front without moving samples; [`Samples`]: the borrowed view every reader reads a column through |
//! | [`channel_meta`] | module | [`ChannelMeta`], [`Limits`], [`ChannelKind`], [`ChannelDescription`]: unit, description, limits, range and kind |
//! | [`convert`](mod@convert) | module | [`convert::convert`]: the one rule that turns a device's numbers into a channel's on/off or state values, with the count it leaves out |
//! | [`channel_set`] | module | [`ChannelSet`]: the loaded channels, unique by id, and their combined extent |
//! | [`kept`] | module | [`kept::KeptColumns`]: the columns of a channel that grows, kept from one frame to the next, so that a live plot works out only the new ones |
//! | [`lod`] | module | [`lod::visible_points`]: a channel over a time range at a pixel width, in `O(pixels · log n)`; [`lod::visible_runs`]: the same for on/off and state channels, as runs and dense pieces |
//! |   [`lod::points`](lod), [`lod::runs`](lod), [`lod::numeric`](lod), [`lod::min_max`](lod), [`lod::codes`](lod), [`lod::cursor`](lod), [`lod::reader`](lod), [`lod::tests`](lod) | modules | its parts |
//! | [`compute`] | module | [`compute::statistics`]: the count, extremes, mean, RMS and standard deviation of a channel over a time range, by sample and by time, read from the index; [`compute::boolean_statistics`] and [`compute::state_statistics`]: the time true, the rising edges, the time in each state and its entries |
//! |   [`compute::statistics`](mod@compute), [`compute::states`](mod@compute), [`compute::pairs`](mod@compute), [`compute::tests`](mod@compute), [`compute::tests::statistics`](mod@compute), [`compute::tests::states`](mod@compute), [`compute::tests::pairs`](mod@compute) | modules | its parts |
//! | [`table`] | module | [`table::Merge`]: the rows of a table of channels read from any time on, one row for each distinct time as the CSV export has them, without building the rows before |
//! | [`pyramid`] | module | the mipmap of mergeable leaves under the min/max and sums indexes and the summaries over a column's chunks |
//! | [`sums`] | module | [`sums::SumIndex`]: the mergeable sums (count, mean, M2, integrals, duration) of every block of a column that [`compute`] reads |
//! | [`csv`] | module | [`csv::import`]: a CSV recording into channels, inferring its delimiter, header, time column and column types |
//! | [`elevation`], [`elevation::stack`] | modules | the height of the ground at a place, from elevation files on disk; the same in coarser copies, and between and beside files |
//! | [`naming`] | module | [`naming::names`]: the one rule that turns header texts into unique channel-id segments and labels, for files and live sources |
//! | [`text`] | module | the text in bytes, UTF-8 or Windows-1252, for files and live sources |
//! | [`ingest`] | module | bytes of a live source into samples: [`ingest::Framer`] cuts frames, [`ingest::LineDecoder`] reads text lines, [`ingest::HostClock`] stamps arrivals; [`ingest::LiveSource`] runs them on a reader thread over a simulator, UDP, TCP or a serial port |
//! |   [`ingest::framer`], [`ingest::framer::config`](ingest::framer), [`ingest::framer::delimited`](ingest::framer), [`ingest::framer::marked`](ingest::framer), [`ingest::framer::tests`](ingest::framer), [`ingest::framer::tests::chunking`](ingest::framer), [`ingest::framer::tests::config`](ingest::framer), [`ingest::framer::tests::delimited`](ingest::framer), [`ingest::framer::tests::marked`](ingest::framer), [`ingest::device`], [`ingest::device::channel`](ingest::device), [`ingest::device::message`](ingest::device), [`ingest::device::valid`](ingest::device), [`ingest::device::error`](ingest::device), [`ingest::device::tests`](ingest::device), [`ingest::binary_decoder`], [`ingest::binary_decoder::plan`](ingest::binary_decoder), [`ingest::binary_decoder::place`](ingest::binary_decoder), [`ingest::binary_decoder::checksum`](mod@ingest::binary_decoder), [`ingest::binary_decoder::tests`](ingest::binary_decoder), [`ingest::decoder`], [`ingest::line_decoder`], [`ingest::line_decoder::line`](ingest::line_decoder), [`ingest::line_decoder::tests`](ingest::line_decoder), [`ingest::line_decoder::tests::headers`](ingest::line_decoder), [`ingest::line_decoder::tests::layout`](ingest::line_decoder), [`ingest::line_decoder::tests::time`](ingest::line_decoder), [`ingest::line_decoder::tests::values`](ingest::line_decoder), [`ingest::decoded`], [`ingest::clock`], [`ingest::clock::device_time`](ingest::clock), [`ingest::clock::diagnostics`](ingest::clock), [`ingest::clock::spread`](ingest::clock), [`ingest::clock::timeline`](ingest::clock), [`ingest::clock::tests`](ingest::clock), [`ingest::clock::tests::diagnostics`](ingest::clock), [`ingest::clock::tests::host`](ingest::clock), [`ingest::clock::tests::spread`](ingest::clock), [`ingest::clock::tests::timeline`](ingest::clock), [`ingest::source`], [`ingest::simulator`], [`ingest::simulator::binary`](ingest::simulator), [`ingest::simulator::numbers`](ingest::simulator), [`ingest::simulator::tests`](ingest::simulator), [`ingest::simulator::tests::binary`](ingest::simulator), [`ingest::simulator::tests::numbers`](ingest::simulator), [`ingest::simulator::tests::pace`](ingest::simulator), [`ingest::reference`], [`ingest::udp`], [`ingest::tcp`], [`ingest::serial`], [`ingest::live`], [`ingest::live::config`](ingest::live), [`ingest::live::handle`](ingest::live), [`ingest::live::message`](ingest::live), [`ingest::live::reader`](ingest::live), [`ingest::live::frames`](ingest::live), [`ingest::live::outbox`](ingest::live), [`ingest::live::tap`](ingest::live), [`ingest::live::quiet`](ingest::live), [`ingest::live::sends`](ingest::live), [`ingest::live::raw`](ingest::live), [`ingest::live::batch`](ingest::live), [`ingest::live::tests`](ingest::live), [`ingest::live::tests::channels`](ingest::live), [`ingest::live::tests::queue`](ingest::live), [`ingest::live::tests::recording`](ingest::live), [`ingest::live::tests::terminal`](ingest::live), [`ingest::live::tests::thread`](ingest::live), [`ingest::live::tests::tcp`](ingest::live), [`ingest::live::tests::udp`](ingest::live), [`ingest::recorder`], [`ingest::recorder::tap`](ingest::recorder), [`ingest::recorder::writing`](ingest::recorder), [`ingest::recorder::testing`](ingest::recorder), [`ingest::recorder::tests`](ingest::recorder), [`ingest::recorder::tests::batches`](ingest::recorder), [`ingest::recorder::tests::endings`](ingest::recorder), [`ingest::recorder::tests::frames`](ingest::recorder), [`ingest::crc32`](ingest), [`ingest::recording`], [`ingest::recording::data`](ingest::recording), [`ingest::recording::format`](ingest::recording), [`ingest::recording::payload`](ingest::recording), [`ingest::recording::frames`](ingest::recording), [`ingest::recording::writer`](ingest::recording), [`ingest::recording::reader`](ingest::recording), [`ingest::recording::channels`](ingest::recording), [`ingest::recording::tests`](ingest::recording), [`ingest::recording::tests::channels`](ingest::recording), [`ingest::recording::tests::damage`](ingest::recording), [`ingest::recording::tests::descriptions`](ingest::recording), [`ingest::recording::tests::round_trip`](ingest::recording), [`ingest::recording::tests::run`](ingest::recording), [`ingest::recording::tests::samples`](ingest::recording), [`csv::exporting`], [`csv::text`](csv), [`csv::iso8601`](csv), [`csv::times`](csv), [`csv::layout`](csv), [`csv::values`](csv), [`csv::parse`](csv), [`csv::channels`](csv), [`csv::checks`](csv), [`csv::tests`](csv), [`csv::tests::cells`](csv), [`csv::tests::channels`](csv), [`csv::tests::kinds`](csv), [`csv::tests::robust`](csv), [`csv::tests::split`](csv), [`csv::tests::times`](csv), [`column::samples`](mod@column), [`column::iter`](mod@column), [`column::shared`](mod@column), [`column::tests`](mod@column), [`column::tests::live`](mod@column), [`column::tests::model`](mod@column), [`column::tests::snapshots`](mod@column), [`column::tests::stored`](mod@column), [`column::tests::views`](mod@column) | modules | the parts |
//! | [`run`] | module | [`run::RunId`], [`run::EventId`], [`run::Event`], [`run::RunInfo`]: what a run is apart from its data, with the rules a file keeps |
//! | [`value`] | module | [`Value`], [`ValueType`]: float, integer, boolean, state, text |
//! | [`time`] | module | [`Timestamp`] and [`TimeRange`]: absolute time |
//! | [`time_window`] | module | [`TimeWindow`], [`MIN_VISIBLE_SPAN`]: extent, visible range, cursor, zoom and pan |
//! | [`silence`] | module | [`silence::SilenceWatch`]: when a source, or some of its channels, stopped sending, the same live as over a whole recording |
//! | [`watch`] | module | [`watch::LimitWatch`]: when a channel was outside its limits, and [`watch::StateWatch`] ([`watch::states`](crate::watch)): when it was in a state to be told of, the same live as over a whole recording |
//! | [`ChannelId`], [`Channel`], [`ChannelData`], [`DataView`], [`Samples`], [`ChannelMeta`], [`Limits`], [`Value`], [`ValueType`], [`ChannelSet`], [`Timestamp`], [`TimeRange`], [`TimeWindow`], [`MIN_VISIBLE_SPAN`] and their error types | re-exports | the crate's whole public API, importable from the root |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std` and `serialport` by default; `serde` behind the optional `serde` feature, which only [`Timestamp`], [`TimeRange`] and [`ChannelId`] derive (for saved files); the app enables `serde` |
//! | Used by | the `octant` app crate (`app/`): its file loader (`csv::import`), state (`TimeWindow`, `Timestamp`, `ChannelId`), Sources panel and plots (`lod::visible_points`, `lod::visible_runs`); the app does not use [`ChannelSet`] today, which stays as library interface |
//!
//! ## Role in the workspace
//!
//! Everything worth testing in isolation lives here, below the user
//! interface. The egui desktop app depends on this crate; this crate
//! depends on `std` and `serialport`, and on `serde` only when its feature
//! is on.
//!
//! ```mermaid
//! flowchart LR
//!     APP["octant<br/>egui desktop app"]
//!     CSV["csv<br/>import · inference"]
//!     LOD["lod<br/>visible_points · visible_runs"]
//!     WINDOW["time_window<br/>TimeWindow · zoom · pan"]
//!     SET["channel_set<br/>ChannelSet (not used by the app)"]
//!     CHANNEL["channel<br/>Channel · ChannelData"]
//!     APP -->|import| CSV
//!     APP -->|queries| LOD
//!     APP --> WINDOW
//!     CSV -->|builds| CHANNEL
//!     LOD -->|reads| CHANNEL
//!     SET -->|owns| CHANNEL
//!     CHANNEL -->|identified by| ID["channel_id<br/>ChannelId"]
//!     CHANNEL -->|described by| META["channel_meta<br/>ChannelMeta · Limits"]
//!     CHANNEL -->|holds| VALUE["value<br/>Value · ValueType"]
//!     CHANNEL -->|timed by| TIME["time<br/>Timestamp · TimeRange"]
//!     WINDOW -->|clamped to| TIME
//! ```
//!
//! ## Time
//!
//! Points in time are [`Timestamp`]s: signed integer nanoseconds since the
//! Unix epoch, so comparisons are exact and a time can never be `NaN`. Lengths
//! of time are [`std::time::Duration`]s. Data recorded without a wall clock
//! starts at [`Timestamp::UNIX_EPOCH`].
//!
//! ## Example
//!
//! ```
//! use octant_origin::{Channel, ChannelId, ChannelSet, TimeWindow, Timestamp};
//! use std::time::Duration;
//!
//! let seconds = |s| Timestamp::UNIX_EPOCH + Duration::from_secs(s);
//! let millis = |ms| Timestamp::UNIX_EPOCH + Duration::from_millis(ms);
//! let speed = ChannelId::parse("vehicle/speed").unwrap();
//! let channels = ChannelSet::try_from(vec![
//!     Channel::float(speed.clone(), [(seconds(0), 0.0), (seconds(10), 120.0)]).with_unit("km/h"),
//! ])
//! .unwrap();
//!
//! let mut window = TimeWindow::new(channels.extent());
//! window.set_current(seconds(5));
//! window.zoom(0.5, seconds(5));
//!
//! let visible = channels.get(&speed).unwrap().range_in(window.visible());
//! assert_eq!(*window.visible(), millis(2_500)..=millis(7_500));
//! assert!(visible.is_empty());
//! ```
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub mod channel;
pub mod channel_id;
pub mod channel_meta;
pub mod channel_set;
pub mod column;
pub mod compute;
pub mod convert;
pub mod csv;
pub mod elevation;
pub mod ingest;
pub mod kept;
pub mod lod;
pub mod naming;
pub(crate) mod pyramid;
pub mod run;
pub mod silence;
pub mod sums;
pub mod table;
mod text;
pub mod time;
pub mod time_window;
pub mod value;
pub mod watch;

pub use channel::{Channel, ChannelData, ChannelError, DataView, StateRun, Transition};
pub use channel_id::{ChannelId, InvalidChannelId};
pub use channel_meta::{
    limit_level, ChannelDescription, ChannelKind, ChannelMeta, InvalidLimits, LimitLevel, Limits,
};
pub use channel_set::{ChannelSet, DuplicateChannel};
pub use column::Samples;
pub use convert::{convert, Converted};
pub use time::{TimeRange, TimeUnit, Timestamp};
pub use time_window::{TimeWindow, MIN_VISIBLE_SPAN};
pub use value::{Value, ValueType};

/// How the tests of this crate wait. The one hang guard, 60 seconds, and the
/// waits built on it: a test waits for data and fails only when it never
/// comes, never because it was slow.
#[cfg(test)]
pub(crate) mod waiting {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    /// The longest any test waits for something to happen: it guards against
    /// a hang, never against slowness.
    pub(crate) const WATCHDOG: Duration = Duration::from_secs(60);

    /// Calls `check` until it returns `Ok`, pausing a millisecond between
    /// calls, and fails after [`WATCHDOG`]. `check` does one round of work
    /// and returns `Err` with where things stand when what is awaited has not
    /// happened yet; the failure names `what` and prints that.
    pub(crate) fn wait_until(what: &str, mut check: impl FnMut() -> Result<(), String>) {
        let begun = Instant::now();
        loop {
            let Err(progress) = check() else { return };
            assert!(
                begun.elapsed() < WATCHDOG,
                "gave up after {} s waiting for {what}: {progress}",
                WATCHDOG.as_secs()
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Runs `body` on a thread and fails the test if it has not returned
    /// within [`WATCHDOG`]: for a body that can block for ever.
    pub(crate) fn within_watchdog<T: Send + 'static>(
        what: &str,
        body: impl FnOnce() -> T + Send + 'static,
    ) -> T {
        let (done, wait) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let _ = done.send(body());
        });
        match wait.recv_timeout(WATCHDOG) {
            Ok(value) => value,
            // The sender was dropped without a value: the body panicked.
            Err(mpsc::RecvTimeoutError::Disconnected) => match thread.join() {
                Err(panic) => std::panic::resume_unwind(panic),
                Ok(()) => panic!("{what}: the body ended without a result"),
            },
            Err(mpsc::RecvTimeoutError::Timeout) => panic!(
                "gave up after {} s waiting for {what}: it blocks",
                WATCHDOG.as_secs()
            ),
        }
    }
}
