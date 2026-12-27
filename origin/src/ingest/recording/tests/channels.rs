//! # Tests of the Channels of a Recording
//!
//! What the channels made of a recording are, and which samples and channels
//! are left out.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recording/tests/channels.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | ids, labels, units and shared times; no spare room; what is left out, counted |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::super::channels`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

#[test]
fn a_recording_makes_channels_with_ids_labels_units_and_shared_times() {
    let (bytes, _) = small();
    let mut recording = read(&bytes);
    let opened = recording.take_channels("run");
    assert_eq!((opened.out_of_order, opened.left_out_channels), (0, 0));
    let channels = opened.channels;
    let ids: Vec<&str> = channels.iter().map(|c| c.id().as_str()).collect();
    assert_eq!(ids, ["run/ch1", "run/temp"]);
    assert_eq!(channels[0].label(), "lat");
    assert_eq!(channels[0].unit(), Some("ns"));
    assert_eq!(channels[1].unit(), None);
    assert_eq!(channels[0].times(), [at(1), at(2), at(30)]);
    // Channels that were sampled together share one column.
    let mut writer = writer_of(&[info("a", "a", None), info("b", "b", None)]);
    let times = [at(1), at(2), at(3)];
    writer.samples(0, &times, &[1.0, 2.0, 3.0]).unwrap();
    writer.samples(1, &times, &[4.0, 5.0, 6.0]).unwrap();
    let shared = read_back(writer).take_channels("s").channels;
    assert!(shared[0].times().shares_storage(&shared[1].times()));
}

#[test]
fn a_repeated_or_invalid_channel_id_is_left_out_and_counted() {
    let mut writer = writer_of(&[
        info("a", "first", None),
        info("a", "second", None),
        info("b", "b", None),
        info("b/c", "slash", None),
        info("b c", "space", None),
    ]);
    for channel in 0..5 {
        writer
            .samples(channel, &[at(1)], &[channel as f64])
            .unwrap();
    }
    let mut read = read_back(writer);
    let opened = read.take_channels("s");
    let ids: Vec<&str> = opened.channels.iter().map(|c| c.id().as_str()).collect();
    assert_eq!(ids, ["s/a", "s/b"]);
    assert_eq!(opened.channels[0].label(), "first", "the first one is kept");
    assert_eq!(opened.left_out_channels, 3);
    assert!(read.channels.is_empty(), "moved out");
}

#[test]
fn the_channels_of_an_opened_recording_have_no_spare_capacity() {
    let mut writer = writer_of(&[info("a", "a", None), info("b", "b", None)]);
    for batch in 0..37_i64 {
        let times: Vec<Timestamp> = (0..113).map(|n| at(batch * 1_000 + n)).collect();
        let values: Vec<f64> = (0..113).map(f64::from).collect();
        writer.samples(0, &times, &values).unwrap();
        writer.samples(1, &times, &values).unwrap();
    }
    let opened = read_back(writer).take_channels("s");
    for channel in &opened.channels {
        let per_sample = std::mem::size_of::<Timestamp>()
            + match channel.data() {
                DataView::Float(_) => 8,
                DataView::Boolean(_) => 1,
                DataView::State { .. } => 4,
                _ => 0,
            };
        assert_eq!(
            channel.allocated_bytes(),
            channel.len() * per_sample,
            "{}: a recorded channel is exact-sized",
            channel.id()
        );
    }
}

#[test]
fn a_sample_earlier_than_the_one_before_it_is_left_out_and_counted() {
    let mut writer = writer_of(&[info("a", "a", None)]);
    writer
        .samples(0, &[at(5), at(6), at(2), at(7)], &[1.0, 2.0, 3.0, 4.0])
        .unwrap();
    let opened = read_back(writer).take_channels("s");
    assert_eq!(opened.out_of_order, 1);
    assert_eq!(opened.channels[0].times(), [at(5), at(6), at(7)]);
}

#[test]
fn samples_at_the_same_time_all_survive_and_only_an_earlier_one_is_left_out() {
    let mut writer = writer_of(&[info("a", "a", None)]);
    // 2 and 2 are one time twice; the 1 after them is earlier than the 2.
    writer
        .samples(
            0,
            &[at(1), at(2), at(2), at(1), at(3), at(3)],
            &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
        )
        .unwrap();
    let opened = read_back(writer).take_channels("run");
    assert_eq!(opened.out_of_order, 1, "only the earlier one");
    let channel = &opened.channels[0];
    assert_eq!(channel.times(), [at(1), at(2), at(2), at(3), at(3)]);
    let DataView::Float(values) = channel.data() else {
        panic!("a float channel");
    };
    assert_eq!(values, &[1.0, 2.0, 3.0, 5.0, 6.0], "in file order");
}
