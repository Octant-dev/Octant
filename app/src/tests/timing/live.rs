//! # Live Probes
//!
//! How long frames take while data arrives, while old samples are trimmed, and
//! what of it is the data itself.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/timing/live.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `a_live_source_at_10_khz_over_16_channels_follows_for_a_minute` | `#[test]` | the simulator with a plot that follows 10 s, a minute of frames at 60 Hz: the median must stay under 8 ms, the 99th percentile under a frame of 60 Hz, and nothing may be dropped. Evidence for the one-hour run, not a replacement |
//! | `a_static_recording_with_the_soak_data_frame_time` | `#[test]` | the same data from a file, with no live source: its baseline. Run it in a process of its own. Numbers only |
//! | `a_live_trim_frame_time_probe` | `#[test]` | the simulator at 20 kHz with 64 channels until they have been trimmed five times (the first after about 56 s): the frames with a trim and the others. Numbers only |
//! | `a_full_load_frame_split_probe` | `#[test]` | the same load, filled to its window, at four window sizes, following and paused, `OCTANT_PROBE_FRAMES` frames each (150 by default): the build, the tessellation and the calls for the points of the traces timed apart, and the size of the output. Numbers only; about three minutes, 2 GB |
//! | `a_live_trim_at_the_full_budget_probe` | `#[test]` | `OCTANT_TRIM_CHANNELS` channels (13, 64 or 1) filled to the 1 GiB budget and trimmed in the same frame. One process per number. Numbers only |
//! | `an_append_to_a_full_live_channel_probe` | `#[test]` | one channel at the full budget, appended to and trimmed. Numbers only |
//! | `a_followed_live_plots_automatic_value_axis_probe` | `#[test]` | how many of the frames of 5 s of following change the Automatic value range, and by how much at most. Numbers only |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | the simulator of [`crate::live`], the live door of [`crate::state`], `state::align::counting`; the helpers of [`super`] |
//! | Used by | `cargo test -- --ignored` in release mode |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::state::align::counting;
use crate::state::app_state::testing::live::layout_of;
use crate::state::live::{live_window, LIVE_MEMORY_BUDGET};
use crate::state::{LiveEvent, LiveKind};
use crate::ui::views::plot::frame::value_range;
use eframe::egui::epaint::Primitive;
use eframe::egui::vec2;
use octant_origin::ingest::ChannelSamples;
use octant_origin::lod;
use std::ops::Range;

/// A window with the simulator connected: `channels` channels at `rate_hz` on
/// a real thread.
fn simulated(rate_hz: u32, channels: usize) -> (Harness<'static, OctantApp>, LiveId) {
    let mut harness = headless_choosing_every(Vec::new(), REAL_STEP);
    let request = ConnectRequest::Simulator {
        rate_hz,
        channels,
        line_limit: None,
    };
    let id = connect_id(&mut harness, request);
    (harness, id)
}

/// Draws frames until the first samples are here.
fn wait_for_samples(harness: &mut Harness<'_, OctantApp>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !harness.state().state.has_live_source() {
        assert!(Instant::now() < deadline, "no samples arrived");
        std::thread::sleep(Duration::from_millis(5));
        harness.step();
    }
}

/// Disconnects `id` and waits until its thread has ended.
fn stop(harness: &mut Harness<'_, OctantApp>, id: LiveId) {
    let context = harness.ctx.clone();
    let app = harness.state_mut();
    app.run_live(LiveCommand::Disconnect(id), &context);
    let deadline = Instant::now() + Duration::from_secs(10);
    while harness.state().live_open() > 0 {
        assert!(Instant::now() < deadline, "the thread did not end");
        std::thread::sleep(Duration::from_millis(5));
        harness.step();
    }
}

/// How many samples the first live channel holds.
fn first_length(harness: &Harness<'_, OctantApp>) -> usize {
    let source = live_source(harness.state());
    source
        .and_then(|source| source.channels.first())
        .map_or(0, Channel::len)
}

