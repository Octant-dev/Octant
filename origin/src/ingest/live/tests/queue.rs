//! # Tests of the Queue to the Consumer
//!
//! What a consumer gets, in which order, when it reads and when it does not.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/tests/queue.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | the layout first and once; batches never empty nor too big; a full queue holds, then drops the oldest, counted; a burst arrives in order; the last round; silence said on time |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::super::outbox`], [`super::super::quiet`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::ingest::line_decoder::Decoded;
use crate::ingest::recorder::RecordMessage;
use crate::waiting::wait_until;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[test]
fn the_layout_comes_before_the_first_samples_and_only_once() {
    let reads = vec![b"p,q\n".to_vec(), b"1,2\n3,4\n".to_vec(), b"5,6\n".to_vec()];
    let (messages, report) = run_script(reads, LineDecoderConfig::default(), 16);
    assert_eq!(report.end, LiveEnd::Finished);
    let layouts: Vec<usize> = messages
        .iter()
        .enumerate()
        .filter(|(_, message)| matches!(message, LiveMessage::Layout(_)))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(layouts, [0]);
    assert!(messages[1..]
        .iter()
        .all(|message| matches!(message, LiveMessage::Samples { .. })));
}

#[test]
fn no_message_is_empty_and_none_holds_more_than_the_batch_size() {
    let line = b"1,2\n".repeat(MAX_BATCH_SAMPLES);
    let reads = vec![
        b"a,b\n".to_vec(),
        line[..line.len() / 2 + 8].to_vec(),
        b"\n\n".to_vec(),
    ];
    let (messages, report) = run_script(reads, LineDecoderConfig::default(), 64);
    assert_eq!(report.end, LiveEnd::Finished);
    let mut total = 0;
    let mut samples_messages = 0;
    for message in &messages {
        if let LiveMessage::Samples { channels, .. } = message {
            let count: usize = channels.iter().map(|group| group.values.len()).sum();
            assert!(count > 0 && count <= MAX_BATCH_SAMPLES, "{count}");
            total += count;
            samples_messages += 1;
        }
    }
    let stats = report.stats.unwrap();
    assert_eq!(total as u64, stats.decoder.samples);
    assert!(
        samples_messages >= 2,
        "one read split into several messages"
    );
}

#[test]
fn a_full_queue_drops_and_counts_and_the_next_message_carries_the_counters() {
    let reads: Vec<Vec<u8>> = std::iter::once(b"a\n".to_vec())
        .chain((0..5).map(|n| format!("{n}\n").into_bytes()))
        .collect();
    // Room for one message: the layout takes it, so every read is held,
    // merged into one pending batch, and dropped at the end.
    let (messages, report) = run_script(reads.clone(), LineDecoderConfig::default(), 1);
    assert_eq!(messages.len(), 1);
    let stats = report.stats.unwrap();
    assert_eq!(stats.dropped_messages, 1);
    assert_eq!(stats.dropped_samples, 5);
    assert_eq!(stats.decoder.samples, 5);
    // With room, nothing drops.
    let (messages, report) = run_script(reads, LineDecoderConfig::default(), 16);
    assert_eq!(messages.len(), 6);
    assert_eq!(report.stats.unwrap().dropped_samples, 0);
}

