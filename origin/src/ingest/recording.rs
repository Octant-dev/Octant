//! # Recording
//!
//! The Octant recording: a small, append-only binary file that holds what a
//! live source delivered (its channels, labels, units, kinds, samples, reconnects,
//! counters and losses), written frame by frame while the session runs and
//! read back exactly. The writer and the reader are pure over
//! [`std::io::Write`] and [`std::io::Read`], with no thread and no file; the
//! format is specified in `docs/RECORDING-FORMAT.md`.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recording.rs` | Core | Arturo de los Rios | 2026-11-28 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`RecordingWriter`] | struct | one method a frame kind, [`RecordingWriter::flush`], [`RecordingWriter::end`], and [`RecordingWriter::finish`] (writes `End`, flushes, gives the sink back) |
//! | [`read_recording`] | fn | a whole recording from a reader: every good frame, then where and why it stopped |
//! | [`Recording`], [`SourceInfo`], [`RecordedChannel`], [`Loss`] | struct | what a reading gives; [`Recording::descriptions`] holds what each channel is when the file has a `Channels` frame, [`Recording::run`] and [`Recording::events`] what the `Run` and `Event` frames hold |
//! | [`Recording::take_channels`], [`OpenedChannels`] | fn, struct | the recorded channels as channels, with what was left out counted |
//! | [`ChannelInfo`] | struct | one channel's segment, label and unit, as a layout lists them |
//! | [`Problem`], [`ProblemKind`] | struct, enum | the frame a reading stopped at, and why |
//! | [`RecordingError`] | enum | a file that is not a recording, or of a newer version, or a read that failed |
//! | [`VERSION`] | const | the format's major version |
//! | `format`, `payload`, `frames` | modules | the format's numbers; the fields of a payload; the payload of each frame kind, written and read side by side |
//! | `data`, `writer`, `reader`, `channels` | modules | what a recording holds; writing one; reading one; its channels made |
//!
//! ## Design
//!
//! - **Frames.** A file is the magic and the version, then frames
//!   `[kind u8][length u32][payload][crc32 u32]`, little-endian, the checksum
//!   over the kind, the length and the payload. Frames are only appended.
//! - **A crash is readable.** A reader keeps every good frame and stops at the
//!   first frame that is cut short, whose checksum fails, or that does not make
//!   sense; [`Recording::tail`] is the number of bytes it did not use and
//!   [`Recording::problem`] says what stopped it. A recording that stops at a
//!   frame boundary with no `End` frame is a recording that was not closed
//!   ([`Recording::ended_cleanly`] is `false`), with no problem to report.
//! - **A run and its marks.** Right after `Source`, a `Run` frame holds the
//!   run's id, the operator, a copy of the device file and the samples held
//!   before recording; an `Event` frame holds each mark made while recording.
//!   Both kinds are unknown to an older reader, which skips them.
//! - **How long it was listened to.** A `Quiet` frame says that no sample had
//!   come by a time. With the place of each `Connection` among the samples it
//!   gives [`Recording::listened`], so that a source that stopped sending is
//!   silent as long in its recording as it was live ([`crate::silence`]).
//! - **Forward compatible.** A frame of a kind this reader does not know is
//!   skipped by its length and counted; a file of a newer major version is
//!   refused, since its frames may mean something else.
//! - **Bounded.** A frame's payload is at most 32 MiB (`MAX_PAYLOAD`) and the
//!   reader never allocates from a length before the bytes are there, so a
//!   hostile file costs memory in proportion to its size, and no more than the
//!   most a line may have fields (4 096 channels, `MAX_FIELDS`) for a layout.
//! - **Exact.** Times are `i64` nanoseconds and values the bits of an `f64`;
//!   there is no text round trip.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::Channel`], [`crate::run`], [`crate::silence::Listened`], `ingest::crc32`; `std` only |
//! | Used by | the app's recorder thread (writes) and its recording opener (reads) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod channels;
mod data;
mod format;
mod frames;
mod payload;
mod reader;
#[cfg(test)]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "test data is small: offsets and counts fit any integer type"
)]
mod tests;
mod writer;

pub use channels::OpenedChannels;
pub use data::{ChannelInfo, Loss, Problem, ProblemKind, RecordedChannel, Recording, SourceInfo};
pub use format::VERSION;
pub use reader::{read_recording, RecordingError};
pub use writer::RecordingWriter;
