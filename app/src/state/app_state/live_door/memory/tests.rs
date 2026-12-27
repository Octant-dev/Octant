//! # Live Door: Memory Tests
//!
//! What a live sample costs, the window the budget leaves each channel, and the
//! trim.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/live_door/memory/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | the tests | `#[test]` fns | named for what they show, each traced by an LLR in `requirements/` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`]; [`crate::state::app_state::testing::live`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::state::app_state::testing::channel_id;
use crate::state::app_state::testing::live::{
    at, batch, connected, end, id, layout, lengths, lengths_of, live_sources, named, samples,
    start, typed_channel_of, typed_descriptions, typed_layout, values_batch,
};
use crate::state::live::{LIVE_MEMORY_BUDGET, MAX_LIVE_CHANNELS};
use crate::state::LiveEvent;
use octant_origin::column::CHUNK;
use octant_origin::ingest::Layout;
use octant_origin::{Channel, ChannelDescription, ChannelKind};

#[test]
fn after_more_than_the_window_the_channel_stays_under_the_window_and_a_chunk() {
    let window = 4_096;
    let mut state = connected();
    state.set_live_window(window);
    let mut next = 0;
    for _ in 0..80 {
        samples(&mut state, 1, vec![batch(0, next, 500)]);
        // The poll trims after the messages it took.
        state.trim_live_sources();
        next += 500;
        let len = lengths(&state)[0];
        assert!(len < window + CHUNK, "{len} samples kept");
    }
    let channel = state.channel(&channel_id("sim/a")).unwrap();
    assert!(channel.len() >= window);
    assert_eq!(channel.times().last().copied(), Some(at(next - 1)));
    assert!(state.sources()[0].live_info().unwrap().trimmed);
    let time = state.time().unwrap();
    assert_eq!(*time.extent().end(), at(next - 1));
    assert_eq!(
        *time.extent().start(),
        *channel.time_span().unwrap().start(),
        "after a trim the extent starts at the oldest sample kept"
    );
}

/// A live source `name` of `channels` channels with one sample each, so that
/// it exists and counts against the shared budget.
fn live_of(state: &mut AppState, n: u64, name: &str, channels: usize) {
    start(state, n, name);
    let names: Vec<String> = (0..channels).map(|c| format!("c{c}")).collect();
    let _ = layout(state, n, &names);
    let _ = samples(state, n, vec![batch(0, 0, 1)]);
}

#[test]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the measured cost is a small positive number of bytes"
)]
fn a_sample_of_a_live_channel_costs_what_the_budget_constant_says() {
    use crate::state::live::BYTES_PER_LIVE_SAMPLE;
    const SAMPLES: i64 = 1_000_000;
    const BATCH: i64 = 4_096;
    let mut state = connected();
    state.set_live_window(usize::MAX / 2);
    let channel_id = channel_id("sim/a");
    // The numeric view and the gaps are built, as a drawn plot builds them,
    // so they grow with every append.
    let _ = samples(&mut state, 1, vec![batch(0, 0, 1)]);
    {
        let channel = state.channel(&channel_id).unwrap();
        let _ = channel.numeric();
        let _ = channel.gaps();
    }
    let mut next = 1;
    while next < SAMPLES {
        let count = BATCH.min(SAMPLES - next);
        let _ = samples(&mut state, 1, vec![batch(0, next, count)]);
        next += count;
    }
    let channel = state.channel(&channel_id).unwrap();
    assert_eq!(channel.len(), usize::try_from(SAMPLES).unwrap());
    let per_sample = channel.used_bytes() as f64 / SAMPLES as f64;
    // 8 bytes of time and 8 of value, and the min/max index, the sums index
    // and block starts: a little over 20 bytes. The constant is that rounded
    // up (the two chunks a channel has allocated beyond its window are
    // taken off the window, not added to the cost).
    assert!(per_sample > 20.0 && per_sample < 20.5, "{per_sample}");
    assert_eq!(
        BYTES_PER_LIVE_SAMPLE,
        per_sample.ceil() as usize,
        "measured {per_sample} bytes a sample"
    );
}

/// Feeds `count` samples to channel 0 of connection `n` in batches.
fn feed(state: &mut AppState, n: u64, channels: usize, count: i64) {
    let mut next = 1;
    while next < count {
        let size = 4_096.min(count - next);
        let batches = (0..channels).map(|c| batch(c, next, size)).collect();
        let _ = samples(state, n, batches);
        next += size;
    }
}