#[test]
fn counters_that_were_dropped_ride_on_the_next_message_that_fits() {
    let Rig {
        mut reader,
        receiver,
        ..
    } = Rig::idle(&loopback(), 1);
    reader.last_times = vec![None];
    reader.outbox.cap = 1;
    let at = Timestamp::from_nanos(1);
    // One round with one decoded sample.
    let round = |reader: &mut Reader, value| {
        reader.decoded.push(Decoded {
            channel: 0,
            time: at,
            value,
        });
        reader.flush();
    };
    round(&mut reader, 1.0);
    round(&mut reader, 2.0);
    assert_eq!(
        reader.outbox.dropped_messages, 0,
        "one sample is held, under the cap"
    );
    round(&mut reader, 3.0);
    assert_eq!(
        (
            reader.outbox.dropped_messages,
            reader.outbox.dropped_samples
        ),
        (1, 2),
        "past the cap the pending batch (2.0 and 3.0) is dropped"
    );
    let _ = receiver.try_recv().unwrap();
    round(&mut reader, 4.0);
    match receiver.try_recv().unwrap() {
        LiveMessage::Samples { stats, channels } => {
            assert_eq!((stats.dropped_messages, stats.dropped_samples), (1, 2));
            assert_eq!(channels[0].values, [4.0]);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_layout_the_full_queue_refused_is_kept_and_sent_before_any_samples() {
    // A send that ended has filled the queue of one.
    let mut rig = Rig::idle(&loopback(), 1);
    rig.reader.outbox.push(LiveMessage::Sent {
        bytes: 0,
        error: None,
    });
    rig.feed("a,b\n1,2\n", 5);
    let Rig {
        mut reader,
        receiver,
        ..
    } = rig;
    let layout = LiveMessage::Layout(plain_layout(&["a", "b"]));
    assert!(reader.outbox.waiting.iter().eq([&layout]), "kept");
    assert_eq!(reader.outbox.batches.len(), 1, "the samples wait behind it");
    assert!(matches!(receiver.try_recv(), Ok(LiveMessage::Sent { .. })));
    reader.flush();
    assert_eq!(receiver.try_recv(), Ok(layout));
    assert!(reader.outbox.waiting.is_empty());
    reader.flush();
    assert!(matches!(
        receiver.try_recv(),
        Ok(LiveMessage::Samples { .. })
    ));
}

#[test]
fn a_relabel_the_full_queue_refused_goes_before_every_sample_that_waits() {
    // Room for one message: the layout takes it.
    let mut rig = Rig::idle(&loopback(), 1);
    rig.feed("1,2\n3,4\n", 5);
    rig.feed("lat,load\n", 6);
    rig.feed("5,6\n", 7);
    let mut got = Vec::new();
    for _ in 0..3 {
        got.extend(rig.receiver.try_iter());
        rig.reader.flush();
    }
    let relabel = plain_layout(&["lat", "load"]).channels;
    assert_eq!(
        got[..2],
        [
            LiveMessage::Layout(plain_layout(&["ch1", "ch2"])),
            LiveMessage::Relabel(relabel)
        ]
    );
    assert_eq!(values(&got[2..], 2)[0], [1.0, 3.0, 5.0]);
}

/// One-line datagrams from a script; once it runs out it sets `done` and
/// times out (after a millisecond) until the reader is stopped.
struct Datagrams {
    reads: IntoIter<Vec<u8>>,
    done: Arc<AtomicBool>,
}

impl ByteSource for Datagrams {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<Read> {
        if let Some(bytes) = self.reads.next() {
            buffer[..bytes.len()].copy_from_slice(&bytes);
            return Ok(Read::Datagram {
                count: bytes.len(),
                from: SocketAddr::from((Ipv4Addr::LOCALHOST, 9)),
            });
        }
        self.done.store(true, Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(1));
        Ok(Read::Timeout)
    }
}

/// What a burst gave: the values per channel in arrival order, how many
/// `Samples` messages carried them, and the report.
struct Burst {
    values: Vec<Vec<f64>>,
    messages: usize,
    report: LiveReport,
}

/// Sends `lines` datagrams of `channels` values each (line `n`, channel
/// `c` holds `n * channels + c`) after a header, to a reader with a
/// queue of 4 whose consumer reads nothing until the script has run out,
/// then reads until the newest sample of every channel has come.
fn burst(lines: usize, channels: usize) -> Burst {
    with_watchdog(move || {
        let header: Vec<String> = (0..channels).map(|c| format!("c{c}")).collect();
        let reads: Vec<Vec<u8>> = std::iter::once(format!("{}\n", header.join(",")))
            .chain((0..lines).map(|n| {
                let line: Vec<String> = (0..channels)
                    .map(|c| (n * channels + c).to_string())
                    .collect();
                format!("{}\n", line.join(","))
            }))
            .map(String::into_bytes)
            .collect();
        let done = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&done);
        let mut handle = spawn_over(4, move || Datagrams {
            reads: reads.into_iter(),
            done: seen,
        });
        // The script has run out: the reader has read every datagram, and
        // what it could not queue it holds. Only then does the consumer
        // read, until the newest sample of every channel has come.
        wait_until("the reader to read the whole script", || {
            if done.load(Ordering::Relaxed) {
                Ok(())
            } else {
                Err("the script is not yet read".to_owned())
            }
        });
        let mut values = vec![Vec::new(); channels];
        let mut messages = 0;
        let newest = |channel: usize| ((lines - 1) * channels + channel) as f64;
        while (0..channels).any(|channel| values[channel].last().copied() != Some(newest(channel)))
        {
            match handle.receiver().recv_timeout(WATCHDOG) {
                Ok(LiveMessage::Samples { channels, .. }) => {
                    messages += 1;
                    for group in channels {
                        values[group.channel].extend_from_slice(&group.values);
                    }
                }
                Ok(_) => {}
                Err(error) => panic!("the newest samples never came: {error}"),
            }
        }
        handle.stop();
        Burst {
            values,
            messages,
            report: handle.join(),
        }
    })
}

#[test]
fn a_burst_of_one_line_datagrams_is_held_while_the_queue_is_full_and_arrives_in_order() {
    const LINES: usize = 10_000;
    let burst = burst(LINES, 1);
    let stats = burst.report.stats.unwrap();
    assert_eq!(burst.report.end, LiveEnd::Stopped);
    let delivered = burst.values[0].len() as u64;
    assert_eq!(stats.decoder.samples, LINES as u64);
    assert_eq!(stats.dropped_samples, 0, "{stats:?}");
    assert_eq!(delivered + stats.dropped_samples, stats.decoder.samples);
    let expected: Vec<f64> = (0..LINES).map(|n| n as f64).collect();
    assert_eq!(burst.values[0], expected, "every value, in order");
    // Three one-line messages filled the queue behind the layout; the
    // rest were merged into full batches.
    assert!(
        burst.messages <= 3 + LINES.div_ceil(MAX_BATCH_SAMPLES),
        "{} messages",
        burst.messages
    );
}

#[test]
fn past_the_pending_cap_the_oldest_are_dropped_and_counted_and_the_newest_kept() {
    const LINES: usize = 40_000;
    const CHANNELS: usize = 8;
    let burst = burst(LINES, CHANNELS);
    let stats = burst.report.stats.unwrap();
    let delivered: u64 = burst.values.iter().map(|got| got.len() as u64).sum();
    assert_eq!(stats.decoder.samples, (LINES * CHANNELS) as u64);
    assert!(stats.dropped_samples > 0, "{stats:?}");
    assert!(stats.dropped_messages > 0, "{stats:?}");
    assert_eq!(
        delivered + stats.dropped_samples,
        stats.decoder.samples,
        "delivered plus dropped is everything decoded"
    );
    assert!(
        delivered >= (MAX_PENDING_SAMPLES - MAX_BATCH_SAMPLES) as u64,
        "the cap's worth was kept: {delivered}"
    );
    for (channel, got) in burst.values.iter().enumerate() {
        assert!(got.windows(2).all(|pair| pair[0] < pair[1]), "in order");
        assert_eq!(
            got.last().copied(),
            Some(((LINES - 1) * CHANNELS + channel) as f64),
            "the newest sample of channel {channel} arrived"
        );
    }
}

/// Lines, then at the end the consumer makes room in the queue: the
/// source drains the messages into `taken` as it reports its end.
struct DrainsAtEnd {
    reads: IntoIter<Vec<u8>>,
    receiver: Receiver<LiveMessage>,
    taken: Arc<Mutex<Vec<LiveMessage>>>,
}

impl ByteSource for DrainsAtEnd {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<Read> {
        if let Some(bytes) = self.reads.next() {
            buffer[..bytes.len()].copy_from_slice(&bytes);
            return Ok(Read::Bytes(bytes.len()));
        }
        let mut taken = self.taken.lock().unwrap();
        taken.extend(self.receiver.try_iter());
        Ok(Read::End)
    }
}

#[test]
fn what_is_held_when_room_appears_at_the_end_is_sent_in_the_last_round() {
    // A queue of one: the layout fills it, so the three lines are held
    // until the source ends and the consumer drains.
    let reads = vec![
        b"a\n".to_vec(),
        b"1\n".to_vec(),
        b"2\n".to_vec(),
        b"3\n".to_vec(),
    ];
    let taken = Arc::new(Mutex::new(Vec::new()));
    let (sender, receiver) = sync_channel(1);
    let source = DrainsAtEnd {
        reads: reads.into_iter(),
        receiver,
        taken: Arc::clone(&taken),
    };
    let (_control, controls) = sync_channel(CONTROL_QUEUE);
    let config = loopback();
    let framer = Framer::new(&config.framer).unwrap();
    let report = Reader::new(Box::new(source), framer, &config, sender, controls)
        .read_to_end(&AtomicBool::new(false));
    assert_eq!(report.end, LiveEnd::Finished);
    let stats = report.stats.unwrap();
    assert_eq!(stats.dropped_samples, 0, "{stats:?}");
    // The last round found room, so nothing held was counted dropped;
    // the queue went away with the source, so the messages sent in that
    // round are not read back.
    assert_eq!(stats.decoder.samples, 3);
}

#[test]
fn while_no_sample_comes_the_reader_says_by_when_in_the_time_of_the_samples() {
    let config = LiveConfig {
        hold_for_tap: true,
        ..loopback()
    };
    let Rig {
        mut reader,
        receiver,
        ..
    } = Rig::idle(&config, 64);
    reader.last_times = vec![None];
    let ms = |count: i64| Timestamp::from_nanos(count * 1_000_000);
    // What is said in the rounds at these times; a sample of a device whose
    // clock is at 7 s comes at 100 s, and one of 11 s at 104 s.
    let mut said = Vec::new();
    for round in (99_900..106_000).step_by(100) {
        reader.quiet.begin_round(ms(round));
        if matches!(round, 100_000 | 104_000) {
            reader.decoded.push(Decoded {
                channel: 0,
                time: ms(round - 93_000),
                value: 1.0,
            });
        }
        reader.flush();
        said.extend(receiver.try_iter().filter_map(|message| match message {
            LiveMessage::Quiet(until) => Some((round, until.as_nanos() / 1_000_000)),
            _ => None,
        }));
    }
    let expected = [101_000, 101_500, 102_000, 102_500, 103_000, 103_500];
    let expected = expected.into_iter().chain([105_000, 105_500]);
    let expected: Vec<(i64, i64)> = expected.map(|round| (round, round - 93_000)).collect();
    assert_eq!(said, expected);
    // What is held for a recording has the last of each silence.
    let held = reader.tap.waiting.iter();
    let held = held.filter(|message| matches!(message, RecordMessage::Quiet(_)));
    let held: Vec<_> = held.cloned().collect();
    let last = |time| RecordMessage::Quiet(ms(time));
    assert_eq!(held, [last(10_500), last(12_500)]);
    // The end is said when it comes, however short ago it was last said.
    reader.quiet.begin_round(ms(105_700));
    reader.quiet.say_again();
    reader.flush();
    let last = receiver.try_iter().last();
    assert_eq!(last, Some(LiveMessage::Quiet(ms(12_700))));
}
