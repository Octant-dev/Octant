//! # Live reader
//!
//! The runtime that turns a transport into messages: one reader thread per
//! connection, blocking time-limited reads, the framer and the decoder (lines or
//! binary frames), and a **bounded** queue to the consumer. The thread never
//! blocks on the consumer: when the queue is full the samples are held in the
//! reader, and later reads are merged into them, up to
//! [`MAX_PENDING_SAMPLES`]; only past that are the oldest dropped and counted,
//! and the counters ride on the next message that fits. The end of a link is
//! the thread's return value, never a message, because a message can be
//! dropped.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live.rs` | Core | Arturo de los Rios | 2026-11-21 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`LiveSource::spawn`] | fn | starts a reader thread and returns a [`LiveHandle`] at once |
//! | [`LiveConfig`], [`Transport`] | structs | the transport (simulator, UDP, TCP or serial), the decoder and the framer; [`LiveConfig::new`] reads plain lines, [`LiveConfig::from_device`] a [`ValidDevice`](super::ValidDevice), whose channels, if it names them, are fixed before the first line |
//! | [`LiveHandle`] | struct | [`receiver`](LiveHandle::receiver), [`control`](LiveHandle::control), [`stop`](LiveHandle::stop), [`is_finished`](LiveHandle::is_finished), [`join`](LiveHandle::join); dropping stops and joins |
//! | [`Control`], [`ControlFull`], [`CONTROL_QUEUE`] | enum, struct, const | a request to the running thread (record to a tap, stop recording, release what was held, open or close the raw feed, send bytes), handled at the top of its next round; 16 queued; a send is written at most [`MAX_SEND_PER_ROUND`] bytes a round |
//! | [`RawFeed`], [`RawLine`], [`RawLines`], [`RAW_QUEUE`] | structs, const | the terminal's feed: the lines the framer cuts, with the refused one marked, in a queue of 4 096 |
//! | [`LiveMessage`], [`Layout`], [`ChannelSamples`], [`LiveStats`] | types | what crosses the queue (`Layout` carries the units; `Relabel` is a late header naming channels that were named from data; `HeaderMismatch` is a header that differs from the channels a device fixed, sent once); the counters include the datagrams left out for coming from another IP address than the locked sender's, and that sender |
//! | [`LiveReport`], [`LiveEnd`] | types | what the thread returns: how it ended and the final counters (none when the thread panicked) |
//! | [`QUIET_AFTER`], [`QUIET_EVERY`] | const | from when on, and how often, the reader says that no sample comes: 1 s, 500 ms |
//! | [`QUEUE_CAPACITY`], [`MAX_BATCH_SAMPLES`], [`MAX_PENDING_SAMPLES`], [`MAX_SEND_PER_ROUND`] | const | 256 messages; 4 096 samples a message; 262 144 samples held while the queue is full; 4 096 bytes of a send written a round |
//!
//! ## Design
//!
//! ```mermaid
//! flowchart LR
//!     source["ByteSource (simulator, UDP, TCP, serial)"] -- read --> thread["reader thread"]
//!     thread --> framer["Framer"] --> decoder["FrameDecoder"]
//!     decoder -- "Samples, per channel" --> queue["sync_channel(256), try_send"]
//!     queue --> consumer["consumer"]
//!     stop["stop flag"] -.-> thread
//!     thread -- "return value" --> report["LiveReport"]
//! ```
//!
//! The socket is opened on the reader thread, so [`LiveSource::spawn`] returns at
//! once and a failure to open is the thread's [`LiveEnd::Failed`]. The first
//! message is [`LiveMessage::Opened`]; [`LiveMessage::Layout`] comes when the
//! decoder learns its names, before any [`LiveMessage::Samples`].
//!
//! Stopping is a flag the thread looks at between reads; a read never blocks
//! longer than [`READ_TIMEOUT`](super::source::READ_TIMEOUT), so the thread ends
//! within about that time.
//!
//! | File | Holds |
//! |---|---|
//! | `live/config.rs` | the settings of a source |
//! | `live/handle.rs` | the hold on a running thread, and the requests to it |
//! | `live/message.rs` | what the thread says |
//! | `live/reader.rs` | the thread: its rounds, the sender it accepts, the order of the samples |
//! | `live/frames.rs` | the frames of a read and their times |
//! | `live/outbox.rs` | what waits for room in the queue to the consumer |
//! | `live/tap.rs` | what goes to a recorder, or is kept for one |
//! | `live/quiet.rs` | when no sample comes |
//! | `live/sends.rs` | what is written to the source |
//! | `live/raw.rs` | the terminal's feed |
//! | `live/batch.rs` | samples grouped per channel |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::framer`], [`super::decoder`], [`super::device`], [`super::clock`], [`super::recorder`], [`super::source`] and the transports; `std::thread`, `std::sync` |
//! | Used by | `app/src/live.rs` (one handle per live connection) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod batch;
mod config;
mod frames;
mod handle;
mod message;
mod outbox;
mod quiet;
mod raw;
mod reader;
mod sends;
mod tap;
#[cfg(test)]
mod tests;

pub use config::{LiveConfig, Transport};
pub use handle::{Control, ControlFull, LiveHandle, LiveSource, CONTROL_QUEUE, QUEUE_CAPACITY};
pub use message::{ChannelSamples, Layout, LiveEnd, LiveMessage, LiveReport, LiveStats};
pub use outbox::{MAX_BATCH_SAMPLES, MAX_PENDING_SAMPLES};
pub use quiet::{QUIET_AFTER, QUIET_EVERY};
pub use raw::{RawFeed, RawLine, RawLines, RAW_QUEUE};
pub use sends::MAX_SEND_PER_ROUND;
