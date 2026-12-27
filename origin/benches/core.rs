//! # Core Benchmarks
//!
//! Criterion benchmarks of the core's hot paths, through its public API only:
//! importing a CSV recording, building and querying the min/max index, and
//! the two visible-data queries a plot makes every frame. Run them with
//! `cargo bench -p octant-origin`; the results are summarized in the README.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/benches/core.rs` | Benchmarks | Arturo de los Rios | 2026-11-19 |
//!
//! ## Interface
//!
//! | Benchmark | Path covered |
//! |---|---|
//! | `csv_export` | [`octant_origin::csv::export`] of the same rows, read back |
//! | `csv_import` | [`octant_origin::csv::import`] on 200 000 rows of float, integer, boolean, state and sparse columns |
//! | `min_max_index` | [`MinMaxIndex::build`] over a million values, and one range query over the middle half |
//! | `statistics` | [`compute::statistics`] over a built channel of ten million samples, at a range that starts and ends inside blocks, the middle half of it, and at a hundredth of it |
//! | `difference` | [`compute::difference`] of two channels of a million samples: at the same times, and read between the samples of the second |
//! | `visible_points` | [`lod::visible_points`] on a million-sample channel at 1 920 pixels: the whole extent and 1 % of it |
//! | `visible_runs` | [`lod::visible_runs`] on a million-transition on/off channel and state channel: the whole extent and 1 % of it |
//! | `append` | building a million-sample channel with its caches, against appending 1 000 samples to it with its caches built ([`Channel::append`]) |
//! | `append_dense_transitions` | appending 1 000 samples to a built million-sample boolean channel that flips every 2 samples, with its transitions and state-mask index built: the `code_index` rebuild each append does |
//! | `trim` | dropping the oldest 125 000 samples of that channel with its caches built ([`Channel::drop_front`]) |
//! | `chunked_trim` | [`Channel::trim_to`] of one channel holding the whole 1 GiB budget (46.7 million samples) by an eighth; and the trim of 64 on/off channels at their window that toggle at every sample, caches built, after each pass of 352 appended samples, the slowest pass printed |
//! | `snapshot` | [`Channel::clone`] of a built channel of ten million samples; appending 1 000 samples to a built channel of a million while a snapshot of it exists |
//! | `silence_watch` | [`SilenceWatch::read`] over ten million samples a millisecond apart, over a hundred thousand five seconds apart, and over sixty-four live channels of which nothing is new but one sample each |
//! | `limit_watch` | [`LimitWatch::read`] over a built channel of ten million samples: none outside its limits, one in 1 000, and every other |
//! | `decode_100k_lines` | [`ingest::Framer`] and [`ingest::LineDecoder`] on 100 000 lines of 8 floats, pushed in 1 460-byte chunks |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin` (`csv`, `lod`, `Channel`, `ChannelId`, `Timestamp`); `criterion` |
//! | Used by | `cargo bench -p octant-origin` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

#![allow(
    clippy::cast_possible_wrap,
    clippy::unwrap_used,
    reason = "benchmark data is generated, and a failure to build it should abort the run"
)]

use criterion::{BatchSize, Criterion, Throughput};
use octant_origin::compute;
use octant_origin::csv::{export, import, CsvOptions};
use octant_origin::ingest::{Framer, LineDecoder};
use octant_origin::lod::{self, MinMaxIndex};
use octant_origin::silence::{Listened, SilenceWatch};
use octant_origin::watch::LimitWatch;
use octant_origin::{Channel, ChannelData, ChannelId, Limits, TimeRange, Timestamp};
use std::fmt::Write as _;
use std::hint::black_box;
use std::time::{Duration, Instant};

/// Rows of the CSV text.
const CSV_ROWS: usize = 200_000;
/// Samples (or transitions) of the channels and the index.
const SAMPLES: usize = 1_000_000;
/// The plot width queried, in pixels.
const PIXELS: usize = 1_920;

/// The time of sample `index`: one millisecond apart.
fn at(index: usize) -> Timestamp {
    Timestamp::from_nanos(index as i64 * 1_000_000)
}

