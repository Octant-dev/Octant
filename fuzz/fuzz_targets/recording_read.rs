//! # Fuzz target: `recording_read`
//!
//! Any bytes into `ingest::recording::read_recording`. It must not panic, and a
//! reading that succeeds must hold together: every channel holds as many values
//! as times, a problem's offset and the tail lie within the input, and a clean
//! end leaves no problem. A `Channels` frame that was read describes exactly the
//! layout's channels, and opening the channels with it leaves out no more than
//! was read. Events come only with a run, each obeys the rules of an event, and
//! no two share an id.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `fuzz/fuzz_targets/recording_read.rs` | Fuzz | Arturo de los Rios | 2026-11-28 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `fuzz_target!` | fuzz target | the check above, run by `cargo fuzz run recording_read` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::ingest::recording::read_recording`; `libfuzzer-sys` |
//! | Used by | `.github/workflows/fuzz.yml` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

#![no_main]

use libfuzzer_sys::fuzz_target;
use octant_origin::ingest::recording::read_recording;

fuzz_target!(|bytes: &[u8]| {
    let Ok(mut recording) = read_recording(bytes) else {
        return;
    };
    let length = bytes.len() as u64;
    assert!(recording.tail <= length, "the tail is longer than the input");
    if let Some(problem) = recording.problem {
        assert!(problem.offset <= length, "a problem beyond the input");
        assert_eq!(
            problem.offset + recording.tail,
            length,
            "the problem's frame and what follows are the tail"
        );
        assert!(!recording.ended_cleanly, "a clean end with a problem");
    }
    for channel in &recording.channels {
        assert_eq!(
            channel.times.len(),
            channel.values.len(),
            "{} holds a different number of values and times",
            channel.info.segment
        );
    }
    if let Some(descriptions) = &recording.descriptions {
        assert_eq!(
            descriptions.len(),
            recording.channels.len(),
            "a description for each channel"
        );
    }
    if recording.run.is_none() {
        assert!(recording.events.is_empty(), "an event without a run");
    }
    let mut ids = std::collections::HashSet::new();
    for event in &recording.events {
        assert!(event.validate().is_ok(), "an event that breaks its rules");
        assert!(ids.insert(event.id), "two events with one id");
    }
    let read: u64 = recording
        .channels
        .iter()
        .map(|channel| channel.values.len() as u64)
        .sum();
    let opened = recording.take_channels("fuzz");
    let kept: u64 = opened.channels.iter().map(|channel| channel.len() as u64).sum();
    assert!(
        kept + opened.rejected + opened.out_of_order <= read,
        "more samples came out than went in"
    );
});
