//! # File Probes
//!
//! How long files take to read, open and write, and the memory that takes.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/timing/files.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `large_file_probe` | `#[test]` | a file of `OCTANT_PROBE_ROWS` rows (2 000 000 by default, about 60 MB; 36 000 000 is about 1 GB) with a float, an integer, a boolean, a state and a sparse column: the time to read, parse and index it with the peak memory after each stage, then to open it through the app, and the frame time at three zooms. Numbers only |
//! | `wide_long_file_probe` | `#[test]` | the same of 1 000 columns by `OCTANT_PROBE_ROWS` rows (20 000 by default). Numbers only |
//! | `column_kind_probe` | `#[test]` | a file of one value column of the kind `OCTANT_PROBE_KIND` (`float`, `integer`, `boolean`, `state` or `sparse`): the peak memory, and what is still held with the channel read and indexed, per row. Run once per kind, since the peak of a process only rises. Numbers only |
//! | `opening_a_long_recording_probe` | `#[test]` | a recording of `OCTANT_PROBE_HOURS` hours of 13 channels at 100 Hz. Numbers only |
//! | `exporting_a_large_source_probe` | `#[test]` | a source of 13 channels exported to CSV while frames go on. Numbers only |
//! | `a_workspace_of_64_mib_is_read_without_a_frame_over_50_ms` | `#[test]` | a workspace file as large as may be, opened over the sample with frames at 60 Hz: none but the one that applies it may take 50 ms, and that one is bounded at one second |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::csv`, [`crate::files`]; the helpers of [`super`] |
//! | Used by | `cargo test -- --ignored` in release mode |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::files::import::import_recording;
use crate::files::workspaces::MAX_WORKSPACE_BYTES;
use crate::files::Files;
use crate::tests::headless_with_files;
use octant_origin::csv::{import, CsvOptions};
use octant_origin::ingest::recording::{ChannelInfo, RecordingWriter, SourceInfo};
use std::io::BufReader;

/// The states of a state column, in turn.
const MODES: [&str; 4] = ["IDLE", "RUN", "HOLD", "SAFE"];

/// The cell of `row` in a column of `kind`; a sparse one has a value on every
/// hundredth row.
fn cell(kind: &str, row: usize) -> String {
    match kind {
        "float" => format!("{:.3}", (row % 1_000) as f64 * 0.013),
        "integer" => (row % 10_000).to_string(),
        "boolean" => (row % 7 < 3).to_string(),
        "state" => MODES[(row / 50) % 4].to_owned(),
        "sparse" if row.is_multiple_of(100) => (row / 100).to_string(),
        "sparse" => String::new(),
        other => panic!("OCTANT_PROBE_KIND {other} is not a column kind"),
    }
}

/// Does to `channels` what the loader does once a file is read
/// (`files::import::import_bytes`).
fn index(channels: &[Channel]) {
    for channel in channels {
        if channel.is_numeric() {
            let _ = channel.numeric();
        }
        let _ = channel.gaps();
        let _ = channel.code_index();
    }
}

/// Frame times with the whole extent of `seconds` shown, then 1 % of it, then
/// 0.01 % of it, from the middle.
fn zoom_frames(harness: &mut Harness<'_, OctantApp>, seconds: usize) {
    let seconds = i64::try_from(seconds).unwrap();
    for (label, divisor) in [("whole extent", 1), ("1 %", 100), ("0.01 %", 10_000)] {
        let width = (seconds / divisor).max(2);
        let start = (seconds - width) / 2;
        let at = |second: i64| Timestamp::from_nanos(second * 1_000_000_000);
        let range = at(start)..=at(start + width);
        let state = &mut harness.state_mut().state;
        state.apply(Intent::SetVisibleRange(range));
        harness.run();
        println!("  frame at {label}: {:.2} ms", frames(harness));
    }
}

#[test]
#[ignore = "probe: run in release mode; OCTANT_PROBE_ROWS=36000000 is about 1 GB"]
fn large_file_probe() {
    // With `OCTANT_LOG=info` the app's own load line is printed too.
    crate::logging::init();
    let rows = probe_rows(2_000_000);
    let folder = Folder::new("large-probe");
    let header = "time_s,level [V],count,armed,mode,sparse";
    let path = write_rows(&folder, "mixed.csv", header, rows, |out, row| {
        write!(out, "{row}")?;
        let kinds = ["float", "integer", "boolean", "state", "sparse"];
        kinds
            .iter()
            .try_for_each(|kind| write!(out, ",{}", cell(kind, row)))
    });
    println!("{rows} rows, {:.0} MiB; {}", mib(&path), peak());

    let start = Instant::now();
    let bytes = std::fs::read(&path).unwrap();
    println!("read:  {:.2} s; {}", start.elapsed().as_secs_f64(), peak());
    let start = Instant::now();
    let result = import(&bytes, &CsvOptions::new("mixed")).unwrap();
    println!("parse: {:.2} s; {}", start.elapsed().as_secs_f64(), peak());
    drop(bytes);
    let start = Instant::now();
    index(&result.channels);
    println!("index: {:.2} s; {}", start.elapsed().as_secs_f64(), peak());
    drop(result);

    let mut harness = headless_choosing(Vec::new());
    open(&mut harness, path);
    harness.state_mut().state.gather_in_first_plot();
    harness.run();
    zoom_frames(&mut harness, rows);
}