/// Prints what the source has counted, and returns how many samples it
/// dropped.
fn print_counters(harness: &Harness<'_, OctantApp>) -> u64 {
    let source = live_source(harness.state()).expect("a live source");
    let stats = &source.live_info().expect("a live source has them").stats;
    println!(
        "samples decoded {}, dropped {} ({} batches), kept per channel {}",
        stats.decoder.samples, stats.dropped_samples, stats.dropped_messages, source.rows
    );
    stats.dropped_samples
}

#[test]
#[ignore = "timing: run in release mode, takes a minute"]
fn a_live_source_at_10_khz_over_16_channels_follows_for_a_minute() {
    /// How long the probe runs.
    const RUN: Duration = Duration::from_secs(60);
    /// The longest the median frame may take, however much has been kept.
    const MEDIAN_LIMIT_MS: f64 = 8.0;
    /// The longest the 99th percentile frame may take: a frame at 60 Hz. The
    /// window waits between frames, and one in twelve or so begins on a
    /// processor that has slowed its clock, where everything takes twice as
    /// long.
    const P99_LIMIT_MS: f64 = 16.7;

    let (mut harness, id) = simulated(10_000, 16);
    wait_for_samples(&mut harness);
    let follow = Intent::SetFollow(Some(Duration::from_secs(10)));
    harness.state_mut().state.apply(follow);

    let started = Instant::now();
    let mut pace = Pace::begin();
    let mut times = Times::default();
    while started.elapsed() < RUN {
        times.0.push(pace.frame(&mut harness));
    }
    println!("in {:.1} s, {times}", started.elapsed().as_secs_f64());
    // The counters are final once the source has stopped.
    stop(&mut harness, id);
    assert_eq!(print_counters(&harness), 0, "samples were dropped");
    let (median, p99) = (times.percentile(50), times.percentile(99));
    assert!(median < MEDIAN_LIMIT_MS, "the median frame: {median:.2} ms");
    assert!(p99 < P99_LIMIT_MS, "the 99th percentile: {p99:.2} ms");
}

#[test]
#[ignore = "measurement: run in release mode, takes about a minute and a half and 2 GB"]
fn a_live_trim_frame_time_probe() {
    /// How many trims are measured, the first with them.
    const TRIMS: usize = 5;
    /// The longest the probe runs.
    const LIMIT: Duration = Duration::from_secs(180);

    let (mut harness, _) = simulated(20_000, 64);
    let started = Instant::now();
    let mut pace = Pace::begin();
    // Frame times, split by whether a trim happened in the frame.
    let (mut with_trim, mut without) = (Times::default(), Times::default());
    let mut previous = 0;
    while with_trim.0.len() < TRIMS && started.elapsed() < LIMIT {
        let took = pace.frame(&mut harness);
        let length = first_length(&harness);
        let times = if length < previous {
            &mut with_trim
        } else {
            &mut without
        };
        times.0.push(took);
        previous = length;
    }
    println!(
        "{:.1} s, 64 channels at 20 kHz, window 1 000 000 samples",
        started.elapsed().as_secs_f64()
    );
    println!("with a trim:    {with_trim}");
    println!("without a trim: {without}");
    print_counters(&harness);
}

/// A window of the full-load probe: its width and height in pixels, and the
/// pixels per point.
type Size = (f32, f32, f32);

/// Some frames of one window under full load, and what they drew.
#[derive(Default)]
struct Load {
    /// The harness's step: logic and ui.
    build: Times,
    /// `Context::tessellate` of the shapes of the frame.
    tessellate: Times,
    /// The calls that ask for the points of the traces.
    points_time: Times,
    /// Primitives, vertices and indices of the output, of every frame.
    output: [usize; 3],
    /// The points of the traces, of every frame.
    points: u64,
    /// The frames in which the channels were trimmed.
    trimmed: Vec<usize>,
}

