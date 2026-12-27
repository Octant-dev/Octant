//! # Tests of the Terminal's Side
//!
//! The lines a terminal is shown, and the bytes it sends.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/tests/terminal.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | the feed is exactly what the framer cuts, drops when full and never holds up the reader; a send goes in order, a little each round, with one result |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`RawFeed`]; [`Control::Raw`], [`Control::Send`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::ingest::framer::FramerConfig;
use std::sync::{Arc, Mutex};

/// A source that gives scripted reads, takes writes (recording them, or
/// failing them), then ends.
struct Talking {
    reads: IntoIter<Vec<u8>>,
    writes: Arc<Mutex<Vec<Vec<u8>>>>,
    /// Takes at most this many bytes a write.
    at_most: usize,
    fail: bool,
    /// Whether a read leaves an empty entry among the writes, to show
    /// where the reads fall between them.
    mark_reads: bool,
}

impl ByteSource for Talking {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<Read> {
        if self.mark_reads {
            self.writes.lock().unwrap().push(Vec::new());
        }
        Ok(next_read(&mut self.reads, buffer))
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.fail {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the device does not listen",
            ));
        }
        let taken = bytes.len().min(self.at_most);
        self.writes.lock().unwrap().push(bytes[..taken].to_vec());
        Ok(taken)
    }
}

/// Runs a reader over `source`, with `controls` queued before it starts, and
/// returns the messages and the report.
fn run_talking(
    source: impl ByteSource + 'static,
    controls: Vec<Control>,
    raw: Option<RawFeed>,
) -> (Vec<LiveMessage>, LiveReport) {
    let mut rig = Rig::new(source, &loopback(), 64);
    for request in controls {
        rig.ask(request);
    }
    rig.reader.raw = raw;
    rig.run()
}

/// A source that gives `reads` and takes every write whole.
fn talking(reads: &[&[u8]]) -> Talking {
    let reads: Vec<_> = reads.iter().map(|bytes| bytes.to_vec()).collect();
    Talking {
        reads: reads.into_iter(),
        writes: Arc::default(),
        at_most: usize::MAX,
        fail: false,
        mark_reads: false,
    }
}

#[test]
fn the_raw_feed_gives_the_lines_the_framer_cuts_and_marks_the_refused_one() {
    let reads: [&[u8]; 3] = [b"p,q\n1,2\n3,4,", b"5\n5,6\r\n7,8", b"\n"];
    let mut framer = Framer::new(&FramerConfig::default()).unwrap();
    let mut expected: Vec<Vec<u8>> = Vec::new();
    for read in reads {
        framer.push(read, |frame| expected.push(frame.to_vec()));
    }
    let (feed, lines) = RawFeed::open();
    let (_, report) = run_talking(talking(&reads), Vec::new(), Some(feed));
    assert_eq!(report.end, LiveEnd::Finished);
    let got = lines.take(100);
    let bytes: Vec<Vec<u8>> = got.iter().map(|line| line.bytes.clone()).collect();
    assert_eq!(bytes, expected, "exactly the framer's output");
    assert_eq!(bytes[2], b"3,4,5", "the refused line, whole");
    let refused: Vec<bool> = got.iter().map(|line| line.refused).collect();
    assert_eq!(
        refused,
        [false, false, true, false, false],
        "only the wrong width"
    );
    assert_eq!(lines.dropped(), 0);
}

#[test]
fn a_full_raw_feed_drops_and_counts_and_never_holds_up_the_reader() {
    let reads: Vec<Vec<u8>> = std::iter::once(b"a,b\n".to_vec())
        .chain((0..200).map(|n| format!("{n},{n}\n").into_bytes()))
        .collect();
    let refs: Vec<&[u8]> = reads.iter().map(Vec::as_slice).collect();
    let (feed, lines) = RawFeed::open_sized(8);
    let (_, report) = run_talking(talking(&refs), Vec::new(), Some(feed));
    assert_eq!(report.end, LiveEnd::Finished, "it was not held up");
    assert_eq!(lines.take(1_000).len(), 8);
    assert_eq!(lines.dropped(), 193, "201 lines, 8 kept");
}

#[test]
fn a_feed_can_be_opened_and_closed_by_control_and_a_closed_feed_costs_nothing() {
    let (feed, lines) = RawFeed::open();
    let reads: [&[u8]; 3] = [b"a\n1\n", b"2\n3\n", b"4\n"];
    // Opened by a control before the first read, closed by one after it:
    // the controls are handled at the top of a round, so queue both and
    // the feed is open for none.
    let (_, _) = run_talking(
        talking(&reads),
        vec![Control::Raw(Some(feed)), Control::Raw(None)],
        None,
    );
    assert!(lines.take(10).is_empty());
    let (feed, lines) = RawFeed::open();
    let (_, _) = run_talking(talking(&reads), vec![Control::Raw(Some(feed))], None);
    assert_eq!(lines.take(10).len(), 5, "open through the whole run");
}

