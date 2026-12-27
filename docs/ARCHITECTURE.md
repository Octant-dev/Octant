# Octant Architecture

This document describes how Octant is built and the decisions behind it.
Per-file detail is in the rustdoc (`cargo docs`).

## Contents

1. [Scope](#1-scope)
2. [Overview](#2-overview)
3. [Data path](#3-data-path)
4. [Architectural decisions](#4-architectural-decisions)

---

## 1. Scope

Octant is a learning project. It is a desktop application for viewing hardware
telemetry: recordings and live streams from test stands, vehicles and embedded devices. Everything runs
on one machine, and every artifact is a plain file with a documented format, so
it can be shared with Git or a shared drive.

Accounts, servers, hosted storage and multi-user collaboration are out of
scope, and so is a physics engine: Octant shows and compares data, it does not
calculate motion. The programs in `tools/flight-sim` make sample and test data.

---

## 2. Overview

Three crates and two tools. The core crate, `octant-origin`, holds the data and time model:
CSV import and export, `Channel`, `TimeWindow`, the level-of-detail queries
`lod::visible_points` and `lod::visible_runs`, and live ingest (`ingest`: the
framer, the decoders, the transports, the recorder and the recording reader).
The app builds on it with one data path: regions emit intents and one reducer
applies them. Its plots and readouts sit in a dock of panels and tabs, and a
workspace file saves and restores the whole arrangement.
The scene crate, `octant-scene` (`scene/`), reads a scene file and its glTF
model (`SCENE-FORMAT.md`) and draws a picture of it with `wgpu` on a graphics
device of its own; it knows neither the core nor the app. The app gives it values
and gets pixels back (`scene_host`, one thread for each 3D view; `map_host`, one
for all the maps; `drawing`, what they share), so the interface never waits for a
picture and keeps its own renderer. All these threads share one `Studio`: the
device, its programs and the Earth's pictures are there once, however many views
draw.
The tool `tools/flight-sim` flies the demo mission (`flight/README.md`); no crate
depends on it.
The tool `tools/octant-sim` (`octant-sim`), is a binary that depends on the core
(`ingest::Simulator` with the reference board's profile, `ingest::reference`) and
on `serialport`, and sends the simulator's bytes over UDP or a serial port; no crate
depends on it, and the app's tests run it as a child process. The reference
board's firmware (a copy of an example, with a `mode` column) and its device file are in
`firmware/reference/`; the firmware is not built by CI or by any crate (`firmware/reference/README.md`).

```mermaid
%%{init: {"flowchart": {"curve": "linear"}}}%%
flowchart LR
    MAIN["main.rs<br/>cli · exit codes"] --> APP["app::OctantApp<br/>frame loop"]
    APP -->|renders| UI["ui<br/>regions · dock · views · widgets"]
    APP -->|applies intents| STATE["state<br/>AppState · Intent · apply() · receive()"]
    APP -->|runs commands| FILES["files<br/>dialogs · loads on worker threads"]
    APP -->|runs commands| LIVE["live<br/>reader threads · recorders"]
    FILES -->|load events| STATE
    FILES -->|reads · writes| WORKSPACE["workspace_file<br/>versioned JSON document"]
    FILES -->|imports| ORIGIN["octant-origin<br/>CSV · Channel · Timestamp<br/>TimeWindow · lod · compute · ingest<br/>std, serialport; serde optional"]
    LIVE -->|live events| STATE
    LIVE -->|ingest| ORIGIN
    UI -. reads .-> STATE
    UI -->|lod queries| ORIGIN
    UI --> THEME["theme<br/>palette · type · sizing"]
```

The app's own dependencies are `eframe` (with its `glow` feature: the windows draw with OpenGL, see `app::window::renderer`; `OCTANT_RENDERER=wgpu` switches to wgpu) and `egui_extras` (the window and the interface), `rfd` (the Open and Save dialogs), `serde` and `serde_json` (the workspace file), `toml` (device files), and `tracing` and `tracing-subscriber` (structured logging to standard error, switched on by `OCTANT_LOG`; the core logs nothing), with `log` to pass the libraries' own records into the same filter (target `deps`). At build time only, `embed-resource` embeds the app icon in the Windows executable (`app/build.rs`). The core depends on `std` and `serialport`, on `serde` only when its optional feature is on, and on `criterion` only to build its benchmarks.

`numbers` (counts, sizes and durations as text) and `paths` (a path without
Windows' extended-length prefix) are small shared helpers at the top of the
crate: the state's notices, the workspace file and the interface all use
`numbers`, and the workspace file and the interface use `paths`, so no layer
reaches into another for them. `logging` installs the `OCTANT_LOG` subscriber
at start-up, `crash` writes every panic to `crash.txt` beside `settings.toml`, and `frame_time` keeps the last frames' build times for the
`--frame-time` readout in the top bar. The command line (`cli`) takes the options and the files to open on the first frame.

| Property | Description |
|---|---|
| Data source | CSV files and Octant recordings (`.octrec`), opened from the Open dialog or by drag and drop, read on worker threads (`app/src/files/loads.rs`, `app/src/files/import.rs`, `octant_origin::csv`, `octant_origin::ingest::recording`); live sources, the built-in simulator (text or binary frames), a UDP port or a serial port, each optionally described by a device file, connected from the Sources panel and read on a thread each (`app/src/live.rs`, `app/src/devices.rs`, `octant_origin::ingest`) |
| Data model | In `octant-origin`: typed columnar channels (float, integer, boolean, state, text) with metadata, absolute `Timestamp`s, addressed by `ChannelId`; `compute` answers range statistics (by sample and by time, the time true of an on/off channel, the time in each state) from the numeric index's mergeable sums (`sums`) and the transitions, never reading every sample |
| Views | Plots and readouts in a dock of panels. A plot draws overlaid (every channel in one area on one value axis) or as grouped lanes (a lane per unit of numbers, one for all on/off channels, one for all state channels, with a legend column), each channel in its palette trace color (or a color the user picked), numbers through `octant_origin::lod::visible_points` and on/off and state rows through `lod::visible_runs`, which gives exact runs wherever a run is a pixel wide. A recording opens as one plot per unit; views sit in a dock of split panels and tab groups (`state::Layout`). A plot is on the shared time range or has its own. A readouts view is a grid of cards, one value per channel; an XY view is one number channel against up to eight others, each sample of X paired with the sample of Y at its time by `octant_origin::compute::pair` (the pairing `difference` also uses; a `PairCursor` walks it a few milliseconds a frame) and drawn as points, a line or, past 100 000 pairs, a density grid that counts every pair; a table view is one row for each distinct time over its channels, merged by `octant_origin::table::Merge` from the key of its top row (a time and which row at it), so only the rows on the screen are ever built; the terminal of a live source is a view too, a tab that holds no state of its own and is never saved |
| Requirements | `requirements/`: what Octant does as built, as system (SYS), high-level (HLR) and low-level (LLR) requirements, each LLR naming its tests; every behavior change updates them in the same commit |
| State changes | Intents applied by `AppState::apply` (`SetColorScheme`, `DismissNotice`, `HoldNotice`, `SetVisibleRange`, `ShowAll`, `Zoom`, `Pan`, `AddView`, `MoveView`, `TurnPage`, `MoveToPage`, `ResizeSplit`, `RemoveView`, `SetActiveView`, `SetChannelInView`, `SetCursor`, `ClearCursors`, `SetPlotTime`, `SetChannelStyle`, `SetChannelColor`, `SetStateColor`, `SetLegend`, `SetHoverInfo`, `MoveChannelInView`, `SetFollow`, `FollowAll`, `ResumeFollow`, `TogglePlay`, `SetSpeed`, `StepPlayhead`, `Scrub`, `EndScrub`, `SetTerminalPaused`, `ClearTerminal`, `SetStacking`, `PlotFlights`, `SetPlotRange`, `SetShowSamples`, `SetChannelHidden`, `SetRows`, `SetHighlight`, `SetValueRange`, `SetChannelLimits`, `SetCardStyle`, `SetLimitLines`, `SetRunDetails`, `AddEvent`, `RenameEvent`, `SetEventNote`, `DeleteEvent`, `AddEvents`; the display ones go through `AppState::apply_look`), load events applied by `AppState::receive` (`Started`, `Finished`, `Refused`, `WorkspaceOpened`, `WorkspaceSaved`, `WorkspaceNotSaved`) and live events applied by `AppState::receive_live` (`Started`, `Device`, `HeaderMismatch`, `Layout`, `Relabel`, `Sent`, `Samples`, `Link`, `Health`, `Ended`, `Recording`, `RecordingNotice`, `Run`, `EventMarked`, `Refused`) |
| Threads | UI thread, plus one worker thread per file while it loads (the CSV parser splits large files across every core), one reader thread per live connection while it is open, one recorder thread per recorded source, one export worker per running export, and short-lived threads that list the serial ports, list the device files, write a remembered device file and save a terminal's lines |
| Persistence | Workspaces: a versioned `.octant` JSON file (Ctrl S, Ctrl Shift S, Open dialog or drop), see D8. Device files: TOML in `Documents/Octant/Devices` (`DEVICE-FORMAT.md`). Recordings: `.octrec` files in `Documents/Octant/Recordings` (`RECORDING-FORMAT.md`). CSV export to a file chosen in the Save dialog. Run files: `<data file name>.octrun` beside a data file, JSON with `format_version` first, holding the operator and notes the user set and, from the events work, the changes to a recording's events; a run is the facts its recording holds plus these changes, and the data file is never rewritten (see D8). Settings: `settings.toml` in the user's configuration folder (`%APPDATA%\Octant`, `$XDG_CONFIG_HOME/octant` or `~/.config/octant`, `~/Library/Application Support/Octant`), TOML with `format_version` first, holding the theme, the live memory budget, the window's rectangle and each dialog's last folder (`app/src/settings.rs` and its parts); never part of a workspace. A file with a key this Octant does not know, or of a newer version, is used and never written; a damaged one is renamed to `settings.toml.bad` and the defaults are used; a write reads the file again and changes only the keys this window changed, through a temporary file and a rename |

---

## 3. Data path

```mermaid
%%{init: {"flowchart": {"curve": "linear"}}}%%
flowchart LR
    file["recordings<br/>CSV · Octant format"] --> importer["ingest::importer"] --> store
    device["devices<br/>serial · UDP"] --> source["ingest::source<br/>(one thread per connection)"] --> store
    source --> recorder["ingest::recorder"]
    store[("channels<br/>columnar chunks + level of detail")] --> query["range query<br/>(channel, time range, pixel width)"]
    query --> views["views<br/>plots · tables · XY · 3D · map"]
```

Views never read raw storage. They request a channel over a time range at a
given resolution and receive what they can draw. This one query contract makes
a large file, a live stream and a replayed recording look the same to every
view. A replay is follow mode on a playhead (`Follow::Playhead`): the shared
window ends at the playhead as it ends at the newest sample live, the app asks
for frames only while it plays, and neither the playhead nor the speed is saved
in a workspace.

A device is described by a device file (`ingest::device` holds the checked model, the
app reads and writes the TOML in `Documents/Octant/Devices`; the format is in
`DEVICE-FORMAT.md`).

The Octant recording (`ingest::recording`, specified in `RECORDING-FORMAT.md`) is
the file a live session is written to: checksummed frames, appended, read
back exactly, and read as far as it goes when a crash cut it. Any source
exports to CSV (`csv::export`, run on a worker): a `time [ns]` column and one
column for each channel, floats in the shortest form that reads back exactly, so
the importer returns the same channels. A live source's terminal shows the raw lines the framer cut
(`Control::Raw`, a best-effort feed that exists only while the panel is open) and,
for a serial port, sends text or hex (`Control::Send`, written between reads).

### Live sources

A source is described by the shape of its data, not by its protocol. Serial
ports deliver a **byte stream** that must be split into frames. UDP delivers
**datagrams**, and each one is already a frame. Framing and decoding are
written once per shape, so a transport adds only open, read and close. TCP is
another byte stream and reuses the serial path unchanged.

```mermaid
%%{init: {"flowchart": {"curve": "linear"}}}%%
flowchart LR
    PORT["serial port, TCP<br/>byte stream"] -->|bytes| FRAMER["framer<br/>delimiter · length · marker"]
    SOCKET["UDP socket<br/>datagrams"] -->|one frame each| DECODER
    FRAMER -->|frames| DECODER["decoder<br/>TOML layout · timestamps"]
    DECODER -->|samples| QUEUE["bounded channel<br/>held when full, drops counted"]
    QUEUE -->|drained in App::logic, shown or hidden| UI["UI thread<br/>store · views"]
```

Each connection has one reader thread that owns the port, blocks on a read
with a timeout, frames, decodes and timestamps (with host time, the lines of one read are spread at the interval learned from the reads, ending at the read's arrival, so a burst is not a step), then sends samples through a
bounded channel. When the channel is full the thread holds the samples and
merges later reads into them, up to 262 144 samples, so a consumer that falls
behind receives fewer, fuller messages; only past that cap are the oldest
dropped and counted. A UDP source accepts only the first sender (the IP
address of the first valid datagram that decodes a line); other senders'
datagrams are counted and dropped before the framer, and a live source holds
at most 256 channels. The UI thread drains the channels in `App::logic`, which
eframe runs before every frame and also while the window is minimized or
covered and draws no frame, so the flow of data does not depend on frames being
drawn. Stopping a source signals its thread and joins it, so shutdown order
follows ownership.

#### Live sources in the app

The app reaches a live connection through three pieces, each with one job.
`app/src/live.rs` owns the reader threads (`Live`, one `LiveHandle` per
connection) and nothing else touches a handle. In each `App::logic`, `Live::poll` takes
at most 64 messages from each queue and turns them into `LiveEvent`s, and
joins a connection only when its thread has finished; a disconnect only sets
the stop flag. The state's third door, `AppState::receive_live`, applies the
events: the first samples make a `Source` (a channel `<name>/<column>` for each
name the decoder learned, typed by the connection's device file: a number, on or
off, or a state with its labels, and a number with its limits and range) added by the path a file takes, so colors,
plots and the time window work unchanged, and later samples are appended in
place with `Channel::append`; a connection whose name is that of a disconnected
live source of the same kind (a reconnect of the same transport) continues that
source when it sends the same channels in the same order, so ids, colors, plots
and follow stay and the counters add up, and opens a source of its own, with a
notice, when it does not, with no channel, source or numeric view cloned.
Every live channel keeps the newest samples its share of one budget allows (1 GiB until the user chooses another in the Settings dialog, 256 MiB up to 75 % of the computer's memory where Octant can read it and 4 GiB elsewhere, in force once the next connection delivers samples) (`live_window_of_cost`: the budget over what one sample of every live channel, connected or not, costs at most, 21 bytes for a number, 38 for an on/off value and 41 for a state, less two chunks, at least 4 096; the budget bounds the memory the channels have allocated: a window, the open chunk reserved whole by `Channel::reserve_open_chunk`, the first chunk's dropped part, and the one chunk a trim kept to open the next in): a few channels keep a long history, many a short one, and a new source shrinks the others' windows. An append never trims: one pass, `AppState::trim_live_sources`, run by every poll, calls `Channel::trim_to` on every live channel, connected or not, which lets go of whole chunks and moves no sample, so there is no work budget, no turns and no frame asked for. The
shared time extent grows to the newest sample in constant time
(`TimeWindow::extend_to`) and is recomputed only when a trim removed samples.
A live source has no file, so a workspace saves its channels' colors and
plots but no recording entry for it; connecting a source of the same name
brings them back. The end of a link is the thread's report, read when it is
joined, never a message that a full queue could drop; a thread that panicked
reports no counters, and the source keeps the last ones it received.

Following and health sit on top of that. The shared window follows the newest
data (`Follow`, on at 10 s by default and chosen by `Intent::SetFollow`): after each live append its
visible range becomes the newest 10 s, 1 min or 10 min of the extent (or all
of it, `Follow::All`). A zoom of the shared range keeps following with the
zoomed span as the length (all when it reaches the whole extent, never under
100 ms) and Show all follows all; a pan pauses it unless the pan ends at the
newest data, where following runs again with the length it had
(`Intent::ResumeFollow` goes back at once; a plot with its own range never
touches it). Plots do not know about it; they read the window as before.
Each link's health is measured on the app side (`live::Tracker`, with the
frame's `Instant` passed in, never read by the state): connecting, receiving,
stale after 2 s without samples (or five times the median interval, at most
10 s), and a rate averaged over the last second, kept on the source and shown
as a dot and a word in the Sources row and as `Live: Receiving 1.0 kHz` in the
top bar. A frame is asked for every 30 ms while a link receives, every
250 ms while connections are open and quiet (so `Stale` shows without input),
and never with none open.

This model was chosen over an async runtime and over a single polling thread:

| Option | Why not |
|---|---|
| Async runtime (tokio) | Octant handles a handful of connections, not thousands. Async adds a runtime and colored functions, and async serial support is weaker than blocking serial on Windows |
| One thread polling every port | Polling either burns CPU or adds latency, and one stalled device delays all the others |
| **One blocking thread per connection** | Threads are cheap at this scale, a stalled device stalls only itself, blocking serial reads are reliable on every OS, and each source is testable alone |

The decision is revisited if Octant needs more than about 50 simultaneous
connections.

---

## 4. Architectural decisions

| # | Decision | Reason | Status |
|---|---|---|---|
| D1 | The core is UI-free and depends only on `std` (plus focused crates later) | It can be tested without a window and reused by other frontends | Done: `std`, `serde` (optional) and `serialport` (the serial transport; no default features, so no `libudev` on Linux) |
| D2 | One mutation path: views emit intents, one reducer applies them | Undo and redo, replayable sessions, testable behavior | Done |
| D3 | Stable identities (`ChannelId`, `RunId`), never positions | Workspaces and other saved files must survive reloads and reordering | Done for channels (a validated path, its segments made from a header by one rule, `naming`, for files and live sources alike) and views (`ViewId`) and runs (`RunId`) |
| D4 | Absolute time: a `Timestamp` (nanoseconds since the Unix epoch) | Aligning runs by wall clock, live data | Done; display is relative to a time origin |
| D5 | Typed channel values (number, integer, boolean, state, text) with metadata | Valve states, modes, flags, state timelines, 3D bindings | Done |
| D6 | Every view reads through the range-query contract | Level of detail, live data and recordings behind one interface | Done: `lod::visible_points(channel, range, pixel_width)` answers number views over in-memory columns with a min/max index (a live channel's through `kept::KeptColumns`, whose columns stay in place while the range moves, so a frame works out only the new ones), and `lod::visible_runs(channel, range, pixel_width)` the on/off and state rows (runs where they are a pixel wide, a dense piece naming the states where columns hold two or more transitions, through a per-channel state-mask index); number traces honour gaps like rows: `VisibleTrace::breaks` marks where a gap at least one column wide lies and the plot breaks the line there and hatches the stretch every channel of an overlay or a lane shares; `Channel::append` grows a channel at its end, and `Channel::drop_front` / `trim_to` drop its oldest samples in whole blocks, with the caches following in place; a channel stores its columns in chunks of 8 192 (`column.rs`, snapshot by clone: `Channel::clone` shares every chunk and its caches) and readers take them as `Samples` views (`Channel::times`, `Channel::data`); the numeric view, its min/max and sums indexes, the transitions and their state masks are chunked too, with a small pyramid over the chunks' summaries, so a trim frees chunks (a live column keeps the last it freed and opens its next chunk in it) and moves nothing and a full chunk's last block of sums closes when the next chunk's first sample arrives |
| D7 | Views are variants of one `ViewKind` enum, one module per kind in state and in the UI; the saved form is tagged by kind | Every view kind is built in, so an enum costs about what a trait registry would per kind, keeps egui out of the state layer, and needs no second serializable description of each view. Revisit when views must come from outside the app, or when the dispatch `match`es pass about 15 arms; the tagged saved form means that switch would not change files | Done: plot (T8), readouts, table and XY kinds |
| D8 | User artifacts are plain files with a version field | Workspaces can be saved, diffed and shared with Git. The workspace file is JSON (`.octant`, `format_version` first): sources by saved name and path, channel colors and line widths (the width optional, absent when normal), views tagged by kind and holding channel ids (a plot also holds its `stacking` (`overlay`, `lanes` or `channels`, written always; a file without it meant lanes), the overlay's one `range` and a manual value range per lane, `ranges`, both absent when empty; also optional, absent when unset: `hidden` channels, `show_samples`, `time` (a plot's own range), `rows` (`steps`), `highlight` (states per channel, `only` when the others are hidden, `colors` per state as `"#rrggbb"`), `legend` (`names`, `values`, `marker`) and `hover`, each absent when it is the default; a channel entry may also hold `color` (`"#rrggbb"`), absent when the palette's), and the layout tree (`layout`, written always, replaced by the default arrangement when missing or not fitting), the active view and the visible range. A newer version is refused, a file over 64 MiB is refused unread, and one naming more than 256 views, 4 096 channels in one view, 256 recordings or 1 000 000 channel entries is refused (limits only: no field is added; the app itself refuses a 257th recording, a recording that would pass 1 000 000 channels, and a 4 097th channel in a view, by hand or when a source opens (it stays in no plot, with a notice), so it never saves a file it would refuse); unknown fields and unknown view kinds are skipped, and a channel missing after reload stays in its plot as a muted row | Done: the document, its golden file, Open (the dialog or a drop) and Save (Ctrl S, Ctrl Shift S), written through a temporary file and a rename. The run file (`<data file>.octrun`) follows the same rules: `format_version` first, a newer version refused, over 16 MiB refused unread and not written, unknown keys skipped for reading, an entry that cannot be used left out and counted, written through a temporary file and a rename; **Octant writes a run file only when it used that file whole or there was none**: a file it refused, or used only in part (an entry left out, a key it does not know, an operator or notes cut), is read-only for the session, never written, renamed or replaced, and the app says so (edits to that run stay in the session); the state queues a save (`AppState::take_run_saves`) and `Files` writes it, so the state does no I/O |
| D9 | Ingest and recording run off the UI thread and hand data over through bounded channels | Live sources without dropped frames | Done for the read path: the runtime is in the core (`LiveSource`) and the app runs the simulator, UDP and serial ports through it; the queues are drained in `App::logic`, so data keeps flowing while the window is hidden; the recorder (`ingest::recorder`) is its own thread, fed by the reader through a tap of 1 024 messages it never waits on, and writes an Octant recording (`RECORDING-FORMAT.md`, with a `Channels` frame that keeps each channel's kind, state labels, limits and range when a device file gave them, so a replay opens the channels the live session showed); what the tap has no room for is counted and noted in the file as a `Loss` |
| D10 | Reading data and commanding hardware are separate paths | A view can never act on a device by accident | Holds: bindings are read-only. The serial terminal is the only code that writes to a device, and it sends only what the user types |
| D11 | Every view has screenshot tests and every intent has a reducer test | The quality bar holds as features grow | Done |
| D12 | Every source file documents its interface and dependencies | The codebase stays navigable as it grows | Done (enforced by a test) |
| D13 | Sources are classified by data shape (byte stream or datagram), not by protocol; framing and decoding are shared per shape | One framer and one decoder, tested once; a new transport is only open, read and close | Done: `octant_origin::ingest` has the `Framer` (delimiter, fixed length or start marker, bounded memory, any chunking), the CSV `LineDecoder` (layout from a header at once, or from two agreeing data lines, host or device time); with host time the `ArrivalSpread` gives each line of one read its own time and the `HostClock`, and a `HostTimeline` smooths those times to the lower envelope of the arrivals (predicted one interval after the line before, pulled to an early arrival at once and to a late one by a 512th, never after its arrival nor more than 100 ms before it, never before the line before; off with `host_time = "arrival"`); `ClockDiagnostics` measures, in fixed memory, how far a device clock drifts from the arrivals (the least-squares slope of the smallest arrival-minus-device-time of each 10 s window over 10 minutes) and the jitter of the arrivals (the 99th percentile above that smallest), and reports it with the link's counters, diagnostics only; the simulator, UDP and a serial port are its transports (`ingest::live`); a serial open drops the bytes buffered before it and the stream skips the partial first line it begins in (`FramerConfig::skip_first_partial`); a device is a `DeviceSpec` (match, serial settings, framing, decoder, channels) checked by `validate` into a `ValidDevice`, which `LiveConfig::from_device` hands to the reader, and a device that names its channels has them from the first line, each a number, on/off or one of named states, a number with warning and alarm limits and a display range (`ChannelDetail`, `ValidDevice::descriptions`) (`ingest::device`; the app reads and writes the file as TOML, `app/src/devices.rs`, format in `DEVICE-FORMAT.md`); a binary device is one fixed-length message of typed fields, bits, scale, a time field and a checksum, decoded by `BinaryDecoder` to the same `Decoded` samples as the line decoder, both behind `FrameDecoder` (`ingest::binary_decoder`, `ingest::decoder`); a device of several messages is cut by a start marker whose id byte gives the frame length (`FrameMode::MarkerById`), each message with its own device clock, and the built-in simulator can make such frames (`SimulatorConfig::binary`, `binary_device`); the simulator also has a reference profile that makes the reference board's lines (`Profile::Reference`, `ingest::reference`), streamed by `octant-sim` |
| D14 | One reader thread per connection with blocking, time-limited reads; data leaves only through a bounded channel; stop means signal and join | A stalled device affects only itself, nothing polls, and shutdown order follows ownership ([live sources](#live-sources)) | Done: `ingest::live` has the thread, the time-limited reads, the `sync_channel` of 256 with `try_send`, samples held in the reader while it is full (merged, at most 262 144) and drop counters past that, stop as flag and join, the end as the thread's return value; the app polls each queue in `App::logic` (before every frame, and while the window is hidden), at most 64 messages a connection, stops with a flag and joins only a finished thread or on drop (`app/src/live.rs`); a serial port is opened on its reader thread like a socket, and the port list is asked for on a short-lived thread whose answer comes back through a channel the frame drains (`app/src/live.rs`); the reader takes requests (`Control`: record to a tap, stop recording) at the top of each round through a bounded queue of 16, and the app keeps one recorder for each recorded source and hands its tap to each new connection of that source, so one file follows reconnects (`app/src/live.rs`) |
| D15 | No global state: no singletons, global managers or event bus. State is owned and passed explicitly; threads communicate only through channels | Ownership, shutdown order and test setup stay visible in the code | Holds: `OctantApp` owns all state |
| D16 | The UI thread never blocks: no I/O, no waiting on locks. Opening a port happens on its reader thread | Frame time stays stable however a device behaves | Holds, with one exception, made of things the user has just asked for: the native Open and Save dialogs are modal and run inside a frame by design; the empty file of a recording or a capture is made (`live::recording`, `live::capture`) in theirs. What is written into them, and making it durable, is their threads' work, at the end too: Stop only asks. A workspace is written on a worker, one write of a file at a time (`files::writes`), and read and parsed on one and applied in one step by `Files::poll` (`LoadEvent::WorkspacePending` and `WorkspaceOpened`); the files asked for meanwhile wait behind it. The live queues do not depend on frames: they are drained in `App::logic`, which also runs while the window is hidden, and during a modal dialog or a long frame each reader holds what does not fit, up to 262 144 samples |

Saved files depend on D3 to D5: changing how channels and time are identified
means migrating every saved file.

### Views and workspaces

`AppState` holds `Views`: a list of `View { id, title, kind }` and the active
one, where `ViewKind` is an enum with one variant per kind (the plot, the readouts, the table, the XY, the terminal, the 3D view, the map and the list of alerts).
Every plot is linked by default to the one shared `TimeWindow`, so linked plots pan and zoom together; an unlinked plot keeps its own range (`PlotTime::Own`) and moves alone, and each plot owns its measurement cursors. A plot
holds its channels as `ChannelId`s; the Sources panel's swatch adds a channel
to, or removes it from, the active view. A newly opened file does not join the
active view: its channels are grouped by unit into one plot each, at most 32 channels a plot and more as further plots of the same unit (the on/off and
state channels together, in lanes), joining a plot already open for the unit;
the first file replaces the empty starting plot with a two-column grid (`state/grouping.rs`). To add a kind of view: (1) a module `state/views/<kind>.rs` and
one `ViewKind` variant; (2) answer the exhaustive `match`es in `ViewKind`
(`channels`, `channels_mut`); (3) a module `ui/views/<kind>/` and one arm in
the UI dispatch; (4) its saved form, tagged by kind, in the workspace file.

Where the views sit is a `Layout`: one or more pages, shown one at a time, each
a tree of `Split { axis, children, fractions }` and `Tabs { views, active }`
nodes over `ViewId`, with every view on one page, once (`state/layout.rs` states
and checks the invariants). Intents place a new view as a tab or a split beside
another or on a page of its own (`AddView { kind, place }`), turn the pages
(`TurnPage`), move a view between them (`MoveToPage`), resize a split, and keep
the layout in step with removal and selection. The active view is always on the
page shown, and only that page is drawn. The layout is saved as an additive
`"layout": { "main": …, "pages": [ … ] }` field, `main` being the first page and
`pages` the others, left out when there are none: a file without it, or
whose layout does not fit its views, gets the default arrangement (one group
per view, stacked), with a notice in the second case, and a layout never makes
a file refuse. A view
reads its time window through `AppState::time_for(view)`, which returns the
shared window for a linked plot and a window over the plot's own range
(`PlotTime::Own`) otherwise.