impl Load {
    /// Draws one frame at `scale` pixels per point, and measures it.
    fn frame(&mut self, harness: &mut Harness<'_, OctantApp>, scale: f32) {
        let before = first_length(harness);
        self.build.0.push(milliseconds(|| harness.step()));
        let counted = counting::counted();
        self.points += counted.points;
        let points_time = counted.time.as_secs_f64() * 1_000.0;
        self.points_time.0.push(points_time);
        if first_length(harness) < before {
            self.trimmed.push(self.build.0.len() - 1);
        }
        // The shapes are tessellated here, at the window's scale; the copy of
        // them is not timed.
        let shapes = harness.output().shapes.clone();
        let mut clipped = Vec::new();
        let took = milliseconds(|| clipped = harness.ctx.tessellate(shapes, scale));
        self.tessellate.0.push(took);
        self.output[0] += clipped.len();
        for clipped in &clipped {
            if let Primitive::Mesh(mesh) = &clipped.primitive {
                self.output[1] += mesh.vertices.len();
                self.output[2] += mesh.indices.len();
            }
        }
    }

    /// Prints the row of the table, and the ten slowest frames under it.
    fn print(&self, (width, height, scale): Size, paused: bool) {
        let frames = self.build.0.len();
        let spread = |times: &Times| {
            let (median, p99) = (times.percentile(50), times.percentile(99));
            let (mean, longest) = (times.mean(), times.longest());
            format!("{mean:6.2} {median:6.2} {p99:6.2} {longest:6.2}")
        };
        println!(
            "{width:>4.0}x{height:<4.0} {scale:>4.1} {:>9} | {} | {} | {} | {:>8} {:>9} {:>9} | {:>9} {:>5}",
            if paused { "paused" } else { "following" },
            spread(&self.build),
            spread(&self.tessellate),
            spread(&self.points_time),
            self.output[0] / frames,
            self.output[1] / frames,
            self.output[2] / frames,
            self.points / frames as u64,
            self.trimmed.len()
        );
        let mut slowest: Vec<(usize, f64)> = self.build.0.iter().copied().enumerate().collect();
        slowest.sort_by(|a, b| b.1.total_cmp(&a.1));
        let slowest = slowest.iter().take(10).map(|(frame, time)| {
            let trim = self.trimmed.contains(frame);
            format!("{time:.1}{}", if trim { " trim" } else { "" })
        });
        let slowest: Vec<String> = slowest.collect();
        println!("          slowest builds: {}", slowest.join(", "));
    }
}

/// Gives the window the size `size`, and pauses the plot if it is to be.
fn resize(harness: &mut Harness<'_, OctantApp>, (width, height, scale): Size, paused: bool) {
    // The pass a new scale takes effect in keeps the old window, rescaled,
    // whatever size is set with it: the size comes after.
    harness.ctx.set_pixels_per_point(scale);
    harness.step();
    harness.set_size(vec2(width / scale, height / scale));
    if paused {
        // A drag that does not end at the newest data pauses following: ten
        // seconds that end a second behind it.
        let source = live_source(harness.state()).expect("a live source");
        let span = source.channels[0].time_span().expect("it has samples");
        let end = span.end().as_nanos() - 1_000_000_000;
        let range = Timestamp::from_nanos(end - 10_000_000_000)..=Timestamp::from_nanos(end);
        let state = &mut harness.state_mut().state;
        state.apply(Intent::SetVisibleRange(range));
    }
}