#[test]
fn a_send_reaches_the_source_in_order_within_one_round_and_comes_back_as_sent() {
    let source = Talking {
        at_most: 2,
        ..talking(&[b"a\n1\n2\n"])
    };
    let writes = Arc::clone(&source.writes);
    let (messages, report) = run_talking(
        source,
        vec![
            Control::Send(b"AT\r\n".to_vec()),
            Control::Send(b"ok".to_vec()),
        ],
        None,
    );
    assert_eq!(report.end, LiveEnd::Finished);
    let written: Vec<u8> = writes.lock().unwrap().concat();
    assert_eq!(written, b"AT\r\nok", "in order, a short write continued");
    let sent: Vec<&LiveMessage> = messages
        .iter()
        .filter(|message| matches!(message, LiveMessage::Sent { .. }))
        .collect();
    assert_eq!(
        sent,
        [
            &LiveMessage::Sent {
                bytes: 4,
                error: None
            },
            &LiveMessage::Sent {
                bytes: 2,
                error: None
            }
        ]
    );
    // And before the first read's samples: the controls come at the top of
    // the round.
    let first_sent = messages
        .iter()
        .position(|message| matches!(message, LiveMessage::Sent { .. }))
        .unwrap();
    let first_samples = messages
        .iter()
        .position(|message| matches!(message, LiveMessage::Samples { .. }))
        .unwrap();
    assert!(first_sent < first_samples);
}

#[test]
fn a_long_send_goes_a_few_thousand_bytes_a_round_and_reads_go_on_between() {
    let send: Vec<u8> = (0..10_000_u32).map(|n| (n % 251) as u8).collect();
    let source = Talking {
        mark_reads: true,
        ..talking(&[b"a\n1\n", b"2\n", b"3\n", b"4\n", b"5\n"])
    };
    let writes = Arc::clone(&source.writes);
    let (messages, report) = run_talking(source, vec![Control::Send(send.clone())], None);
    assert_eq!(report.end, LiveEnd::Finished);
    let log = writes.lock().unwrap().clone();
    let written: Vec<u8> = log.concat();
    assert_eq!(written, send, "complete and in order");
    let first = log.iter().position(|entry| !entry.is_empty()).unwrap();
    let last = log.iter().rposition(|entry| !entry.is_empty()).unwrap();
    assert!(
        log[first..last].iter().any(Vec::is_empty),
        "a read fell between the writes: {:?}",
        log.iter().map(Vec::len).collect::<Vec<_>>()
    );
    let mut round = 0;
    for entry in &log {
        if entry.is_empty() {
            round = 0;
        }
        round += entry.len();
        assert!(round <= MAX_SEND_PER_ROUND, "{round} bytes in one round");
    }
    let results: Vec<&LiveMessage> = messages
        .iter()
        .filter(|message| matches!(message, LiveMessage::Sent { .. }))
        .collect();
    assert_eq!(
        results,
        [&LiveMessage::Sent {
            bytes: 10_000,
            error: None
        }],
        "one result for the send"
    );
}

#[test]
fn a_write_that_fails_comes_back_as_an_error_and_the_source_keeps_reading() {
    let source = Talking {
        fail: true,
        ..talking(&[b"a\n1\n2\n", b"3\n"])
    };
    let (messages, report) = run_talking(source, vec![Control::Send(b"hello".to_vec())], None);
    assert_eq!(report.end, LiveEnd::Finished, "the reader goes on");
    let error = messages
        .iter()
        .find_map(|message| match message {
            LiveMessage::Sent { bytes: 5, error } => error.clone(),
            _ => None,
        })
        .expect("a Sent with an error");
    assert!(
        error.contains("does not listen") && error.contains("0 of 5"),
        "{error}"
    );
    assert_eq!(
        report.stats.unwrap().decoder.samples,
        3,
        "all the lines were read"
    );
}

#[test]
fn a_source_that_cannot_send_says_so() {
    let only_reads = Script::new(vec![b"a\n1\n".to_vec()]);
    let send = Control::Send(b"x".to_vec());
    let (messages, _) = run_talking(only_reads, vec![send], None);
    assert!(messages.iter().any(|message| matches!(
        message,
        LiveMessage::Sent { bytes: 1, error: Some(text) } if text.contains("cannot send")
    )));
}
