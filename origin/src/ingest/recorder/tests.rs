//! # Tests of the Recorder
//!
//! What the tests of the recorder share: the messages a reader would hand over.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recorder/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `channels`, `layout_of`, `layout` | fn | the names of some channels, and the message that gives them |
//! | `samples` | fn | a message of samples |
//! | `BATCH` | const | samples enough to be written as a frame of their own |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::Recorder`], [`super::testing`] |
//! | Used by | the test files beside this one |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod batches;
mod endings;
mod frames;

use super::testing::{run, source, Memory};
use super::*;
use crate::ingest::decoded::ChannelNames;
use crate::ingest::live::{ChannelSamples, Layout, LiveStats};
use crate::ingest::recording::{read_recording, ProblemKind};
use crate::ChannelDescription;

/// Samples that fill a batch, so a message is a frame of its own.
const BATCH: i64 = super::RECORD_BATCH as i64;

/// Channels given as segment, label and unit.
fn channels(given: &[(&str, &str, Option<&str>)]) -> ChannelNames {
    ChannelNames {
        names: given.iter().map(|(name, ..)| (*name).to_owned()).collect(),
        labels: given
            .iter()
            .map(|(_, label, _)| (*label).to_owned())
            .collect(),
        units: given
            .iter()
            .map(|(.., unit)| unit.map(str::to_owned))
            .collect(),
    }
}

/// The layout of [`channels`] with no descriptions.
fn layout_of(given: &[(&str, &str, Option<&str>)]) -> RecordMessage {
    RecordMessage::Layout(Layout {
        channels: channels(given),
        descriptions: None,
    })
}

/// The layout of two channels.
fn layout() -> RecordMessage {
    layout_of(&[("a", "A", Some("V")), ("b", "B", None)])
}

/// `count` samples of `channel`, of the values and at the times from `from`.
fn samples(channel: usize, from: i64, count: i64) -> RecordMessage {
    RecordMessage::Samples(vec![ChannelSamples {
        channel,
        times: (from..from + count).map(Timestamp::from_nanos).collect(),
        values: (from..from + count).map(|n| n as f64).collect(),
    }])
}
