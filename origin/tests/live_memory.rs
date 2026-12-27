//! # Live Memory
//!
//! The memory bound of a live channel: fed in the batches of a 20 kHz source
//! and trimmed after every batch, as the app does, each channel has allocated
//! at most its window and two chunks, however long it runs, and no single
//! allocation is larger than a chunk (so the doubling that used to show as
//! steps in the memory is gone).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/tests/live_memory.rs` | Tests | Arturo de los Rios | 2026-12-14 |
//!
//! ## Interface
//!
//! | Test | Checks |
//! |---|---|
//! | `sixty_four_live_channels_stay_within_their_windows_and_two_chunks` | 64 channels, a window each: the peak of the capacities they report against `64 × (window + 2 × CHUNK) × bytes a sample` and a fixed overhead, and the largest allocation after the first window |
//! | `two_hundred_and_fifty_six_live_channels_stay_within_a_gibibyte` | 256 channels at the window the 1 GiB budget gives each (ignored: it allocates the gibibyte) |
//! | `a_scaled_budget_of_256_channels_is_kept` | the same shape of 256 channels at a window of 8 192, whose bound is the scaled budget |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::{Channel, ChannelData, ChannelId, Timestamp}`, [`octant_origin::column::CHUNK`] |
//! | Used by | `cargo test` |
//!
//! ## Design
//!
//! The workspace forbids `unsafe`, so a counting global allocator is not an
//! option. The bound is checked through the capacities the channels report
//! ([`Channel::allocated_bytes`], [`Channel::largest_allocation_bytes`]): the
//! sum of what the columns and the numeric view asked the allocator for.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

// A test file: its helpers may unwrap and cast small counts.
#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_wrap,
    reason = "test code with small numbers"
)]

use octant_origin::column::CHUNK;
use octant_origin::{Channel, ChannelData, ChannelId, Timestamp};

/// What a sample costs in the bound: 8 bytes of time, 8 of value, and the
/// indexes (the app's constant for it).
const BYTES_PER_SAMPLE: usize = 21;

/// The fixed overhead of each channel in the bound: the pyramids' levels
/// round their capacities up, and a channel holds a few small structures.
const OVERHEAD_PER_CHANNEL: usize = 96 * 1024;

/// The samples of a pass: 20 kHz read in 17.6 ms.
const PER_PASS: usize = 352;

/// What a run measured.
struct Measured {
    /// The most bytes all the channels together had allocated after a pass.
    peak: usize,
    /// The most bytes all the channels together had allocated just after an
    /// append, before the trim.
    peak_before_trim: usize,
    /// The largest single allocation of a column after the first window.
    largest: usize,
}

/// A channel with its numeric view built, as a drawn plot has it.
fn live_channel(index: usize) -> Channel {
    let id = ChannelId::parse(&format!("live/c{index}")).unwrap();
    let channel = Channel::float(id, std::iter::empty::<(Timestamp, f64)>());
    let _ = channel.numeric();
    channel
}

/// Feeds `channels` channels until each has seen `passes` passes, trimming
/// to `window` and reserving after each, and measures.
fn run(channels: usize, window: usize, passes: usize) -> Measured {
    let mut all: Vec<Channel> = (0..channels).map(live_channel).collect();
    let mut measured = Measured {
        peak: 0,
        peak_before_trim: 0,
        largest: 0,
    };
    let first_window = window / PER_PASS + 2;
    for pass in 0..passes {
        let from = i64::try_from(pass * PER_PASS).unwrap();
        let times: Vec<Timestamp> = (0..PER_PASS as i64)
            .map(|n| Timestamp::from_nanos((from + n) * 50_000))
            .collect();
        for channel in &mut all {
            let values = (0..PER_PASS).map(|n| (n % 100) as f64).collect();
            channel.append(&times, ChannelData::Float(values)).unwrap();
        }
        measured.peak_before_trim = measured
            .peak_before_trim
            .max(all.iter().map(Channel::allocated_bytes).sum());
        for channel in &mut all {
            channel.trim_to(window);
            channel.reserve_open_chunk();
        }
        measured.peak = measured
            .peak
            .max(all.iter().map(Channel::allocated_bytes).sum());
        if pass > first_window {
            for channel in &all {
                measured.largest = measured.largest.max(channel.largest_allocation_bytes());
            }
        }
    }
    for channel in &all {
        assert!(channel.len() >= window, "{} kept", channel.len());
        assert!(channel.len() < window + CHUNK, "{} kept", channel.len());
    }
    measured
}

/// The bound of the allocated bytes of `channels` channels of `window`.
fn bound(channels: usize, window: usize) -> usize {
    channels * ((window + 2 * CHUNK) * BYTES_PER_SAMPLE + OVERHEAD_PER_CHANNEL)
}

#[test]
fn sixty_four_live_channels_stay_within_their_windows_and_two_chunks() {
    const WINDOW: usize = 30_000;
    let measured = run(64, WINDOW, 3 * WINDOW / PER_PASS);
    println!(
        "64 channels, window {WINDOW}: peak {} bytes against a bound of {}; before a trim {}; largest allocation {}",
        measured.peak,
        bound(64, WINDOW),
        measured.peak_before_trim,
        measured.largest
    );
    assert!(measured.peak <= bound(64, WINDOW), "{}", measured.peak);
    assert!(
        measured.peak_before_trim <= bound(64, WINDOW) + 64 * PER_PASS * BYTES_PER_SAMPLE,
        "{}",
        measured.peak_before_trim
    );
    assert!(
        measured.largest <= CHUNK * std::mem::size_of::<f64>(),
        "no allocation is larger than a chunk of a column: {}",
        measured.largest
    );
}

#[test]
fn a_scaled_budget_of_256_channels_is_kept() {
    const WINDOW: usize = 8_192;
    let measured = run(256, WINDOW, 3 * WINDOW / PER_PASS);
    println!(
        "256 channels, window {WINDOW}: peak {} bytes against a bound of {}",
        measured.peak,
        bound(256, WINDOW)
    );
    assert!(measured.peak <= bound(256, WINDOW), "{}", measured.peak);
    assert!(measured.largest <= CHUNK * std::mem::size_of::<f64>());
}

#[test]
#[ignore = "allocates a gibibyte: run on demand, in release"]
fn two_hundred_and_fifty_six_live_channels_stay_within_a_gibibyte() {
    // The window the app gives each of 256 channels: its share of 1 GiB at 21
    // bytes a sample, less two chunks.
    let window = (1_usize << 30) / (256 * BYTES_PER_SAMPLE) - 2 * CHUNK;
    let measured = run(256, window, 2 * window / PER_PASS);
    println!(
        "256 channels, window {window}: peak {} bytes of {} (1 GiB); bound {}",
        measured.peak,
        1_usize << 30,
        bound(256, window)
    );
    assert!(measured.peak <= bound(256, window), "{}", measured.peak);
    assert!(measured.peak <= (1_usize << 30) + 256 * OVERHEAD_PER_CHANNEL);
}