#[test]
fn the_window_is_the_budget_over_every_live_channel_and_shrinks_as_sources_come() {
    use crate::state::live::{live_window, BYTES_PER_LIVE_SAMPLE, LIVE_MEMORY_BUDGET};
    let mut state = AppState::default();
    live_of(&mut state, 1, "board", 13);
    let thirteen = LIVE_MEMORY_BUDGET / (13 * BYTES_PER_LIVE_SAMPLE) - 2 * CHUNK;
    assert_eq!(state.live_window(), thirteen);
    assert_eq!(state.live_window(), live_window(13, LIVE_MEMORY_BUDGET));
    // 250 000 samples in the first source's first channel: under its
    // window of about 4.1 million, so none is trimmed.
    feed(&mut state, 1, 1, 250_000);
    assert_eq!(
        state.channel(&channel_id("board/c0")).unwrap().len(),
        250_000
    );
    // A second source of 256 channels: both windows shrink to the budget
    // over 269 channels.
    live_of(&mut state, 2, "rig", 256);
    let both = LIVE_MEMORY_BUDGET / (269 * BYTES_PER_LIVE_SAMPLE) - 2 * CHUNK;
    assert_eq!(state.live_window(), both);
    assert!(both < 250_000, "the first source is now over its window");
    // An append no longer trims: the staged pass the poll runs does.
    let _ = samples(&mut state, 1, vec![batch(0, 250_000, 10)]);
    assert_eq!(
        state.channel(&channel_id("board/c0")).unwrap().len(),
        250_010,
        "the append left the channel as it was"
    );
    state.trim_live_sources();
    let len = state.channel(&channel_id("board/c0")).unwrap().len();
    assert!(
        len < both + CHUNK && len >= both,
        "{len} against a window of {both}"
    );
}

/// How many channels of the first `channels` of source `name` hold the
/// window and a chunk or more: the most a trim leaves is less.
fn over_the_limit(state: &AppState, name: &str, channels: usize) -> usize {
    let limit = state.live_window() + CHUNK;
    (0..channels)
        .filter(|c| {
            state
                .channel(&channel_id(&format!("{name}/c{c}")))
                .unwrap()
                .len()
                >= limit
        })
        .count()
}

#[test]
fn one_pass_trims_every_live_channel_of_every_source() {
    let mut state = AppState::default();
    live_of(&mut state, 1, "board", 20);
    feed(&mut state, 1, 20, 250_000);
    end(&mut state, 1);
    live_of(&mut state, 2, "rig", 3);
    feed(&mut state, 2, 3, 250_000);
    // A source of 256 channels shrinks the window under the 250 000 the
    // twenty channels hold.
    live_of(&mut state, 3, "extra", 256);
    let window = state.live_window();
    assert!(window < 250_000 - CHUNK);
    assert_eq!(over_the_limit(&state, "board", 20), 20);
    assert_eq!(over_the_limit(&state, "rig", 3), 3);
    // An append leaves it alone: only the pass trims.
    let before = state.channel(&channel_id("rig/c0")).unwrap().len();
    let _ = samples(&mut state, 2, vec![batch(0, 250_000, 100)]);
    assert_eq!(
        state.channel(&channel_id("rig/c0")).unwrap().len(),
        before + 100,
        "no trim in the append"
    );
    state.trim_live_sources();
    assert_eq!(over_the_limit(&state, "board", 20), 0);
    assert_eq!(over_the_limit(&state, "rig", 3), 0);
    for (name, count) in [("board", 20), ("rig", 3)] {
        for c in 0..count {
            let len = state
                .channel(&channel_id(&format!("{name}/c{c}")))
                .unwrap()
                .len();
            assert!(
                len >= window && len < window + CHUNK,
                "{name}/c{c}: {len} for a window of {window}"
            );
        }
    }
    let source = live_sources(&state)[0];
    assert!(source.live_info().unwrap().trimmed);
    assert_eq!(
        source.rows,
        state.channel(&channel_id("board/c0")).unwrap().len()
    );
}

#[test]
fn many_sources_never_take_a_channel_below_the_floor() {
    use crate::state::live::{live_window, MIN_LIVE_WINDOW};
    let mut state = AppState::default();
    for n in 0..16 {
        live_of(&mut state, n + 1, &format!("s{n}"), MAX_LIVE_CHANNELS);
    }
    assert!(state.live_window() >= MIN_LIVE_WINDOW);
    assert_eq!(
        state.live_window(),
        live_window(16 * 256, LIVE_MEMORY_BUDGET)
    );
    assert_eq!(
        live_window(1_000_000, LIVE_MEMORY_BUDGET),
        MIN_LIVE_WINDOW,
        "the floor holds"
    );
    assert_eq!(
        live_window(0, LIVE_MEMORY_BUDGET),
        live_window(1, LIVE_MEMORY_BUDGET),
        "no channels is one"
    );
}

