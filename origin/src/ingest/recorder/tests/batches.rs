//! # Tests of the Samples of a Recording
//!
//! How samples are gathered into frames, and what order they keep with the
//! rest.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recorder/tests/batches.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | a board of one-line messages, and what is written between samples |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Recorder`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

/// The messages a board of `channels` channels would send: `lines`
/// messages of one line each.
fn board_messages(channels: usize, lines: i64) -> Vec<RecordMessage> {
    (0..lines)
        .map(|line| {
            RecordMessage::Samples(
                (0..channels)
                    .map(|channel| ChannelSamples {
                        channel,
                        times: vec![Timestamp::from_nanos(line * 10_000_000)],
                        values: vec![(line * 31 + channel as i64) as f64],
                    })
                    .collect(),
            )
        })
        .collect()
}

/// The layout of a board of `channels` channels.
fn board_layout(channels: usize) -> RecordMessage {
    let names: Vec<String> = (0..channels).map(|n| format!("c{n}")).collect();
    let given: Vec<_> = names.iter().map(|name| (&**name, &**name, None)).collect();
    layout_of(&given)
}

/// A message of one sample of `value` for `channel`.
fn samples_with(channel: usize, value: f64) -> RecordMessage {
    RecordMessage::Samples(vec![ChannelSamples {
        channel,
        times: vec![Timestamp::from_nanos(value as i64)],
        values: vec![value],
    }])
}

#[test]
fn a_board_of_one_line_messages_costs_at_most_17_bytes_a_sample_and_reads_back_equal() {
    const CHANNELS: usize = 12;
    const LINES: i64 = 6_000;
    let sink = Memory::default();
    let bytes = Arc::clone(&sink.bytes);
    let (recorder, tap) = Recorder::start_writer(move || Ok(sink), source(), run());
    tap.try_send(board_layout(CHANNELS)).unwrap();
    for message in board_messages(CHANNELS, LINES) {
        // The recorder keeps up: wait for room (a reader with a slow disk
        // would lose samples, which is its own test).
        crate::waiting::wait_until("room in the tap", || {
            tap.try_send(message.clone())
                .map_err(|_| "the tap is full".to_owned())
        });
    }
    assert_eq!(recorder.stop().result, Ok(()));
    let bytes = bytes.lock().unwrap();
    let samples = CHANNELS * LINES as usize;
    let per_sample = bytes.len() as f64 / samples as f64;
    assert!(per_sample <= 17.0, "{per_sample} bytes a sample");
    let read = read_recording(bytes.as_slice()).unwrap();
    assert!(read.ended_cleanly);
    for (channel, recorded) in read.channels.iter().enumerate() {
        assert_eq!(recorded.values.len(), LINES as usize);
        for line in 0..LINES as usize {
            assert_eq!(
                recorded.times[line],
                Timestamp::from_nanos(line as i64 * 10_000_000)
            );
            assert_eq!(
                recorded.values[line],
                (line as i64 * 31 + channel as i64) as f64
            );
        }
    }
}

#[test]
fn a_connection_a_relabel_and_a_loss_come_after_every_sample_before_them_and_before_every_one_after(
) {
    let sink = Memory::default();
    let bytes = Arc::clone(&sink.bytes);
    let (recorder, tap) = Recorder::start_writer(move || Ok(sink), source(), run());
    tap.try_send(board_layout(1)).unwrap();
    tap.try_send(samples_with(0, 1.0)).unwrap();
    tap.try_send(samples_with(0, 2.0)).unwrap();
    tap.try_send(RecordMessage::Connection(Timestamp::from_nanos(7)))
        .unwrap();
    tap.try_send(samples_with(0, 3.0)).unwrap();
    let renamed = channels(&[("c0", "renamed", None)]);
    tap.try_send(RecordMessage::Relabel(renamed)).unwrap();
    tap.try_send(samples_with(0, 4.0)).unwrap();
    // Let the messages so far be taken, then the loss be seen before the next.
    crate::waiting::wait_until("the four samples to be written", || {
        let written = recorder.progress().samples;
        if written >= 4 {
            Ok(())
        } else {
            Err(format!("{written} of 4 samples"))
        }
    });
    tap.note_lost(5);
    crate::waiting::wait_until("the loss to be written", || {
        let lost = recorder.progress().lost;
        if lost >= 5 {
            Ok(())
        } else {
            Err(format!("{lost} of 5 samples noted"))
        }
    });
    tap.try_send(samples_with(0, 5.0)).unwrap();
    assert_eq!(recorder.stop().result, Ok(()));
    // Read the frames back in order by cutting the file after each byte
    // and noting what each new whole frame changed.
    let bytes = bytes.lock().unwrap().clone();
    let mut seen: Vec<String> = Vec::new();
    let mut previous = (0, 0, 0, 0);
    for cut in 8..=bytes.len() {
        let read = read_recording(&bytes[..cut]).unwrap();
        if read.problem.is_some() {
            continue;
        }
        let now = (
            read.channels.first().map_or(0, |c| c.values.len()),
            read.connections.len(),
            read.losses.len(),
            usize::from(
                read.channels
                    .first()
                    .is_some_and(|c| c.info.label == "renamed"),
            ),
        );
        if now == previous {
            continue;
        }
        seen.push(if now.0 != previous.0 {
            format!("samples to {}", now.0)
        } else if now.1 != previous.1 {
            "connection".to_owned()
        } else if now.2 != previous.2 {
            "loss".to_owned()
        } else {
            "relabel".to_owned()
        });
        previous = now;
    }
    assert_eq!(
        seen,
        [
            "samples to 2",
            "connection",
            "samples to 3",
            "relabel",
            "samples to 4",
            "loss",
            "samples to 5"
        ],
        "{seen:?}"
    );
}

#[test]
fn a_stop_writes_every_sample_that_was_held() {
    let sink = Memory::default();
    let bytes = Arc::clone(&sink.bytes);
    let (recorder, tap) = Recorder::start_writer(move || Ok(sink), source(), run());
    tap.try_send(board_layout(2)).unwrap();
    for n in 0..10_u8 {
        tap.try_send(samples_with(usize::from(n % 2), f64::from(n)))
            .unwrap();
    }
    assert_eq!(recorder.stop().result, Ok(()));
    let read = read_recording(bytes.lock().unwrap().as_slice()).unwrap();
    assert!(read.ended_cleanly);
    assert_eq!(read.channels[0].values, [0.0, 2.0, 4.0, 6.0, 8.0]);
    assert_eq!(read.channels[1].values, [1.0, 3.0, 5.0, 7.0, 9.0]);
}
