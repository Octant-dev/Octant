//! # Align door
//!
//! The state's side of a source's time offset: the intent `SetOffset`, and the
//! lookups the views use to find where a source sits. The offset itself and
//! the arithmetic on it are in [`crate::state::align`].
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/align_door.rs` | State | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `AppState::set_offset` | fn | the intent `SetOffset`: the offset of a source; a live source and an offset that would pass the limits of time are refused with a Warning |
//! | [`AppState::offset_of`] | fn | the offset of the source that holds a channel, 0 for an unknown one |
//! | [`AppState::source_offset`] | fn | the offset of the source called so |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::AppState`], [`crate::state::align`] |
//! | Used by | [`AppState::apply`](super::AppState), the plots, the readouts, the export |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::AppState;
use crate::state::{align, NoticeLevel};
use octant_origin::ChannelId;

impl AppState {
    /// The intent `SetOffset`: shows the source called `name` `offset_ns`
    /// nanoseconds from its own times. A live source is the reference and
    /// stays where it is; so does a source an offset would push past the
    /// limits of time. Either is said in a Warning.
    pub(super) fn set_offset(&mut self, name: &str, offset_ns: i64) {
        let Some(source) = self.sources.iter_mut().find(|source| source.name == name) else {
            return;
        };
        if source.is_live() || source.is_derived() {
            let text = if source.is_live() {
                format!(
                    "{} is live: it is the reference and cannot be moved.",
                    source.file
                )
            } else {
                format!(
                    "{} is computed: it follows the sources it comes from.",
                    source.file
                )
            };
            self.notify(NoticeLevel::Warning, text);
            return;
        }
        if source
            .span()
            .is_some_and(|span| !align::fits(&span, offset_ns))
        {
            let text = format!(
                "{} cannot move by that much: its times would pass the limits of time.",
                source.file
            );
            self.notify(NoticeLevel::Warning, text);
            return;
        }
        if source.offset_ns == offset_ns {
            return;
        }
        source.offset_ns = offset_ns;
        self.update_time(false);
        self.recompute_differences_of(name);
    }

    /// Returns how far the views show the source that holds `channel` from
    /// its own times, in nanoseconds; 0 for a channel that is not loaded.
    pub(crate) fn offset_of(&self, channel: &ChannelId) -> i64 {
        self.channel_index
            .get(channel)
            .and_then(|(source, _)| self.sources.get(*source))
            .map_or(0, |source| source.offset_ns)
    }

    /// Returns the offset of the source called `name`, 0 for an unknown one.
    pub(crate) fn source_offset(&self, name: &str) -> i64 {
        self.sources
            .iter()
            .find(|source| source.name == name)
            .map_or(0, |source| source.offset_ns)
    }
}

#[cfg(test)]
mod tests;