#[test]
#[ignore = "measurement: run in release mode, takes about three minutes and 2 GB"]
fn a_full_load_frame_split_probe() {
    /// Frames run, not timed, after a change of size.
    const WARM_UP: usize = 10;
    /// The longest the fill is waited for.
    const FILL_LIMIT: Duration = Duration::from_secs(120);
    /// The windows measured.
    const SIZES: [Size; 4] = [
        (1_920.0, 1_080.0, 1.0),
        (2_560.0, 1_440.0, 1.0),
        (3_840.0, 2_160.0, 1.0),
        (2_560.0, 1_440.0, 1.5),
    ];

    // Frames timed at each size: a frame costs about 100 ms here (the build,
    // the tessellation and the copy of the shapes), so 300 frames at each of
    // the eight rows would take five minutes; 150 keep the probe under three.
    // `OCTANT_PROBE_FRAMES=300` runs the longer one.
    let frames_each: usize = setting("OCTANT_PROBE_FRAMES", 150);
    let (mut harness, _) = simulated(20_000, 64);
    // The fill is not timed: the frames run, paced, until the first channel
    // has been trimmed once, which is when it has reached its window.
    let filling = Instant::now();
    let mut pace = Pace::begin();
    let mut most = 0;
    while first_length(&harness) >= most {
        most = first_length(&harness);
        assert!(filling.elapsed() < FILL_LIMIT, "the window did not fill");
        pace.frame(&mut harness);
    }
    let seconds = filling.elapsed().as_secs_f64();
    println!("filled to {most} samples a channel after {seconds:.0} s");
    println!(
        "{:>9} {:>4} {:>9} | {:^27} | {:^27} | {:^27} | {:>8} {:>9} {:>9} | {:>9} {:>5}",
        "size",
        "ppp",
        "plot",
        "build ms",
        "tessellate ms",
        "points time ms",
        "prims",
        "vertices",
        "indices",
        "points",
        "trims"
    );
    let each = "mean p50 p99 max";
    println!(
        "{:>24} | {each:^27} | {each:^27} | {each:^27} | the mean of a frame",
        ""
    );
    for paused in [false, true] {
        for size in SIZES {
            resize(&mut harness, size, paused);
            let mut pace = Pace::begin();
            for _ in 0..WARM_UP {
                pace.frame(&mut harness);
            }
            let (width, height, scale) = size;
            let drawn = harness.ctx.content_rect().size() * scale;
            let off = (drawn - vec2(width, height)).length();
            assert!(off < 1.5, "{drawn} drawn, not {width} x {height}");
            let _ = counting::counted();
            let mut load = Load::default();
            for _ in 0..frames_each {
                load.frame(&mut harness, scale);
                pace.wait();
            }
            load.print(size, paused);
        }
    }
    print_counters(&harness);
}

#[test]
#[ignore = "timing: run in release mode, takes a minute"]
fn a_static_recording_with_the_soak_data_frame_time() {
    /// Rows: what the soak holds per channel after its minute.
    const ROWS: usize = 600_200;
    /// Columns, as in the soak.
    const COLUMNS: usize = 16;
    /// Frames, as in the soak (a minute at 60 Hz).
    const FRAMES: usize = 3_600;

    let folder = Folder::new("static-soak");
    let names: Vec<String> = (0..COLUMNS).map(|c| format!("c{c} [V]")).collect();
    let header = format!("time_s,{}", names.join(","));
    let path = write_rows(&folder, "static.csv", &header, ROWS, |out, row| {
        write!(out, "{:.4}", row as f64 * 0.0001)?;
        (1..=COLUMNS).try_for_each(|column| {
            let phase = (row % 1_000) as f64 * 0.00628 * column as f64;
            write!(out, ",{:.3}", 10.0 * column as f64 + phase.sin())
        })
    });
    let mut harness = headless_choosing_every(Vec::new(), REAL_STEP);
    open(&mut harness, path);
    let state = &mut harness.state_mut().state;
    let end = *state.time().unwrap().extent().end();
    let start = Timestamp::from_nanos(end.as_nanos() - 10_000_000_000);
    state.apply(Intent::SetVisibleRange(start..=end));
    harness.run();

    let mut pace = Pace::begin();
    let times = Times((0..FRAMES).map(|_| pace.frame(&mut harness)).collect());
    println!("static recording: {times}");
}