#[test]
#[ignore = "probe: run in release mode"]
fn wide_long_file_probe() {
    const COLUMNS: usize = 1_000;
    let rows = probe_rows(20_000);
    let folder = Folder::new("wide-long-probe");
    let names: Vec<String> = (0..COLUMNS).map(|c| format!("c{c} [bar]")).collect();
    let header = format!("time_s,{}", names.join(","));
    let path = write_rows(&folder, "wide_long.csv", &header, rows, |out, row| {
        write!(out, "{row}")?;
        (0..COLUMNS).try_for_each(|column| write!(out, ",{}", (row + column) % 17))
    });
    let size = mib(&path);
    println!("{COLUMNS} columns, {rows} rows, {size:.0} MiB; {}", peak());
    let mut harness = headless_choosing(Vec::new());
    open(&mut harness, path);
    zoom_frames(&mut harness, rows);
}

#[test]
#[ignore = "probe: run in release mode, once per OCTANT_PROBE_KIND"]
fn column_kind_probe() {
    let kind = setting("OCTANT_PROBE_KIND", "float".to_owned());
    let rows = probe_rows(2_000_000);
    let folder = Folder::new("kind-probe");
    let path = write_rows(&folder, "single.csv", "time_s,value", rows, |out, row| {
        write!(out, "{row},{}", cell(&kind, row))
    });
    let before = memory::held().unwrap_or(0.0);
    let bytes = std::fs::read(&path).unwrap();
    let result = import(&bytes, &CsvOptions::new("kind")).unwrap();
    drop(bytes);
    index(&result.channels);
    let held = memory::held().unwrap_or(0.0) - before;
    let peak = memory::most_held().unwrap_or(0.0) - before;
    let size = mib(&path);
    println!(
        "{kind}: {rows} rows, file {size:.0} MiB; peak +{peak:.0} MiB ({:.1} x the file), held +{held:.0} MiB = {:.1} bytes a row",
        peak / size,
        held * 1_048_576.0 / rows as f64,
    );
}

/// Writes a recording of [`CHANNELS`] channels sampled together at 100 Hz for
/// `lines` lines, ten thousand at a time.
fn write_long_recording(path: &Path, lines: usize) {
    const CHUNK: usize = 10_000;
    let file = BufWriter::new(File::create(path).unwrap());
    let mut writer = RecordingWriter::new(file).unwrap();
    let source = SourceInfo {
        name: "probe".to_owned(),
        description: "probe".to_owned(),
        version: "0".to_owned(),
        started: time_of(0, 0),
    };
    writer.source(&source).unwrap();
    let channels = (0..CHANNELS).map(|n| ChannelInfo {
        segment: format!("ch{n}"),
        label: format!("ch{n}"),
        unit: None,
    });
    writer.layout(&channels.collect::<Vec<_>>()).unwrap();
    for from in (0..lines).step_by(CHUNK) {
        let chunk = from..(from + CHUNK).min(lines);
        let times = chunk.clone().map(|line| time_of(line, 10_000_000));
        let times: Vec<Timestamp> = times.collect();
        for channel in 0..CHANNELS {
            let value = |line: usize| (line as f64 * 0.01 + channel as f64).sin();
            let values: Vec<f64> = chunk.clone().map(value).collect();
            writer.samples(channel, &times, &values).unwrap();
        }
    }
    writer.finish().unwrap();
}

/// The channels of the long recording: what the reference board sends.
const CHANNELS: usize = 13;

/// Opens a recording of `OCTANT_PROBE_HOURS` hours (1 by default; 24 is a day,
/// a file of about 1.8 GB), written with the recording writer, through the
/// app's loader, and prints the time and the peak memory.
#[test]
#[ignore = "probe: run in release mode; OCTANT_PROBE_HOURS=24 is a day of 13 channels at 100 Hz"]
fn opening_a_long_recording_probe() {
    let hours: usize = setting("OCTANT_PROBE_HOURS", 1);
    let folder = Folder::new("long-recording-probe");
    let path = folder.0.join("probe.octrec");
    write_long_recording(&path, hours * 3_600 * 100);
    let begun = Instant::now();
    let source = import_recording(
        BufReader::with_capacity(1 << 20, File::open(&path).unwrap()),
        std::fs::metadata(&path).unwrap().len(),
        "probe".to_owned(),
        "probe.octrec".to_owned(),
        path.clone(),
        begun,
    )
    .unwrap();
    println!(
        "{hours} h, {CHANNELS} channels, 100 Hz: {} samples a channel, file {:.0} MiB, opened in {:.1} s, {}",
        source.rows,
        mib(&path),
        begun.elapsed().as_secs_f64(),
        peak()
    );
}

