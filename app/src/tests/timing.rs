//! # Timing Tests
//!
//! Probes of speed and memory, `#[ignore]`d because they measure rather than
//! check behavior; run them in release mode: `cargo test --release -p octant
//! --lib <name> -- --ignored --nocapture`. This file holds what they share.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/timing.rs` | Tests | Arturo de los Rios | 2026-11-18 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `setting`, `probe_rows` | fn | a number from the environment, such as `OCTANT_PROBE_ROWS`, or a default |
//! | `milliseconds`, `frames` | fn | the time of one act, and the mean of five frames |
//! | `Times` | struct | the mean, the median, the 99th percentile and the longest of some frames |
//! | `Pace` | struct | frames as a screen of 60 Hz asks for them |
//! | `settle` | fn | frames until none asks for another |
//! | `open`, `mib` | fn | a file opened through the app, with the time it took; its size |
//! | `write_rows` | fn | a file of many rows, written row by row |
//! | `time_of` | fn | the time of a sample by its number |
//! | `open_big` | fn | a source of many samples, as if a recording had been read |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | the harness of [`crate::tests`] |
//! | Used by | `cargo test -- --ignored` in release mode |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod files;
mod live;
mod memory;
mod views;

use super::live::{connect_id, live_source};
use super::{drop_files, headless_choosing, headless_choosing_every, wait_for_loads, REAL_STEP};
use crate::app::OctantApp;
use crate::live::ConnectRequest;
use crate::requests::{FileCommand, LiveCommand};
use crate::state::{Intent, LiveId, LoadEvent, LoadId, RecordingFacts, Source, ViewId, ViewKind};
use crate::tests::Folder;
use egui_kittest::Harness;
use memory::peak;
use octant_origin::column::Column;
use octant_origin::{Channel, ChannelData, ChannelId, Timestamp};
use std::fmt;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::{Duration, Instant};

/// The longest a probe waits for a file to open.
const PROBE_OPEN_LIMIT: Duration = Duration::from_secs(3_600);

/// What the environment variable `name` says, or `default`.
fn setting<T: FromStr>(name: &str, default: T) -> T {
    let text = std::env::var(name).ok();
    text.and_then(|text| text.parse().ok()).unwrap_or(default)
}

/// Rows for a probe: `OCTANT_PROBE_ROWS`, or `default`.
fn probe_rows(default: usize) -> usize {
    setting("OCTANT_PROBE_ROWS", default)
}

/// How long `act` takes, in milliseconds.
fn milliseconds(act: impl FnOnce()) -> f64 {
    let begun = Instant::now();
    act();
    begun.elapsed().as_secs_f64() * 1_000.0
}

/// The times of some frames, in milliseconds.
#[derive(Default)]
struct Times(Vec<f64>);

impl Times {
    /// The mean.
    fn mean(&self) -> f64 {
        self.0.iter().sum::<f64>() / self.0.len().max(1) as f64
    }

    /// The time that `percent` of the frames are not above.
    fn percentile(&self, percent: usize) -> f64 {
        let mut sorted = self.0.clone();
        sorted.sort_by(f64::total_cmp);
        let at = (sorted.len() * percent / 100).min(sorted.len().saturating_sub(1));
        sorted.get(at).copied().unwrap_or(0.0)
    }

    /// The longest.
    fn longest(&self) -> f64 {
        self.0.iter().copied().fold(0.0, f64::max)
    }
}

impl fmt::Display for Times {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} frames: mean {:.2} ms, median {:.2} ms, p99 {:.2} ms, longest {:.2} ms",
            self.0.len(),
            self.mean(),
            self.percentile(50),
            self.percentile(99),
            self.longest()
        )
    }
}

/// Draws frames as a screen of 60 Hz asks for them.
struct Pace {
    /// When the next frame is due.
    next: Instant,
}

impl Pace {
    /// The first frame is due now.
    fn begin() -> Self {
        Self {
            next: Instant::now(),
        }
    }

    /// Draws a frame, waits until the next one is due and returns how long the
    /// frame took, in milliseconds.
    fn frame(&mut self, harness: &mut Harness<'_, OctantApp>) -> f64 {
        let took = milliseconds(|| harness.step());
        self.wait();
        took
    }