/// The whole extent of a channel of [`SAMPLES`] samples, and a hundredth of it
/// from the middle.
fn ranges() -> [(&'static str, TimeRange); 2] {
    let width = SAMPLES / 100;
    let start = (SAMPLES - width) / 2;
    [
        ("whole extent", at(0)..=at(SAMPLES - 1)),
        ("1 percent", at(start)..=at(start + width)),
    ]
}

/// A channel id under the source `bench`.
fn id(name: &str) -> ChannelId {
    ChannelId::parse(&format!("bench/{name}")).unwrap()
}

/// CSV text of [`CSV_ROWS`] rows with a float, an integer, a boolean, a state
/// and a sparse column.
fn csv_text() -> String {
    let mut text = String::from("time_s,level [V],count,armed,mode,sparse\n");
    for row in 0..CSV_ROWS {
        let sparse = if row % 100 == 0 {
            (row / 100).to_string()
        } else {
            String::new()
        };
        writeln!(
            text,
            "{row},{:.3},{},{},{},{sparse}",
            (row % 1_000) as f64 * 0.013,
            row % 10_000,
            row % 7 < 3,
            ["IDLE", "RUN", "HOLD", "SAFE"][(row / 50) % 4],
        )
        .unwrap();
    }
    text
}

/// Benchmarks [`octant_origin::csv::export`].
fn csv_export(criterion: &mut Criterion) {
    let read = import(csv_text().as_bytes(), &CsvOptions::new("bench")).unwrap();
    let channels: Vec<&Channel> = read.channels.iter().collect();
    let mut group = criterion.benchmark_group("csv_export");
    group.throughput(Throughput::Elements(read.rows as u64));
    group.sample_size(20);
    group.bench_function("200000 rows, five column kinds", |bencher| {
        bencher.iter(|| export(&channels, None, std::io::sink(), &mut |_, _| true).unwrap());
    });
    group.finish();
}

/// Benchmarks [`octant_origin::csv::import`].
fn csv_import(criterion: &mut Criterion) {
    let text = csv_text();
    let options = CsvOptions::new("bench");
    let mut group = criterion.benchmark_group("csv_import");
    group.sample_size(20);
    group.throughput(Throughput::Bytes(text.len() as u64));
    group.bench_function("200000 rows, five column kinds", |bencher| {
        bencher.iter(|| import(black_box(text.as_bytes()), &options).unwrap());
    });
    group.finish();
}

/// Benchmarks building and querying [`MinMaxIndex`].
fn min_max_index(criterion: &mut Criterion) {
    let values: Vec<f64> = (0..SAMPLES).map(|n| ((n % 1_000) as f64).sin()).collect();
    let mut group = criterion.benchmark_group("min_max_index");
    group.sample_size(20);
    group.bench_function("build over 1000000 values", |bencher| {
        bencher.iter(|| MinMaxIndex::build(black_box(&values)));
    });
    let index = MinMaxIndex::build(&values);
    group.bench_function("range over the middle half", |bencher| {
        bencher.iter(|| index.range(black_box(&values), SAMPLES / 4..SAMPLES * 3 / 4));
    });
    group.finish();
}

/// Benchmarks [`compute::statistics`] over ten million samples.
fn statistics(criterion: &mut Criterion) {
    /// Samples of the channel.
    const TEN_MILLION: usize = 10_000_000;
    let channel = Channel::float(
        id("level"),
        (0..TEN_MILLION).map(|n| (at(n), ((n % 1_000) as f64).sin())),
    );
    let _ = (channel.numeric(), channel.gaps());
    // Both ends inside blocks: not multiples of 32.
    let ranges = [
        ("middle half", at(2_500_017)..=at(7_500_029)),
        ("1 percent", at(4_950_011)..=at(5_050_023)),
    ];
    let mut group = criterion.benchmark_group("statistics");
    for (label, range) in &ranges {
        group.bench_function(format!("10 million samples, {label}"), |bencher| {
            bencher.iter(|| compute::statistics(&channel, black_box(range)));
        });
    }
    group.finish();
}

/// Benchmarks [`compute::difference`] of two channels of [`SAMPLES`] samples.
fn difference(criterion: &mut Criterion) {
    let channel = |name: &str, period: usize| {
        let value = |n: usize| ((n % period) as f64).sin();
        let channel = Channel::float(id(name), (0..SAMPLES).map(|n| (at(n), value(n))));
        let _ = channel.gaps();
        channel
    };
    let (a, b) = (channel("a", 1_000), channel("b", 977));
    let mut group = criterion.benchmark_group("difference");
    group.throughput(Throughput::Elements(SAMPLES as u64));
    for (label, offset_ns) in [("same times", 0), ("between samples", 300_000)] {
        group.bench_function(label, |bencher| {
            bencher.iter(|| compute::difference(&a, &b, black_box(offset_ns)));
        });
    }
    group.finish();
}

/// Benchmarks [`lod::visible_points`].
fn visible_points(criterion: &mut Criterion) {
    let channel = Channel::float(
        id("level"),
        (0..SAMPLES).map(|n| (at(n), ((n % 1_000) as f64).sin())),
    );
    // Build the index once, as the loader does, so the query alone is timed.
    let _ = channel.numeric();
    let mut group = criterion.benchmark_group("visible_points");
    for (label, range) in ranges() {
        group.bench_function(label, |bencher| {
            bencher.iter(|| lod::visible_points(&channel, black_box(&range), PIXELS));
        });
    }
    group.finish();
}

/// Benchmarks [`lod::visible_runs`].
fn visible_runs(criterion: &mut Criterion) {
    let flag = Channel::boolean(id("armed"), (0..SAMPLES).map(|n| (at(n), n % 2 == 0)));
    let labels = ["IDLE", "RUN", "HOLD", "SAFE"].map(str::to_owned).to_vec();
    let mode = Channel::state(
        id("mode"),
        labels,
        (0..SAMPLES).map(|n| (at(n), u32::try_from(n % 4).unwrap())),
    )
    .unwrap();
    let _ = (flag.code_index(), mode.code_index());
    let mut group = criterion.benchmark_group("visible_runs");
    for (label, range) in ranges() {
        group.bench_function(format!("on/off, {label}"), |bencher| {
            bencher.iter(|| lod::visible_runs(&flag, black_box(&range), PIXELS));
        });
        group.bench_function(format!("state, {label}"), |bencher| {
            bencher.iter(|| lod::visible_runs(&mode, black_box(&range), PIXELS));
        });
    }
    group.finish();
}

/// A channel of [`SAMPLES`] floats with its numeric view and gaps built.
fn built_channel() -> Channel {
    let channel = Channel::float(
        id("level"),
        (0..SAMPLES).map(|n| (at(n), ((n % 1_000) as f64).sin())),
    );
    let _ = (channel.numeric(), channel.gaps());
    channel
}

/// Benchmarks [`Channel::append`] of a batch to a built channel, next to
/// building that channel.
fn append(criterion: &mut Criterion) {
    /// Samples in one appended batch.
    const BATCH: usize = 1_000;
    /// Appends timed on one copy of the channel before a fresh one is made.
    const ROUNDS: u64 = 128;
    let mut group = criterion.benchmark_group("append");
    group.sample_size(10);
    group.bench_function("build 1000000 samples with their caches", |bencher| {
        bencher.iter(built_channel);
    });
    let base = built_channel();
    // The batches follow the one sample appended untimed below, each 1 ms on.
    let batches: Vec<Vec<Timestamp>> = (0..usize::try_from(ROUNDS).unwrap())
        .map(|round| {
            let first = SAMPLES + 1 + round * BATCH;
            (first..first + BATCH).map(at).collect()
        })
        .collect();
    group.bench_function("append 1000 to a built channel of 1000000", |bencher| {
        bencher.iter_custom(|iterations| {
            let mut spent = Duration::ZERO;
            let mut remaining = iterations;
            while remaining > 0 {
                // A copy shares its columns with `base`; one untimed append
                // makes it own them, so only the appends are timed.
                let mut channel = base.clone();
                channel
                    .append(&[at(SAMPLES)], ChannelData::Float(vec![0.0]))
                    .unwrap();
                let rounds = remaining.min(ROUNDS);
                let start = Instant::now();
                for times in &batches[..usize::try_from(rounds).unwrap()] {
                    let values = ChannelData::Float(vec![0.5; BATCH]);
                    channel.append(black_box(times), values).unwrap();
                }
                spent += start.elapsed();
                remaining -= rounds;
            }
            spent
        });
    });
    group.finish();
}

/// A boolean channel of [`SAMPLES`] samples that flips every 2 samples, with
/// its transitions, state-mask index and gaps built.
fn dense_boolean_channel() -> Channel {
    let channel = Channel::boolean(
        id("flips"),
        (0..SAMPLES).map(|n| (at(n), (n / 2).is_multiple_of(2))),
    );
    let _ = (channel.transitions(), channel.code_index(), channel.gaps());
    channel
}

/// Benchmarks [`Channel::append`] of a batch to a built boolean channel with
/// a transition every 2 samples: the transitions extend, and the state-mask
/// index is rebuilt from all of them each time.
fn append_dense_transitions(criterion: &mut Criterion) {
    /// Samples in one appended batch.
    const BATCH: usize = 1_000;
    /// Appends timed on one copy of the channel before a fresh one is made.
    const ROUNDS: u64 = 128;
    let mut group = criterion.benchmark_group("append_dense_transitions");
    group.sample_size(10);
    let base = dense_boolean_channel();
    let batches: Vec<(Vec<Timestamp>, Vec<bool>)> = (0..usize::try_from(ROUNDS).unwrap())
        .map(|round| {
            let first = SAMPLES + 1 + round * BATCH;
            (
                (first..first + BATCH).map(at).collect(),
                (first..first + BATCH)
                    .map(|n| (n / 2).is_multiple_of(2))
                    .collect(),
            )
        })
        .collect();
    group.bench_function(
        "append 1000 to a built boolean channel of 1000000 flipping every 2",
        |bencher| {
            bencher.iter_custom(|iterations| {
                let mut spent = Duration::ZERO;
                let mut remaining = iterations;
                while remaining > 0 {
                    let mut channel = base.clone();
                    channel
                        .append(
                            &[at(SAMPLES)],
                            ChannelData::Boolean(vec![(SAMPLES / 2).is_multiple_of(2)]),
                        )
                        .unwrap();
                    let rounds = remaining.min(ROUNDS);
                    let start = Instant::now();
                    for (times, values) in &batches[..usize::try_from(rounds).unwrap()] {
                        channel
                            .append(black_box(times), ChannelData::Boolean(values.clone()))
                            .unwrap();
                    }
                    spent += start.elapsed();
                    remaining -= rounds;
                }
                spent
            });
        },
    );
    group.finish();
}

/// Benchmarks framing and decoding 100 000 lines of eight floats.
fn decode_100k_lines(criterion: &mut Criterion) {
    /// Lines in the stream.
    const LINES: usize = 100_000;
    /// A network packet's payload: how a serial driver or socket chunks.
    const CHUNK: usize = 1_460;
    let mut text = String::new();
    for row in 0..LINES {
        for column in 0..8 {
            if column > 0 {
                text.push(',');
            }
            write!(text, "{:.4}", (row * 8 + column) as f64 * 0.0137).unwrap();
        }
        text.push_str("\r\n");
    }
    let bytes = text.into_bytes();
    let mut group = criterion.benchmark_group("decode_100k_lines");
    group.sample_size(10);
    group.throughput(Throughput::Elements(LINES as u64));
    group.bench_function("framer and decoder, 8 floats a line", |bencher| {
        bencher.iter(|| {
            let mut framer = Framer::default();
            let mut decoder = LineDecoder::default();
            let mut samples = Vec::with_capacity(8 * LINES);
            for chunk in black_box(&bytes).chunks(CHUNK) {
                framer.push(chunk, |frame| {
                    decoder.decode_line(frame, Timestamp::UNIX_EPOCH, &mut samples);
                });
            }
            samples
        });
    });
    group.finish();
}

/// Benchmarks [`Channel::drop_front`] of an eighth of a built channel: the
/// move of the columns, with the caches following in place.
fn trim(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("trim");
    group.sample_size(10);
    let base = built_channel();
    group.bench_function("trim_1m_by_125k", |bencher| {
        bencher.iter_batched_ref(
            || {
                // A copy shares its columns with `base`; one untimed append
                // makes it own them, so only the trim itself is timed.
                let mut channel = base.clone();
                channel
                    .append(&[at(SAMPLES)], ChannelData::Float(vec![0.0]))
                    .unwrap();
                channel
            },
            |channel| channel.drop_front(black_box(SAMPLES / 8)),
            BatchSize::LargeInput,
        );
    });
    group.finish();
}

/// The window of one channel at the whole 1 GiB budget, in samples: the
/// budget over 23 bytes a sample, about 46.7 million.
const FULL_BUDGET_SAMPLES: usize = (1 << 30) / 23;

/// Channels of the many-channel trim benchmark.
const CHANNELS: usize = 64;
/// Samples a pass appends to each: 20 kHz read in 17.6 ms.
const PASS: usize = 352;

/// Benchmarks the trim of a chunked channel: one channel holding the whole
/// budget, by an eighth; and 64 on/off channels that toggle at every sample,
/// with their caches built, appended to and trimmed pass by pass.
fn chunked_trim(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("chunked_trim");
    group.sample_size(10);
    let base = Channel::float(
        id("full"),
        (0..FULL_BUDGET_SAMPLES).map(|n| (at(n), (n % 1_000) as f64)),
    );
    let _ = (base.numeric(), base.gaps());
    group.bench_function("trim_full_budget_by_an_eighth", |bencher| {
        bencher.iter_batched_ref(
            || {
                // A snapshot shares every chunk; one untimed append makes it
                // own the open one, so only the trim itself is timed.
                let mut channel = base.clone();
                channel
                    .append(&[at(FULL_BUDGET_SAMPLES)], ChannelData::Float(vec![0.0]))
                    .unwrap();
                channel
            },
            |channel| channel.trim_to(black_box(FULL_BUDGET_SAMPLES - FULL_BUDGET_SAMPLES / 8)),
            BatchSize::LargeInput,
        );
    });
    drop(base);

    // 64 channels at the window a 1 GiB budget gives each of 64.
    let window = (1 << 30) / (CHANNELS * 21) - 2 * 8_192;
    let mut flags: Vec<Channel> = (0..CHANNELS)
        .map(|c| {
            let channel = Channel::boolean(
                id(&format!("flag{c}")),
                (0..window).map(|n| (at(n), n % 2 == 0)),
            );
            let _ = (
                channel.numeric(),
                channel.gaps(),
                channel.transitions(),
                channel.code_index(),
            );
            channel
        })
        .collect();
    let mut next = window;
    let mut slowest = Duration::ZERO;
    let mut passes: Vec<Duration> = Vec::new();
    group.bench_function("trim_64_dense_on_off_channels_at_their_window", |bencher| {
        bencher.iter_custom(|rounds| {
            let mut total = Duration::ZERO;
            for _ in 0..rounds {
                let times: Vec<Timestamp> = (next..next + PASS).map(at).collect();
                for flag in &mut flags {
                    let values = (next..next + PASS).map(|n| n % 2 == 0).collect();
                    flag.append(&times, ChannelData::Boolean(values)).unwrap();
                }
                next += PASS;
                let begun = Instant::now();
                for flag in &mut flags {
                    black_box(flag.trim_to(window));
                    flag.reserve_open_chunk();
                }
                let took = begun.elapsed();
                slowest = slowest.max(took);
                passes.push(took);
                total += took;
            }
            total
        });
    });
    // Another benchmark was asked for by name.
    if passes.is_empty() {
        return;
    }
    println!("slowest pass of 64 channels (trim and reserve): {slowest:?}");
    // The passes in the order they ran, so a slow one can be told from the
    // first (which reserves every open chunk) and from the rest.
    let first = passes.first().copied().unwrap_or_default();
    let mut order: Vec<(usize, Duration)> = passes.iter().copied().enumerate().collect();
    order.sort_by_key(|&(_, took)| std::cmp::Reverse(took));
    passes.sort();
    println!(
        "  {} passes, median {:?}, 99th {:?}, first {first:?}, slowest five (pass, time) {:?}",
        passes.len(),
        passes[passes.len() / 2],
        passes[passes.len() * 99 / 100],
        &order[..order.len().min(5)],
    );
    group.finish();
}

/// Benchmarks a snapshot of a built channel of ten million samples, and an
/// append to a built channel of a million while a snapshot of it exists
/// (the first append copies the open chunk).
fn snapshots(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("snapshot");
    group.sample_size(20);
    let big = Channel::float(
        id("big"),
        (0..10_000_000).map(|n| (at(n), (n % 1_000) as f64)),
    );
    let _ = (big.numeric(), big.gaps());
    group.bench_function("clone_a_built_channel_of_10m", |bencher| {
        bencher.iter(|| black_box(big.clone()));
    });
    drop(big);
    let base = built_channel();
    group.bench_function("append_1000_beside_a_snapshot_of_1m", |bencher| {
        bencher.iter_batched_ref(
            || (base.clone(), base.clone()),
            |(channel, _snapshot)| {
                let times: Vec<Timestamp> = (SAMPLES..SAMPLES + 1_000).map(at).collect();
                channel
                    .append(&times, ChannelData::Float(vec![0.5; 1_000]))
                    .unwrap();
            },
            BatchSize::LargeInput,
        );
    });
    group.finish();
}

/// Benchmarks reading a built channel of ten million samples for what is
/// outside its limits: nothing, ten thousand excursions, and one in which
/// every other sample is.
fn limit_watch(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("limit_watch");
    group.sample_size(20);
    for (name, every) in [("none", 0), ("one_in_1000", 1_000), ("every_other", 2)] {
        let value = |n: usize| {
            if every > 0 && n.is_multiple_of(every) {
                11.0
            } else {
                5.0
            }
        };
        let channel = Channel::float(id("watched"), (0..10_000_000).map(|n| (at(n), value(n))));
        let _ = channel.numeric();
        let limits = Limits::new(None, Some(10.0)).ok();
        group.bench_function(format!("10m_{name}_outside"), |bencher| {
            bencher.iter(|| {
                // Over once the value was back for five samples.
                let settle = at(5).duration_since(at(0));
                let mut found = Vec::new();
                LimitWatch::new(limits, None, settle).read(&channel, usize::MAX, &mut found);
                black_box(found.len())
            });
        });
    }
    group.finish();
}

/// Benchmarks looking for silences: in ten million samples a millisecond
/// apart, which are passed over; in a hundred thousand five seconds apart, each
/// of which is looked at; and in sixty-four channels that a sample was added to.
fn silence_watch(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("silence_watch");
    group.sample_size(20);
    let time = |ms: usize| at(0) + Duration::from_millis(ms as u64);
    let listened = Listened::default();
    for (name, count, step) in [("10m_fast", 10_000_000, 1), ("100k_slow", 100_000, 5_000)] {
        let samples = (0..count).map(|n| (time(n * step), 0.0));
        let channel = [Channel::float(id("listened"), samples)];
        group.bench_function(name, |bencher| {
            bencher.iter(|| {
                let mut found = Vec::new();
                SilenceWatch::default().read(&channel, &listened, usize::MAX, &mut found);
                black_box(found.len())
            });
        });
    }
    let live = |count: usize| -> Vec<Channel> {
        let channels = (0..64).map(|place| {
            let samples = (0..count).map(|n| (time(n), 0.0));
            Channel::float(id(&format!("live{place}")), samples)
        });
        channels.collect()
    };
    let (before, after) = (live(100_000), live(100_001));
    let (mut known, mut found) = (SilenceWatch::default(), Vec::new());
    known.read(&before, &listened, usize::MAX, &mut found);
    group.bench_function("64_live_one_new", |bencher| {
        bencher.iter_batched(
            || known.clone(),
            |mut watch| watch.read(&after, &listened, usize::MAX, &mut Vec::new()),
            BatchSize::SmallInput,
        );
    });
    group.finish();
}

fn main() {
    let mut criterion = Criterion::default().configure_from_args();
    csv_export(&mut criterion);
    csv_import(&mut criterion);
    min_max_index(&mut criterion);
    statistics(&mut criterion);
    difference(&mut criterion);
    visible_points(&mut criterion);
    visible_runs(&mut criterion);
    append(&mut criterion);
    append_dense_transitions(&mut criterion);
    trim(&mut criterion);
    chunked_trim(&mut criterion);
    snapshots(&mut criterion);
    limit_watch(&mut criterion);
    silence_watch(&mut criterion);
    decode_100k_lines(&mut criterion);
    criterion.final_summary();
}