/// Exports a source of 13 channels sampled together, `OCTANT_PROBE_ROWS` rows
/// each (8 640 000 by default, a day at 100 Hz), to a CSV file through the app,
/// while the harness keeps drawing frames; prints the export time, the file
/// size, the peak memory and the frames while it ran.
#[test]
#[ignore = "probe: run in release mode; writes a file of about 2.2 GB at the default size"]
fn exporting_a_large_source_probe() {
    /// A frame, and the rest a screen leaves the worker.
    fn frame(harness: &mut Harness<'_, OctantApp>) -> f64 {
        let took = milliseconds(|| harness.step());
        std::thread::sleep(Duration::from_millis(4));
        took
    }
    let rows = probe_rows(8_640_000);
    let folder = Folder::new("export-probe");
    let out = folder.0.join("big.csv");
    let target = out.clone();
    let mut harness = headless_with_files(move || {
        Files::with_picker(Box::new(|_| None))
            .with_export_picker(Box::new(move |_, _| Some(target.clone())))
    });
    open_big(&mut harness, 13, rows, 10_000_000);
    let idle = Times((0..300).map(|_| frame(&mut harness)).collect());
    println!("without an export: {idle}");

    let context = harness.ctx.clone();
    let command = FileCommand::ExportCsv {
        source: "big".to_owned(),
        visible: false,
    };
    let begun = Instant::now();
    harness.state_mut().run_files(command, &context);
    let copied = begun.elapsed().as_secs_f64();
    let mut during = Times::default();
    while !harness.state().state.exports().is_empty() {
        during.0.push(frame(&mut harness));
    }
    println!(
        "{rows} rows x 13: command (snapshot of the channels) {copied:.2} s, export {:.1} s, file {:.0} MiB; {}",
        begun.elapsed().as_secs_f64(),
        mib(&out),
        peak()
    );
    println!("while it exports:  {during}");
}

/// A valid workspace file of just under the 64 MiB cap, and what makes it
/// big: one million channel entries (the cap on entries), each with an id, a
/// trace and a color, about 63 bytes each, then blanks up to the size cap.
fn write_workspace_at_the_cap(folder: &Folder) -> PathBuf {
    let mut text = String::from(r#"{ "format_version": 1, "sources": [], "channels": ["#);
    for n in 0..1_000_000 {
        let comma = if n > 0 { "," } else { "" };
        let _ = fmt::Write::write_fmt(
            &mut text,
            format_args!(
                r##"{comma}{{ "id": "p/channel_{n:07}", "trace": 0, "color": "#336699" }}"##
            ),
        );
    }
    text.push_str(r#"], "views": [], "active_view": 1 }"#);
    let cap = usize::try_from(MAX_WORKSPACE_BYTES).unwrap();
    text.push_str(&" ".repeat(cap - text.len()));
    folder.file("big.octant", &text)
}

/// Opens a workspace of 64 MiB (see [`write_workspace_at_the_cap`]) through
/// the app with frames paced at 60 Hz, over a window that already holds the
/// built-in sample, and prints every frame from the drop to a second after
/// the workspace is applied. The read and parse run on a worker, so no frame
/// may take over 50 ms but the one that applies the workspace: that step (the
/// reducer's, which builds one display for each of the million channel
/// entries and frees the document) stays on the interface thread, so its time
/// is printed and only bounded, against a regression.
#[test]
#[ignore = "timing: run in release mode, takes about 10 seconds"]
fn a_workspace_of_64_mib_is_read_without_a_frame_over_50_ms() {
    /// The longest any frame but the applying one may take.
    const LIMIT_MS: f64 = 50.0;
    /// The longest the applying frame may take: a guard, not the goal.
    const APPLY_GUARD_MS: f64 = 1_000.0;

    let folder = Folder::new("workspace-64-mib");
    let path = write_workspace_at_the_cap(&folder);
    let mut harness = headless_choosing_every(Vec::new(), REAL_STEP);
    let context = harness.ctx.clone();
    harness
        .state_mut()
        .run_files(FileCommand::OpenSample, &context);
    wait_for_loads(&mut harness);
    assert_eq!(harness.state().state.sources().len(), 1);

    drop_files(&mut harness, vec![path]);
    let dropped = Instant::now();
    let mut pace = Pace::begin();
    let mut others = Times::default();
    let applying = loop {
        let took = pace.frame(&mut harness);
        if harness.state().state.workspace().is_some() {
            break took;
        }
        others.0.push(took);
        assert!(dropped.elapsed() < PROBE_OPEN_LIMIT, "it did not open");
    };
    println!(
        "applied {:.2} s after the drop, in a frame of {applying:.2} ms (the apply step {:?})",
        dropped.elapsed().as_secs_f64(),
        harness.state().workspace_apply_time(),
    );
    println!("before it: {others}");
    others.0.extend((0..60).map(|_| pace.frame(&mut harness)));
    println!("with a second after it: {others}");
    let longest = others.longest();
    assert!(
        longest < LIMIT_MS,
        "a frame took {longest:.2} ms, over {LIMIT_MS} ms"
    );
    assert!(
        applying < APPLY_GUARD_MS,
        "the applying frame took {applying:.2} ms"
    );
}