#[test]
fn adding_a_source_shrinks_what_the_first_keeps_in_the_next_pass() {
    let mut state = AppState::default();
    live_of(&mut state, 1, "board", 1);
    feed(&mut state, 1, 1, 400_000);
    let alone = state.live_window();
    let len = |state: &AppState| state.channel(&channel_id("board/c0")).unwrap().len();
    state.trim_live_sources();
    assert_eq!(
        len(&state),
        400_000,
        "the window of one channel holds it all"
    );
    live_of(&mut state, 2, "rig", 256);
    let shared = state.live_window();
    assert!(shared < alone && shared + CHUNK < 400_000);
    assert_eq!(len(&state), 400_000, "nothing is trimmed before the pass");
    state.trim_live_sources();
    assert!(len(&state) >= shared && len(&state) < shared + CHUNK);
}

#[allow(clippy::cast_possible_wrap, reason = "test data is small")]
/// Delivers `passes` passes of `per_pass` samples to each of `channels`
/// channels of a source, trimming after each, and returns the largest length
/// and the largest allocated bytes any channel had after a trim, once
/// `warm_up` passes had gone.
fn deliver_and_trim(
    state: &mut AppState,
    (channels, per_pass): (usize, i64),
    (warm_up, passes): (usize, usize),
) -> (usize, usize) {
    let (mut longest, mut allocated) = (0, 0);
    for pass in 0..passes {
        let from = pass as i64 * per_pass;
        let batches = (0..channels)
            .map(|channel| batch(channel, from, per_pass))
            .collect();
        let _ = samples(state, 1, batches);
        state.trim_live_sources();
        if pass >= warm_up {
            for channel in &live_sources(state)[0].channels {
                longest = longest.max(channel.len());
                allocated = allocated.max(channel.allocated_bytes());
            }
        }
    }
    (longest, allocated)
}

