<p align="center">
  <img src="app/assets/app-icon/octant-app-icon.svg" alt="Octant logo" width="128" height="128">
</p>

<h1 align="center">Octant</h1>

<p align="center">A learning project: a desktop application that displays telemetry, written in Rust.</p>

<p align="center">
  <a href="https://github.com/Octant-dev/Octant/actions/workflows/ci.yml?query=branch%3Adevelop"><img src="https://github.com/Octant-dev/Octant/actions/workflows/ci.yml/badge.svg?branch=develop" alt="CI"></a>
  <a href="https://github.com/Octant-dev/Octant/actions/workflows/fuzz.yml?query=branch%3Adevelop"><img src="https://github.com/Octant-dev/Octant/actions/workflows/fuzz.yml/badge.svg?branch=develop" alt="Fuzz"></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue" alt="License: MIT OR Apache-2.0"></a>
</p>

Octant opens recordings and live streams from test stands, vehicles and embedded
devices, plots them, compares runs, and marks events, states and limits on one
time axis. It runs locally and stores everything as plain files.

https://github.com/user-attachments/assets/1882fef7-ade9-4f78-894e-dfc7c47295fe

<p align="center">Every flight and drive in this film is simulated. 2 min 27 s, with sound.<br>
Video not playing? <a href="https://arturodelosrios.com/projects/octant/octant-film.mp4">Watch it on arturodelosrios.com</a>.</p>

## About this project

Octant is a personal learning project by Arturo de los Rios, published as open
source so that others can read, use and learn from it. It is a way to study these
subjects by building them:

| Subject | Where to look |
|---|---|
| Drawing millions of samples within one frame | [`docs/DRAWING-LARGE-DATA.md`](docs/DRAWING-LARGE-DATA.md) |
| Structure of a desktop application in Rust | [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) |
| Reading, decoding and recording live device data | [`docs/DEVICE-FORMAT.md`](docs/DEVICE-FORMAT.md), [`docs/RECORDING-FORMAT.md`](docs/RECORDING-FORMAT.md) |
| 3D graphics driven by data | [`docs/SCENE-FORMAT.md`](docs/SCENE-FORMAT.md) |
| Embedded firmware, navigation and flight control in C | [`firmware/reference/`](firmware/reference), [`flight/`](flight/README.md) |
| Requirements traced to tests, property tests and fuzzing | [`requirements/`](requirements/README.md), [`fuzz/`](fuzz) |

It is not a commercial product, comes without support or warranty, and is not
intended for operational or safety-critical use.

> **Status:** version 1.0.0. Octant is used on Windows 11; on Linux only the automatic
> tests are run. Reconnecting to a device while recording is tested in software, but not
> with hardware: keep a second log of any test that cannot be repeated.

## What it does

- **Files:** CSV and Octant recordings (`.octrec`).
- **Live:** a simulator, UDP, TCP or serial port, described by a TOML device file;
  record, replay, export to CSV, and a terminal (serial also sends text or hex).
- **Views:** plots overlaid or in lanes with state timelines, tables, XY, a map, and
  readout cards with gauges, bars and limit warnings; the layout is saved to a
  workspace file.
- **3D:** a glTF model moved by the data, with its path. A rocket, an aircraft and a
  rover are included as samples.
- **Compare:** events on the timeline, two runs aligned on an event or an
  offset with their difference, and statistics between two cursors.

Octant displays data; it does not simulate or calculate motion. A simulation runs as a
separate program and sends its values to Octant, or saves them as a CSV file. The 3D
view illustrates those values and is not a measuring instrument.

## Design

- **The core has no UI code.** `octant-origin` holds channels, time, time
  navigation and live ingest, depends on `std` and `serialport` (`serde`
  optional), and is tested without a window.
- **One way to change state.** The UI emits intents; one reducer applies them.
  Every behavior has a unit test, and every screen has a screenshot test.
- **Identity and time are settled first.** Channels are addressed by stable
  path ids and samples carry absolute timestamps, so saved workspaces survive
  reloads and runs can be aligned by wall clock.
- **Views are built around one query.** A view asks for a channel over a time
  range at a resolution, so a large file, a live stream and a replay look the
  same to it. Samples are held in memory, in chunks with a min/max index; live
  data grows and is trimmed by whole chunks.

The reasoning behind each decision is in
[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md). A device that Octant reads is
described by a small TOML file, documented in
[`docs/DEVICE-FORMAT.md`](docs/DEVICE-FORMAT.md). A live session is recorded
in the Octant recording format, documented in
[`docs/RECORDING-FORMAT.md`](docs/RECORDING-FORMAT.md). How millions of samples
are drawn within a frame, with measurements, is in
[`docs/DRAWING-LARGE-DATA.md`](docs/DRAWING-LARGE-DATA.md).

