//! # Batch
//!
//! Samples that go out together, grouped per channel.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/live/batch.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `Batch` | struct | the samples of one message, with their count |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ChannelSamples`] |
//! | Used by | `outbox.rs`, `tap.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::ChannelSamples;
use crate::ingest::line_decoder::Decoded;

/// Samples that will be one message, grouped per channel.
#[derive(Debug, Default)]
pub(super) struct Batch {
    /// The samples per channel, in ascending channel order, none empty.
    pub(super) channels: Vec<ChannelSamples>,
    /// How many samples `channels` holds in all.
    pub(super) samples: usize,
}

impl Batch {
    /// Adds `sample` after the samples of its channel.
    #[inline]
    pub(super) fn push(&mut self, sample: &Decoded) {
        let place = self
            .channels
            .binary_search_by_key(&sample.channel, |group| group.channel);
        let at = place.unwrap_or_else(|at| {
            let group = ChannelSamples {
                channel: sample.channel,
                times: Vec::new(),
                values: Vec::new(),
            };
            self.channels.insert(at, group);
            at
        });
        let group = &mut self.channels[at];
        group.times.push(sample.time);
        group.values.push(sample.value);
        self.samples += 1;
    }
}