    /// Waits until the next frame is due.
    fn wait(&mut self) {
        self.next += Duration::from_secs_f64(1.0 / 60.0);
        if let Some(wait) = self.next.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
    }
}

/// The mean time of five frames, in milliseconds.
fn frames(harness: &mut Harness<'_, OctantApp>) -> f64 {
    harness.step();
    milliseconds(|| (0..5).for_each(|_| harness.step())) / 5.0
}

/// Draws frames until none asks for another: a long source is read for its
/// alerts over many of them.
fn settle(harness: &mut Harness<'_, OctantApp>) {
    let begun = Instant::now();
    while harness.try_run().is_err() {
        assert!(begun.elapsed() < PROBE_OPEN_LIMIT, "it never came to rest");
    }
}

/// Opens `path` as a drop does, waits for it, and prints how long that took.
fn open(harness: &mut Harness<'_, OctantApp>, path: PathBuf) {
    let begun = Instant::now();
    drop_files(harness, vec![path]);
    harness.step();
    while !harness.state().state.opening().is_empty() {
        assert!(begun.elapsed() < PROBE_OPEN_LIMIT, "the file did not open");
        std::thread::sleep(Duration::from_millis(2));
        harness.step();
    }
    let seconds = begun.elapsed().as_secs_f64();
    settle(harness);
    println!("open through the app: {seconds:.2} s; {}", peak());
}

/// The size of the file at `path`, in MiB.
fn mib(path: &Path) -> f64 {
    std::fs::metadata(path).unwrap().len() as f64 / 1_048_576.0
}

/// Writes `name` into `folder`, `header` and then `rows` lines that `line`
/// writes, and returns its path.
fn write_rows(
    folder: &Folder,
    name: &str,
    header: &str,
    rows: usize,
    line: impl Fn(&mut dyn Write, usize) -> std::io::Result<()>,
) -> PathBuf {
    let path = folder.0.join(name);
    let mut out = BufWriter::new(File::create(&path).unwrap());
    writeln!(out, "{header}").unwrap();
    for row in 0..rows {
        line(&mut out, row).unwrap();
        writeln!(out).unwrap();
    }
    out.flush().unwrap();
    path
}

/// The time of sample `n` of a channel with one every `step_ns`.
fn time_of(n: usize, step_ns: i64) -> Timestamp {
    Timestamp::from_nanos(1_780_000_000_000_000_000 + i64::try_from(n).unwrap() * step_ns)
}

/// Puts the source `big` into the app as if a recording had been read:
/// `channels` sines of `rows` samples, one every `step_ns`, sampled together.
fn open_big(harness: &mut Harness<'_, OctantApp>, channels: u32, rows: usize, step_ns: i64) {
    let times = (0..rows).map(|n| time_of(n, step_ns));
    let times = Column::from_vec(times.collect());
    let channels = (0..channels).map(|c| {
        let values = (0..rows).map(|n| (n as f64 * 0.001 + f64::from(c)).sin());
        let id = ChannelId::parse(&format!("big/ch{c}")).unwrap();
        Channel::with_shared_times(id, times.clone(), ChannelData::Float(values.collect())).unwrap()
    });
    let facts = RecordingFacts {
        device: None,
        source: "probe".to_owned(),
        description: String::new(),
        version: String::new(),
        started: 0,
        connections: 1,
        ended_cleanly: true,
        tail: 0,
        lost: 0,
        out_of_order: 0,
        rejected: 0,
        left_out_channels: 0,
    };
    let (name, file) = ("big".to_owned(), "big.octrec".to_owned());
    let path = PathBuf::from("/data/big.octrec");
    let source = Source::from_recording(
        name.clone(),
        file.clone(),
        path.clone(),
        0,
        channels.collect(),
        facts,
    );
    let id = LoadId(1);
    let state = &mut harness.state_mut().state;
    state.receive(LoadEvent::Started {
        id,
        name,
        file,
        path,
    });
    state.receive(LoadEvent::Finished {
        id,
        result: Ok(Box::new(source)),
    });
    settle(harness);
}