## Quick start

For Windows there is an installer under [Releases](https://github.com/Octant-dev/Octant/releases).
It is not signed, so Windows reports an unknown publisher. Everything below builds
Octant from its source.

[`docs/GUIDE.md`](docs/GUIDE.md) is a short guide, from opening a recording to
comparing two runs.

Octant is written in Rust. [`rust-toolchain.toml`](rust-toolchain.toml) pins the
toolchain, so [rustup](https://rustup.rs) installs the right version on first
build. On Windows you also need the MSVC build tools (Visual Studio Build Tools
with the C++ workload).

```bash
cargo run -p octant              # the workbench; open a CSV recording with Ctrl O, or the sample from the welcome page
cargo run -p octant -- --help
cargo run -p octant -- run.csv day.octant   # files open on the first frame, in the order given
```

`octant [--frame-time] [-h | --help] [--] [FILE]...` opens each file as the Open
dialog does: a workspace replaces what was open before it, and the files after
it open into the workspace. Everything after `--` is a file, even a name that
starts with `-`. A file that is missing is a notice in the window.

The theme, the picture of the welcome page, the memory live sources may use (Settings, the gear in the top bar),
the window's place and the folder of each dialog are remembered in
`settings.toml` in the user's configuration folder (`%APPDATA%\Octant`,
`~/.config/octant`, `~/Library/Application Support/Octant`).

On Windows, `tools/installer/build.sh` makes an installer (it needs
[NSIS](https://nsis.sourceforge.io) 3). It installs for the current user, without an
administrator, adds Octant to the Start menu, and makes `.octrec` recordings and
`.octant` workspaces open in it. Recordings, workspaces and settings stay after an uninstall.

Ctrl S saves the workspace (its plots, their layout, colors and visible
range) as a `.octant` file; open it again with Ctrl O or by dropping it on
the window.

## Diagnostics

If Octant stops by itself, `crash.txt` says why: it is beside `settings.toml`, on
Windows in `%APPDATA%\Octant`. The file stays on your computer.

`octant --frame-time` shows how long the interface takes to build a frame, as
the mean and the longest of the last 60 frames, in the top bar. Logging is
off until `OCTANT_LOG` holds a filter written like `RUST_LOG`, such as `info`
or `octant=debug`; events go to standard error. A release build on Windows is a program without a
console, so send what it prints to a file (`2> octant.log`). The libraries' own records
(the window system's scheduling of frames, for one) come under the target
`deps`: `OCTANT_LOG=octant::terminal_window=trace,deps=trace` traces how the
popped-out terminal's frames are asked for and delivered. The windows draw with
OpenGL; `OCTANT_RENDERER=wgpu` draws them with wgpu instead, for diagnosis. With `OCTANT_LOG=info`, each
file that opens logs its size, rows, channels and the time to parse, to index
and in all.

```bash
OCTANT_LOG=info cargo run --release -p octant -- --frame-time
```

## Workspace

| Crate | Path | Role |
|---|---|---|
| `octant-origin` | [`origin/`](origin) | Core: CSV import and export, channels, time, time navigation, level-of-detail queries and live ingest (framer, decoders, transports, recorder, recording reader). Depends on `std` and `serialport`; `serde` is optional. |
| `octant` | [`app/`](app) | egui desktop app: the workbench, its plots, dock and workspace file; live connections, device files, recording, replay, CSV and picture export and the terminal. It builds on `octant-origin`. |
| `octant-sim` | [`tools/octant-sim/`](tools/octant-sim) | A test streamer: the core's simulator, with the reference board's profile, sent over UDP or a serial port. Depends on `octant-origin` and `serialport`. Its device file and the board's firmware are in `firmware/reference/`. |
| `flight-sim` | [`tools/flight-sim/`](tools/flight-sim) | The demo flight: a rocket and a spaceplane, each flown by its own flight computer in C, streamed to Octant as two devices. See [`flight/`](flight/README.md). |
| `octant-origin-fuzz` | [`fuzz/`](fuzz) | Fuzz targets for the core's parsers and live decoders. Its own workspace, built with a nightly compiler on CI only. |

```mermaid
%%{init: {"flowchart": {"curve": "linear"}}}%%
flowchart TB
    main["main.rs<br/>cli · exit codes"] --> shell["app<br/>OctantApp frame loop"]
    shell --> ui["ui<br/>regions · dock · views · widgets"]
    shell --> state["state<br/>AppState · Intent · apply()"]
    shell --> files["files<br/>dialogs · loads on worker threads"]
    shell --> live["live<br/>reader threads · recorders"]
    files -->|load events| state
    files -->|reads · writes| workspace["workspace_file<br/>versioned JSON"]
    files -->|imports| origin
    live -->|live events| state
    live -->|ingest| origin
    ui -. reads .-> state
    ui -->|lod queries| origin
    ui --> theme["theme<br/>palette · type · sizing"]
    origin["octant-origin<br/>CSV · Channel · Timestamp · TimeWindow · lod · ingest<br/>std, serialport; serde optional"]
```

## Requirements

What Octant does is recorded in [`requirements/`](requirements), in
[StrictDoc](https://github.com/strictdoc-project/strictdoc)'s format, as system (SYS), high-level (HLR) and low-level (LLR) requirements, each
statement atomic and testable, each LLR naming the tests that verify it.
Every change in behavior updates them in the same commit; a removed behavior
marks its requirement `Obsolete`. This is practice in writing and tracing
requirements; it claims conformance to no standard. The rules are in
[`requirements/README.md`](requirements/README.md).

## Performance

Measured on an Intel Core i7-10850H laptop (32 GB, Windows 11), release
profile. These are single runs on one machine and show the order of magnitude only. A frame budget at 60 fps is 16.7 ms.

**Core benchmarks** (`cargo bench -p octant-origin`, Criterion, median of the
reported interval):

| Benchmark | Time |
|---|---|
| `csv::import`, 200 000 rows of five column kinds (about 5.5 MiB) | 30 ms (183 MiB/s) |
| `MinMaxIndex::build` over 1 000 000 values | 3.6 ms |
| `MinMaxIndex::range` over the middle half | 0.31 µs |
| `visible_points`, 1 000 000 samples, 1 920 px, whole extent | 146 µs |
| `visible_points`, the same at 1 % of the extent | 91 µs |
| `visible_runs`, 1 000 000 transitions (on/off or state), whole extent | 0.79 to 0.81 ms |
| `visible_runs`, the same at 1 % of the extent | 0.30 to 0.32 ms |
| `LimitWatch::read`, 10 000 000 samples, none outside the limits | 5 µs |
| `LimitWatch::read`, the same with 10 000 stretches outside, or with every other sample outside | 30 ms, 0.16 s |

**A 1 GB recording** (36 000 000 rows, 1 071 MiB; float, integer, boolean,
state and sparse columns), through the app's load path and a headless frame
(ignored probes in `app/src/tests/timing/`, run with
`OCTANT_PROBE_ROWS=36000000 cargo test --release -p octant --lib large_file_probe -- --ignored --nocapture`):

| Measure | Result |
|---|---|
| Open in the release app (`OCTANT_LOG=info`) | 10.1 s: read 0.8 s, parse 5.9 s, index 3.4 s |
| Open through the app's load path, headless | 9.4 s |
| Peak memory while opening | about 2.7 GiB (2.5 times the file) |
| Frame build at the whole extent, 1 % and 0.01 % | 5.5 ms, 2.3 ms, 0.8 ms |
| 1 000 columns by 20 000 rows (46 MiB): open, then frames | 0.9 s; 22.3 ms, 3.5 ms, 2.0 ms |

Memory by column kind (20 000 000 rows, one value column besides time, one
process per kind; `column_kind_probe`), measured as the loader leaves a
channel: every channel but text holds its `f64` copy and index, the plot draws
all of them through it:

| Kind | Peak while opening | Held once open |
|---|---|---|
| float | 2.6 times the file | 17 bytes a row |
| integer | 2.9 times the file | 25 bytes a row |
| boolean | 2.3 times the file | 23 bytes a row |
| state | 2.6 times the file | 22 bytes a row |
| sparse (a value every 100th row) | 2.7 times the file | 0.3 bytes a row |

**Full load** (the simulator, 64 channels at 20 kHz, two plots that follow 10 s;
the release app's window maximized at 1920 x 1140, Intel UHD, 60 Hz):

| Measure | Result |
|---|---|
| Between two frames, the store filling | median 16.7 ms; 1 to 2 % of the frames come a refresh late |
| The same, the store full and trimmed | median 16.7 ms; 1 to 2 % late |
| Processor time of a frame, either way | 11.5 ms |
| Frame build and triangles, headless at 1920 x 1080 | 12 ms and 2.2 ms |

The frame times of the files are the interface's build time, measured without a
GPU. On the release app with `--frame-time`, the 1 GB file was zoomed and
panned by hand and stayed smooth.

Two results are over their budget: the parse peak, which
sets how much memory a load needs (the check reserves three times the file,
and the integer peak of 2.9 times leaves little margin), and a frame with 1 000 columns at the whole extent, which takes longer
than 16.7 ms.

## Development

| Task | Command |
|---|---|
| The full gate (what CI's Windows job runs, one line per step), once before a review or merge | `tools/gate.sh` |
| A quick check while working: format, lint and only the tests named | `tools/gate.sh --quick -p octant-origin <filter>` |
| Format | `cargo fmt --all` |
| Lint (clippy pedantic, documentation required on every item) | `cargo clippy --workspace --all-targets -- -D warnings` |
| Test | `cargo test --workspace --no-fail-fast` |
| Accept an intended visual change | `UPDATE_SNAPSHOTS=true cargo test -p octant` |
| Build and open the documentation | `cargo docs --open` |
| Benchmark the core | `cargo bench -p octant-origin` |
| Stream the reference board's lines to the app (choose `firmware/reference/reference.toml` in the Connect form) | `cargo run -p octant-sim -- udp 127.0.0.1:5000` |
| Fuzz a parser (nightly; CI does it) | `cargo +nightly fuzz run csv_import` in `fuzz/` |
| Build the Windows installer (needs [NSIS](https://nsis.sourceforge.io) 3) | `tools/installer/build.sh` |

Tests include unit and property tests of the core, a unit test for every
intent, and headless GUI tests. The GUI tests compare screenshots of the shell in
both themes at 100 % and 125 % scale and drive it with simulated clicks. Baselines are in
[`app/tests/snapshots/`](app/tests/snapshots).

Every source file starts with a header describing its purpose, interface and
dependencies. A test enforces the format, which is defined
in [`docs/DOCUMENTATION.md`](docs/DOCUMENTATION.md). `cargo docs` renders the
headers, their Mermaid diagrams and a file tree in the sidebar of every page.

CI runs all checks on Windows, and build, lint and non-screenshot tests on
Linux ([`ci.yml`](.github/workflows/ci.yml)). A second workflow fuzzes ten
targets: the CSV import and its parallel split, the ISO 8601 parser, the
recording reader, the framer, the line and binary decoders, and the device,
run and workspace file readers
(`csv_import`, `csv_split`, `iso8601`, `recording_read`, `framer`,
`line_decoder`, `binary_decoder`, `device_file`, `run_file`,
`workspace_file`). It runs each for two minutes on every push
to `main` and `develop`, for fifteen minutes every week, and on demand for a
chosen time ([`fuzz.yml`](.github/workflows/fuzz.yml)).

### Branches

| Branch | Purpose |
|---|---|
| `main` | Releases |
| `develop` | Integration; feature branches start here and merge back into it |

## Third-party assets

- Icons come from [Rerun](https://github.com/rerun-io/rerun) (MIT OR
  Apache-2.0). See [`app/assets/icons/NOTICE.md`](app/assets/icons/NOTICE.md).
- Serial ports are read with [serialport](https://github.com/serialport/serialport-rs)
  (MPL-2.0, used unmodified as a library), without its default features, so
  Linux needs no `libudev`.
- Fonts are [Inter](https://github.com/rsms/inter) and
  [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono), both under the
  SIL Open Font License 1.1. Licenses are in
  [`app/assets/fonts/`](app/assets/fonts).
- The Earth of the 3D view and the map is made from Blue Marble: Next Generation
  (Reto Stöckli, NASA Earth Observatory) and Natural Earth's coasts, both free to
  use. See [`scene/assets/earth/README.md`](scene/assets/earth/README.md). NASA does
  not endorse Octant.
- The drivers in [`firmware/reference/halcogen/`](firmware/reference/halcogen) are
  Texas Instruments', written by its HALCoGen, under the BSD license at the top of
  each file.
- The spaceplane in [`flight/`](flight/README.md) is modelled on Dream Chaser from
  published data. Dream Chaser is a trademark of Sierra Space. This project is not
  affiliated with or endorsed by Sierra Space.

## Contributing

Bug reports, questions and pull requests are welcome; see
[`CONTRIBUTING.md`](CONTRIBUTING.md). To report a security problem, see
[`SECURITY.md`](SECURITY.md).

## License

Copyright (c) 2026 Arturo de los Rios. Licensed under either of

- the MIT license ([`LICENSE-MIT`](LICENSE-MIT))
- the Apache License, Version 2.0 ([`LICENSE-APACHE`](LICENSE-APACHE))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in Octant by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.

Third-party assets keep their own licenses (see above).