#[test]
#[ignore = "measurement: prints numbers, takes a few seconds"]
fn a_followed_live_plots_automatic_value_axis_probe() {
    /// The plot's width in pixels for the query (a wide plot).
    const PIXELS: usize = 1_200;
    let (mut harness, id) = simulated(100, 4);
    wait_for_samples(&mut harness);
    // Fill the window first, so the 5 s measured are a window sliding over data.
    let mut pace = Pace::begin();
    let filling = Instant::now();
    while filling.elapsed() < Duration::from_secs(12) {
        pace.frame(&mut harness);
    }
    let started = Instant::now();
    let mut ranges: Vec<(f64, f64)> = Vec::new();
    while started.elapsed() < Duration::from_secs(5) {
        pace.frame(&mut harness);
        let state = &harness.state().state;
        let window = state.time_for(ViewId(1)).unwrap();
        let plot = state.views().get(ViewId(1)).unwrap().kind.plot().unwrap();
        let channels = plot.channels.iter().filter_map(|id| state.channel(id));
        let traces: Vec<_> = channels
            .map(|channel| lod::visible_points(channel, window.visible(), PIXELS))
            .collect();
        ranges.push(value_range(None, &traces.iter().collect::<Vec<_>>()));
    }
    let mut changed = 0;
    let (mut low, mut high, mut span_change) = (0.0_f64, 0.0_f64, 0.0_f64);
    let span = |range: (f64, f64)| range.1 - range.0;
    for pair in ranges.windows(2) {
        let (before, after) = (pair[0], pair[1]);
        changed += usize::from(before != after);
        low = low.max((after.0 - before.0).abs());
        high = high.max((after.1 - before.1).abs());
        span_change = span_change.max((span(after) - span(before)).abs());
    }
    let spans = ranges.iter().copied().map(span);
    let lowest = spans.clone().fold(f64::INFINITY, f64::min);
    let highest = spans.fold(f64::NEG_INFINITY, f64::max);
    println!(
        "value axis, Automatic, following 10 s of 4 channels at 100 Hz: {} frames in {:.1} s",
        ranges.len(),
        started.elapsed().as_secs_f64()
    );
    println!(
        "  range changed on {changed} of {} frame steps; largest change: low {low:.4}, high {high:.4}; span {lowest:.3} to {highest:.3} (largest span change in one frame {span_change:.4})",
        ranges.len().saturating_sub(1)
    );
    stop(&mut harness, id);
}

/// The live trim at the full budget: `OCTANT_TRIM_CHANNELS` channels (13 by
/// default) are filled through the state's live door to their window plus an
/// eighth, then one message more makes every channel cross its limit in the
/// same frame, and frames go on until every channel is back to its window.
/// Prints the worst and the mean frame time of those frames, how many it took,
/// and the process's peak memory against the budget. One process per number, so
/// the peak is its own:
///
/// ```text
/// $env:OCTANT_TRIM_CHANNELS = "64"; cargo test --release -p octant a_live_trim_at_the_full_budget_probe -- --ignored --nocapture
/// ```
///
/// A drawn frame is a `harness.step`, which also runs the live poll.
#[test]
#[ignore = "measurement: run in release mode, one OCTANT_TRIM_CHANNELS per process, up to 2 GB"]
fn a_live_trim_at_the_full_budget_probe() {
    /// Samples per channel in one injected message while filling.
    const CHUNK: usize = 250_000;
    let channels: usize = setting("OCTANT_TRIM_CHANNELS", 13);
    let rate: i64 = setting("OCTANT_TRIM_RATE", 100);
    let mut harness = headless_choosing_every(Vec::new(), REAL_STEP);
    let id = LiveId(0);
    let names: Vec<String> = (1..=channels).map(|n| format!("ch{n}")).collect();
    let state = &mut harness.state_mut().state;
    let _ = state.receive_live(LiveEvent::Started {
        id,
        name: "probe".to_owned(),
        kind: LiveKind::Simulator,
        description: "probe".to_owned(),
    });
    let layout = layout_of(&names);
    let _ = state.receive_live(LiveEvent::Layout { id, layout });
    let window = live_window(channels, LIVE_MEMORY_BUDGET);
    let limit = window + window / 8;
    let step_ns = 1_000_000_000 / rate;
    // The samples `numbers` of every channel.
    let batches_of = |numbers: Range<usize>| -> Vec<ChannelSamples> {
        let of = |channel| ChannelSamples {
            channel,
            times: numbers.clone().map(|n| time_of(n, step_ns)).collect(),
            values: numbers.clone().map(|n| (n % 1_000) as f64).collect(),
        };
        (0..channels).map(of).collect()
    };
    let send = |harness: &mut Harness<'_, OctantApp>, batches| {
        let state = &mut harness.state_mut().state;
        let _ = state.receive_live(LiveEvent::Samples { id, batches });
        // A poll between messages, as the live source has: the staged pass
        // keeps the columns' reserved memory at the window's.
        harness.step();
    };
    for from in (0..limit).step_by(CHUNK) {
        send(&mut harness, batches_of(from..(from + CHUNK).min(limit)));
    }
    harness.step();
    // The gaps of every channel are built, as drawing the plot would.
    let source = live_source(harness.state()).expect("a live source");
    for channel in &source.channels {
        let _ = channel.gaps();
    }
    println!(
        "{channels} channels at {rate} Hz, window {window} samples, filled to the limit {limit}; {}",
        peak()
    );
    // One message makes every channel cross its limit in the same frame: a
    // small one, as the poll takes them, for it is the trim that is measured,
    // not the append. The batches are built before the clock starts.
    let batches = batches_of(limit..limit + 1_000);
    let mut trimming = Times(vec![milliseconds(|| send(&mut harness, batches))]);
    let longest = |harness: &Harness<'_, OctantApp>| {
        let source = live_source(harness.state()).expect("a live source");
        source.channels.iter().map(Channel::len).max().unwrap_or(0)
    };
    let deadline = Instant::now() + Duration::from_secs(120);
    while longest(&harness) > limit && Instant::now() < deadline {
        trimming.0.push(milliseconds(|| harness.step()));
    }
    // Frames after, with nothing to trim: what drawing the plot costs.
    let steady = (0..20).map(|_| milliseconds(|| harness.step()));
    let steady = Times(steady.collect());
    println!(
        "until every channel is back: {trimming}; longest channel now {}; {}",
        longest(&harness),
        peak()
    );
    println!("each (ms): {:.1?}; without a trim: {steady}", trimming.0);
}