/// A state with one source of `channels` channels and a window of `window`.
fn many_channels(channels: usize, window: usize) -> AppState {
    let mut state = AppState::default();
    start(&mut state, 1, "many");
    let names: Vec<String> = (0..channels).map(|n| format!("c{n}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    layout(&mut state, 1, &refs);
    let _ = samples(&mut state, 1, vec![batch(0, 0, 1)]);
    state.set_live_window(window);
    state
}

#[test]
fn passes_of_any_size_keep_a_channel_under_its_window_and_a_chunk_and_its_memory_bounded() {
    const CHANNELS: usize = 8;
    const WINDOW: usize = 20_000;
    // A pass of 333 samples (many small passes) and of 6 667 (a few large).
    for per_pass in [333_i64, 6_667] {
        let mut state = many_channels(CHANNELS, WINDOW);
        let (longest, allocated) = deliver_and_trim(&mut state, (CHANNELS, per_pass), (150, 400));
        assert!(
            longest < WINDOW + CHUNK + usize::try_from(per_pass).unwrap(),
            "length {longest}"
        );
        // Time and value, 16 bytes a sample, in the window and two chunks
        // and the pass that was just appended.
        let bound = 16 * (WINDOW + 2 * CHUNK + usize::try_from(per_pass).unwrap());
        assert!(allocated <= bound, "{allocated} bytes against {bound}");
    }
}

#[test]
fn a_trimmed_state_and_on_off_channel_keep_their_newest_samples_and_their_labels() {
    let window = 1_024;
    let mut state = AppState::default();
    typed_layout(&mut state, 1, typed_descriptions());
    state.set_live_window(window);
    let mut next = 0_i64;
    for _ in 0..40 {
        let modes: Vec<f64> = (next..next + 500).map(|n| (n % 3) as f64).collect();
        let flags: Vec<f64> = (next..next + 500).map(|n| (n % 2) as f64).collect();
        samples(
            &mut state,
            1,
            vec![values_batch(0, next, &modes), values_batch(1, next, &flags)],
        );
        state.trim_live_sources();
        next += 500;
    }
    let mode = typed_channel_of(&state, "mode");
    let button = typed_channel_of(&state, "btn");
    for channel in [&mode, &button] {
        assert!(channel.len() >= window, "{} kept", channel.len());
        assert!(channel.len() < window + CHUNK, "{} kept", channel.len());
        assert_eq!(channel.times().last().copied(), Some(at(next - 1)));
    }
    assert_eq!(mode.state_labels().unwrap(), ["IDLE", "MASKED", "BUSY"]);
    assert_eq!(button.kind(), ChannelKind::Boolean);
    // The newest value is the one the device sent last.
    let last = next - 1;
    assert_eq!(
        mode.value(mode.len() - 1),
        Some(octant_origin::Value::State {
            code: u32::try_from(last % 3).unwrap(),
            label: ["IDLE", "MASKED", "BUSY"][usize::try_from(last % 3).unwrap()],
        })
    );
    assert_eq!(
        button.value(button.len() - 1),
        Some(octant_origin::Value::Boolean(last % 2 == 1))
    );
    assert!(state.sources()[0].live_info().unwrap().trimmed);
}

#[test]
fn a_budget_of_256_mib_limits_the_channels_of_a_live_source() {
    use crate::state::live::{live_window, LIVE_MEMORY_BUDGET};
    use crate::state::Intent;
    const MIB: usize = 1 << 20;
    let mut state = AppState::default();
    state.apply(Intent::SetLiveMemory(256));
    live_of(&mut state, 1, "rig", 256);
    let window = live_window(256, 256 * MIB);
    assert_eq!(state.live_window(), window);
    assert!(window < live_window(256, LIVE_MEMORY_BUDGET) / 3);
    // One channel goes past its window and a chunk: the trim brings it back
    // to the window the budget leaves it, to within a chunk.
    let count = i64::try_from(window + CHUNK + 1_000).unwrap();
    let _ = samples(&mut state, 1, vec![batch(0, 1, count)]);
    state.trim_live_sources();
    let len = state.channel(&channel_id("rig/c0")).unwrap().len();
    assert!(
        len >= window && len < window + CHUNK,
        "{len} against a window of {window}"
    );
}

#[test]
fn a_budget_chosen_while_connected_changes_nothing_until_a_new_connection() {
    use crate::state::live::{live_window, LIVE_MEMORY_BUDGET};
    use crate::state::Intent;
    let mut state = AppState::default();
    live_of(&mut state, 1, "board", 13);
    let before = state.live_window();
    assert_eq!(before, live_window(13, LIVE_MEMORY_BUDGET));
    state.apply(Intent::SetLiveMemory(512));
    assert_eq!(state.live_memory_mib(), 512, "the choice is kept");
    assert_eq!(
        state.live_window(),
        before,
        "a connected source keeps its window"
    );
    end(&mut state, 1);
    assert_eq!(state.live_window(), before, "so does a source that ended");

    // The next connection starts with the new budget.
    live_of(&mut state, 2, "second", 13);
    assert_eq!(state.live_window(), live_window(26, 512 << 20));
}

#[test]
fn the_budget_chosen_stays_between_the_floor_and_the_ceiling() {
    use crate::state::Intent;
    let mut state = AppState::default();
    assert_eq!(state.live_memory_mib(), 1024, "the default is 1 GiB");
    assert_eq!(
        state.live_ceiling_mib(),
        4096,
        "the ceiling of an unknown memory"
    );
    state.apply(Intent::SetLiveMemory(10));
    assert_eq!(state.live_memory_mib(), 256);
    state.apply(Intent::SetLiveMemory(1 << 40));
    assert_eq!(state.live_memory_mib(), 4096);
    state.start_live_memory(8000, 6000);
    assert_eq!(state.live_ceiling_mib(), 6000);
    assert_eq!(
        state.live_memory_mib(),
        6000,
        "what a file holds is clamped too"
    );
    // The budget a state starts with is in force before any connection.
    live_of(&mut state, 1, "rig", 100);
    assert_eq!(
        state.live_window(),
        crate::state::live::live_window(100, 6000 << 20)
    );
    assert_eq!(
        AppState::live_window_at(256, 64),
        crate::state::live::live_window(64, 256 << 20)
    );
}

#[test]
fn a_connection_that_never_delivers_leaves_the_open_sources_and_the_budget_alone() {
    use crate::state::Intent;
    let mut state = AppState::default();
    live_of(&mut state, 1, "board", 64);
    feed(&mut state, 1, 1, 700_000);
    state.trim_live_sources();
    let kept = lengths_of(&state, 0);
    let window = state.live_window();
    state.apply(Intent::SetLiveMemory(256));

    // It starts and fails to open.
    start(&mut state, 2, "other");
    state.trim_live_sources();
    end(&mut state, 2);
    // It opens and says its channels, and no sample comes.
    start(&mut state, 3, "silent");
    layout(&mut state, 3, &["a"]);
    state.trim_live_sources();
    assert_eq!(state.live_window(), window);
    assert_eq!(lengths_of(&state, 0), kept, "nothing was trimmed");

    // Its first samples put the chosen budget in force.
    let _ = samples(&mut state, 3, vec![batch(0, 0, 1)]);
    assert_eq!(
        state.live_window(),
        crate::state::live::live_window(65, 256 << 20)
    );
}

#[test]
fn a_reconnect_puts_the_chosen_budget_in_force_with_its_first_samples() {
    use crate::state::live::live_window;
    use crate::state::Intent;
    let mut state = AppState::default();
    live_of(&mut state, 1, "board", 13);
    end(&mut state, 1);
    state.apply(Intent::SetLiveMemory(512));
    let before = state.live_window();
    start(&mut state, 2, "board");
    let names: Vec<String> = (0..13).map(|c| format!("c{c}")).collect();
    layout(
        &mut state,
        2,
        &names.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    assert_eq!(state.live_window(), before);
    let _ = samples(&mut state, 2, vec![batch(0, 10, 1)]);
    assert_eq!(live_sources(&state).len(), 1, "the source is continued");
    assert_eq!(state.live_window(), live_window(13, 512 << 20));
}

/// The most every channel of a device of one kind allocates against the
/// budget, when its value changes at every sample and every cache is built.
fn allocated_at_the_budget(kind: &ChannelKind) -> usize {
    const CHANNELS: usize = 64;
    let mut state = AppState::default();
    state.apply(crate::state::Intent::SetLiveMemory(256));
    start(&mut state, 1, "dev");
    let names: Vec<String> = (0..CHANNELS).map(|c| format!("c{c}")).collect();
    let _ = state.receive_live(LiveEvent::Layout {
        id: id(1),
        layout: Layout {
            channels: named(&names),
            descriptions: Some(
                (0..CHANNELS)
                    .map(|_| ChannelDescription {
                        kind: kind.clone(),
                        ..ChannelDescription::default()
                    })
                    .collect(),
            ),
        },
    });
    let mut most = 0;
    let mut next = 0_i64;
    let mut built = false;
    loop {
        let values: Vec<f64> = (next..next + 4_096).map(|n| (n % 2) as f64).collect();
        let batches = (0..CHANNELS)
            .map(|c| values_batch(c, next, &values))
            .collect();
        let _ = samples(&mut state, 1, batches);
        next += 4_096;
        if !built {
            for channel in &state.sources()[0].channels {
                let _ = (channel.numeric(), channel.gaps());
                if *kind != ChannelKind::Number {
                    let _ = (channel.transitions(), channel.code_index());
                }
            }
            built = true;
        }
        state.trim_live_sources();
        let allocated = state.sources()[0]
            .channels
            .iter()
            .map(Channel::allocated_bytes)
            .sum();
        most = most.max(allocated);
        let window = i64::try_from(state.live_window() + 3 * CHUNK).unwrap();
        if next > 2 * window {
            return most;
        }
    }
}

#[test]
fn channels_of_every_kind_stay_within_the_budget_when_every_sample_changes() {
    let states: std::sync::Arc<[String]> = ["A".to_owned(), "B".to_owned()].into();
    for kind in [
        ChannelKind::Number,
        ChannelKind::Boolean,
        ChannelKind::State(states),
    ] {
        let most = allocated_at_the_budget(&kind);
        println!(
            "{kind:?}: {most} bytes, {} % of the budget",
            most * 100 / (256 << 20)
        );
        assert!(most <= 256 << 20, "{kind:?} allocated {most} bytes");
    }
}

#[test]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the measured cost is a small positive number of bytes"
)]
fn a_sample_of_an_on_off_or_state_channel_costs_what_its_constant_says_when_every_one_changes() {
    use crate::state::live::{BYTES_PER_LIVE_BOOLEAN, BYTES_PER_LIVE_STATE};
    const BATCH: i64 = 4_096;
    const BATCHES: i64 = 128;
    let mut state = AppState::default();
    typed_layout(&mut state, 1, typed_descriptions());
    state.set_live_window(usize::MAX / 2);
    for n in 0..BATCHES {
        let values: Vec<f64> = (0..BATCH).map(|at| (at % 2) as f64).collect();
        let from = n * BATCH;
        samples(
            &mut state,
            1,
            vec![
                values_batch(0, from, &values),
                values_batch(1, from, &values),
            ],
        );
    }
    for (name, constant) in [
        ("mode", BYTES_PER_LIVE_STATE),
        ("btn", BYTES_PER_LIVE_BOOLEAN),
    ] {
        let channel = typed_channel_of(&state, name);
        let _ = (channel.numeric(), channel.gaps(), channel.code_index());
        let per_sample = channel.used_bytes() as f64 / channel.len() as f64;
        assert_eq!(constant, per_sample.ceil() as usize, "{name}: {per_sample}");
    }
}
