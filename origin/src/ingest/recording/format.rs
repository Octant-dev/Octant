//! # The Numbers of the Format
//!
//! The magic, the version, the limits and the kind bytes of
//! `docs/RECORDING-FORMAT.md`, each in one place for the writer and the reader.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recording/format.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`VERSION`] | const | the major version this Octant writes and reads |
//! | `MAGIC`, `HEADER_LEN`, `FRAME_HEAD`, `FRAME_SUM` | const | what a file starts with, and what surrounds a payload |
//! | `MAX_PAYLOAD`, `MAX_FRAME_SAMPLES` | const | the limits of a frame: 32 MiB, 1 048 576 samples |
//! | `KIND_*`, `CHANNEL_*`, `LIMIT_*` | const | the kind of a frame, the kind of a channel, the bounds a limit has |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std` only |
//! | Used by | `writer.rs`, `reader.rs`, `frames.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

/// The first seven bytes of a recording: `OCTREC` and a zero.
pub(super) const MAGIC: [u8; 7] = *b"OCTREC\0";

/// The format's major version, the eighth byte of a file.
pub const VERSION: u8 = 1;

/// The length of what comes before the first frame: the magic and the version.
pub(super) const HEADER_LEN: usize = MAGIC.len() + 1;

/// The length of a frame's head: its kind and its payload's length.
pub(super) const FRAME_HEAD: usize = 1 + 4;

/// The length of the checksum that ends a frame.
pub(super) const FRAME_SUM: usize = 4;

/// The largest payload of one frame, in bytes. A frame with a longer one is
/// not read, and not written.
pub(super) const MAX_PAYLOAD: usize = 32 * 1024 * 1024;

/// The most samples one `Samples` frame holds.
pub(super) const MAX_FRAME_SAMPLES: usize = 1 << 20;

/// The kind byte of the `Source` frame.
pub(super) const KIND_SOURCE: u8 = 1;
/// The kind byte of the `Connection` frame.
pub(super) const KIND_CONNECTION: u8 = 2;
/// The kind byte of the `Layout` frame.
pub(super) const KIND_LAYOUT: u8 = 3;
/// The kind byte of the `Relabel` frame.
pub(super) const KIND_RELABEL: u8 = 4;
/// The kind byte of the `Samples` frame.
pub(super) const KIND_SAMPLES: u8 = 5;
/// The kind byte of the `Counters` frame.
pub(super) const KIND_COUNTERS: u8 = 6;
/// The kind byte of the `Loss` frame.
pub(super) const KIND_LOSS: u8 = 7;
/// The kind byte of the `End` frame.
pub(super) const KIND_END: u8 = 8;
/// The kind byte of the `Channels` frame.
pub(super) const KIND_CHANNELS: u8 = 9;
/// The kind byte of the `Run` frame.
pub(super) const KIND_RUN: u8 = 10;
/// The kind byte of the `Event` frame.
pub(super) const KIND_EVENT: u8 = 11;
/// The kind byte of the `Quiet` frame.
pub(super) const KIND_QUIET: u8 = 12;

/// The kind byte of a number in a `Channels` frame.
pub(super) const CHANNEL_NUMBER: u8 = 0;
/// The kind byte of an on/off channel in a `Channels` frame.
pub(super) const CHANNEL_BOOLEAN: u8 = 1;
/// The kind byte of a state channel in a `Channels` frame.
pub(super) const CHANNEL_STATE: u8 = 2;
/// The flag bit that says a limit has a low bound.
pub(super) const LIMIT_LOW: u8 = 1;
/// The flag bit that says a limit has a high bound.
pub(super) const LIMIT_HIGH: u8 = 2;