/// One live channel at the full memory budget with its gaps and numeric view
/// built, appended to 4 096 samples at a time with a trim after each, for
/// three cycles of its window: the slowest append and the slowest trim (the
/// gap median must not be computed over the whole channel).
#[test]
#[ignore = "measurement: run in release mode; holds about 1.5 GB"]
fn an_append_to_a_full_live_channel_probe() {
    /// Samples in one append.
    const APPEND: usize = 4_096;
    /// How many times the channel gains, and loses, an eighth of its window.
    const CYCLES: usize = 3;
    let window = live_window(1, LIVE_MEMORY_BUDGET);
    let samples = |numbers: Range<usize>| -> (Vec<Timestamp>, ChannelData) {
        let times = numbers.clone().map(|n| time_of(n, 10_000_000));
        let values = numbers.map(|n| (n % 1_000) as f64);
        (times.collect(), ChannelData::Float(values.collect()))
    };
    let (times, values) = samples(0..window);
    let id = ChannelId::parse("probe/ch1").unwrap();
    let mut channel = Channel::new(id, times, values).unwrap();
    let _ = (channel.numeric(), channel.gaps());
    // As the app does: the open chunk reserved whole after each batch.
    channel.reserve_open_chunk();
    let (mut appends, mut trims) = (Times::default(), Times::default());
    for index in 0..CYCLES * (window / 8) / APPEND {
        let from = window + index * APPEND;
        let (times, values) = samples(from..from + APPEND);
        let appended = milliseconds(|| channel.append(&times, values).unwrap());
        if appended > 1.0 {
            println!("append {index}: {appended:.1} ms");
        }
        appends.0.push(appended);
        trims.0.push(milliseconds(|| {
            channel.trim_to(window);
            channel.reserve_open_chunk();
        }));
    }
    let slow = appends.0.iter().filter(|time| **time > 1.0).count();
    println!(
        "{window} samples, {} appends of {APPEND}: slowest append {:.2} ms ({slow} over 1 ms), slowest trim {:.2} ms; {}",
        appends.0.len(),
        appends.longest(),
        trims.longest(),
        peak()
    );
}
